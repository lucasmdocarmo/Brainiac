//! Single workspace owner; deterministic scheduling; effects stay in native adapters.
use crate::{
    artifact_store::{Result, Store},
    authority::Effect,
    candidate, checks, evidence, executor, governance,
    journal::{self, Admission, Journal, State as AttemptState},
    patch,
    policy::{self, ResolvedAction},
    protocol::records::*,
    reasoning,
    task_plan::{
        Role,
        planner::{self, Plan},
    },
    workspace::{Lease, Manager},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Pending,
    Running,
    Satisfied,
    Failed,
    WaitingAuthority,
    Cancelled,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Failure {
    CheckFailed,
    Authority,
    Preflight,
    Cancelled,
    InterruptedBeforeDispatch,
    Reasoning,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Progress {
    status: TaskStatus,
    tries: u32,
    steps: u32,
    reserved_ms: u64,
    attempt_started_ms: Option<u64>,
    failure: Option<Failure>,
    outputs: Vec<String>,
    checks: BTreeMap<String, String>,
    #[serde(default)]
    last_attempt: Option<String>,
}
impl Default for Progress {
    fn default() -> Self {
        Self {
            status: TaskStatus::Pending,
            tries: 1,
            steps: 0,
            reserved_ms: 0,
            attempt_started_ms: None,
            failure: None,
            outputs: vec![],
            checks: BTreeMap::new(),
            last_attempt: None,
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Pending {
    task: TaskId,
    attempt: AttemptId,
    action: ActionId,
    kind: String,
    input: String,
    trace: Option<Value>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct State {
    schema: String,
    run: RunId,
    plan: String,
    epoch: u32,
    candidate: String,
    configuration: String,
    started_ms: u64,
    wall_limit_ms: u64,
    reserved_ms: u64,
    progress: BTreeMap<String, Progress>,
    pending: Option<Pending>,
    last_transition: Value,
    #[serde(default)]
    stop: Option<String>,
    #[serde(default)]
    reasoning_pending: bool,
    #[serde(default)]
    repair: Option<repair::Cycle>,
    #[serde(default)]
    repairs: Vec<repair::History>,
    #[serde(default)]
    reviews: BTreeMap<String, String>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub enum Work {
    Design { content: String },
    Patch(patch::Patch),
    Check(Box<checks::Check>),
    Command(executor::CommandSpec),
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Packet {
    pub api_version: String,
    pub sequence: u64,
    pub task: TaskId,
    pub action: ResolvedAction,
    pub work: Work,
    /// Optional one-turn BRC-017 script. Only matching action proposals may act.
    pub script: Option<String>,
}
impl Packet {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        governance::decode(bytes)
    }
}
/// Not deserializable; minted by the current owner and fenced at dispatch.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ticket {
    generation: i64,
    sequence: u64,
    plan: String,
    task: TaskId,
}
impl Ticket {
    pub fn task(&self) -> &TaskId {
        &self.task
    }
    pub fn sequence(&self) -> u64 {
        self.sequence
    }
}
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Guard {
    Ready {
        task: TaskId,
    },
    ReconciliationRequired {
        attempts: Vec<String>,
    },
    RetryRequired {
        task: TaskId,
        failure: Option<Failure>,
    },
    UnsupportedCheck {
        task: TaskId,
        checks: Vec<String>,
    },
    BudgetExhausted,
    TasksSatisfied,
    ReviewRequired {
        task: TaskId,
    },
    ReviewBlocked {
        task: TaskId,
        receipt: String,
    },
    Stopped {
        reason: String,
    },
}
pub struct Supervisor {
    lease: Lease,
    journal: Journal,
    store: Store,
    state: Option<State>,
    sequence: u64,
    poisoned: bool,
}
impl Supervisor {
    pub fn open(root: &Path, run: &str, journal_path: &Path, store_path: &Path) -> Result<Self> {
        let root = root.canonicalize().map_err(|_| "invalid_workspace_root")?;
        let lease = Manager::open(&root)?.claim(run)?;
        let jp = journal_path
            .canonicalize()
            .map_err(|_| "invalid_journal_root")?;
        let sp = store_path.canonicalize().map_err(|_| "invalid_store")?;
        for a in [&root, &lease.record.project] {
            for b in [&jp, &sp] {
                if a.starts_with(b) || b.starts_with(a) {
                    return Err("overlapping_supervisor_state");
                }
            }
        }
        if jp.starts_with(&sp) || sp.starts_with(&jp) {
            return Err("overlapping_supervisor_state");
        }
        let journal = Journal::open(&jp)?;
        let store = Store::open(&sp)?;
        lease.bind_supervisor(&jp)?;
        let key = format!("run:{run}");
        let saved = journal.workflow(&key)?;
        let (sequence, state) = match saved {
            None => (0, None),
            Some((seq, bytes)) => {
                let state: State =
                    serde_json::from_str(&bytes).map_err(|_| "invalid_workflow_state")?;
                if state.schema != "brainiac-workflow-state/v1"
                    || state.run.as_str() != key
                    || state.configuration != lease.record.configuration
                {
                    return Err("workflow_binding_mismatch");
                }
                (seq, Some(state))
            }
        };
        let mut this = Self {
            lease,
            journal,
            store,
            state,
            sequence,
            poisoned: false,
        };
        this.recover()?;
        Ok(this)
    }
    pub fn lease(&self) -> &Lease {
        &self.lease
    }
    fn state(&self) -> Result<&State> {
        if self.poisoned {
            return Err("workflow_reload_required");
        }
        self.state.as_ref().ok_or("workflow_not_started")
    }
    fn persist(&mut self) -> Result<()> {
        if self.poisoned {
            return Err("workflow_reload_required");
        }
        let s = self.state.as_ref().ok_or("workflow_not_started")?;
        let bytes = serde_json::to_string(s).map_err(|_| "invalid_workflow_state")?;
        match self
            .journal
            .save_workflow(s.run.as_str(), self.sequence, &bytes)
        {
            Ok(seq) => {
                self.sequence = seq;
                Ok(())
            }
            Err(e) => {
                self.poisoned = true;
                Err(e)
            }
        }
    }
    fn plan(&self) -> Result<Plan> {
        planner::old_plan(&self.store, &self.state()?.plan)
    }
    pub fn activate(&mut self, id: &str) -> Result<Value> {
        if self.state.as_ref().is_some_and(|s| s.stop.is_some()) {
            return Err("workflow_stopped");
        }
        if self.poisoned {
            return Err("workflow_reload_required");
        }
        if self.journal.attempts()?.iter().any(|a| {
            matches!(
                a.state,
                AttemptState::Running | AttemptState::OutcomeUnknown | AttemptState::Prepared
            )
        }) {
            return Err("unreconciled_or_active_action");
        }
        let p = planner::current_plan(&self.store, &self.lease, id)?;
        let now = journal::now_ms()?;
        let (epoch, started_ms, wall_limit_ms, reserved_ms) = if let Some(s) = &self.state {
            if s.plan == id {
                return self.report();
            }
            let old = self.plan()?;
            if s.pending.is_some()
                || p.input.previous.as_ref().map(Digest::as_str) != Some(s.plan.as_str())
                || p.input.id != old.input.id
                || p.run != s.run
            {
                return Err("workflow_revision_mismatch");
            }
            (
                s.epoch.checked_add(1).ok_or("workflow_epoch_limit")?,
                s.started_ms,
                s.wall_limit_ms,
                s.reserved_ms,
            )
        } else {
            (1, now, u64::from(p.wall_time_seconds) * 1000, 0)
        };
        let progress = p
            .graph
            .tasks
            .iter()
            .map(|t| (t.id.as_str().into(), Progress::default()))
            .collect();
        let repairs = self
            .state
            .as_ref()
            .map(|s| s.repairs.clone())
            .unwrap_or_default();
        self.state = Some(State {
            schema: "brainiac-workflow-state/v1".into(),
            run: p.run,
            plan: id.into(),
            epoch,
            candidate: p.candidate.as_str().into(),
            configuration: p.configuration.as_str().into(),
            started_ms,
            wall_limit_ms,
            reserved_ms,
            progress,
            pending: None,
            stop: None,
            reasoning_pending: false,
            repair: None,
            repairs,
            reviews: BTreeMap::new(),
            last_transition: json!({"kind":"activate","plan":id,"invalidated":"all task execution states; history retained"}),
        });
        self.persist()?;
        self.report()
    }
    fn check_candidate(&self) -> Result<()> {
        if candidate::read(&self.lease)?.digest() != self.state()?.candidate {
            Err("workflow_candidate_drift")
        } else {
            Ok(())
        }
    }
    pub fn guard(&self) -> Result<Guard> {
        let s = self.state()?;
        let unknown: Vec<_> = self
            .journal
            .attempts()?
            .into_iter()
            .filter(|a| {
                matches!(
                    a.state,
                    AttemptState::Running | AttemptState::OutcomeUnknown
                )
            })
            .map(|a| a.id)
            .collect();
        if !unknown.is_empty() || s.pending.is_some() {
            return Ok(Guard::ReconciliationRequired { attempts: unknown });
        }
        if let Some(reason) = &s.stop {
            return Ok(Guard::Stopped {
                reason: reason.clone(),
            });
        }
        if s.reasoning_pending {
            return Ok(Guard::ReconciliationRequired { attempts: vec![] });
        }
        self.check_candidate()?;
        let now = journal::now_ms()?;
        if now < s.started_ms
            || now - s.started_ms >= s.wall_limit_ms
            || s.reserved_ms >= s.wall_limit_ms
        {
            return Ok(Guard::BudgetExhausted);
        }
        let p = self.plan()?;
        for id in &p.order {
            let t = p
                .graph
                .tasks
                .iter()
                .find(|t| t.id == *id)
                .ok_or("invalid_plan_order")?;
            let progress = s
                .progress
                .get(id.as_str())
                .ok_or("invalid_workflow_state")?;
            if progress.status == TaskStatus::Satisfied {
                if t.role == Role::Reviewer {
                    self.verify_review(id.as_str())?;
                }
                for attempt in &progress.outputs {
                    if !self
                        .journal
                        .verified(&attempt.clone().try_into().map_err(|_| "invalid_attempt")?)?
                    {
                        return Err("workflow_output_unavailable");
                    }
                }
                continue;
            }
            if !t.depends_on.iter().all(|d| {
                s.progress
                    .get(d.as_str())
                    .is_some_and(|s| s.status == TaskStatus::Satisfied)
            }) {
                continue;
            }
            if progress.status != TaskStatus::Pending {
                return Ok(Guard::RetryRequired {
                    task: id.clone(),
                    failure: progress.failure,
                });
            }
            let unsupported: Vec<_> = t
                .checks
                .iter()
                .filter(|c| {
                    !matches!(
                        c.kind.as_str(),
                        "build" | "behavior-tests" | "review" | "requirement-coverage"
                    )
                })
                .map(|c| c.kind.clone())
                .collect();
            if t.role == Role::Reviewer {
                match s.reviews.get(id.as_str()) {
                    None => return Ok(Guard::ReviewRequired { task: id.clone() }),
                    Some(receipt) if !self.review_clear(receipt)? => {
                        return Ok(Guard::ReviewBlocked {
                            task: id.clone(),
                            receipt: receipt.clone(),
                        });
                    }
                    _ => (),
                }
            }
            if !unsupported.is_empty() {
                return Ok(Guard::UnsupportedCheck {
                    task: id.clone(),
                    checks: unsupported,
                });
            }
            if progress.attempt_started_ms.is_some_and(|start| {
                now < start || now - start >= u64::from(t.budget.wall_time_seconds) * 1000
            }) || progress.steps >= 64
                || progress.reserved_ms >= u64::from(t.budget.wall_time_seconds) * 1000
            {
                return Ok(Guard::BudgetExhausted);
            }
            if t.role == Role::Reviewer {
                return Ok(match s.reviews.get(id.as_str()) {
                    Some(receipt) => Guard::ReviewBlocked {
                        task: id.clone(),
                        receipt: receipt.clone(),
                    },
                    None => Guard::ReviewRequired { task: id.clone() },
                });
            }
            return Ok(Guard::Ready { task: id.clone() });
        }
        Ok(Guard::TasksSatisfied)
    }
    pub fn next(&self) -> Result<Ticket> {
        match self.guard()? {
            Guard::Ready { task } => Ok(Ticket {
                generation: self.journal.generation(),
                sequence: self.sequence,
                plan: self.state()?.plan.clone(),
                task,
            }),
            _ => Err("workflow_gate_waiting"),
        }
    }
    pub fn request(&self, t: &Ticket) -> Result<reasoning::Request> {
        self.fence(t)?;
        let s = self.state()?;
        let p = self.plan()?;
        let task = p
            .graph
            .tasks
            .iter()
            .find(|v| v.id == t.task)
            .ok_or("unknown_task")?;
        let mut request = reasoning::Request {
            api_version: reasoning::REQUEST_VERSION.into(),
            run: s.run.clone(),
            task: t.task.clone(),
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
            purpose: reasoning::Purpose::Act,
            prompt: format!(
                "Propose only the next typed action for this selected task. The host owns scheduling, permissions and completion. Plan {}, epoch {}, sequence {}. No model statement can satisfy a gate.",
                s.plan, s.epoch, self.sequence
            ),
            context: vec![],
        };
        let repairing = s
            .repair
            .as_ref()
            .is_some_and(|r| r.task == t.task && r.patch_pending);
        let role = if repairing {
            "implementer"
        } else {
            match task.role {
                Role::Designer => "planner",
                Role::Implementer => "implementer",
                Role::Tester => "tester",
                Role::Reviewer => "reviewer",
            }
        };
        crate::skills::selection::select(
            &self.store,
            &self.lease,
            &crate::skills::selection::Request {
                task: t.task.clone(),
                task_kind: "feature".into(),
                role: role.into(),
                explicit: vec![],
            },
        )?
        .lock
        .attach(&mut request)?;
        crate::feature_spec::planner::context(
            &mut request,
            "Selected task and required outputs:",
            task,
        )?;
        crate::feature_spec::planner::context(
            &mut request,
            "Protected project constraints:",
            &p.protected_constraints,
        )?;
        if repairing {
            crate::feature_spec::planner::context(
                &mut request,
                "Native failure diagnosis; propose a patch only:",
                &self.diagnosis_for(&t.task)?,
            )?;
        }
        request.digest()?;
        Ok(request)
    }
    fn fence(&self, t: &Ticket) -> Result<()> {
        self.journal.fence()?;
        let s = self.state()?;
        if t.generation != self.journal.generation()
            || t.sequence != self.sequence
            || t.plan != s.plan
        {
            return Err("stale_dispatch_ticket");
        }
        match self.guard()? {
            Guard::Ready { task } if task == t.task => Ok(()),
            _ => Err("task_not_ready"),
        }
    }
    pub fn report(&self) -> Result<Value> {
        Ok(
            json!({"schema":"brainiac-workflow-report/v1","generation":self.journal.generation(),"sequence":self.sequence,"state":self.state()?,"guard":self.guard()?}),
        )
    }
    pub fn retry(
        &mut self,
        task: &TaskId,
        failure: Failure,
        reason: &str,
        sequence: u64,
    ) -> Result<Value> {
        if sequence != self.sequence {
            return Err("stale_workflow_cursor");
        }
        if reason.trim().is_empty()
            || reason.len() > 2048
            || crate::snapshot::sensitive_bytes(reason.as_bytes())
        {
            return Err("invalid_retry_reason");
        }
        match self.guard()? {
            Guard::RetryRequired {
                task: id,
                failure: Some(f),
            } if id == *task && f == failure => (),
            _ => return Err("retry_not_eligible"),
        }
        if failure == Failure::CheckFailed {
            let id = self
                .state()?
                .progress
                .get(task.as_str())
                .and_then(|p| p.last_attempt.clone())
                .ok_or("failure_not_recorded")?;
            let a = self
                .journal
                .action_for_attempt(&id.try_into().map_err(|_| "invalid_attempt")?)?;
            if matches!(a.proposal.operation, Operation::Check { .. }) {
                let check = checks::Check::read(
                    &self.journal.artifacts().get(a.artifact.as_str(), 65536)?,
                )?;
                if matches!(check.phase, checks::Phase::Build | checks::Phase::Test) {
                    return Err("repair_required");
                }
            }
        }
        let p = self.plan()?;
        let t = p
            .graph
            .tasks
            .iter()
            .find(|t| t.id == *task)
            .ok_or("unknown_task")?;
        let s = self.state.as_mut().ok_or("workflow_not_started")?;
        let progress = s.progress.get_mut(task.as_str()).ok_or("unknown_task")?;
        if progress.tries >= t.budget.max_attempts {
            return Err("task_retry_limit");
        }
        progress.tries += 1;
        progress.status = TaskStatus::Pending;
        progress.failure = None;
        progress.reserved_ms = 0;
        progress.attempt_started_ms = None;
        // Keep output history but require fresh check coverage after a retry.
        progress.checks.clear();
        s.last_transition = json!({"kind":"retry","task":task,"failure":failure,"reason":reason});
        self.persist()?;
        self.report()
    }
    pub fn step(
        &mut self,
        t: &Ticket,
        packet: &Packet,
        admission: &Admission<'_>,
        control: &executor::Control<'_>,
    ) -> Result<Value> {
        self.fence(t)?;
        if control.cancel.load(std::sync::atomic::Ordering::Acquire) {
            self.stop("cancelled")?;
            return Ok(json!({"schema":"brainiac-workflow-step/v1","workflow":self.report()?}));
        }
        let s = self.state()?;
        if packet.api_version != "brainiac-workflow-packet/v1"
            || packet.sequence != self.sequence
            || packet.task != t.task
            || packet.action.proposal.task != t.task
            || packet.action.proposal.run != s.run
            || packet.action.proposal.snapshot.as_str() != s.candidate
            || packet.action.configuration.as_str() != s.configuration
        {
            return Err("workflow_packet_mismatch");
        }
        let plan = self.plan()?;
        let task = plan
            .graph
            .tasks
            .iter()
            .find(|v| v.id == t.task)
            .ok_or("unknown_task")?;
        let repairing = s
            .repair
            .as_ref()
            .is_some_and(|r| r.task == t.task && r.patch_pending);
        if repairing && !matches!(packet.work, Work::Patch(_)) {
            return Err("repair_patch_required");
        }
        let kind = match (&packet.work, &task.role) {
            (Work::Patch(_), _) if repairing => "repair-patch",
            (Work::Design { content }, Role::Designer) => {
                if content.trim().is_empty() || content.len() > 16384 {
                    return Err("invalid_design");
                }
                "design"
            }
            (Work::Patch(_), Role::Implementer) => "patch",
            (Work::Check(c), Role::Tester) => match c.phase {
                checks::Phase::Configure => "configure",
                checks::Phase::Build => "build",
                checks::Phase::Test => "behavior-tests",
            },
            (Work::Command(_), Role::Tester) => "command",
            _ => return Err("task_operation_mismatch"),
        };
        let bytes = serde_json::to_vec(&packet.work).map_err(|_| "invalid_work")?;
        if bytes.len() > 65536
            || crate::snapshot::sensitive_bytes(&bytes)
            || control
                .secrets
                .iter()
                .any(|s| s.is_empty() || bytes.windows(s.len()).any(|w| w == s))
        {
            return Err("sensitive_or_oversized_work");
        }
        let now = journal::now_ms()?;
        let progress = &s.progress[t.task.as_str()];
        let timeout = packet.action.timeout_ms;
        let task_limit = u64::from(task.budget.wall_time_seconds) * 1000;
        let task_elapsed = progress
            .attempt_started_ms
            .map_or(0, |start| now.saturating_sub(start));
        if timeout > task_limit.saturating_sub(task_elapsed)
            || timeout == 0
            || timeout > task_limit.saturating_sub(progress.reserved_ms)
            || timeout > s.wall_limit_ms.saturating_sub(s.reserved_ms)
            || timeout
                > s.wall_limit_ms
                    .saturating_sub(now.saturating_sub(s.started_ms))
        {
            return Err("workflow_budget_exceeded");
        }
        // Reject reused action IDs before recording a new workflow intent.
        if self
            .journal
            .attempts()?
            .iter()
            .any(|a| a.run == s.run.as_str() && a.action == packet.action.proposal.id.as_str())
        {
            return Err("workflow_action_already_used");
        }
        let mut trace = None;
        if let Some(bytes) = &packet.script {
            let request = self.request(t)?;
            let mut script = reasoning::Scripted::read(bytes.as_bytes())?;
            if script.remaining() != 1 {
                return Err("workflow_script_turn_limit");
            }
            let turn = script.next(&request)?;
            trace = Some(
                json!({"script":turn.script,"request":turn.request,"response":turn.response,"index":turn.index}),
            );
            if !matches!(turn.outcome,reasoning::Outcome::Reply(reasoning::Reply::Proposal(ref p)) if *p==packet.action.proposal)
            {
                let progress = self
                    .state
                    .as_mut()
                    .unwrap()
                    .progress
                    .get_mut(t.task.as_str())
                    .unwrap();
                progress.status = TaskStatus::Failed;
                progress.failure = Some(Failure::Reasoning);
                self.state.as_mut().unwrap().last_transition =
                    json!({"kind":"invalid_reasoning","task":t.task,"trace":trace});
                self.persist()?;
                return Ok(
                    json!({"schema":"brainiac-workflow-step/v1","status":"invalid_reasoning","trace":trace,"workflow":self.report()?}),
                );
            }
        }
        if control.cancel.load(std::sync::atomic::Ordering::Acquire) {
            self.stop("cancelled")?;
            return Ok(json!({"schema":"brainiac-workflow-step/v1","workflow":self.report()?}));
        }
        let input = governance::save(self.journal.artifacts(), &packet.work)?;
        let identity = policy::hash(&(s.run.as_str(), s.epoch, self.sequence));
        let attempt: AttemptId = format!("attempt:wf-{}", &identity[..48])
            .try_into()
            .map_err(|_| "invalid_attempt")?;
        let pending = Pending {
            task: t.task.clone(),
            attempt: attempt.clone(),
            action: packet.action.proposal.id.clone(),
            kind: kind.into(),
            input,
            trace,
        };
        let s = self.state.as_mut().unwrap();
        s.reserved_ms += timeout;
        let progress = s.progress.get_mut(t.task.as_str()).unwrap();
        progress.reserved_ms += timeout;
        progress.attempt_started_ms.get_or_insert(now);
        progress.steps += 1;
        progress.status = TaskStatus::Running;
        s.last_transition =
            json!({"kind":"dispatch_intent","task":pending.task,"attempt":pending.attempt});
        s.pending = Some(pending);
        self.persist()?;
        checkpoint("intent");
        if control.cancel.load(std::sync::atomic::Ordering::Acquire) {
            self.stop("cancelled")?;
            self.finish_pending(Some("command_cancelled_before_dispatch"))?;
            return Ok(json!({"schema":"brainiac-workflow-step/v1","workflow":self.report()?}));
        }
        let result: Result<()> = match &packet.work {
            Work::Design { content } => {
                self.record_design(attempt, &packet.action, content, admission)
            }
            Work::Patch(p) => patch::apply(
                &mut self.journal,
                &self.lease,
                attempt,
                p,
                &packet.action,
                admission,
            )
            .map(|_| ()),
            Work::Command(c) => executor::execute(
                &mut self.journal,
                &self.lease,
                attempt,
                c,
                &packet.action,
                admission,
                control,
            )
            .map(|_| ()),
            Work::Check(c) => checks::run(
                &mut self.journal,
                &self.lease,
                attempt,
                checks::Execution {
                    check: c,
                    action: &packet.action,
                },
                admission,
                control,
            )
            .map(|_| ()),
        };
        checkpoint("effect");
        if control.cancel.load(std::sync::atomic::Ordering::Acquire) {
            self.stop("cancelled")?;
            checkpoint("cancel-intent");
        }
        self.finish_pending(result.err())?;
        Ok(json!({"schema":"brainiac-workflow-step/v1","workflow":self.report()?}))
    }
    fn record_design(
        &mut self,
        id: AttemptId,
        a: &ResolvedAction,
        content: &str,
        admission: &Admission<'_>,
    ) -> Result<()> {
        let digest: Digest = crate::blueprint::semantic::sha(content.as_bytes())
            .try_into()
            .expect("SHA-256");
        if a.proposal.operation
            != (Operation::RecordDesign {
                content: digest.clone(),
            })
            || a.artifact != digest
            || a.tool != design_tool()
            || a.resources
                != vec![policy::Resource {
                    area: policy::Area::Evidence,
                    name: "design".into(),
                }]
            || a.proposal.effects != vec![Effect::ExportEvidence]
        {
            return Err("design_action_mismatch");
        }
        let ticket = self.journal.prepare(id.clone(), a, &[], admission)?;
        checkpoint("prepared");
        self.journal.start(&ticket, admission)?;
        checkpoint("running");
        let proof = evidence::record(
            self.journal.artifacts(),
            evidence::Metadata {
                binding: evidence::Binding {
                    candidate: a.proposal.snapshot.clone(),
                    configuration: a.configuration.clone(),
                    tool: a.tool.clone(),
                },
                attempt: id,
                producer: "native-design-record".into(),
                kind: evidence::Kind::ActionResult,
                result: CheckResult::Passed,
            },
            content.as_bytes(),
            &[],
        )?;
        self.journal.finish(
            &ticket,
            journal::Outcome::Succeeded,
            &proof.try_into().expect("SHA-256"),
            journal::now_ms()?,
        )
    }
    fn finish_pending(&mut self, error: Option<&str>) -> Result<()> {
        let Some(pending) = self.state()?.pending.clone() else {
            return Ok(());
        };
        let attempt = self.journal.find_attempt(&pending.attempt)?;
        let mut native_stop = None;
        if attempt.as_ref().is_some_and(|a| {
            matches!(
                a.state,
                AttemptState::Running | AttemptState::OutcomeUnknown
            )
        }) {
            if let Some(code) = error {
                self.state.as_mut().unwrap().last_transition =
                    json!({"kind":"outcome_unknown","attempt":pending.attempt,"diagnostic":code});
                self.persist()?;
            }
            return Ok(());
        }
        if let Some(a) = &attempt
            && matches!(
                a.state,
                AttemptState::Succeeded
                    | AttemptState::Failed
                    | AttemptState::Cancelled
                    | AttemptState::Rejected
            )
        {
            let action = self.journal.action_for_attempt(&pending.attempt)?;
            if a.run != self.state()?.run.as_str()
                || a.action != pending.action.as_str()
                || action.proposal.task != pending.task
                || action.configuration.as_str() != self.state()?.configuration
            {
                return Err("workflow_attempt_binding_mismatch");
            }
            let m = evidence::verify(
                self.journal.artifacts(),
                a.evidence.as_deref().ok_or("workflow_output_unavailable")?,
                &evidence::Binding {
                    candidate: action.proposal.snapshot,
                    configuration: action.configuration,
                    tool: action.tool,
                },
            )?;
            if matches!(
                action.proposal.operation,
                Operation::Command { .. } | Operation::Check { .. }
            ) {
                let v: Value = serde_json::from_slice(
                    &self
                        .journal
                        .artifacts()
                        .get(m.payload.as_str(), evidence::MAX_PAYLOAD)?,
                )
                .map_err(|_| "invalid_native_result")?;
                if v["cancelled"] == true {
                    native_stop = Some("cancelled");
                } else if v["timed_out"] == true {
                    native_stop = Some("deadline_exceeded");
                }
            }
            if m.attempt != pending.attempt {
                return Err("workflow_evidence_mismatch");
            }
        }
        let mut after = None;
        let (status, failure, passed) = match attempt.as_ref().map(|a| a.state) {
            Some(AttemptState::Succeeded) => {
                if !self.journal.verified(&pending.attempt)? {
                    return Err("workflow_output_unavailable");
                }
                if matches!(pending.kind.as_str(), "patch" | "repair-patch") {
                    let a = attempt.as_ref().unwrap();
                    let intent = a
                        .external_identity
                        .as_deref()
                        .and_then(|s| s.strip_prefix("patch:"))
                        .ok_or("missing_patch_intent")?;
                    let i: patch::Intent =
                        serde_json::from_slice(&self.journal.artifacts().get(intent, 65536)?)
                            .map_err(|_| "invalid_patch_intent")?;
                    if i.before != self.state()?.candidate
                        || i.after != candidate::read(&self.lease)?.digest()
                    {
                        return Err("workflow_patch_binding_mismatch");
                    }
                    after = Some(i.after);
                }
                (TaskStatus::Pending, None, true)
            }
            Some(AttemptState::Rejected) => (
                TaskStatus::WaitingAuthority,
                Some(Failure::Authority),
                false,
            ),
            Some(AttemptState::Failed) => (TaskStatus::Failed, Some(Failure::CheckFailed), false),
            Some(AttemptState::Cancelled) => {
                (TaskStatus::Cancelled, Some(Failure::Cancelled), false)
            }
            Some(AttemptState::Prepared) => return Ok(()),
            None if error == Some("command_cancelled_before_dispatch") => {
                (TaskStatus::Cancelled, Some(Failure::Cancelled), false)
            }
            None => (
                TaskStatus::Failed,
                Some(if error.is_some() {
                    Failure::Preflight
                } else {
                    Failure::InterruptedBeforeDispatch
                }),
                false,
            ),
            _ => return Err("invalid_workflow_attempt"),
        };
        let plan = self.plan()?;
        let s = self.state.as_mut().unwrap();
        if let Some(reason) = native_stop {
            s.stop.get_or_insert(reason.into());
        }
        if let Some(after) = after {
            if pending.kind == "repair-patch" && after == s.candidate {
                s.stop = Some("repair_no_progress".into());
            }
            s.candidate = after;
            s.reviews.clear();
            if let Some(r) = &mut s.repair {
                r.patch_pending = false;
            }
            for t in &plan.graph.tasks {
                if matches!(t.role, Role::Tester | Role::Reviewer) {
                    let p = s.progress.get_mut(t.id.as_str()).unwrap();
                    p.status = TaskStatus::Pending;
                    p.failure = None;
                    p.checks.clear();
                }
            }
        }
        let p = s
            .progress
            .get_mut(pending.task.as_str())
            .ok_or("unknown_task")?;
        p.status = status;
        p.failure = failure;
        p.last_attempt = Some(pending.attempt.as_str().into());
        if passed {
            p.outputs.push(pending.attempt.as_str().into());
            if matches!(pending.kind.as_str(), "build" | "behavior-tests") {
                p.checks
                    .insert(pending.kind.clone(), pending.attempt.as_str().into());
            }
            let task = plan
                .graph
                .tasks
                .iter()
                .find(|t| t.id == pending.task)
                .ok_or("unknown_task")?;
            if matches!(pending.kind.as_str(), "design" | "patch")
                || (task.role == Role::Tester
                    && !task.checks.is_empty()
                    && task.checks.iter().all(|c| p.checks.contains_key(&c.kind)))
            {
                p.status = TaskStatus::Satisfied;
            }
        }
        if p.status == TaskStatus::Satisfied
            && s.repair.as_ref().is_some_and(|r| r.task == pending.task)
        {
            s.repair = None;
        }
        // A persisted native cancellation remains a run stop after a crash before folding.
        if failure == Some(Failure::Cancelled) && error.is_some() {
            s.stop.get_or_insert("cancelled".into());
        }
        s.pending = None;
        s.last_transition = json!({"kind":"dispatch_result","task":pending.task,"attempt":pending.attempt,"status":status,"failure":failure,"diagnostic":error});
        self.persist()
    }
    fn recover(&mut self) -> Result<()> {
        for a in self.journal.attempts()? {
            if a.run != format!("run:{}", self.lease.record.run) {
                continue;
            }
            let id = a.id.try_into().map_err(|_| "invalid_attempt")?;
            if a.state == AttemptState::Prepared {
                self.journal.cancel_prepared(&id)?;
                continue;
            }
            if a.state != AttemptState::OutcomeUnknown {
                continue;
            }

            if a.external_identity
                .as_deref()
                .is_some_and(|s| s.starts_with("patch:"))
            {
                patch::reconcile(&mut self.journal, &self.lease, &id, journal::now_ms()?)?;
            } else {
                executor::reconcile_absent_group(&mut self.journal, &id)?;
            }
        }
        if self.state.as_ref().is_some_and(|s| s.reasoning_pending) {
            self.state.as_mut().unwrap().reasoning_pending = false;
            self.stop("reasoning_interrupted")?;
        }
        if self.state.is_some() {
            self.finish_pending(None)?;
        }
        Ok(())
    }
}
pub fn design_tool() -> Digest {
    crate::blueprint::semantic::sha(b"brainiac-record-design/v1")
        .try_into()
        .expect("SHA-256")
}
#[cfg(not(test))]
fn checkpoint(_: &str) {}
#[cfg(test)]
thread_local! { static CHECKPOINT:std::cell::Cell<Option<fn(&str)>>=const {std::cell::Cell::new(None)}; }
#[cfg(test)]
fn checkpoint(name: &str) {
    CHECKPOINT.with(|c| {
        if let Some(f) = c.get() {
            f(name)
        }
    })
}

#[cfg(all(test, target_os = "macos"))]
#[path = "../tests/support/supervisor_crash.rs"]
mod tests;

mod completion;
pub use completion::observed_coverage;
mod lifecycle;
mod repair;
mod review;
pub use review::observed_review;
