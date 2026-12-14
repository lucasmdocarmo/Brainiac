use super::*;
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct Cycle {
    pub task: TaskId,
    pub patch_pending: bool,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct History {
    pub task: TaskId,
    pub attempt: String,
    pub signature: String,
    pub candidate: String,
    pub reason: String,
}
impl Supervisor {
    pub fn diagnose(&self) -> Result<Value> {
        match self.guard()? {
            Guard::RetryRequired {
                task,
                failure: Some(Failure::CheckFailed),
            } => self.diagnosis_for(&task),
            _ => Err("repair_not_eligible"),
        }
    }
    pub(super) fn diagnosis_for(&self, task: &TaskId) -> Result<Value> {
        let s = self.state()?;
        let id: AttemptId = s
            .progress
            .get(task.as_str())
            .and_then(|p| p.last_attempt.clone())
            .ok_or("failure_not_recorded")?
            .try_into()
            .map_err(|_| "invalid_attempt")?;
        let a = self.journal.attempt(&id)?;
        if a.state != AttemptState::Failed {
            return Err("repair_requires_failed_check");
        }
        let action = self.journal.action_for_attempt(&id)?;
        if action.proposal.snapshot.as_str() != s.candidate
            || action.configuration.as_str() != s.configuration
            || action.proposal.task != *task
        {
            return Err("stale_failure");
        }
        let check = checks::Check::read(
            &self
                .journal
                .artifacts()
                .get(action.artifact.as_str(), 65536)?,
        )?;
        if check.digest() != action.artifact
            || !matches!(check.phase, checks::Phase::Build | checks::Phase::Test)
            || check.operation() != action.proposal.operation
        {
            return Err("repair_requires_failed_check");
        }
        let receipt = a.evidence.ok_or("missing_failure_evidence")?;
        let m = evidence::verify(
            self.journal.artifacts(),
            &receipt,
            &evidence::Binding {
                candidate: action.proposal.snapshot,
                configuration: action.configuration,
                tool: action.tool,
            },
        )?;
        if m.attempt != id
            || m.result != CheckResult::Failed
            || m.kind != evidence::Kind::Check
            || m.redacted
            || m.truncated
        {
            return Err("incomplete_failure_evidence");
        }
        let result: Value = serde_json::from_slice(
            &self
                .journal
                .artifacts()
                .get(m.payload.as_str(), evidence::MAX_PAYLOAD)?,
        )
        .map_err(|_| "invalid_failure_evidence")?;
        let class = result["check"]["status"]
            .as_str()
            .ok_or("invalid_failure_evidence")?;
        if !matches!(class, "compile_failed" | "tests_failed" | "no_tests") {
            return Err("failure_requires_host_intervention");
        }
        let snippet = |name: &str| -> Result<String> {
            if result[name]["withheld"] != false || result[name]["truncated"] != false {
                return Err("incomplete_failure_evidence");
            }
            let bytes: Vec<u8> = serde_json::from_value(result[name]["bytes"].clone())
                .map_err(|_| "invalid_failure_evidence")?;
            Ok(String::from_utf8_lossy(&bytes).chars().take(2048).collect())
        };
        // Conservative repeat detector: a second failure of the same native class stops.
        // This may stop distinct defects; it cannot silently spend another repair cycle.
        let signature = policy::hash(&(
            task.as_str(),
            class,
            check.phase,
            result["exit_code"].clone(),
        ));
        Ok(
            json!({"schema":"brainiac-repair-diagnosis/v1","task":task,"attempt":id,"candidate":s.candidate,"evidence":receipt,"class":class,"signature":signature,"stdout":snippet("stdout")?,"stderr":snippet("stderr")?,"limit":"2048 characters per stream; full immutable evidence retained"}),
        )
    }
    pub fn repair(&mut self, sequence: u64, reason: &str) -> Result<Value> {
        if sequence != self.sequence {
            return Err("stale_workflow_cursor");
        }
        if reason.trim().is_empty()
            || reason.len() > 2048
            || crate::snapshot::sensitive_bytes(reason.as_bytes())
        {
            return Err("invalid_repair_reason");
        }
        let d = self.diagnose()?;
        let task: TaskId = d["task"]
            .as_str()
            .unwrap()
            .to_string()
            .try_into()
            .map_err(|_| "unknown_task")?;
        let plan = self.plan()?;
        let budget = &plan
            .graph
            .tasks
            .iter()
            .find(|t| t.id == task)
            .ok_or("unknown_task")?
            .budget;
        let s = self.state()?;
        let signature = d["signature"].as_str().unwrap();
        let stop = if s
            .repairs
            .iter()
            .any(|r| r.task == task && r.signature == signature)
        {
            Some("repair_repeat_failure")
        } else if s.repairs.len() >= plan.repair_limit as usize
            || s.progress[task.as_str()].tries >= budget.max_attempts
        {
            Some("repair_budget_exhausted")
        } else {
            None
        };
        if let Some(reason) = stop {
            self.stop(reason)?;
            return self.report();
        }
        let s = self.state.as_mut().unwrap();
        s.repairs.push(History {
            task: task.clone(),
            attempt: d["attempt"].as_str().unwrap().into(),
            signature: signature.into(),
            candidate: s.candidate.clone(),
            reason: reason.into(),
        });
        s.repair = Some(Cycle {
            task: task.clone(),
            patch_pending: true,
        });
        let p = s.progress.get_mut(task.as_str()).unwrap();
        p.tries += 1;
        p.status = TaskStatus::Pending;
        p.failure = None;
        p.reserved_ms = 0;
        p.attempt_started_ms = None;
        p.checks.clear();
        s.last_transition = json!({"kind":"repair_started","diagnosis":d,"reason":reason});
        self.persist()?;
        self.report()
    }
}
