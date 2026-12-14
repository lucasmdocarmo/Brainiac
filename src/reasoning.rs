//! Deterministic proposal-only reasoning. No executor, grant, journal, network,
//! environment lookup or clock enters this interface.
use crate::{
    policy,
    protocol::{self, records::*},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use std::io::Read;

pub const SCRIPT_VERSION: &str = "brainiac-script/v1";
pub const REQUEST_VERSION: &str = "brainiac-reasoning-request/v1";
pub const REPLY_VERSION: &str = "brainiac-reasoning/v1";
pub const MAX_SCRIPT_BYTES: usize = 1024 * 1024;
pub const MAX_TURNS: usize = 32;

type Result<T> = std::result::Result<T, &'static str>;

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Purpose {
    Specify,
    Plan,
    Act,
    Review,
}
#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Request {
    pub api_version: String,
    #[schemars(with = "String")]
    pub run: RunId,
    #[schemars(with = "String")]
    pub task: TaskId,
    #[schemars(with = "String")]
    pub candidate: Digest,
    #[schemars(with = "String")]
    pub configuration: Digest,
    pub purpose: Purpose,
    pub prompt: String,
    /// Host-selected, inert context. Selection and evidence verification belong
    /// to the supervisor; model text never establishes an observed check result.
    pub context: Vec<String>,
}
impl Request {
    pub fn read(reader: impl Read) -> Result<Self> {
        let bytes = bounded(reader, protocol::MAX_BYTES)?;
        let request: Self = decode(&bytes)?;
        request.digest()?;
        Ok(request)
    }
    pub fn digest(&self) -> Result<Digest> {
        if self.api_version != REQUEST_VERSION {
            return Err("unsupported_reasoning_request");
        }
        if self.prompt.is_empty()
            || self.prompt.len() > 16384
            || self.prompt.contains('\0')
            || self.context.len() > 16
            || self
                .context
                .iter()
                .any(|s| s.len() > 4096 || s.contains('\0'))
        {
            return Err("reasoning_request_limit");
        }
        if serde_json::to_vec(self)
            .map_err(|_| "invalid_reasoning_request")?
            .len()
            > protocol::MAX_BYTES
        {
            return Err("reasoning_request_limit");
        }
        Ok(Digest::try_from(policy::hash(self)).expect("SHA-256"))
    }
}
#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ScriptDocument {
    api_version: String,
    name: String,
    steps: Vec<Step>,
}
#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct Step {
    #[schemars(with = "String")]
    request: Digest,
    // Raw frames intentionally allow malformed output for conformance testing.
    output: String,
}
pub fn script_schema() -> schemars::Schema {
    schemars::schema_for!(ScriptDocument)
}
pub fn request_schema() -> schemars::Schema {
    schemars::schema_for!(Request)
}
fn bounded(reader: impl Read, limit: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader
        .take((limit + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "reasoning_input_unreadable")?;
    if bytes.len() > limit {
        return Err("reasoning_input_limit");
    }
    Ok(bytes)
}
fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    protocol::check_depth(bytes).map_err(|_| "reasoning_input_depth")?;
    serde_json::from_slice(bytes).map_err(|_| "invalid_reasoning_document")
}
fn bytes_digest(bytes: &[u8]) -> Digest {
    Digest::try_from(format!("{:x}", Sha256::digest(bytes))).expect("SHA-256")
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reply {
    Proposal(ActionProposal),
    /// A structurally decoded suggestion, never an admitted executable plan.
    PlanDraft(Plan),
    SpecDraft(crate::feature_spec::Draft),
    TaskPlan(crate::task_plan::Draft),
    ReviewDraft(crate::review::Draft),
    Refusal {
        reason: String,
    },
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
enum NonAction {
    PlanDraft(Plan),
    SpecDraft(crate::feature_spec::Draft),
    TaskPlan(crate::task_plan::Draft),
    ReviewDraft(crate::review::Draft),
    Refusal { reason: String },
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Frame<'a> {
    schema: String,
    #[serde(borrow)]
    body: &'a serde_json::value::RawValue,
}

/// Shared normalization boundary for scripted and future live adapters.
/// Only existing protocol request frames can become ActionProposal values.
pub fn decode_reply(bytes: &[u8], request: &Request) -> Result<Reply> {
    request.digest()?;
    if bytes.len() > protocol::MAX_BYTES {
        return Err("reasoning_output_limit");
    }
    protocol::check_depth(bytes).map_err(|_| "reasoning_output_depth")?;
    let frame: Frame = serde_json::from_slice(bytes).map_err(|_| "invalid_reasoning_output")?;
    if frame.schema == protocol::VERSION {
        let proposal = protocol::decode_proposal(bytes).map_err(|e| match e {
            protocol::ErrorCode::ExpectedProposal => "expected_reasoning_proposal",
            _ => "invalid_reasoning_proposal",
        })?;
        if request.purpose != Purpose::Act {
            return Err("unexpected_reasoning_reply");
        }
        if proposal.run != request.run
            || proposal.task != request.task
            || proposal.snapshot != request.candidate
        {
            return Err("reasoning_proposal_binding_mismatch");
        }
        return Ok(Reply::Proposal(proposal));
    }
    if frame.schema != REPLY_VERSION {
        return Err("unsupported_reasoning_output");
    }
    let body: NonAction =
        serde_json::from_str(frame.body.get()).map_err(|_| "invalid_reasoning_output")?;
    match body {
        NonAction::ReviewDraft(draft) if request.purpose == Purpose::Review => {
            draft.validate()?;
            Ok(Reply::ReviewDraft(draft))
        }
        NonAction::ReviewDraft(_) => Err("unexpected_reasoning_reply"),
        NonAction::TaskPlan(draft) if request.purpose == Purpose::Plan => {
            draft.validate()?;
            Ok(Reply::TaskPlan(draft))
        }
        NonAction::TaskPlan(_) => Err("unexpected_reasoning_reply"),
        NonAction::SpecDraft(draft) if request.purpose == Purpose::Specify => {
            draft.validate()?;
            Ok(Reply::SpecDraft(draft))
        }
        NonAction::SpecDraft(_) => Err("unexpected_reasoning_reply"),
        NonAction::PlanDraft(plan) if request.purpose == Purpose::Plan => {
            if plan.revision == 0
                || plan.tasks.is_empty()
                || plan.tasks.len() > 64
                || plan.artifacts.len() > 64
                || plan.check_profile.is_empty()
                || plan.check_profile.len() > 128
                || plan
                    .artifacts
                    .iter()
                    .any(|s| s.len() > 4096 || s.contains('\0'))
                || plan
                    .tasks
                    .iter()
                    .map(TaskId::as_str)
                    .collect::<std::collections::BTreeSet<_>>()
                    .len()
                    != plan.tasks.len()
            {
                return Err("invalid_reasoning_plan");
            }
            Ok(Reply::PlanDraft(plan))
        }
        NonAction::PlanDraft(_) => Err("unexpected_reasoning_reply"),
        NonAction::Refusal { reason } => {
            if reason.trim().is_empty() || reason.len() > 4096 || reason.contains('\0') {
                return Err("invalid_reasoning_refusal");
            }
            Ok(Reply::Refusal { reason })
        }
    }
}
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Reply(Reply),
    /// Raw malformed content is neither returned nor executed.
    InvalidOutput {
        code: &'static str,
    },
}
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Turn {
    pub schema: &'static str,
    pub script: Digest,
    pub index: usize,
    pub request: Digest,
    pub response: Digest,
    pub outcome: Outcome,
}

/// Owns a bounded sequence and cursor. A turn consumes no tools or authority.
/// Mismatched input does not advance. Matched malformed/refusal output consumes
/// one turn; deciding whether to repair or stop belongs to the supervisor.
pub struct Scripted {
    identity: Digest,
    name: String,
    steps: Vec<Step>,
    cursor: usize,
}
impl Scripted {
    pub fn read(reader: impl Read) -> Result<Self> {
        let bytes = bounded(reader, MAX_SCRIPT_BYTES)?;
        let script: ScriptDocument = decode(&bytes)?;
        if script.api_version != SCRIPT_VERSION {
            return Err("unsupported_reasoning_script");
        }
        if script.name.is_empty()
            || script.name.len() > 128
            || !script
                .name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
            || script.steps.is_empty()
            || script.steps.len() > MAX_TURNS
            || script
                .steps
                .iter()
                .any(|s| s.output.len() > protocol::MAX_BYTES)
        {
            return Err("reasoning_script_limit");
        }
        Ok(Self {
            identity: bytes_digest(&bytes),
            name: script.name,
            steps: script.steps,
            cursor: 0,
        })
    }
    pub fn identity(&self) -> &Digest {
        &self.identity
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn remaining(&self) -> usize {
        self.steps.len() - self.cursor
    }
    pub fn next(&mut self, request: &Request) -> Result<Turn> {
        let digest = request.digest()?;
        let step = self
            .steps
            .get(self.cursor)
            .ok_or("reasoning_script_exhausted")?;
        if step.request != digest {
            return Err("reasoning_request_mismatch");
        }
        let outcome = match decode_reply(step.output.as_bytes(), request) {
            Ok(reply) => Outcome::Reply(reply),
            Err(code) => Outcome::InvalidOutput { code },
        };
        let turn = Turn {
            schema: "brainiac-scripted-turn/v1",
            script: self.identity.clone(),
            index: self.cursor,
            request: digest,
            response: bytes_digest(step.output.as_bytes()),
            outcome,
        };
        self.cursor += 1;
        Ok(turn)
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Batch {
    api_version: String,
    requests: Vec<Request>,
}
pub fn read_requests(reader: impl Read) -> Result<Vec<Request>> {
    let bytes = bounded(reader, MAX_SCRIPT_BYTES)?;
    let batch: Batch = decode(&bytes)?;
    if batch.api_version != "brainiac-reasoning-requests/v1" {
        return Err("unsupported_reasoning_batch");
    }
    if batch.requests.is_empty() || batch.requests.len() > MAX_TURNS {
        return Err("reasoning_batch_limit");
    }
    for request in &batch.requests {
        request.digest()?;
    }
    Ok(batch.requests)
}

/// Unix file adapter for explicitly selected, bounded, read-only bundles.
#[cfg(unix)]
pub fn bundle_file(root: &std::path::Path, path: &str) -> Result<std::fs::File> {
    use std::os::unix::fs::MetadataExt;
    if !policy::local_name(path) || path.split('/').count() > 16 {
        return Err("unsafe_reasoning_path");
    }
    let root = crate::bounded_fs::directory(root).map_err(|_| "reasoning_bundle_unreadable")?;
    let f = crate::bounded_fs::open_relative(&root, std::path::Path::new(path), false)
        .map_err(|_| "unsafe_reasoning_file")?;
    if f.metadata().map_err(|_| "unsafe_reasoning_file")?.nlink() != 1 {
        return Err("unsafe_reasoning_file");
    }
    Ok(f)
}

/// Implementations return raw bounded output and must honor cancellation/deadline.
/// They receive no workspace, authority or executor. Live transports are separate work.
pub trait Backend {
    fn generate(
        &mut self,
        request: &Request,
        control: &crate::control::Control<'_>,
    ) -> Result<Vec<u8>>;
}
impl Backend for Scripted {
    fn generate(
        &mut self,
        request: &Request,
        control: &crate::control::Control<'_>,
    ) -> Result<Vec<u8>> {
        control.check()?;
        let digest = request.digest()?;
        let step = self
            .steps
            .get(self.cursor)
            .ok_or("reasoning_script_exhausted")?;
        if step.request != digest {
            return Err("reasoning_request_mismatch");
        }
        let bytes = step.output.as_bytes().to_vec();
        control.check()?;
        self.cursor += 1;
        Ok(bytes)
    }
}
