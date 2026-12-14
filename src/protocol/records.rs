//! Structural wire records. Resource, policy and graph validation follow decoding.
use crate::authority::Effect;
use serde::{Deserialize, Serialize};

macro_rules! id {
    ($name:ident, $prefix:literal) => {
        #[derive(
            Clone,
            Debug,
            PartialEq,
            Eq,
            PartialOrd,
            Ord,
            Serialize,
            Deserialize,
            schemars::JsonSchema,
        )]
        #[serde(try_from = "String")]
        pub struct $name(String);

        impl $name {
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl TryFrom<String> for $name {
            type Error = &'static str;
            fn try_from(value: String) -> Result<Self, Self::Error> {
                let suffix = value
                    .strip_prefix(concat!($prefix, ":"))
                    .ok_or("invalid ID prefix")?;
                if suffix.is_empty()
                    || suffix.len() > 64
                    || !suffix
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
                {
                    return Err("invalid ID suffix");
                }
                Ok(Self(value))
            }
        }
    };
}
id!(ProjectId, "project");
id!(SpecId, "spec");
id!(PlanId, "plan");
id!(TaskId, "task");
id!(RunId, "run");
id!(ActionId, "action");
id!(AttemptId, "attempt");
id!(EvidenceId, "evidence");
id!(ReviewId, "review");
id!(ApprovalId, "approval");
id!(RequirementId, "requirement");
id!(GrantId, "grant");

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(try_from = "String")]
pub struct Digest(String);
impl Digest {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl TryFrom<String> for Digest {
    type Error = &'static str;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.len() == 64
            && value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            Ok(Self(value))
        } else {
            Err("expected lowercase SHA-256 hex")
        }
    }
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    Created,
    Planning,
    Ready,
    Running,
    Reviewing,
    Verified,
    Delivered,
    WaitingForInput,
    WaitingForAuthority,
    Cancelling,
    Cancelled,
    Blocked,
    Failed,
    OutcomeUnknown,
}
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskState {
    Planned,
    Ready,
    Running,
    Verified,
    Blocked,
    Failed,
    Cancelled,
    Skipped,
}
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttemptState {
    Prepared,
    Running,
    Succeeded,
    Rejected,
    Failed,
    Cancelled,
    OutcomeUnknown,
}
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckResult {
    Passed,
    Failed,
    Unsupported,
    Inconclusive,
}
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Disposition {
    Open,
    Resolved,
    Accepted,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub id: ProjectId,
    pub root: String,
    pub repository: String,
    pub toolchains: Vec<String>,
    pub adapters: Vec<String>,
}
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Requirement {
    pub id: RequirementId,
    pub description: String,
    pub acceptance: Vec<String>,
}
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FeatureSpec {
    pub id: SpecId,
    pub project: ProjectId,
    pub revision: u64,
    pub request: String,
    pub scope: String,
    pub exclusions: Vec<String>,
    pub requirements: Vec<Requirement>,
    pub constraints: Vec<String>,
}
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub id: PlanId,
    pub revision: u64,
    pub specification: SpecId,
    pub spec_digest: Digest,
    pub tasks: Vec<TaskId>,
    pub artifacts: Vec<String>,
    pub check_profile: String,
}
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub id: TaskId,
    pub state: TaskState,
    pub role: String,
    pub requirements: Vec<RequirementId>,
    pub dependencies: Vec<TaskId>,
    pub inputs: Vec<Digest>,
    pub acceptance: Vec<String>,
    pub max_attempts: u32,
    pub timeout_ms: u64,
}
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub id: RunId,
    pub project: ProjectId,
    pub plan: PlanId,
    pub snapshot: Digest,
    pub configuration: Digest,
    pub grant: GrantId,
    pub state: RunState,
    pub current_task: Option<TaskId>,
}
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub enum Operation {
    #[serde(rename = "record-design/v1")]
    RecordDesign { content: Digest },
    #[serde(rename = "inspect/v1")]
    Inspect { paths: Vec<String> },
    #[serde(rename = "patch/v1")]
    Patch { diff: Digest },
    #[serde(rename = "command/v1")]
    Command { spec: Digest },
    #[serde(rename = "check/v1")]
    Check { adapter: String, profile: String },
}
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ActionProposal {
    pub id: ActionId,
    pub task: TaskId,
    pub run: RunId,
    pub snapshot: Digest,
    pub operation: Operation,
    pub effects: Vec<Effect>,
}
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionAttempt {
    pub id: AttemptId,
    pub action: ActionId,
    pub state: AttemptState,
    pub external_identity: Option<String>,
    pub started_at_ms: Option<u64>,
    pub finished_at_ms: Option<u64>,
}
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub id: EvidenceId,
    pub attempt: AttemptId,
    pub producer: String,
    pub snapshot: Digest,
    pub configuration: Digest,
    pub artifacts: Vec<Digest>,
    pub result: CheckResult,
    pub limitations: Vec<String>,
}
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Finding {
    pub description: String,
    pub disposition: Disposition,
}
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Review {
    pub id: ReviewId,
    pub candidate: Digest,
    pub reviewer: String,
    pub backend: String,
    pub findings: Vec<Finding>,
    pub supersedes: Option<ReviewId>,
}
// Serializable receipt from the trusted store. Decoding it authenticates no issuer.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApprovalRecord {
    pub id: ApprovalId,
    pub issuer: String,
    pub action: ActionId,
    pub action_digest: Digest,
    pub artifact: Digest,
    pub environment: String,
    pub scope: String,
    pub expires_at_ms: u64,
}
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Record {
    Project(Project),
    FeatureSpec(FeatureSpec),
    Plan(Plan),
    Task(Task),
    Run(Run),
    ActionProposal(ActionProposal),
    ActionAttempt(ActionAttempt),
    Evidence(Evidence),
    Review(Review),
    Approval(ApprovalRecord),
}
