//! Review proposals contain observations, never identities or authorization.
use crate::protocol::records::Digest;
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Finding {
    pub id: String,
    pub path: String,
    pub line: u32,
    pub description: String,
    pub recommendation: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Draft {
    pub summary: String,
    pub findings: Vec<Finding>,
    pub uncertainty: Vec<String>,
}
impl Draft {
    pub fn validate(&self) -> Result<(), &'static str> {
        fn text(s: &str) -> bool {
            !s.trim().is_empty()
                && s.len() <= 2048
                && !s.contains('\0')
                && !crate::snapshot::sensitive_bytes(s.as_bytes())
        }
        if !text(&self.summary)
            || self.findings.len() > 32
            || self.uncertainty.len() > 16
            || self.uncertainty.iter().any(|s| !text(s))
        {
            return Err("invalid_review_draft");
        }
        let mut ids = std::collections::BTreeSet::new();
        for f in &self.findings {
            if !text(&f.id)
                || f.id.len() > 64
                || !ids.insert(&f.id)
                || !crate::policy::local_name(&f.path)
                || f.line == 0
                || !text(&f.description)
                || !text(&f.recommendation)
            {
                return Err("invalid_review_finding");
            }
        }
        Ok(())
    }
}
/// Host attestation, deliberately not deserializable. A model cannot mint this.
/// The trusted caller authenticates the issuer and isolation of these sessions.
#[derive(Serialize)]
pub struct Authority {
    pub(crate) issuer: String,
    pub(crate) reviewer_session: String,
    pub(crate) implementer_session: String,
    pub(crate) request: Digest,
    pub(crate) expires_ms: u64,
    pub(crate) disposition: Option<Digest>,
}
impl Authority {
    /// Trusted host authorization for exactly these dispositions, separate from review.
    pub fn authorize_dispositions(mut self, digest: Digest) -> Self {
        self.disposition = Some(digest);
        self
    }
    pub fn attest(
        issuer: String,
        reviewer_session: String,
        implementer_session: String,
        request: Digest,
        expires_ms: u64,
    ) -> Result<Self, &'static str> {
        if [&issuer, &reviewer_session, &implementer_session]
            .iter()
            .any(|s| {
                s.trim().is_empty()
                    || s.len() > 128
                    || s.contains('\0')
                    || crate::snapshot::sensitive_bytes(s.as_bytes())
            })
            || reviewer_session == implementer_session
        {
            return Err("review_independence_required");
        }
        Ok(Self {
            issuer,
            reviewer_session,
            implementer_session,
            request,
            expires_ms,
            disposition: None,
        })
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Disposition {
    pub finding: String,
    /// Only a host-attested reviewer may dismiss a false positive. Fixes need re-review.
    pub rationale: String,
}

pub fn disposition_digest(receipt: &str, dispositions: &[Disposition]) -> Digest {
    crate::policy::hash(&("brainiac-review-disposition/v1", receipt, dispositions))
        .try_into()
        .expect("SHA-256")
}
