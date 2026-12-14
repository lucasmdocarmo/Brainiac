//! Effect vocabulary for brainiac-authority/v1. Passing this first screen
//! only establishes membership in the host grant. Dispatch requires the
//! resource, policy, isolation and approval checks in the authority contract.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    ReadSource,
    PatchSource,
    ExecuteProcess,
    ExportEvidence,
    Network,
    UseCredential,
    WriteRemote,
    Delegate,
    Deploy,
}

impl Effect {
    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "read_source" => Self::ReadSource,
            "patch_source" => Self::PatchSource,
            "execute_process" => Self::ExecuteProcess,
            "export_evidence" => Self::ExportEvidence,
            "network" => Self::Network,
            "use_credential" => Self::UseCredential,
            "write_remote" => Self::WriteRemote,
            "delegate" => Self::Delegate,
            "deploy" => Self::Deploy,
            _ => return None,
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    EmptyRequest,
    UnknownEffect,
    OutsideHostGrant,
}

/// Constructed by trusted host code. Untrusted strings may request effects.
pub struct HostGrant<'a> {
    effects: &'a [Effect],
}

impl<'a> HostGrant<'a> {
    pub fn new(effects: &'a [Effect]) -> Self {
        Self { effects }
    }

    /// Check every requested effect without altering the operator's grant.
    pub fn check_effect_names(&self, requested: &[&str]) -> Result<(), Refusal> {
        if requested.is_empty() {
            return Err(Refusal::EmptyRequest);
        }
        for name in requested {
            let effect = Effect::parse(name).ok_or(Refusal::UnknownEffect)?;
            if !self.effects.contains(&effect) {
                return Err(Refusal::OutsideHostGrant);
            }
        }
        Ok(())
    }
}
