//! Versioned text-file replacements with preconditions and durable recovery data.
use crate::{
    artifact_store::Result,
    blueprint::semantic::sha,
    bounded_fs,
    candidate::{self, FileIdentity},
    evidence,
    journal::{Admission, Journal, Outcome, Reconciliation},
    policy::{self, Area, ResolvedAction, Resource},
    protocol::records::*,
    workspace::Lease,
};
use rustix::fs::{AtFlags, Mode, OFlags, openat, renameat, unlinkat};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, fs::File, io::Write, os::unix::fs::MetadataExt, path::Path};

pub const MAX_BYTES: usize = 65536;
#[derive(Deserialize, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Patch {
    pub api_version: String,
    #[schemars(with = "String")]
    pub base: Digest,
    pub changes: Vec<Change>,
}
#[derive(Deserialize, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Change {
    pub path: String,
    #[schemars(with = "Option<String>")]
    pub before: Option<Digest>,
    pub after: Option<String>,
    pub executable: bool,
}
impl Patch {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > MAX_BYTES || crate::protocol::check_depth(bytes).is_err() {
            return Err("patch_document_limit");
        }
        let p: Self = serde_json::from_slice(bytes).map_err(|_| "invalid_patch")?;
        p.validate()?;
        Ok(p)
    }
    fn validate(&self) -> Result<()> {
        if self.api_version != "brainiac-patch/v1"
            || self.changes.is_empty()
            || self.changes.len() > 64
        {
            return Err("invalid_patch");
        }
        let mut names = BTreeSet::new();
        for c in &self.changes {
            if !c.path.is_ascii()
                || !policy::local_name(&c.path)
                || c.path.split('/').count() > 32
                || !names.insert(c.path.to_lowercase())
            {
                return Err("unsafe_patch_path");
            }
            if c.before.is_none() && c.after.is_none() {
                return Err("empty_patch_change");
            }
            if c.after
                .as_ref()
                .is_some_and(|s| s.contains('\0') || crate::snapshot::sensitive_bytes(s.as_bytes()))
            {
                return Err("sensitive_or_binary_patch");
            }
        }
        if serde_json::to_vec(self).map_err(|_| "invalid_patch")?.len() > MAX_BYTES {
            return Err("patch_document_limit");
        }
        Ok(())
    }
    pub fn digest(&self) -> Digest {
        Digest::try_from(policy::hash(self)).expect("SHA-256")
    }
}
/// Human-reviewable whole-file diffs. This performs no writes or journal changes.
pub fn preview(lease: &Lease, p: &Patch) -> Result<serde_json::Value> {
    p.validate()?;
    let tree = candidate::read(lease)?;
    if tree.digest() != p.base.as_str() {
        return Err("stale_candidate");
    }
    let root = lease.area("source")?;
    let mut changes = Vec::new();
    for c in &p.changes {
        let old = tree.files.get(&c.path);
        if old.map(|v| v.sha256.as_str()) != c.before.as_ref().map(Digest::as_str) {
            return Err("patch_conflict");
        }
        expected(
            &root,
            &c.path,
            c.before.as_ref().map(Digest::as_str),
            old.is_some_and(|v| v.executable),
        )?;
        parent(&root, &c.path)?;
        let before = tree
            .bytes
            .get(&c.path)
            .map(|b| {
                if b.contains(&0) || crate::snapshot::sensitive_bytes(b) {
                    return Err("sensitive_or_binary_patch");
                }
                std::str::from_utf8(b).map_err(|_| "sensitive_or_binary_patch")
            })
            .transpose()?;
        changes.push(
            serde_json::json!({"path":c.path,"before":before,"after":c.after,
            "old_executable":old.is_some_and(|v|v.executable),"new_executable":c.executable}),
        );
    }
    Ok(
        serde_json::json!({"schema":"brainiac-patch-preview/v1","format":"whole-file-replacement",
        "base":p.base,"patch":p.digest(),"tool":tool_digest(),"changes":changes}),
    )
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub path: String,
    pub before: Option<String>,
    pub after: Option<String>,
    pub old_executable: bool,
    pub new_executable: bool,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Intent {
    pub schema: String,
    pub attempt: AttemptId,
    pub before: String,
    pub after: String,
    pub configuration: Digest,
    pub tool: Digest,
    pub entries: Vec<Entry>,
}
#[derive(Serialize)]
pub struct Applied {
    pub schema: &'static str,
    pub before: String,
    pub after: String,
    pub intent: String,
    pub evidence: String,
}
pub fn tool_digest() -> Digest {
    Digest::try_from(sha(concat!(
        include_str!("patch.rs"),
        include_str!("candidate.rs"),
        include_str!("bounded_fs.rs"),
        include_str!("workspace.rs"),
        include_str!("policy.rs"),
        include_str!("journal.rs"),
        include_str!("evidence.rs"),
        include_str!("artifact_store.rs"),
        include_str!("../Cargo.lock")
    )
    .as_bytes()))
    .expect("SHA-256")
}
fn parent(root: &File, path: &str) -> Result<(File, String)> {
    let p = Path::new(path);
    let dir = match p.parent().filter(|p| !p.as_os_str().is_empty()) {
        Some(p) => bounded_fs::open_relative(root, p, true).map_err(|_| "unsafe_patch_parent")?,
        None => root.try_clone().map_err(|_| "unsafe_patch_parent")?,
    };
    Ok((
        dir,
        p.file_name()
            .and_then(|s| s.to_str())
            .ok_or("unsafe_patch_path")?
            .to_owned(),
    ))
}
fn action_matches(lease: &Lease, p: &Patch, a: &ResolvedAction) -> Result<()> {
    let mut resources = Vec::new();
    for change in &p.changes {
        resources.push(Resource {
            area: Area::SourceRead,
            name: change.path.clone(),
        });
        resources.push(Resource {
            area: Area::SourcePatch,
            name: change.path.clone(),
        });
    }
    if a.proposal.run.as_str() != format!("run:{}", lease.record.run)
        || a.configuration.as_str() != lease.record.configuration
        || a.proposal.snapshot != p.base
        || a.artifact != p.digest()
        || a.tool != tool_digest()
        || a.resources != resources
        || !matches!(&a.proposal.operation,Operation::Patch{diff} if *diff==p.digest())
    {
        return Err("patch_action_mismatch");
    }
    Ok(())
}
fn expected(root: &File, path: &str, digest: Option<&str>, executable: bool) -> Result<()> {
    match bounded_fs::open_relative(root, Path::new(path), false) {
        Ok(f) => {
            let meta = f.metadata().map_err(|_| "patch_read_failed")?;
            let bytes = bounded_fs::bytes(&f, 8 * 1024 * 1024).map_err(|_| "patch_read_failed")?;
            if meta.nlink() != 1
                || digest != Some(sha(&bytes).as_str())
                || (meta.mode() & 0o111 != 0) != executable
            {
                return Err("patch_conflict");
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && digest.is_none() => (),
        Err(_) => return Err("patch_conflict"),
    }
    Ok(())
}
pub fn apply(
    j: &mut Journal,
    lease: &Lease,
    id: AttemptId,
    p: &Patch,
    a: &ResolvedAction,
    admission: &Admission<'_>,
) -> Result<Applied> {
    p.validate()?;
    action_matches(lease, p, a)?;
    let root = lease.area("source")?;
    let mut tree = candidate::read(lease)?;
    let before = tree.digest();
    if before != p.base.as_str() {
        return Err("stale_candidate");
    }
    let mut entries = Vec::new();
    let mut parents = Vec::new();
    // Validate every precondition and parent before persisting or mutating.
    for c in &p.changes {
        let old = tree.files.get(&c.path);
        if old.map(|v| v.sha256.as_str()) != c.before.as_ref().map(Digest::as_str) {
            return Err("patch_conflict");
        }
        if tree.bytes.get(&c.path).is_some_and(|b| {
            b.contains(&0) || std::str::from_utf8(b).is_err() || crate::snapshot::sensitive_bytes(b)
        }) {
            return Err("sensitive_or_binary_patch");
        }
        expected(
            &root,
            &c.path,
            c.before.as_ref().map(Digest::as_str),
            old.is_some_and(|v| v.executable),
        )?;
        parents.push(parent(&root, &c.path)?);
        entries.push(Entry {
            path: c.path.clone(),
            before: old.map(|v| v.sha256.clone()),
            after: c.after.as_ref().map(|s| sha(s.as_bytes())),
            old_executable: old.is_some_and(|v| v.executable),
            new_executable: c.executable,
        });
    }
    for c in &p.changes {
        if let Some(bytes) = tree.bytes.get(&c.path) {
            j.artifacts().put(bytes, 8 * 1024 * 1024)?;
        }
        if let Some(after) = &c.after {
            j.artifacts().put(after.as_bytes(), MAX_BYTES)?;
            tree.files.insert(
                c.path.clone(),
                FileIdentity {
                    sha256: sha(after.as_bytes()),
                    executable: c.executable,
                },
            );
        } else {
            tree.files.remove(&c.path);
        }
    }
    let projected: usize = tree
        .files
        .keys()
        .map(|name| {
            p.changes
                .iter()
                .find(|c| &c.path == name)
                .and_then(|c| c.after.as_ref())
                .map_or_else(|| tree.bytes.get(name).map_or(0, Vec::len), String::len)
        })
        .sum();
    if tree.files.len() > 4096 || projected > 32 * 1024 * 1024 {
        return Err("candidate_limit");
    }
    let after = tree.digest();
    let intent = Intent {
        schema: "brainiac-patch-intent/v1".into(),
        attempt: id.clone(),
        before: before.clone(),
        after: after.clone(),
        configuration: a.configuration.clone(),
        tool: a.tool.clone(),
        entries,
    };
    let intent_id = j.artifacts().put(
        &serde_json::to_vec(&intent).map_err(|_| "invalid_patch_intent")?,
        MAX_BYTES,
    )?;
    let ticket = j.prepare(id.clone(), a, &[], admission)?;
    // Recheck observed edits before dispatch, including unmodified source files.
    if candidate::read(lease)?.digest() != before {
        return Err("stale_candidate");
    }
    let dispatch = Admission {
        now_ms: crate::journal::now_ms()?,
        ..*admission
    };
    j.start(&ticket, &dispatch)?;
    j.attach_external(&ticket, &format!("patch:{intent_id}"))?;
    let staging = lease.control()?;
    let result = (|| {
        for (index, (entry, (dir, name))) in intent.entries.iter().zip(&parents).enumerate() {
            expected(
                &root,
                &entry.path,
                entry.before.as_deref(),
                entry.old_executable,
            )?;
            if let Some(blob) = &entry.after {
                let bytes = j.artifacts().get(blob, MAX_BYTES)?;
                // O_EXCL and descriptor-relative rename keep link targets untouched.
                let temp = format!(
                    ".brainiac-{}-{index}",
                    id.as_str().trim_start_matches("attempt:")
                );
                let mut f = File::from(
                    openat(
                        &staging,
                        temp.as_str(),
                        OFlags::WRONLY
                            | OFlags::CREATE
                            | OFlags::EXCL
                            | OFlags::CLOEXEC
                            | OFlags::NOFOLLOW,
                        Mode::RUSR | Mode::WUSR,
                    )
                    .map_err(|_| "patch_stage_failed")?,
                );
                f.write_all(&bytes).map_err(|_| "patch_stage_failed")?;
                rustix::fs::fchmod(
                    &f,
                    if entry.new_executable {
                        Mode::RWXU
                    } else {
                        Mode::RUSR | Mode::WUSR
                    },
                )
                .map_err(|_| "patch_stage_failed")?;
                f.sync_all().map_err(|_| "patch_sync_failed")?;
                renameat(&staging, temp.as_str(), dir, name.as_str())
                    .map_err(|_| "patch_replace_failed")?;
            } else {
                unlinkat(dir, name.as_str(), AtFlags::empty())
                    .map_err(|_| "patch_delete_failed")?;
            }
            dir.sync_all().map_err(|_| "patch_sync_failed")?;
            staging.sync_all().map_err(|_| "patch_sync_failed")?;
            checkpoint(index);
        }
        if candidate::read(lease)?.digest() != after {
            return Err("candidate_changed_during_patch");
        }
        let evidence = record(j, &intent, evidence::Kind::ActionResult, true)?;
        j.finish(
            &ticket,
            Outcome::Succeeded,
            &evidence,
            crate::journal::now_ms()?,
        )?;
        Ok(Applied {
            schema: "brainiac-patch-result/v1",
            before,
            after,
            intent: intent_id,
            evidence: evidence.as_str().into(),
        })
    })();
    if result.is_err() {
        let _ = j.mark_unknown(&ticket, admission.now_ms);
    }
    result
}
fn record(j: &Journal, intent: &Intent, kind: evidence::Kind, passed: bool) -> Result<Digest> {
    let metadata = evidence::Metadata {
        binding: evidence::Binding {
            candidate: Digest::try_from(intent.before.clone())
                .map_err(|_| "invalid_patch_intent")?,
            configuration: intent.configuration.clone(),
            tool: intent.tool.clone(),
        },
        attempt: intent.attempt.clone(),
        producer: "native-patch".into(),
        kind,
        result: if passed {
            CheckResult::Passed
        } else {
            CheckResult::Failed
        },
    };
    Digest::try_from(evidence::record(
        j.artifacts(),
        metadata,
        serde_json::to_vec(intent)
            .map_err(|_| "invalid_patch_intent")?
            .as_slice(),
        &[],
    )?)
    .map_err(|_| "invalid_evidence_id")
}
/// Read-only inspection except for a terminal journal reconciliation when the
/// entire candidate matches a recorded boundary. Mixed edits stay unresolved.
pub fn reconcile(
    j: &mut Journal,
    lease: &Lease,
    id: &AttemptId,
    now_ms: u64,
) -> Result<serde_json::Value> {
    let attempt = j.attempt(id)?;
    if attempt.run != format!("run:{}", lease.record.run) {
        return Err("patch_run_mismatch");
    }
    // Only an unknown outcome can be reconciled. Checked first, so a settled attempt is never
    // reported as unknown when the candidate has moved on, and no evidence is written for it.
    if attempt.state != crate::journal::State::OutcomeUnknown {
        return Err("reconciliation_required");
    }
    let external = attempt.external_identity.ok_or("missing_patch_intent")?;
    let blob = external
        .strip_prefix("patch:")
        .ok_or("missing_patch_intent")?;
    let bytes = j.artifacts().get(blob, MAX_BYTES)?;
    let intent: Intent = serde_json::from_slice(&bytes).map_err(|_| "invalid_patch_intent")?;
    if intent.schema != "brainiac-patch-intent/v1"
        || intent.attempt != *id
        || intent.configuration.as_str() != lease.record.configuration
    {
        return Err("invalid_patch_intent");
    }
    let current = candidate::read(lease)?.digest();
    let passed = current == intent.after;
    let restored = current == intent.before;
    if !passed && !restored {
        return Ok(
            serde_json::json!({"state":"outcome_unknown","reason":"partial_or_conflicting_patch","intent":blob,"entries":intent.entries}),
        );
    }
    let proof = record(j, &intent, evidence::Kind::Reconciliation, passed)?;
    j.reconcile(
        id,
        &Reconciliation {
            outcome: if passed {
                Outcome::Succeeded
            } else {
                Outcome::Cancelled
            },
            evidence: &proof,
            external_identity: Some(&external),
            quiescent: true,
        },
        now_ms,
    )?;
    Ok(
        serde_json::json!({"state":if passed{"succeeded"}else{"cancelled"},"candidate":current,"evidence":proof}),
    )
}
#[cfg(not(test))]
fn checkpoint(_index: usize) {}
#[cfg(test)]
thread_local! {static CHECKPOINT:std::cell::Cell<Option<fn(usize)>>=const {std::cell::Cell::new(None)};}
#[cfg(test)]
fn checkpoint(index: usize) {
    CHECKPOINT.with(|h| {
        if let Some(f) = h.get() {
            f(index)
        }
    })
}

#[cfg(test)]
#[path = "../tests/support/actions.rs"]
mod test_support;
#[cfg(test)]
mod tests {
    use super::test_support::*;
    use super::*;
    use std::{
        fs,
        process::{Command, Stdio},
    };
    #[test]
    fn interrupted_patch_keeps_intent_and_requires_explicit_boundary_reconciliation() {
        for completed in [false, true] {
            let f = Fixture::new();
            let result = Command::new(std::env::current_exe().unwrap())
                .args(["--ignored", "--exact", "patch::tests::patch_crash_child"])
                .env("BRAINIAC_WORK", &f.work)
                .env("BRAINIAC_STATE", &f.state)
                .env("BRAINIAC_AFTER", if completed { "2" } else { "0" })
                .stdout(Stdio::null())
                .status()
                .unwrap();
            assert!(!result.success());
            let lease = f.lease();
            let mut j = Journal::open(&f.state).unwrap();
            assert_eq!(
                j.attempt(&attempt()).unwrap().state,
                crate::journal::State::OutcomeUnknown
            );
            let report = reconcile(&mut j, &lease, &attempt(), 100).unwrap();
            if completed {
                assert_eq!(report["state"], "succeeded");
                assert!(j.verified(&attempt()).unwrap());
            } else {
                assert_eq!(report["state"], "outcome_unknown");
                assert_eq!(
                    fs::read(lease.root.join("source/src/main.rs")).unwrap(),
                    b"changed\n"
                );
                assert!(!lease.root.join("source/src/new.rs").exists());
                // The operator restores the recorded original. Reconciliation observes;
                // it neither replays the patch nor silently performs rollback.
                let blob = report["entries"][0]["before"].as_str().unwrap();
                fs::write(
                    lease.root.join("source/src/main.rs"),
                    j.artifacts().get(blob, 65536).unwrap(),
                )
                .unwrap();
                let report = reconcile(&mut j, &lease, &attempt(), 101).unwrap();
                assert_eq!(report["state"], "cancelled");
            }
            assert_eq!(
                fs::read(f.project.join("src/main.rs")).unwrap(),
                b"original\n"
            );
        }
    }
    #[test]
    #[ignore = "killed-writer subprocess invoked by interrupted_patch test"]
    fn patch_crash_child() {
        let work = std::env::var_os("BRAINIAC_WORK").unwrap();
        let state = std::env::var_os("BRAINIAC_STATE").unwrap();
        let lease = crate::workspace::Manager::open(Path::new(&work))
            .unwrap()
            .claim("test")
            .unwrap();
        let p = test_support::patch(&lease);
        let a = patch_action(&lease, &p);
        CHECKPOINT.with(|h| {
            h.set(Some(|index| {
                if index
                    == std::env::var("BRAINIAC_AFTER")
                        .unwrap()
                        .parse::<usize>()
                        .unwrap()
                {
                    // SIGKILL has no unwinding/destructor path.
                    let result = std::process::Command::new("/bin/kill")
                        .args(["-KILL", &std::process::id().to_string()])
                        .status();
                    panic!("kill failed: {result:?}");
                }
            }))
        });
        let mut j = Journal::open(Path::new(&state)).unwrap();
        admitted(&a, &host(), |ad| {
            super::apply(&mut j, &lease, attempt(), &p, &a, ad)
        })
        .unwrap();
        panic!("crash checkpoint missed");
    }
}
