//! Whole-feature completion is derived from current native evidence, never model prose.
use super::*;
use crate::{
    feature_spec::{self, planner as specs},
    verification,
};
use std::collections::BTreeSet;

fn check_actions(j: &Journal, s: &State) -> Result<verification::Request> {
    let mut actions = BTreeMap::new();
    for p in s.progress.values() {
        for (kind, attempt) in &p.checks {
            let id = attempt.clone().try_into().map_err(|_| "invalid_attempt")?;
            let a = j.action_for_attempt(&id)?;
            actions.insert(kind.clone(), a.proposal.id);
        }
    }
    Ok(verification::Request { actions })
}

/// Coverage proves declared criterion-to-check traceability and observed outcomes.
/// It does not prove that a test oracle fully describes arbitrary natural language.
pub fn observed_coverage(store: &Store, lease: &Lease, j: &Journal) -> Result<Value> {
    let run = format!("run:{}", lease.record.run);
    let (_, bytes) = j.workflow(&run)?.ok_or("coverage_workflow_missing")?;
    let s: State = serde_json::from_str(&bytes).map_err(|_| "invalid_workflow_state")?;
    if s.candidate != candidate::read(lease)?.digest()
        || s.configuration != lease.record.configuration
        || s.pending.is_some()
        || s.reasoning_pending
        || s.stop.is_some()
    {
        return Err("coverage_stale_or_unresolved");
    }
    if j.attempts()?.iter().any(|a| {
        a.run == run
            && matches!(
                a.state,
                AttemptState::Prepared | AttemptState::Running | AttemptState::OutcomeUnknown
            )
    }) {
        return Err("coverage_unknown_action");
    }
    let plan = planner::old_plan(store, &s.plan)?;
    let spec = specs::load_spec(store, plan.input.specification.as_str())?;
    let frozen = governance::Frozen::load(store, lease)?;
    let profile = verification::Profile::read(frozen.config(false)?)?;
    let adapter = if frozen.blueprint.language() == "rust" {
        checks::Adapter::Cargo
    } else {
        checks::Adapter::CmakeCtest
    };
    let mut rows = vec![];
    for task in &plan.graph.tasks {
        if task.role != Role::Reviewer
            && s.progress.get(task.id.as_str()).map(|p| p.status) != Some(TaskStatus::Satisfied)
        {
            return Err("coverage_task_incomplete");
        }
        if task.role == Role::Reviewer {
            let id = s.reviews.get(task.id.as_str()).ok_or("review_missing")?;
            let r = super::review::load(j, id)?;
            super::review::check_binding(
                j,
                &r,
                &s.candidate,
                &s.configuration,
                &profile.toolchain,
            )?;
            if !r.clear() || r.candidate != s.candidate || r.configuration != s.configuration {
                return Err("review_stale_or_blocked");
            }
        }
        for c in &task.checks {
            // This is the graph/evidence gate itself, not a general analysis adapter.
            if c.kind == "requirement-coverage" {
                if !c.acceptance.is_empty() {
                    return Err("analysis_evidence_unsupported");
                }
                continue;
            }
            let proof = if c.kind == "review" {
                let id = s.reviews.get(task.id.as_str()).ok_or("review_missing")?;
                observed_review(j, &run, &s.candidate, &s.configuration, &profile.toolchain)?;
                id.clone()
            } else {
                let attempt = s.progress[task.id.as_str()]
                    .checks
                    .get(&c.kind)
                    .ok_or("coverage_check_missing")?;
                let id = attempt.clone().try_into().map_err(|_| "invalid_attempt")?;
                let a = j.action_for_attempt(&id)?;
                if a.proposal.task != task.id
                    || a.proposal.operation
                        != (Operation::Check {
                            adapter: adapter.name().into(),
                            profile: adapter.profile().into(),
                        })
                {
                    return Err("coverage_check_binding_mismatch");
                }
                let (status, _, proof) = verification::observed(
                    j,
                    lease,
                    &profile,
                    &c.kind,
                    &a.proposal.id,
                    &s.candidate,
                );
                if status != "passed" {
                    return Err("coverage_check_not_passed");
                }
                proof.ok_or("coverage_evidence_missing")?
            };
            rows.push(json!({"task":task.id,"requirement":c.requirement,"acceptance":c.acceptance,"check":c.id,"kind":c.kind,"evidence":proof}));
        }
    }
    for req in &spec.proposed.requirements {
        if !req.mandatory {
            continue;
        }
        for ac in &req.acceptance {
            if ac.method == feature_spec::Method::Analysis {
                return Err("analysis_evidence_unsupported");
            }
            if !rows.iter().any(|r| {
                r["requirement"] == req.id.as_str()
                    && r["acceptance"]
                        .as_array()
                        .is_some_and(|v| v.iter().any(|a| a == &ac.id))
            }) {
                return Err("acceptance_evidence_missing");
            }
        }
    }
    Ok(
        json!({"schema":"brainiac-requirement-coverage/v1","run":run,"candidate":s.candidate,"configuration":s.configuration,"plan":s.plan,"specification":plan.input.specification,"mappings":rows}),
    )
}

