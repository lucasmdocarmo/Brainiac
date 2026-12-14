//! Single-owner durable attempts. Committed running state precedes effects.
//! Recovery never dispatches; an uncertain effect requires a trusted observer.
use crate::{
    artifact_store::{Result, Store},
    bounded_fs, evidence,
    policy::{self, Approval, Context, ResolvedAction},
    protocol::records::*,
};
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};
use rustix::fs::{Mode, OFlags, mkdirat, openat};
use serde::{Deserialize, Serialize};
use std::{fs::File, os::unix::fs::MetadataExt, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Prepared,
    Running,
    Succeeded,
    Failed,
    Cancelled,
    Rejected,
    OutcomeUnknown,
}
impl State {
    fn name(self) -> &'static str {
        match self {
            Self::Prepared => "prepared",
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Rejected => "rejected",
            Self::OutcomeUnknown => "outcome_unknown",
        }
    }
    fn parse(s: &str) -> Result<Self> {
        Ok(match s {
            "prepared" => Self::Prepared,
            "running" => Self::Running,
            "succeeded" => Self::Succeeded,
            "failed" => Self::Failed,
            "cancelled" => Self::Cancelled,
            "rejected" => Self::Rejected,
            "outcome_unknown" => Self::OutcomeUnknown,
            _ => return Err("invalid_journal_state"),
        })
    }
}
#[derive(Clone, Copy)]
pub enum Outcome {
    Succeeded,
    Failed,
    Cancelled,
}
impl Outcome {
    fn state(self) -> State {
        match self {
            Self::Succeeded => State::Succeeded,
            Self::Failed => State::Failed,
            Self::Cancelled => State::Cancelled,
        }
    }
}
pub struct Admission<'a> {
    pub context: &'a Context<'a>,
    pub approval: Option<&'a Approval>,
    pub now_ms: u64,
}
/// Only this journal owner can mint a ticket. Tickets from an earlier ownership
/// generation cannot dispatch or finish under a replacement owner.
pub struct Ticket {
    attempt: AttemptId,
    generation: i64,
}
impl Ticket {
    pub fn attempt(&self) -> &AttemptId {
        &self.attempt
    }
}
#[derive(Debug, Serialize)]
pub struct Attempt {
    pub id: String,
    pub run: String,
    pub action: String,
    pub state: State,
    pub generation: i64,
    pub external_identity: Option<String>,
    pub evidence: Option<String>,
}
pub struct Reconciliation<'a> {
    pub outcome: Outcome,
    pub evidence: &'a Digest,
    pub external_identity: Option<&'a str>,
    /// Asserted by a trusted adapter after checking that no old work can act.
    pub quiescent: bool,
}
pub struct Journal {
    db: Connection,
    _owner: crate::ownership::Lock,
    artifacts: Store,
    generation: i64,
}
fn sql<T>(result: rusqlite::Result<T>) -> Result<T> {
    result.map_err(|_| "journal_database_error")
}
fn time(ms: u64) -> Result<i64> {
    i64::try_from(ms).map_err(|_| "invalid_timestamp")
}
fn preflight(root: &File, name: &str) -> Result<()> {
    match bounded_fs::open_relative(root, Path::new(name), false) {
        Ok(f) => {
            let m = f.metadata().map_err(|_| "unsafe_journal_file")?;
            if m.nlink() != 1 {
                return Err("unsafe_journal_file");
            }
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err("unsafe_journal_file"),
    }
}
fn lock(root: &File) -> Result<crate::ownership::Lock> {
    let f = File::from(
        openat(
            root,
            "owner.lock",
            OFlags::RDWR | OFlags::CREATE | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK,
            Mode::RUSR | Mode::WUSR,
        )
        .map_err(|_| "journal_lock_failed")?,
    );
    let m = f.metadata().map_err(|_| "journal_lock_failed")?;
    if !m.is_file() || m.nlink() != 1 {
        return Err("unsafe_journal_file");
    }
    crate::ownership::Lock::exclusive(f).map_err(|_| "journal_busy")
}
impl Journal {
    /// Opens an existing private supervisor directory. It and its parent path
    /// bindings are trusted. Every ownership acquisition is a recovery boundary.
    pub fn open(path: &Path) -> Result<Self> {
        let path = path.canonicalize().map_err(|_| "invalid_journal_root")?;
        let root = bounded_fs::directory(&path).map_err(|_| "invalid_journal_root")?;
        let owner = lock(&root)?;
        for name in ["state.db", "state.db-wal", "state.db-shm"] {
            preflight(&root, name)?;
        }
        let mut db = sql(Connection::open_with_flags(
            path.join("state.db"),
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        ))?;
        let version: i64 = sql(db.pragma_query_value(None, "user_version", |r| r.get(0)))?;
        if !matches!(version, 0..=2) {
            return Err("unsupported_journal_schema");
        }
        if version == 0 {
            let tables: i64 = sql(db.query_row(
                "SELECT count(*) FROM sqlite_master WHERE name NOT LIKE 'sqlite_%'",
                [],
                |r| r.get(0),
            ))?;
            if tables != 0 {
                return Err("unrecognized_journal_database");
            }
        }
        let mode: String = sql(db.query_row("PRAGMA journal_mode=WAL", [], |r| r.get(0)))?;
        sql(db.execute_batch("PRAGMA synchronous=FULL; PRAGMA fullfsync=ON; PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF;"))?;
        let synchronous: i64 = sql(db.pragma_query_value(None, "synchronous", |r| r.get(0)))?;
        let full: i64 = sql(db.pragma_query_value(None, "fullfsync", |r| r.get(0)))?;
        if mode != "wal" || synchronous != 2 || full != 1 {
            return Err("journal_durability_unavailable");
        }
        let integrity: String = sql(db.query_row("PRAGMA quick_check", [], |r| r.get(0)))?;
        if integrity != "ok" {
            return Err("journal_corrupt");
        }
        if version == 0 {
            sql(db.execute_batch("BEGIN IMMEDIATE;
                CREATE TABLE owner (singleton INTEGER PRIMARY KEY CHECK(singleton=1), generation INTEGER NOT NULL);
                INSERT INTO owner VALUES (1,0);
                CREATE TABLE attempts (
                    id TEXT PRIMARY KEY, run TEXT NOT NULL, action TEXT NOT NULL,
                    action_hash TEXT NOT NULL, action_json TEXT NOT NULL, dependencies TEXT NOT NULL,
                    state TEXT NOT NULL CHECK(state IN ('prepared','running','succeeded','failed','cancelled','rejected','outcome_unknown')),
                    generation INTEGER NOT NULL, external_identity TEXT, evidence TEXT,
                    UNIQUE(run,action));
                CREATE TABLE events (
                    sequence INTEGER PRIMARY KEY AUTOINCREMENT, attempt TEXT NOT NULL REFERENCES attempts(id),
                    state TEXT NOT NULL, generation INTEGER NOT NULL, time_ms INTEGER, evidence TEXT);
                PRAGMA user_version=1;
                COMMIT;"))?;
        }
        if version < 2 {
            sql(db.execute_batch("BEGIN IMMEDIATE;
                CREATE TABLE workflow_heads(run TEXT PRIMARY KEY, sequence INTEGER NOT NULL, data TEXT NOT NULL, digest TEXT NOT NULL);
                CREATE TABLE workflow_events(run TEXT NOT NULL, sequence INTEGER NOT NULL, generation INTEGER NOT NULL, data TEXT NOT NULL, digest TEXT NOT NULL, PRIMARY KEY(run,sequence));
                PRAGMA user_version=2; COMMIT;"))?;
        }
        match mkdirat(&root, "artifacts", Mode::RWXU) {
            Ok(()) => (),
            Err(e) if e == rustix::io::Errno::EXIST => (),
            Err(_) => return Err("artifact_directory_failed"),
        }
        bounded_fs::open_relative(&root, Path::new("artifacts"), true)
            .map_err(|_| "unsafe_artifact_directory")?;
        let artifacts = Store::open(&path.join("artifacts"))?;
        let tx = sql(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let old: i64 = sql(tx.query_row(
            "SELECT generation FROM owner WHERE singleton=1",
            [],
            |r| r.get(0),
        ))?;
        let generation = old.checked_add(1).ok_or("generation_exhausted")?;
        sql(tx.execute(
            "UPDATE owner SET generation=?1 WHERE singleton=1",
            [generation],
        ))?;
        sql(tx.execute("INSERT INTO events(attempt,state,generation) SELECT id,'outcome_unknown',?1 FROM attempts WHERE state='running'",[generation]))?;
        sql(tx.execute(
            "UPDATE attempts SET state='outcome_unknown',generation=?1 WHERE state='running'",
            [generation],
        ))?;
        checkpoint("recovery.before_commit");
        sql(tx.commit())?;
        checkpoint("recovery.after_commit");
        root.sync_all().map_err(|_| "journal_sync_failed")?;
        Ok(Self {
            db,
            _owner: owner,
            artifacts,
            generation,
        })
    }
    pub(crate) fn generation(&self) -> i64 {
        self.generation
    }
    pub(crate) fn workflow(&self, run: &str) -> Result<Option<(u64, String)>> {
        self.fence()?;
        let row: Option<(i64, String, String)> = sql(self
            .db
            .query_row(
                "SELECT sequence,data,digest FROM workflow_heads WHERE run=?1",
                [run],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional())?;
        row.map(|(seq, data, digest)| {
            if seq < 1 || crate::blueprint::semantic::sha(data.as_bytes()) != digest {
                return Err("workflow_integrity_error");
            }
            Ok((seq as u64, data))
        })
        .transpose()
    }
    pub(crate) fn save_workflow(&mut self, run: &str, previous: u64, data: &str) -> Result<u64> {
        self.fence()?;
        if data.len() > 262144 || previous >= 10000 {
            return Err("workflow_history_limit");
        }
        let sequence = previous + 1;
        let tx = sql(self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate))?;
        let current: Option<i64> = sql(tx
            .query_row(
                "SELECT sequence FROM workflow_heads WHERE run=?1",
                [run],
                |r| r.get(0),
            )
            .optional())?;
        if current.unwrap_or(0) != previous as i64 {
            return Err("stale_workflow_cursor");
        }
        let digest = crate::blueprint::semantic::sha(data.as_bytes());
        sql(tx.execute("INSERT INTO workflow_heads(run,sequence,data,digest) VALUES(?1,?2,?3,?4) ON CONFLICT(run) DO UPDATE SET sequence=excluded.sequence,data=excluded.data,digest=excluded.digest",params![run,sequence as i64,data,digest]))?;
        sql(tx.execute("INSERT INTO workflow_events(run,sequence,generation,data,digest) VALUES(?1,?2,?3,?4,?5)",params![run,sequence as i64,self.generation,data,digest]))?;
        sql(tx.commit())?;
        Ok(sequence)
    }
    pub(crate) fn cancel_prepared(&mut self, id: &AttemptId) -> Result<()> {
        self.fence()?;
        if self.attempt(id)?.state != State::Prepared {
            return Err("invalid_attempt_transition");
        }
        let action = self.action(id)?;
        let kind = if matches!(
            action.proposal.operation,
            Operation::Command { .. } | Operation::Check { .. }
        ) {
            evidence::Kind::Check
        } else {
            evidence::Kind::ActionResult
        };
        let proof = evidence::record(
            &self.artifacts,
            evidence::Metadata {
                binding: evidence::Binding {
                    candidate: action.proposal.snapshot,
                    configuration: action.configuration,
                    tool: action.tool,
                },
                attempt: id.clone(),
                producer: "native-prepared-recovery".into(),
                kind,
                result: CheckResult::Failed,
            },
            // JSON, because the supervisor reads a command or check attempt's payload as a
            // native result when it folds the attempt into the workflow.
            br#"{"status":"cancelled","reason":"prepared_intent_never_started"}"#.as_slice(),
            &[],
        )?;
        self.transition(
            id,
            State::Prepared,
            State::Cancelled,
            Some(&proof),
            now_ms()?,
        )
    }
    pub(crate) fn action_for_attempt(&self, id: &AttemptId) -> Result<ResolvedAction> {
        self.action(id)
    }
    pub(crate) fn attempts(&self) -> Result<Vec<Attempt>> {
        let mut stmt = sql(self.db.prepare("SELECT id FROM attempts ORDER BY id"))?;
        let ids = sql(stmt.query_map([], |r| r.get::<_, String>(0)))?;
        let mut result = Vec::new();
        for id in ids {
            if result.len() >= 1024 {
                return Err("journal_report_limit");
            }
            result.push(
                self.attempt(&AttemptId::try_from(sql(id)?).map_err(|_| "invalid_journal_id")?)?,
            );
        }
        Ok(result)
    }
    pub fn artifacts(&self) -> &Store {
        &self.artifacts
    }
    pub(crate) fn fence(&self) -> Result<()> {
        let current: i64 =
            sql(self
                .db
                .query_row("SELECT generation FROM owner WHERE singleton=1", [], |r| {
                    r.get(0)
                }))?;
        if current != self.generation {
            return Err("stale_owner");
        }
        Ok(())
    }
    fn ticket(&self, ticket: &Ticket) -> Result<()> {
        self.fence()?;
        if ticket.generation != self.generation {
            return Err("stale_ticket");
        }
        Ok(())
    }
    pub(crate) fn find_attempt(&self, id: &AttemptId) -> Result<Option<Attempt>> {
        self.fence()?;
        let exists: bool = sql(self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM attempts WHERE id=?1)",
            [id.as_str()],
            |r| r.get(0),
        ))?;
        if exists {
            self.attempt(id).map(Some)
        } else {
            Ok(None)
        }
    }
    pub fn attempt(&self, id: &AttemptId) -> Result<Attempt> {
        let row=sql(self.db.query_row("SELECT id,run,action,state,generation,external_identity,evidence FROM attempts WHERE id=?1",[id.as_str()],|r|{
            Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?,r.get::<_,i64>(4)?,r.get::<_,Option<String>>(5)?,r.get::<_,Option<String>>(6)?))
        }).optional())?.ok_or("unknown_attempt")?;
        Ok(Attempt {
            id: row.0,
            run: row.1,
            action: row.2,
            state: State::parse(&row.3)?,
            generation: row.4,
            external_identity: row.5,
            evidence: row.6,
        })
    }
    fn action(&self, id: &AttemptId) -> Result<ResolvedAction> {
        let (data, expected): (String, String) = sql(self.db.query_row(
            "SELECT action_json,action_hash FROM attempts WHERE id=?1",
            [id.as_str()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        ))?;
        let action: ResolvedAction =
            serde_json::from_str(&data).map_err(|_| "invalid_journal_action")?;
        if policy::hash(&action) != expected {
            return Err("journal_action_digest_mismatch");
        }
        Ok(action)
    }

    pub fn report(&self) -> Result<serde_json::Value> {
        let count: i64 = sql(self
            .db
            .query_row("SELECT count(*) FROM attempts", [], |r| r.get(0)))?;
        if count > 1024 {
            return Err("journal_report_limit");
        }
        let mut stmt = sql(self.db.prepare("SELECT id FROM attempts ORDER BY id"))?;
        let ids = sql(stmt.query_map([], |r| r.get::<_, String>(0)))?;
        let mut attempts = Vec::new();
        for id in ids {
            let id = AttemptId::try_from(sql(id)?).map_err(|_| "invalid_journal_id")?;
            attempts.push(self.attempt(&id)?);
        }
        Ok(
            serde_json::json!({"schema":"brainiac-journal/v1","generation":self.generation,"attempts":attempts}),
        )
    }
    pub fn prepare(
        &mut self,
        id: AttemptId,
        action: &ResolvedAction,
        dependencies: &[ActionId],
        admission: &Admission<'_>,
    ) -> Result<Ticket> {
        self.fence()?;
        let now = time(admission.now_ms)?;
        let bytes = serde_json::to_vec(action).map_err(|_| "invalid_action")?;
        if bytes.len() > 65536
            || dependencies.len() > 128
            || crate::snapshot::sensitive_bytes(&bytes)
        {
            return Err("invalid_action");
        }
        let mut seen = std::collections::BTreeSet::new();
        for dep in dependencies {
            if dep == &action.proposal.id || !seen.insert(dep.as_str()) {
                return Err("invalid_dependency");
            }
            let exists: bool = sql(self.db.query_row(
                "SELECT EXISTS(SELECT 1 FROM attempts WHERE run=?1 AND action=?2)",
                params![action.proposal.run.as_str(), dep.as_str()],
                |r| r.get(0),
            ))?;
            if !exists {
                return Err("unknown_dependency");
            }
        }
        let hash = policy::hash(action);
        let deps = serde_json::to_string(dependencies).map_err(|_| "invalid_dependency")?;
        let prior: Option<(String, String, String)> = sql(self
            .db
            .query_row(
                "SELECT id,action_hash,dependencies FROM attempts WHERE run=?1 AND action=?2",
                params![action.proposal.run.as_str(), action.proposal.id.as_str()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional())?;
        if let Some((old_id, old_hash, old_deps)) = prior {
            if old_id != id.as_str() || old_hash != hash || old_deps != deps {
                return Err("action_identity_conflict");
            }
            return Ok(Ticket {
                attempt: id,
                generation: self.generation,
            });
        }
        let decision = policy::evaluate(
            action,
            admission.context,
            admission.approval,
            admission.now_ms,
        );
        let evidence = evidence::record_decision(&self.artifacts, action, &decision, id.clone())?;
        let state = if decision.allowed {
            State::Prepared
        } else {
            State::Rejected
        };
        let tx = sql(self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate))?;
        sql(tx.execute(
            "INSERT INTO attempts VALUES (?1,?2,?3,?4,?5,?6,?7,?8,NULL,?9)",
            params![
                id.as_str(),
                action.proposal.run.as_str(),
                action.proposal.id.as_str(),
                hash,
                std::str::from_utf8(&bytes).expect("JSON"),
                deps,
                state.name(),
                self.generation,
                evidence
            ],
        ))?;
        sql(tx.execute(
            "INSERT INTO events(attempt,state,generation,time_ms,evidence) VALUES (?1,?2,?3,?4,?5)",
            params![id.as_str(), state.name(), self.generation, now, evidence],
        ))?;
        checkpoint("prepare.before_commit");
        sql(tx.commit())?;
        checkpoint("prepare.after_commit");
        if !decision.allowed {
            return Err(decision.reason);
        }
        Ok(Ticket {
            attempt: id,
            generation: self.generation,
        })
    }
    fn transition(
        &mut self,
        id: &AttemptId,
        from: State,
        to: State,
        evidence: Option<&str>,
        now_ms: u64,
    ) -> Result<()> {
        self.fence()?;
        let now = time(now_ms)?;
        let tx = sql(self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate))?;
        let changed = sql(tx.execute(
            "UPDATE attempts SET state=?1,generation=?2,evidence=?3 WHERE id=?4 AND state=?5 AND (SELECT generation FROM owner WHERE singleton=1)=?2",
            params![
                to.name(),
                self.generation,
                evidence,
                id.as_str(),
                from.name()
            ],
        ))?;
        if changed != 1 {
            return Err("invalid_attempt_transition");
        }
        sql(tx.execute(
            "INSERT INTO events(attempt,state,generation,time_ms,evidence) VALUES (?1,?2,?3,?4,?5)",
            params![id.as_str(), to.name(), self.generation, now, evidence],
        ))?;
        checkpoint(match to {
            State::Running => "running.before_commit",
            _ => "terminal.before_commit",
        });
        sql(tx.commit())?;
        checkpoint(match to {
            State::Running => "running.after_commit",
            _ => "terminal.after_commit",
        });
        Ok(())
    }
    pub(crate) fn recorded_action(
        &self,
        run: &RunId,
        action: &ActionId,
    ) -> Result<(Attempt, ResolvedAction)> {
        let id: String = sql(self.db.query_row(
            "SELECT id FROM attempts WHERE run=?1 AND action=?2",
            params![run.as_str(), action.as_str()],
            |r| r.get(0),
        ))?;
        let id = AttemptId::try_from(id).map_err(|_| "invalid_journal_id")?;
        Ok((self.attempt(&id)?, self.action(&id)?))
    }
    pub(crate) fn verified_action(
        &self,
        run: &RunId,
        action: &ActionId,
    ) -> Result<(ResolvedAction, serde_json::Value)> {
        let id: String = sql(self.db.query_row(
            "SELECT id FROM attempts WHERE run=?1 AND action=?2",
            params![run.as_str(), action.as_str()],
            |r| r.get(0),
        ))?;
        let id = AttemptId::try_from(id).map_err(|_| "invalid_journal_id")?;
        if !self.verified(&id)? {
            return Err("dependency_incomplete");
        }
        let a = self.action(&id)?;
        let receipt = self
            .attempt(&id)?
            .evidence
            .ok_or("missing_check_evidence")?;
        let m = evidence::verify(
            self.artifacts(),
            &receipt,
            &evidence::Binding {
                candidate: a.proposal.snapshot.clone(),
                configuration: a.configuration.clone(),
                tool: a.tool.clone(),
            },
        )?;
        let payload = self
            .artifacts()
            .get(m.payload.as_str(), evidence::MAX_PAYLOAD)?;
        Ok((
            a,
            serde_json::from_slice(&payload).map_err(|_| "invalid_check_evidence")?,
        ))
    }
    pub fn start(&mut self, ticket: &Ticket, admission: &Admission<'_>) -> Result<()> {
        self.ticket(ticket)?;
        if self.attempt(&ticket.attempt)?.state != State::Prepared {
            return Err("invalid_attempt_transition");
        }
        let active: bool = sql(self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM attempts WHERE state IN ('running','outcome_unknown'))",
            [],
            |r| r.get(0),
        ))?;
        if active {
            return Err("unreconciled_or_active_action");
        }
        let action = self.action(&ticket.attempt)?;
        let data: String = sql(self.db.query_row(
            "SELECT dependencies FROM attempts WHERE id=?1",
            [ticket.attempt.as_str()],
            |r| r.get(0),
        ))?;
        let deps: Vec<ActionId> = serde_json::from_str(&data).map_err(|_| "invalid_dependency")?;
        for dep in deps {
            let id: String = sql(self.db.query_row(
                "SELECT id FROM attempts WHERE run=?1 AND action=?2",
                params![action.proposal.run.as_str(), dep.as_str()],
                |r| r.get(0),
            ))?;
            if !self.verified(&AttemptId::try_from(id).map_err(|_| "invalid_journal_id")?)? {
                return Err("dependency_incomplete");
            }
        }
        let decision = policy::evaluate(
            &action,
            admission.context,
            admission.approval,
            admission.now_ms,
        );
        let evidence =
            evidence::record_decision(&self.artifacts, &action, &decision, ticket.attempt.clone())?;
        if !decision.allowed {
            self.transition(
                &ticket.attempt,
                State::Prepared,
                State::Rejected,
                Some(&evidence),
                admission.now_ms,
            )?;
            return Err(decision.reason);
        }
        self.transition(
            &ticket.attempt,
            State::Prepared,
            State::Running,
            Some(&evidence),
            admission.now_ms,
        )
    }
    pub fn attach_external(&mut self, ticket: &Ticket, identity: &str) -> Result<()> {
        self.ticket(ticket)?;
        if identity.is_empty()
            || identity.len() > 256
            || identity.chars().any(char::is_control)
            || crate::snapshot::sensitive_bytes(identity.as_bytes())
        {
            return Err("invalid_external_identity");
        }
        let previous = self.attempt(&ticket.attempt)?;
        if previous.state == State::Running
            && previous.external_identity.as_deref() == Some(identity)
        {
            return Ok(());
        }
        let changed=sql(self.db.execute("UPDATE attempts SET external_identity=?1 WHERE id=?2 AND state='running' AND external_identity IS NULL AND (SELECT generation FROM owner WHERE singleton=1)=?3",params![identity,ticket.attempt.as_str(),self.generation]))?;
        if changed != 1 {
            return Err("invalid_attempt_transition");
        }
        Ok(())
    }
    fn check_evidence(
        &self,
        id: &AttemptId,
        outcome: Outcome,
        digest: &Digest,
        reconciliation: bool,
    ) -> Result<()> {
        let action = self.action(id)?;
        let binding = evidence::Binding {
            candidate: action.proposal.snapshot,
            configuration: action.configuration,
            tool: action.tool,
        };
        let m = evidence::verify(&self.artifacts, digest.as_str(), &binding)?;
        let kind = if reconciliation {
            evidence::Kind::Reconciliation
        } else if matches!(
            action.proposal.operation,
            Operation::Check { .. } | Operation::Command { .. }
        ) {
            evidence::Kind::Check
        } else {
            evidence::Kind::ActionResult
        };
        let result = if matches!(outcome, Outcome::Succeeded) {
            CheckResult::Passed
        } else {
            CheckResult::Failed
        };
        if m.attempt != *id || m.kind != kind || m.result != result || m.redacted || m.truncated {
            return Err("invalid_completion_evidence");
        }
        Ok(())
    }
    pub fn finish(
        &mut self,
        ticket: &Ticket,
        outcome: Outcome,
        evidence: &Digest,
        now_ms: u64,
    ) -> Result<()> {
        self.ticket(ticket)?;
        self.check_evidence(&ticket.attempt, outcome, evidence, false)?;
        self.transition(
            &ticket.attempt,
            State::Running,
            outcome.state(),
            Some(evidence.as_str()),
            now_ms,
        )
    }
    pub fn mark_unknown(&mut self, ticket: &Ticket, now_ms: u64) -> Result<()> {
        self.ticket(ticket)?;
        self.transition(
            &ticket.attempt,
            State::Running,
            State::OutcomeUnknown,
            None,
            now_ms,
        )
    }
    pub fn reconcile(
        &mut self,
        id: &AttemptId,
        observation: &Reconciliation<'_>,
        now_ms: u64,
    ) -> Result<()> {
        self.fence()?;
        let attempt = self.attempt(id)?;
        if attempt.state != State::OutcomeUnknown
            || !observation.quiescent
            || attempt.external_identity.as_deref() != observation.external_identity
        {
            return Err("reconciliation_required");
        }
        self.check_evidence(id, observation.outcome, observation.evidence, true)?;
        self.transition(
            id,
            State::OutcomeUnknown,
            observation.outcome.state(),
            Some(observation.evidence.as_str()),
            now_ms,
        )
    }
    pub fn verified(&self, id: &AttemptId) -> Result<bool> {
        let row = self.attempt(id)?;
        if row.state != State::Succeeded {
            return Ok(false);
        }
        let digest = Digest::try_from(row.evidence.ok_or("missing_completion_evidence")?)
            .map_err(|_| "invalid_evidence_id")?;
        // A reconciliation result has its own typed provenance.
        let action = self.action(id)?;
        let m = evidence::verify(
            &self.artifacts,
            digest.as_str(),
            &evidence::Binding {
                candidate: action.proposal.snapshot,
                configuration: action.configuration,
                tool: action.tool,
            },
        )?;
        let reconciled = m.kind == evidence::Kind::Reconciliation;
        self.check_evidence(id, Outcome::Succeeded, &digest, reconciled)?;
        Ok(true)
    }
}

#[cfg(not(test))]
fn checkpoint(_name: &str) {}
#[cfg(test)]
thread_local! { static CHECKPOINT: std::cell::Cell<Option<fn(&str)>> = const {std::cell::Cell::new(None)}; }
#[cfg(test)]
fn checkpoint(name: &str) {
    CHECKPOINT.with(|hook| {
        if let Some(callback) = hook.get() {
            callback(name)
        }
    });
}

pub(crate) fn now_ms() -> Result<u64> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|v| v.as_millis().min(u64::MAX as u128) as u64)
        .map_err(|_| "invalid_host_clock")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        authority::Effect,
        policy::{Area, HostAuthority, Resource, Scope},
    };
    use std::{
        io::Read,
        process::{Command, Stdio},
        time::{Duration, Instant},
    };

    fn action() -> ResolvedAction {
        serde_json::from_str(include_str!("../examples/control/request.json")).unwrap()
    }
    fn id() -> AttemptId {
        AttemptId::try_from("attempt:fixture".to_owned()).unwrap()
    }
    fn host() -> HostAuthority {
        HostAuthority {
            id: GrantId::try_from("grant:test".to_owned()).unwrap(),
            revision: 1,
            expires_at_ms: 10000,
            revoked: false,
            scope: Scope {
                effects: vec![Effect::ReadSource],
                resources: vec![Resource {
                    area: Area::SourceRead,
                    name: "src".into(),
                }],
                max_timeout_ms: 1000,
                approval_required: false,
                isolation: vec![],
            },
        }
    }
    fn with_admission<T>(a: &ResolvedAction, run: impl FnOnce(Admission<'_>) -> T) -> T {
        let h = host();
        let c = Context {
            host: &h,
            project: &h.scope,
            run: &h.scope,
            backend: &h.scope,
            snapshot: &a.proposal.snapshot,
            configuration: &a.configuration,
            run_id: &a.proposal.run,
        };
        run(Admission {
            context: &c,
            approval: None,
            now_ms: 1,
        })
    }
    fn evidence(
        j: &Journal,
        a: &ResolvedAction,
        attempt: AttemptId,
        kind: evidence::Kind,
    ) -> Digest {
        let meta = evidence::Metadata {
            binding: evidence::Binding {
                candidate: a.proposal.snapshot.clone(),
                configuration: a.configuration.clone(),
                tool: a.tool.clone(),
            },
            attempt,
            producer: "fixture".into(),
            kind,
            result: CheckResult::Passed,
        };
        Digest::try_from(
            evidence::record(j.artifacts(), meta, b"observed complete".as_slice(), &[]).unwrap(),
        )
        .unwrap()
    }
    fn hook(point: &str) {
        if std::env::var("BRAINIAC_CRASH_POINT").unwrap() == point {
            let root = std::env::var_os("BRAINIAC_CRASH_ROOT").unwrap();
            std::fs::write(Path::new(&root).join("ready"), point).unwrap();
            let _ = std::io::stdin().read(&mut [0]);
            panic!("parent must kill the fixture");
        }
    }
    #[test]
    #[ignore = "subprocess fixture executed by crash_recovery_matrix"]
    fn crash_child() {
        let path = std::env::var_os("BRAINIAC_CRASH_ROOT").unwrap();
        let root = Path::new(&path);
        let point = std::env::var("BRAINIAC_CRASH_POINT").unwrap();
        if point.starts_with("recovery.") {
            CHECKPOINT.with(|h| h.set(Some(hook)));
        }
        let mut journal = Journal::open(root).unwrap();
        CHECKPOINT.with(|h| h.set(Some(hook)));
        let a = action();
        with_admission(&a, |admission| {
            let ticket = journal.prepare(id(), &a, &[], &admission).unwrap();
            journal.start(&ticket, &admission).unwrap();
            journal
                .attach_external(&ticket, "fixture-operation-1")
                .unwrap();
            std::fs::write(root.join("effect"), b"one effect").unwrap();
            checkpoint("effect.observed");
            let result = evidence(&journal, &a, id(), evidence::Kind::ActionResult);
            checkpoint("evidence.written");
            journal
                .finish(&ticket, Outcome::Succeeded, &result, 2)
                .unwrap();
        });
    }
    #[test]
    fn crash_recovery_matrix() {
        for (point, expected) in [
            ("prepare.before_commit", None),
            ("prepare.after_commit", Some(State::Prepared)),
            ("running.before_commit", Some(State::Prepared)),
            ("running.after_commit", Some(State::OutcomeUnknown)),
            ("effect.observed", Some(State::OutcomeUnknown)),
            ("evidence.written", Some(State::OutcomeUnknown)),
            ("terminal.before_commit", Some(State::OutcomeUnknown)),
            ("terminal.after_commit", Some(State::Succeeded)),
            ("recovery.before_commit", Some(State::OutcomeUnknown)),
            ("recovery.after_commit", Some(State::OutcomeUnknown)),
        ] {
            let temp = tempfile::tempdir().unwrap();
            if point.starts_with("recovery.") {
                let mut j = Journal::open(temp.path()).unwrap();
                let a = action();
                with_admission(&a, |admission| {
                    let t = j.prepare(id(), &a, &[], &admission).unwrap();
                    j.start(&t, &admission).unwrap();
                });
            }
            let mut child = Command::new(std::env::current_exe().unwrap())
                .args(["--ignored", "--exact", "journal::tests::crash_child"])
                .env("BRAINIAC_CRASH_POINT", point)
                .env("BRAINIAC_CRASH_ROOT", temp.path())
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .spawn()
                .unwrap();
            let deadline = Instant::now() + Duration::from_secs(5);
            while !temp.path().join("ready").exists() {
                assert!(Instant::now() < deadline, "{point}");
                assert!(child.try_wait().unwrap().is_none(), "{point}");
                std::thread::sleep(Duration::from_millis(10));
            }
            assert_eq!(Journal::open(temp.path()).err(), Some("journal_busy"));
            child.kill().unwrap();
            child.wait().unwrap();
            let before = std::fs::read(temp.path().join("effect")).ok();
            let j = Journal::open(temp.path()).unwrap();
            assert_eq!(j.attempt(&id()).ok().map(|a| a.state), expected, "{point}");
            if expected == Some(State::Succeeded) {
                assert!(j.verified(&id()).unwrap())
            }
            assert_eq!(std::fs::read(temp.path().join("effect")).ok(), before);
        }
    }
    #[test]
    fn recovery_requires_observation_and_blocks_dependents() {
        let tmp = tempfile::tempdir().unwrap();
        let a = action();
        let mut j = Journal::open(tmp.path()).unwrap();
        let old = with_admission(&a, |admission| {
            let t = j.prepare(id(), &a, &[], &admission).unwrap();
            j.start(&t, &admission).unwrap();
            j.attach_external(&t, "remote:42").unwrap();
            t
        });
        drop(j);
        let mut j = Journal::open(tmp.path()).unwrap();
        assert!(!j.verified(&id()).unwrap());
        let mut next = action();
        next.proposal.id = ActionId::try_from("action:next".to_owned()).unwrap();
        let next_id = AttemptId::try_from("attempt:next".to_owned()).unwrap();
        let next_ticket = with_admission(&next, |admission| {
            assert_eq!(j.start(&old, &admission).err(), Some("stale_ticket"));
            let t = j
                .prepare(
                    next_id,
                    &next,
                    std::slice::from_ref(&a.proposal.id),
                    &admission,
                )
                .unwrap();
            assert_eq!(
                j.start(&t, &admission).err(),
                Some("unreconciled_or_active_action")
            );
            t
        });
        let proof = evidence(&j, &a, id(), evidence::Kind::Reconciliation);
        let mut observation = Reconciliation {
            outcome: Outcome::Succeeded,
            evidence: &proof,
            external_identity: Some("remote:42"),
            quiescent: false,
        };
        assert_eq!(
            j.reconcile(&id(), &observation, 3).err(),
            Some("reconciliation_required")
        );
        observation.quiescent = true;
        j.reconcile(&id(), &observation, 3).unwrap();
        assert!(j.verified(&id()).unwrap());
        with_admission(&next, |admission| {
            j.start(&next_ticket, &admission).unwrap()
        });
        assert_eq!(j.attempt(&id()).unwrap().state, State::Succeeded);
    }
    #[test]
    fn identity_policy_and_missing_evidence_fail_closed() {
        let tmp = tempfile::tempdir().unwrap();
        let mut j = Journal::open(tmp.path()).unwrap();
        let a = action();
        with_admission(&a, |admission| {
            let ticket = j.prepare(id(), &a, &[], &admission).unwrap();
            j.prepare(id(), &a, &[], &admission).unwrap();
            let mut changed = action();
            changed.environment = "changed".into();
            assert_eq!(
                j.prepare(id(), &changed, &[], &admission).err(),
                Some("action_identity_conflict")
            );
            j.start(&ticket, &admission).unwrap();
            assert_eq!(
                j.start(&ticket, &admission).err(),
                Some("invalid_attempt_transition")
            );
            let proof = evidence(&j, &a, id(), evidence::Kind::ActionResult);
            j.finish(&ticket, Outcome::Succeeded, &proof, 2).unwrap();
            assert!(j.verified(&id()).unwrap());
            std::fs::remove_file(j.artifacts().root().join(proof.as_str())).unwrap();
            assert_eq!(j.verified(&id()).err(), Some("artifact_unavailable"));
        });
        let mut rejected = action();
        rejected.proposal.id = ActionId::try_from("action:denied".to_owned()).unwrap();
        let h = HostAuthority {
            revoked: true,
            ..host()
        };
        let c = Context {
            host: &h,
            project: &h.scope,
            run: &h.scope,
            backend: &h.scope,
            snapshot: &rejected.proposal.snapshot,
            configuration: &rejected.configuration,
            run_id: &rejected.proposal.run,
        };
        let denied = AttemptId::try_from("attempt:denied".to_owned()).unwrap();
        assert_eq!(
            j.prepare(
                denied.clone(),
                &rejected,
                &[],
                &Admission {
                    context: &c,
                    approval: None,
                    now_ms: 5
                }
            )
            .err(),
            Some("host_grant_inactive")
        );
        assert_eq!(j.attempt(&denied).unwrap().state, State::Rejected);
    }
    #[test]
    fn dispatch_revalidates_authority_and_terminal_results() {
        let tmp = tempfile::tempdir().unwrap();
        let mut j = Journal::open(tmp.path()).unwrap();
        let a = action();
        let ticket = with_admission(&a, |admission| {
            j.prepare(id(), &a, &[], &admission).unwrap()
        });
        let h = HostAuthority {
            revoked: true,
            ..host()
        };
        let c = Context {
            host: &h,
            project: &h.scope,
            run: &h.scope,
            backend: &h.scope,
            snapshot: &a.proposal.snapshot,
            configuration: &a.configuration,
            run_id: &a.proposal.run,
        };
        assert_eq!(
            j.start(
                &ticket,
                &Admission {
                    context: &c,
                    approval: None,
                    now_ms: 2
                }
            )
            .err(),
            Some("host_grant_inactive")
        );
        assert_eq!(j.attempt(&id()).unwrap().state, State::Rejected);
        for (name, outcome, expected) in [
            ("failed", Outcome::Failed, State::Failed),
            ("cancelled", Outcome::Cancelled, State::Cancelled),
        ] {
            let mut a = action();
            a.proposal.id = ActionId::try_from(format!("action:{name}")).unwrap();
            let id = AttemptId::try_from(format!("attempt:{name}")).unwrap();
            let ticket = with_admission(&a, |admission| {
                let t = j.prepare(id.clone(), &a, &[], &admission).unwrap();
                j.start(&t, &admission).unwrap();
                t
            });
            let passing = evidence(&j, &a, id.clone(), evidence::Kind::ActionResult);
            assert_eq!(
                j.finish(&ticket, outcome, &passing, 3).err(),
                Some("invalid_completion_evidence")
            );
            let meta = evidence::Metadata {
                binding: evidence::Binding {
                    candidate: a.proposal.snapshot.clone(),
                    configuration: a.configuration.clone(),
                    tool: a.tool.clone(),
                },
                attempt: id.clone(),
                producer: "fixture".into(),
                kind: evidence::Kind::ActionResult,
                result: CheckResult::Failed,
            };
            let failure = Digest::try_from(
                evidence::record(j.artifacts(), meta, b"observed failure".as_slice(), &[]).unwrap(),
            )
            .unwrap();
            j.finish(&ticket, outcome, &failure, 3).unwrap();
            assert_eq!(j.attempt(&id).unwrap().state, expected);
            assert!(!j.verified(&id).unwrap());
        }
    }
}
