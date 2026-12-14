use super::*;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
impl Supervisor {
    pub(super) fn stop(&mut self, reason: &str) -> Result<()> {
        let s = self.state.as_mut().ok_or("workflow_not_started")?;
        s.stop.get_or_insert_with(|| reason.into());
        s.last_transition = json!({"kind":"stop_requested","reason":reason});
        self.persist()
    }
    /// Idle/recovered cancellation. Active owners use the shared token or CLI signals.
    pub fn cancel(&mut self, sequence: u64, reason: &str) -> Result<Value> {
        if sequence != self.sequence {
            return Err("stale_workflow_cursor");
        }
        if reason.trim().is_empty()
            || reason.len() > 2048
            || crate::snapshot::sensitive_bytes(reason.as_bytes())
        {
            return Err("invalid_cancel_reason");
        }
        self.stop("cancelled")?;
        self.state.as_mut().unwrap().last_transition = json!({"kind":"cancel","reason":reason});
        self.persist()?;
        self.report()
    }
    pub fn reason(
        &mut self,
        ticket: &Ticket,
        backend: &mut impl reasoning::Backend,
        cancel: &AtomicBool,
        timeout_ms: u64,
    ) -> Result<Value> {
        let request = self.request(ticket)?;
        let reply = self.run_reasoning(&request, backend, cancel, timeout_ms)?;
        Ok(json!({"schema":"brainiac-workflow-step/v1","reply":reply,"workflow":self.report()?}))
    }
    /// Attach native host-selected data before hashing/persisting the actual request.
    pub fn reason_with_context(
        &mut self,
        ticket: &Ticket,
        selection: &crate::context::Selection,
        backend: &mut impl reasoning::Backend,
        cancel: &AtomicBool,
        timeout_ms: u64,
    ) -> Result<Value> {
        let mut request = self.request(ticket)?;
        selection.attach(&mut request)?;
        let reply = self.run_reasoning(&request, backend, cancel, timeout_ms)?;
        Ok(json!({"schema":"brainiac-workflow-step/v1","reply":reply,"workflow":self.report()?}))
    }
    pub(super) fn run_reasoning(
        &mut self,
        request: &reasoning::Request,
        backend: &mut impl reasoning::Backend,
        cancel: &AtomicBool,
        timeout_ms: u64,
    ) -> Result<Option<reasoning::Reply>> {
        self.journal.fence()?;
        let now = journal::now_ms()?;
        let s = self.state()?;
        if s.stop.is_some() || s.pending.is_some() || s.reasoning_pending {
            return Err("workflow_gate_waiting");
        }
        let plan = self.plan()?;
        let task = plan
            .graph
            .tasks
            .iter()
            .find(|t| t.id == request.task)
            .ok_or("unknown_task")?;
        let progress = &s.progress[request.task.as_str()];
        let task_limit = u64::from(task.budget.wall_time_seconds) * 1000;
        let elapsed = progress
            .attempt_started_ms
            .map_or(0, |start| now.saturating_sub(start));
        if timeout_ms == 0
            || progress.steps >= 64
            || now < s.started_ms
            || timeout_ms
                > s.wall_limit_ms
                    .saturating_sub(now.saturating_sub(s.started_ms))
            || timeout_ms > s.wall_limit_ms.saturating_sub(s.reserved_ms)
            || timeout_ms > task_limit.saturating_sub(progress.reserved_ms)
            || timeout_ms > task_limit.saturating_sub(elapsed)
        {
            return Err("workflow_budget_exceeded");
        }
        if cancel.load(Ordering::Acquire) {
            self.stop("cancelled")?;
            return Ok(None);
        }
        let digest = request.digest()?;
        let s = self.state.as_mut().unwrap();
        s.reserved_ms += timeout_ms;
        s.reasoning_pending = true;
        let p = s.progress.get_mut(request.task.as_str()).unwrap();
        p.steps += 1;
        p.reserved_ms += timeout_ms;
        p.attempt_started_ms.get_or_insert(now);
        s.last_transition = json!({"kind":"reasoning_intent","request":digest,"task":request.task});
        self.persist()?;
        checkpoint("reasoning-intent");
        let control = crate::control::Control {
            cancel,
            deadline: Instant::now() + Duration::from_millis(timeout_ms),
        };
        let result = backend.generate(request, &control).and_then(|bytes| {
            control.check()?;
            reasoning::decode_reply(&bytes, request)
                .map(|reply| (reply, crate::blueprint::semantic::sha(&bytes)))
        });
        checkpoint("reasoning-result");
        let result = if let Err(code) = control.check() {
            Err(code)
        } else {
            result
        };
        self.state.as_mut().unwrap().reasoning_pending = false;
        let reply = match result {
            Ok((reply, hash)) if !cancel.load(Ordering::Acquire) => {
                self.state.as_mut().unwrap().last_transition =
                    json!({"kind":"reasoning_result","request":digest,"response":hash});
                Some(reply)
            }
            Ok(_) | Err("reasoning_cancelled") => {
                self.stop("cancelled")?;
                None
            }
            Err("reasoning_deadline") => {
                self.stop("deadline_exceeded")?;
                None
            }
            Err(code) => {
                let s = self.state.as_mut().unwrap();
                let p = s.progress.get_mut(request.task.as_str()).unwrap();
                p.status = TaskStatus::Failed;
                p.failure = Some(Failure::Reasoning);
                s.last_transition =
                    json!({"kind":"reasoning_failure","code":code,"request":digest});
                None
            }
        };
        self.persist()?;
        Ok(reply)
    }
}