impl Supervisor {
    pub fn completion(&self) -> Result<Value> {
        let s = self.state()?;
        let guard = self.guard()?;
        let coverage = observed_coverage(&self.store, &self.lease, &self.journal);
        let checks = verification::evaluate(
            &self.store,
            &self.lease,
            &self.journal,
            &check_actions(&self.journal, s)?,
        )?;
        let unresolved = self.journal.attempts()?.iter().any(|a| {
            a.run == s.run.as_str()
                && matches!(
                    a.state,
                    AttemptState::Prepared | AttemptState::Running | AttemptState::OutcomeUnknown
                )
        }) || s.pending.is_some()
            || s.reasoning_pending;
        let status = if unresolved {
            "unresolved"
        } else if matches!(guard, Guard::TasksSatisfied)
            && checks.report.checks_satisfied
            && coverage.is_ok()
        {
            "verified"
        } else {
            "incomplete"
        };
        Ok(
            json!({"schema":"brainiac-completion/v1","status":status,"run":s.run,"candidate":s.candidate,"configuration":s.configuration,"plan":s.plan,"guard":guard,"coverage":coverage.as_ref().ok(),"coverageDiagnostic":coverage.as_ref().err(),"verification":checks,"tasks":s.progress}),
        )
    }

    /// Operator-requested local export to the existing immutable journal artifact store.
    /// No deployment, target mutation, or externally chosen output path is involved.
    pub fn export(&self) -> Result<Value> {
        let completion = self.completion()?;
        let s = self.state()?;
        let frozen = governance::Frozen::load(&self.store, &self.lease)?;
        let tree = candidate::read(&self.lease)?;
        let before: BTreeMap<_, _> = frozen
            .archive
            .files
            .iter()
            .map(|f| (f.path.to_string_lossy().into_owned(), f))
            .collect();
        let names: BTreeSet<_> = before.keys().chain(tree.files.keys()).cloned().collect();
        let mut diff = String::new();
        let mut changes = vec![];
        for name in names {
            let old = before.get(&name);
            let new = tree.bytes.get(&name);
            let mode = tree.files.get(&name).is_some_and(|f| f.executable);
            if old.map(|f| (f.bytes.as_slice(), f.executable)) == new.map(|b| (b.as_slice(), mode))
            {
                continue;
            }
            let old_text = std::str::from_utf8(old.map(|f| f.bytes.as_slice()).unwrap_or_default())
                .map_err(|_| "binary_export_unsupported")?;
            let new_text = std::str::from_utf8(new.map(Vec::as_slice).unwrap_or_default())
                .map_err(|_| "binary_export_unsupported")?;
            if crate::snapshot::sensitive_bytes(old_text.as_bytes())
                || crate::snapshot::sensitive_bytes(new_text.as_bytes())
            {
                return Err("sensitive_export_content");
            }
            diff.push_str(&text_diff(
                &name,
                old.map(|_| old_text),
                old.is_some_and(|f| f.executable),
                new.map(|_| new_text),
                mode,
            ));
            changes.push(json!({"path":name,"before":old.map(|f| crate::blueprint::semantic::sha(&f.bytes)),"after":new.map(|_|new_text),"executable":mode}));
        }
        let plan = self.plan()?;
        let specification: Value =
            serde_json::from_slice(&self.store.get(plan.input.specification.as_str(), 262144)?)
                .map_err(|_| "invalid_specification")?;
        let mut artifacts = BTreeMap::new();
        let mut attempts = vec![];
        for attempt in self
            .journal
            .attempts()?
            .into_iter()
            .filter(|a| a.run == s.run.as_str())
        {
            let action = self.journal.action_for_attempt(
                &attempt
                    .id
                    .clone()
                    .try_into()
                    .map_err(|_| "invalid_attempt")?,
            )?;
            if matches!(action.proposal.operation, Operation::Check { .. }) {
                artifacts.insert(
                    action.artifact.as_str().to_owned(),
                    self.journal
                        .artifacts()
                        .get(action.artifact.as_str(), evidence::MAX_PAYLOAD)?,
                );
            }
            if let Some(intent) = attempt
                .external_identity
                .as_deref()
                .and_then(|s| s.strip_prefix("patch:"))
            {
                artifacts.insert(
                    intent.to_owned(),
                    self.journal.artifacts().get(intent, 65536)?,
                );
            }
            let action_id = governance::save(self.journal.artifacts(), &action)?;
            artifacts.insert(
                action_id.clone(),
                self.journal
                    .artifacts()
                    .get(&action_id, evidence::MAX_PAYLOAD)?,
            );
            if let Some(id) = &attempt.evidence {
                let bytes = self.journal.artifacts().get(id, evidence::MAX_PAYLOAD)?;
                let v: Value = serde_json::from_slice(&bytes).map_err(|_| "invalid_evidence")?;
                if let Some(payload) = v["payload"].as_str() {
                    let bytes = self
                        .journal
                        .artifacts()
                        .get(payload, evidence::MAX_PAYLOAD)?;
                    artifacts.insert(payload.to_owned(), bytes);
                }
                artifacts.insert(id.clone(), bytes);
            }
            if artifacts.values().map(Vec::len).sum::<usize>() > 8 * 1024 * 1024 {
                return Err("delivery_evidence_limit");
            }
            attempts.push(serde_json::to_value(attempt).map_err(|_| "invalid_attempt")?);
        }
        for id in s.reviews.values() {
            let bytes = self.journal.artifacts().get(id, 65536)?;
            let r: Value = serde_json::from_slice(&bytes).map_err(|_| "invalid_review_record")?;
            if let Some(context) = r["context"].as_str() {
                artifacts.insert(
                    context.to_owned(),
                    self.journal.artifacts().get(context, 65536)?,
                );
            }
            artifacts.insert(id.clone(), bytes);
        }
        for bytes in artifacts.values() {
            if crate::snapshot::sensitive_bytes(bytes) {
                return Err("sensitive_export_content");
            }
        }
        let bundle = json!({"schema":"brainiac-delivery/v1","status":completion["status"],"completion":completion,"snapshot":self.lease.record.snapshot,"plan":plan,"specification":specification,"diff":diff,"changes":changes,"reviews":s.reviews,"attempts":attempts,"artifacts":artifacts,"toolchain":verification::Profile::read(frozen.config(false)?)?.toolchain,"limitations":["Offline scripted reasoning; model quality not established","Coverage validates declared mappings and observed checks, not semantic completeness of test oracles","Reviewed cooperating macOS execution only; no hostile-code isolation qualification","Export does not merge, publish or deploy"]});
        let bytes = serde_json::to_vec(&bundle).map_err(|_| "invalid_delivery")?;
        if crate::snapshot::sensitive_bytes(&bytes) {
            return Err("sensitive_export_content");
        }
        self.check_candidate()?;
        let id = self.journal.artifacts().put(&bytes, 32 * 1024 * 1024)?;
        Ok(
            json!({"schema":"brainiac-delivery-receipt/v1","status":bundle["status"],"id":id,"path":self.journal.artifacts().root().join(&id),"candidate":s.candidate}),
        )
    }
}

