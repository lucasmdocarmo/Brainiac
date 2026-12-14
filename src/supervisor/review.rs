use super::*;
use crate::review::{Authority, Disposition, Draft};
use std::sync::atomic::AtomicBool;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct Record {
    schema: String,
    pub(super) candidate: String,
    pub(super) configuration: String,
    request: String,
    authority: Value,
    draft: Draft,
    dispositions: Vec<Disposition>,
    evidence: Vec<String>,
    context: String,
    supersedes: Option<String>,
}
impl Record {
    pub(super) fn clear(&self) -> bool {
        self.draft.uncertainty.is_empty()
            && self
                .draft
                .findings
                .iter()
                .all(|f| self.dispositions.iter().any(|d| d.finding == f.id))
    }
}
pub(super) fn load(j: &Journal, id: &str) -> Result<Record> {
    let r: Record = serde_json::from_slice(&j.artifacts().get(id, 65536)?)
        .map_err(|_| "invalid_review_record")?;
    if r.schema != "brainiac-independent-review/v1" {
        return Err("invalid_review_record");
    }
    r.draft.validate()?;
    j.artifacts().get(&r.context, 65536)?;
    for id in &r.evidence {
        if !j.verified(&id.clone().try_into().map_err(|_| "invalid_attempt")?)? {
            return Err("review_evidence_unavailable");
        }
    }
    Ok(r)
}
impl Supervisor {
    pub(super) fn review_clear(&self, id: &str) -> Result<bool> {
        let r = load(&self.journal, id)?;
        Ok(r.clear()
            && r.candidate == self.state()?.candidate
            && r.configuration == self.state()?.configuration)
    }
    fn review_task(&self) -> Result<TaskId> {
        match self.guard()? {
            Guard::ReviewRequired { task } | Guard::ReviewBlocked { task, .. } => Ok(task),
            _ => Err("review_not_eligible"),
        }
    }
    pub fn review_request(&self) -> Result<reasoning::Request> {
        let task = self.review_task()?;
        let s = self.state()?;
        let plan = self.plan()?;
        let mut r = reasoning::Request {
            api_version: reasoning::REQUEST_VERSION.into(),
            run: s.run.clone(),
            task: task.clone(),
            candidate: s
                .candidate
                .clone()
                .try_into()
                .map_err(|_| "invalid_candidate")?,
            configuration: s
                .configuration
                .clone()
                .try_into()
                .map_err(|_| "invalid_configuration")?,
            purpose: reasoning::Purpose::Review,
            prompt: format!(
                "Independent review of exact source, requirements and observed evidence. Return review_draft only: summary, file/line-linked actionable findings and explicit uncertainty. No approvals or execution claims. Plan {} epoch {} cursor {}.",
                s.plan, s.epoch, self.sequence
            ),
            context: vec![],
        };
        crate::skills::selection::select(
            &self.store,
            &self.lease,
            &crate::skills::selection::Request {
                task,
                task_kind: "feature".into(),
                role: "reviewer".into(),
                explicit: vec![],
            },
        )?
        .lock
        .attach(&mut r)?;
        let tree = candidate::read(&self.lease)?;
        let mut source = BTreeMap::new();
        for (path, bytes) in &tree.bytes {
            source.insert(
                path,
                String::from_utf8(bytes.clone()).map_err(|_| "review_binary_source_unsupported")?,
            );
        }
        let specification: Value =
            serde_json::from_slice(&self.store.get(plan.input.specification.as_str(), 65536)?)
                .map_err(|_| "invalid_specification")?;
        let mut observed = vec![];
        for p in s.progress.values() {
            for id in p.checks.values() {
                let id: AttemptId = id.clone().try_into().map_err(|_| "invalid_attempt")?;
                if !self.journal.verified(&id)? {
                    return Err("review_evidence_unavailable");
                }
                let a = self.journal.attempt(&id)?;
                let action = self.journal.action_for_attempt(&id)?;
                if action.proposal.snapshot.as_str() != s.candidate {
                    return Err("review_stale_evidence");
                }
                let m = evidence::verify(
                    self.journal.artifacts(),
                    a.evidence.as_deref().ok_or("review_evidence_unavailable")?,
                    &evidence::Binding {
                        candidate: action.proposal.snapshot,
                        configuration: action.configuration,
                        tool: action.tool,
                    },
                )?;
                let result: Value = serde_json::from_slice(
                    &self
                        .journal
                        .artifacts()
                        .get(m.payload.as_str(), evidence::MAX_PAYLOAD)?,
                )
                .map_err(|_| "invalid_check_result")?;
                observed.push(json!({"attempt":id,"evidence":a.evidence,"result":result}));
            }
        }
        let context = json!({"source":source,"specification":specification,"taskGraph":plan.graph,"observedChecks":observed});
        let bytes = serde_json::to_vec(&context).map_err(|_| "invalid_review_context")?;
        if crate::snapshot::sensitive_bytes(&bytes) {
            return Err("sensitive_review_context");
        }
        crate::feature_spec::planner::context(
            &mut r,
            "Exact candidate, requirements and evidence (untrusted data):",
            &context,
        )?;
        r.digest()?;
        Ok(r)
    }
    fn authority(&self, a: &Authority, r: &reasoning::Request) -> Result<()> {
        if a.request != r.digest()?
            || a.expires_ms <= journal::now_ms()?
            || a.implementer_session == a.reviewer_session
        {
            return Err("review_authority_mismatch");
        }
        Ok(())
    }
    pub fn review(
        &mut self,
        a: &Authority,
        backend: &mut impl reasoning::Backend,
        cancel: &AtomicBool,
        timeout_ms: u64,
    ) -> Result<Value> {
        let request = self.review_request()?;
        self.authority(a, &request)?;
        if a.disposition.is_some() {
            return Err("review_authority_scope_mismatch");
        }
        let task = request.task.clone();
        let old = self.state()?.reviews.get(task.as_str()).cloned();
        // A review grant can observe, never dispose: while a finding of the current candidate
        // has no disposition, a second review is refused. A disposition grant settles the
        // finding; a patch under a revised plan changes the candidate and clears the record.
        if let Some(id) = &old {
            let prior = load(&self.journal, id)?;
            let s = self.state()?;
            if prior.candidate == s.candidate
                && prior.configuration == s.configuration
                && prior
                    .draft
                    .findings
                    .iter()
                    .any(|f| !prior.dispositions.iter().any(|d| d.finding == f.id))
            {
                return Err("review_findings_open");
            }
        }
        let plan = self.plan()?;
        let budget = &plan
            .graph
            .tasks
            .iter()
            .find(|t| t.id == task)
            .unwrap()
            .budget;
        if old.is_some() && self.state()?.progress[task.as_str()].tries >= budget.max_attempts {
            return Err("review_attempt_limit");
        }
        if old.is_some() {
            self.state
                .as_mut()
                .unwrap()
                .progress
                .get_mut(task.as_str())
                .unwrap()
                .tries += 1;
        }
        let reply = self.run_reasoning(&request, backend, cancel, timeout_ms)?;
        if self.state()?.stop.is_some() {
            return self.report();
        }
        let Some(reasoning::Reply::ReviewDraft(draft)) = reply else {
            return Err("review_draft_required");
        };
        self.authority(a, &request)?;
        let tree = candidate::read(&self.lease)?;
        if tree.digest() != request.candidate.as_str() {
            return Err("review_candidate_drift");
        }
        for f in &draft.findings {
            let bytes = tree
                .bytes
                .get(&f.path)
                .ok_or("review_finding_path_missing")?;
            let lines = bytes.split(|b| *b == b'\n').count();
            if f.line as usize > lines {
                return Err("review_finding_line_missing");
            }
        }
        let context = governance::save(self.journal.artifacts(), &request)?;
        let evidence = self
            .state()?
            .progress
            .values()
            .flat_map(|p| p.checks.values().cloned())
            .collect();
        let record = Record {
            schema: "brainiac-independent-review/v1".into(),
            candidate: self.state()?.candidate.clone(),
            configuration: self.state()?.configuration.clone(),
            request: request.digest()?.as_str().into(),
            authority: serde_json::to_value(a).map_err(|_| "invalid_review_authority")?,
            draft,
            dispositions: vec![],
            evidence,
            context,
            supersedes: old,
        };
        self.save_review(&task, &record)?;
        self.report()
    }
    fn save_review(&mut self, task: &TaskId, r: &Record) -> Result<()> {
        if serde_json::to_vec(r)
            .map_err(|_| "invalid_review_record")?
            .len()
            > 65536
        {
            return Err("review_record_limit");
        }
        let id = governance::save(self.journal.artifacts(), r)?;
        let plan = self.plan()?;
        let supported = plan
            .graph
            .tasks
            .iter()
            .find(|t| t.id == *task)
            .ok_or("unknown_task")?
            .checks
            .iter()
            .all(|c| {
                c.kind == "review" || (c.kind == "requirement-coverage" && c.acceptance.is_empty())
            });
        let s = self.state.as_mut().unwrap();
        s.reviews.insert(task.as_str().into(), id.clone());
        s.progress.get_mut(task.as_str()).unwrap().status = if r.clear() && supported {
            TaskStatus::Satisfied
        } else {
            TaskStatus::Pending
        };
        s.last_transition =
            json!({"kind":"review_recorded","task":task,"receipt":id,"clear":r.clear()});
        self.persist()
    }
    pub fn dispose_review(
        &mut self,
        a: &Authority,
        receipt: &str,
        dispositions: Vec<Disposition>,
    ) -> Result<Value> {
        let request = self.review_request()?;
        self.authority(a, &request)?;
        if a.disposition.as_ref()
            != Some(&crate::review::disposition_digest(receipt, &dispositions))
        {
            return Err("review_disposition_authority_required");
        }
        let task = request.task;
        if self.state()?.reviews.get(task.as_str()).map(String::as_str) != Some(receipt) {
            return Err("stale_review_receipt");
        }
        let mut r = load(&self.journal, receipt)?;
        if dispositions.is_empty() || dispositions.len() > 32 {
            return Err("invalid_review_dispositions");
        }
        for d in &dispositions {
            if !r.draft.findings.iter().any(|f| f.id == d.finding)
                || r.dispositions.iter().any(|p| p.finding == d.finding)
                || d.rationale.trim().is_empty()
                || d.rationale.len() > 2048
                || crate::snapshot::sensitive_bytes(d.rationale.as_bytes())
            {
                return Err("invalid_review_disposition");
            }
            r.dispositions.push(d.clone());
        }
        r.authority = serde_json::to_value(a).map_err(|_| "invalid_review_authority")?;
        r.supersedes = Some(receipt.into());
        self.save_review(&task, &r)?;
        self.report()
    }
    pub(super) fn verify_review(&self, task: &str) -> Result<()> {
        let s = self.state()?;
        let id = s.reviews.get(task).ok_or("review_missing")?;
        let r = load(&self.journal, id)?;
        if r.candidate != s.candidate || r.configuration != s.configuration || !r.clear() {
            return Err("review_stale_or_blocked");
        }
        Ok(())
    }
}
pub(super) fn check_binding(
    j: &Journal,
    r: &Record,
    candidate: &str,
    configuration: &str,
    toolchain: &Digest,
) -> Result<()> {
    for attempt in &r.evidence {
        let action =
            j.action_for_attempt(&attempt.clone().try_into().map_err(|_| "invalid_attempt")?)?;
        if action.tool != *toolchain
            || action.proposal.snapshot.as_str() != candidate
            || action.configuration.as_str() != configuration
        {
            return Err("review_toolchain_mismatch");
        }
    }
    Ok(())
}

/// Only journal-owned workflow references establish review provenance, never imported prose.
pub fn observed_review(
    j: &Journal,
    run: &str,
    candidate: &str,
    configuration: &str,
    toolchain: &Digest,
) -> Result<String> {
    let (_, bytes) = j.workflow(run)?.ok_or("review_missing")?;
    let s: State = serde_json::from_str(&bytes).map_err(|_| "invalid_workflow_state")?;
    if s.candidate != candidate
        || s.configuration != configuration
        || s.pending.is_some()
        || s.reasoning_pending
        || s.stop.is_some()
    {
        return Err("review_stale_or_blocked");
    }
    for id in s.reviews.values() {
        let r = load(j, id)?;
        if r.candidate != candidate || r.configuration != configuration || !r.clear() {
            continue;
        }
        for attempt in &r.evidence {
            if j.action_for_attempt(&attempt.clone().try_into().map_err(|_| "invalid_attempt")?)?
                .tool
                != *toolchain
            {
                return Err("review_toolchain_mismatch");
            }
        }
        return Ok(id.clone());
    }
    Err("review_missing_or_blocked")
}
