//! Snapshot-bound evidence with explicit redaction/truncation completeness.
use crate::{
    artifact_store::{Result, Store},
    protocol::records::{AttemptId, CheckResult, Digest},
};
use serde::{Deserialize, Serialize};
use std::io::Read;
pub const MAX_PAYLOAD: usize = 1024 * 1024;
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub candidate: Digest,
    pub configuration: Digest,
    pub tool: Digest,
}
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Check,
    PolicyDecision,
    ActionResult,
    Reconciliation,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Metadata {
    pub binding: Binding,
    pub attempt: AttemptId,
    pub producer: String,
    pub kind: Kind,
    pub result: CheckResult,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    schema: String,
    pub kind: Kind,
    pub binding: Binding,
    pub attempt: AttemptId,
    pub producer: String,
    pub result: CheckResult,
    pub payload: Digest,
    pub retained_bytes: usize,
    pub redacted: bool,
    pub truncated: bool,
}
impl Manifest {
    pub fn usable_as_pass(&self) -> bool {
        self.kind == Kind::Check
            && self.result == CheckResult::Passed
            && !self.redacted
            && !self.truncated
    }
}
/// Literal secrets are supplied by the credential-owning host, outside prompts.
pub fn record(
    store: &Store,
    metadata: Metadata,
    reader: impl Read,
    secrets: &[Vec<u8>],
) -> Result<String> {
    let Metadata {
        binding,
        attempt,
        producer,
        kind,
        result,
    } = metadata;
    if crate::snapshot::sensitive_bytes(producer.as_bytes())
        || producer.is_empty()
        || producer.len() > 128
        || !producer
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.'))
    {
        return Err("invalid_producer");
    }
    if secrets.iter().any(Vec::is_empty) {
        return Err("empty_redaction_pattern");
    }
    let mut bytes = Vec::new();
    reader
        .take((MAX_PAYLOAD + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "evidence_read_failed")?;
    let truncated = bytes.len() > MAX_PAYLOAD;
    // Discard a truncated tail to prevent partially captured secrets escaping.
    let redacted = truncated
        || crate::snapshot::sensitive_bytes(&bytes)
        || secrets
            .iter()
            .any(|secret| bytes.windows(secret.len()).any(|part| part == secret));
    if redacted {
        bytes = b"[evidence withheld by data policy]\n".to_vec()
    }
    let payload = Digest::try_from(store.put(&bytes, MAX_PAYLOAD)?).expect("SHA-256");
    let manifest = Manifest {
        schema: "brainiac-evidence/v1".into(),
        kind,
        binding,
        attempt,
        producer,
        result,
        payload,
        retained_bytes: bytes.len(),
        redacted,
        truncated,
    };
    store.put(
        &serde_json::to_vec(&manifest).map_err(|_| "invalid_manifest")?,
        65536,
    )
}
pub fn verify(store: &Store, id: &str, expected: &Binding) -> Result<Manifest> {
    let bytes = store.get(id, 65536)?;
    crate::protocol::check_depth(&bytes).map_err(|_| "invalid_evidence")?;
    let m: Manifest = serde_json::from_slice(&bytes).map_err(|_| "invalid_evidence")?;
    if m.schema != "brainiac-evidence/v1" || m.binding != *expected {
        return Err("evidence_binding_mismatch");
    }
    let payload = store.get(m.payload.as_str(), MAX_PAYLOAD)?;
    if payload.len() != m.retained_bytes {
        return Err("evidence_length_mismatch");
    }
    Ok(m)
}

/// Stores both admission and refusal decisions using the same immutable format.
pub fn record_decision(
    store: &Store,
    action: &crate::policy::ResolvedAction,
    decision: &crate::policy::Decision,
    attempt: AttemptId,
) -> Result<String> {
    if decision.action_digest != crate::policy::hash(action) {
        return Err("decision_action_mismatch");
    }
    let metadata = Metadata {
        binding: Binding {
            candidate: action.proposal.snapshot.clone(),
            configuration: action.configuration.clone(),
            tool: action.tool.clone(),
        },
        attempt,
        producer: "policy-evaluator".into(),
        kind: Kind::PolicyDecision,
        result: if decision.allowed {
            CheckResult::Passed
        } else {
            CheckResult::Failed
        },
    };
    record(
        store,
        metadata,
        serde_json::to_vec(decision)
            .map_err(|_| "invalid_decision")?
            .as_slice(),
        &[],
    )
}