fn text_diff(
    name: &str,
    old: Option<&str>,
    old_exec: bool,
    new: Option<&str>,
    new_exec: bool,
) -> String {
    let a = serde_json::to_string(&format!("a/{name}")).unwrap();
    let b = serde_json::to_string(&format!("b/{name}")).unwrap();
    let mut diff = format!("diff --git {a} {b}\n");
    let old_mode = if old_exec { "100755" } else { "100644" };
    let new_mode = if new_exec { "100755" } else { "100644" };
    match (old, new) {
        (None, Some(_)) => diff.push_str(&format!("new file mode {new_mode}\n")),
        (Some(_), None) => diff.push_str(&format!("deleted file mode {old_mode}\n")),
        _ if old_mode != new_mode => {
            diff.push_str(&format!("old mode {old_mode}\nnew mode {new_mode}\n"))
        }
        _ => (),
    }
    let old_text = old.unwrap_or_default();
    let new_text = new.unwrap_or_default();
    if old_text != new_text {
        diff.push_str(&format!(
            "--- {}\n+++ {}\n",
            if old.is_some() { &a } else { "/dev/null" },
            if new.is_some() { &b } else { "/dev/null" }
        ));
        let n = old_text.lines().count();
        let m = new_text.lines().count();
        diff.push_str(&format!(
            "@@ -{},{} +{},{} @@\n",
            usize::from(n > 0),
            n,
            usize::from(m > 0),
            m
        ));
        for (prefix, text) in [('-', old_text), ('+', new_text)] {
            for line in text.split_inclusive('\n') {
                diff.push(prefix);
                diff.push_str(line);
                if !line.ends_with('\n') {
                    diff.push_str("\n\\ No newline at end of file\n");
                }
            }
        }
    }
    diff
}

