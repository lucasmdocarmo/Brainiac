//! Pure dispatch admission. Trusted host code supplies the current grant, adapter
//! contract, backend limits and authenticated approvals on every evaluation.
use crate::{
    authority::Effect,
    protocol::records::{ActionProposal, ApprovalId, Digest, GrantId, Operation},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Area {
    SourceRead,
    ToolchainRead,
    SourcePatch,
    BuildWrite,
    ScratchWrite,
    Evidence,
    Network,
    Credential,
    Remote,
    Environment,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Resource {
    pub area: Area,
    pub name: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Isolation {
    Filesystem,
    Network,
    ProcessTree,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scope {
    pub effects: Vec<Effect>,
    /// Literal subtrees for local file areas; exact identifiers for other areas.
    pub resources: Vec<Resource>,
    pub max_timeout_ms: u64,
    pub approval_required: bool,
    pub isolation: Vec<Isolation>,
}
#[derive(Serialize)]
pub struct HostAuthority {
    pub id: GrantId,
    pub revision: u64,
    pub expires_at_ms: u64,
    pub revoked: bool,
    pub scope: Scope,
}
/// Constructed by the trusted adapter after resolving the proposal's resources.
/// The executor must use exactly these resolved resources and command identity.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolvedAction {
    pub proposal: ActionProposal,
    pub configuration: Digest,
    pub tool: Digest,
    pub artifact: Digest,
    pub environment: String,
    pub resources: Vec<Resource>,
    pub timeout_ms: u64,
}
pub struct Context<'a> {
    pub host: &'a HostAuthority,
    pub project: &'a Scope,
    pub run: &'a Scope,
    pub backend: &'a Scope,
    pub snapshot: &'a Digest,
    pub configuration: &'a Digest,
    pub run_id: &'a crate::protocol::records::RunId,
}
/// This type deliberately has no deserializer. Loading an approval receipt from
/// untrusted model/project JSON never constructs an authenticated approval.
#[derive(Serialize)]
pub struct Approval {
    id: ApprovalId,
    issuer: String,
    binding: String,
    expires_at_ms: u64,
}
impl Approval {
    pub fn issue(
        id: ApprovalId,
        issuer: String,
        decision: &Decision,
        expires_at_ms: u64,
    ) -> Result<Self, &'static str> {
        if decision.reason != "approval_required"
            || issuer.is_empty()
            || expires_at_ms <= decision.evaluated_at_ms
        {
            return Err("invalid_approval");
        }
        Ok(Self {
            id,
            issuer,
            binding: decision.binding.clone(),
            expires_at_ms,
        })
    }
}
#[derive(Serialize)]
pub struct Decision {
    pub schema: &'static str,
    pub allowed: bool,
    pub reason: &'static str,
    pub binding: String,
    pub action_digest: String,
    pub evaluated_at_ms: u64,
}
pub(crate) fn hash(value: &impl Serialize) -> String {
    let mut json = serde_json::to_value(value).expect("serializable contract");
    json.sort_all_objects();
    format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&json).expect("JSON"))
    )
}
fn file_area(area: &Area) -> bool {
    matches!(
        area,
        Area::SourceRead
            | Area::SourcePatch
            | Area::BuildWrite
            | Area::ScratchWrite
            | Area::Evidence
    )
}
pub(crate) fn local_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 4096
        && name.split('/').all(|c| {
            !c.is_empty()
                && c != "."
                && c != ".."
                && !c.eq_ignore_ascii_case(".git")
                && !c.contains(['\\', '\0', ':'])
                && !c.chars().any(char::is_control)
        })
}
fn resource_effect(area: &Area) -> Effect {
    match area {
        Area::SourceRead => Effect::ReadSource,
        Area::SourcePatch => Effect::PatchSource,
        Area::BuildWrite | Area::ScratchWrite | Area::ToolchainRead => Effect::ExecuteProcess,
        Area::Evidence => Effect::ExportEvidence,
        Area::Network => Effect::Network,
        Area::Credential => Effect::UseCredential,
        Area::Remote => Effect::WriteRemote,
        Area::Environment => Effect::Deploy,
    }
}
fn covers(scope: &Scope, resource: &Resource) -> bool {
    scope.resources.iter().any(|grant| {
        grant.area == resource.area
            && if file_area(&grant.area) {
                local_name(&grant.name)
                    && (resource.name == grant.name
                        || resource
                            .name
                            .strip_prefix(&grant.name)
                            .is_some_and(|s| s.starts_with('/')))
            } else {
                grant.name == resource.name
            }
    })
}
fn required(operation: &Operation) -> Option<&'static [Effect]> {
    Some(match operation {
        Operation::Inspect { paths }
            if !paths.is_empty() && paths.iter().all(|p| local_name(p)) =>
        {
            &[Effect::ReadSource]
        }
        Operation::RecordDesign { .. } => &[Effect::ExportEvidence],
        Operation::Command { .. } => &[Effect::ReadSource, Effect::ExecuteProcess],
        Operation::Patch { .. } => &[Effect::ReadSource, Effect::PatchSource],
        Operation::Check { adapter, profile }
            if matches!(
                (adapter.as_str(), profile.as_str()),
                ("cargo", "project-declared-cargo") | ("cmake-ctest", "project-declared-cmake")
            ) =>
        {
            &[Effect::ReadSource, Effect::ExecuteProcess]
        }
        _ => return None,
    })
}
pub fn evaluate(
    action: &ResolvedAction,
    context: &Context<'_>,
    approval: Option<&Approval>,
    now_ms: u64,
) -> Decision {
    let binding = hash(&(
        &action,
        context.host,
        context.project,
        context.run,
        context.backend,
        context.snapshot,
        context.configuration,
        context.run_id,
    ));
    let reason = admit(action, context, approval, now_ms, &binding);
    Decision {
        schema: "brainiac-policy-decision/v1",
        allowed: reason == "allowed",
        reason,
        binding,
        action_digest: hash(action),
        evaluated_at_ms: now_ms,
    }
}
fn admit(
    action: &ResolvedAction,
    c: &Context<'_>,
    approval: Option<&Approval>,
    now: u64,
    binding: &str,
) -> &'static str {
    if c.host.revoked || now >= c.host.expires_at_ms {
        return "host_grant_inactive";
    }
    if action.proposal.snapshot != *c.snapshot
        || action.configuration != *c.configuration
        || action.proposal.run != *c.run_id
    {
        return "stale_action";
    }
    let Some(required) = required(&action.proposal.operation) else {
        return "unsupported_operation";
    };
    let effects = &action.proposal.effects;
    if effects.iter().any(|e| !required.contains(e)) {
        return "unsupported_action_effect";
    }
    if !required.iter().all(|e| effects.contains(e)) {
        return "underdeclared_effects";
    }
    if action.timeout_ms == 0 || action.resources.is_empty() {
        return "missing_resource_or_budget";
    }
    if action.resources.iter().any(|r| {
        r.name.is_empty()
            || r.name.len() > 4096
            || (file_area(&r.area) && !local_name(&r.name))
            || !effects.contains(&resource_effect(&r.area))
    }) {
        return "invalid_resource";
    }
    if effects.iter().any(|e| {
        !action
            .resources
            .iter()
            .any(|r| resource_effect(&r.area) == *e)
    }) {
        return "unbound_effect";
    }
    if let Operation::Inspect { paths } = &action.proposal.operation
        && paths.iter().any(|p| {
            !action.resources.contains(&Resource {
                area: Area::SourceRead,
                name: p.clone(),
            })
        })
    {
        return "unbound_inspect_path";
    }
    if let Operation::RecordDesign { content } = &action.proposal.operation
        && content != &action.artifact
    {
        return "design_artifact_mismatch";
    }
    if let Operation::Patch { diff } = &action.proposal.operation
        && diff != &action.artifact
    {
        return "patch_artifact_mismatch";
    }
    for scope in [&c.host.scope, c.project, c.run, c.backend] {
        if required.contains(&Effect::ExecuteProcess)
            && [
                Isolation::Filesystem,
                Isolation::Network,
                Isolation::ProcessTree,
            ]
            .iter()
            .any(|i| !scope.isolation.contains(i))
        {
            return "isolation_unavailable";
        }
        if action.timeout_ms > scope.max_timeout_ms
            || effects.iter().any(|e| !scope.effects.contains(e))
            || action.resources.iter().any(|r| !covers(scope, r))
        {
            return "outside_authority";
        }
    }
    if [&c.host.scope, c.project, c.run, c.backend]
        .iter()
        .any(|s| s.approval_required)
    {
        let Some(approval) = approval else {
            return "approval_required";
        };
        if now >= approval.expires_at_ms {
            return "approval_expired";
        }
        if approval.binding != binding {
            return "approval_binding_mismatch";
        }
    }
    "allowed"
}