#[cfg(test)]
mod export_tests {
    use super::text_diff;
    use std::{fs, os::unix::fs::PermissionsExt, process::Command};
    #[test]
    fn git_applies_add_delete_empty_modes_quoted_names_and_line_endings() {
        for (name, old, old_exec, new, new_exec) in [
            ("empty.txt", None, false, Some(""), false),
            ("removed.txt", Some(""), false, None, false),
            (
                "mode.sh",
                Some("echo fixture\n"),
                false,
                Some("echo fixture\n"),
                true,
            ),
            (
                "space quote\".txt",
                Some("old\r\nlast"),
                false,
                Some("new\r\nlast\n"),
                false,
            ),
            ("new.txt", None, false, Some("added without newline"), false),
            (
                "delete.txt",
                Some("deleted without newline"),
                false,
                None,
                false,
            ),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            git2::Repository::init(tmp.path()).unwrap();
            let file = tmp.path().join(name);
            if let Some(text) = old {
                fs::write(&file, text).unwrap();
                fs::set_permissions(
                    &file,
                    fs::Permissions::from_mode(if old_exec { 0o755 } else { 0o644 }),
                )
                .unwrap();
            }
            let patch = tmp.path().join("change.patch");
            fs::write(&patch, text_diff(name, old, old_exec, new, new_exec)).unwrap();
            let out = Command::new("git")
                .arg("apply")
                .arg(&patch)
                .current_dir(tmp.path())
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{name}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            if let Some(text) = new {
                assert_eq!(fs::read_to_string(&file).unwrap(), text);
                assert_eq!(
                    fs::metadata(&file).unwrap().permissions().mode() & 0o111 != 0,
                    new_exec
                );
            } else {
                assert!(!file.exists());
            }
        }
    }
}
