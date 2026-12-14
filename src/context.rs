//! Host-scoped context selection. Repository and artifact text is data, never authority.
use crate::{
    artifact_store::{Result, Store},
    candidate, governance, policy,
    protocol::records::*,
    reasoning,
    workspace::Lease,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;

#[derive(Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", deny_unknown_fields, rename_all = "snake_case")]
pub enum Source {
    File {
        path: String,
    },
    Artifact {
        #[schemars(with = "String")]
        id: Digest,
    },
}
impl Source {
    fn key(&self) -> String {
        match self {
            Self::File { path } => format!("file:{path}"),
            Self::Artifact { id } => format!("artifact:{}", id.as_str()),
        }
    }
}
#[derive(Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Item {
    pub source: Source,
    pub reason: String,
    pub required: bool,
    pub max_bytes: usize,
}
#[derive(Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Input {
    pub api_version: String,
    #[schemars(with = "String")]
    pub run: RunId,
    #[schemars(with = "String")]
    pub task: TaskId,
    #[schemars(with = "String")]
    pub candidate: Digest,
    #[schemars(with = "String")]
    pub configuration: Digest,
    pub max_bytes: usize,
    pub max_items: usize,
    pub items: Vec<Item>,
}
impl Input {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        let input: Self = governance::decode(bytes)?;
        input.validate()?;
        Ok(input)
    }
    pub fn digest(&self) -> Result<String> {
        self.validate()?;
        Ok(policy::hash(self))
    }
    fn validate(&self) -> Result<()> {
        if self.api_version != "brainiac-context-selection/v1"
            || self.max_bytes == 0
            || self.max_bytes > 32768
            || self.max_items == 0
            || self.max_items > 16
            || self.items.len() > 64
        {
            return Err("invalid_context_limits");
        }
        let mut seen = BTreeSet::new();
        for item in &self.items {
            if !seen.insert(item.source.key())
                || item.reason.trim().is_empty()
                || item.reason.len() > 512
                || item.reason.contains('\0')
                || item.max_bytes == 0
                || item.max_bytes > 65536
            {
                return Err("invalid_context_item");
            }
            if let Source::File { path } = &item.source
                && (!policy::local_name(path) || path.len() > 512)
            {
                return Err("unsafe_context_path");
            }
        }
        if crate::snapshot::sensitive_bytes(
            &serde_json::to_vec(self).map_err(|_| "invalid_context_input")?,
        ) {
            return Err("sensitive_context_input");
        }
        Ok(())
    }
}
/// Only a trusted host creates this exact selection grant; not deserializable.
pub struct Scope {
    request: String,
    sources: BTreeSet<String>,
    artifacts: BTreeSet<Digest>,
    expires_ms: u64,
}
impl Scope {
    pub fn allow(
        input: &Input,
        sources: Vec<String>,
        artifacts: Vec<Digest>,
        expires_ms: u64,
    ) -> Result<Self> {
        if sources.len() > 64
            || artifacts.len() > 64
            || sources.iter().any(|s| !policy::local_name(s))
            || sources.iter().collect::<BTreeSet<_>>().len() != sources.len()
            || artifacts.iter().collect::<BTreeSet<_>>().len() != artifacts.len()
        {
            return Err("invalid_context_scope");
        }
        Ok(Self {
            request: input.digest()?,
            sources: sources.into_iter().collect(),
            artifacts: artifacts.into_iter().collect(),
            expires_ms,
        })
    }
    fn validate(&self, input: &Input) -> Result<()> {
        if self.request != input.digest()? || self.expires_ms <= crate::journal::now_ms()? {
            return Err("context_scope_mismatch");
        }
        Ok(())
    }
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SelectionEntry {
    source: Source,
    reason: String,
    sha256: Option<String>,
    selected_sha256: Option<String>,
    total_bytes: usize,
    selected_bytes: usize,
    truncated: bool,
    omitted: Option<String>,
}
/// Private fields and no Deserialize prevent model-authored manifests from being attached.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Selection {
    schema: &'static str,
    run: RunId,
    task: TaskId,
    candidate: Digest,
    configuration: Digest,
    input: String,
    scope: String,
    expires_ms: u64,
    entries: Vec<SelectionEntry>,
    chunks: Vec<String>,
}
impl Selection {
    pub fn attach(&self, request: &mut reasoning::Request) -> Result<()> {
        if self.expires_ms <= crate::journal::now_ms()? {
            return Err("context_scope_expired");
        }
        if request.run != self.run
            || request.task != self.task
            || request.candidate != self.candidate
            || request.configuration != self.configuration
        {
            return Err("context_request_binding_mismatch");
        }
        // Validate a complete replacement first; failure cannot partially mutate a request.
        let mut next = reasoning::Request::read(
            serde_json::to_vec(request)
                .map_err(|_| "invalid_context_request")?
                .as_slice(),
        )?;
        next.context.extend(self.chunks.clone());
        next.digest()?;
        *request = next;
        Ok(())
    }
    pub fn report(&self) -> Result<Value> {
        serde_json::to_value(self).map_err(|_| "invalid_context_manifest")
    }
    pub fn save(&self, store: &Store) -> Result<String> {
        governance::save(store, self)
    }
}
fn forbidden_path(path: &str) -> bool {
    path.split('/').any(|p| {
        let p = p.to_ascii_lowercase();
        p == ".env"
            || p.starts_with(".env.")
            || matches!(
                p.as_str(),
                ".ssh" | ".aws" | ".codex" | ".agents" | "credentials" | "credentials.json"
            )
            || p.ends_with(".pem")
            || p.ends_with(".key")
    })
}
pub fn select(store: &Store, lease: &Lease, input: &Input, scope: &Scope) -> Result<Selection> {
    input.validate()?;
    scope.validate(input)?;
    let tree = candidate::read(lease)?;
    if input.run.as_str() != format!("run:{}", lease.record.run)
        || input.candidate.as_str() != tree.digest()
        || input.configuration.as_str() != lease.record.configuration
    {
        return Err("context_candidate_mismatch");
    }
    let mut result = Selection {
        schema: "brainiac-context-manifest/v1",
        run: input.run.clone(),
        task: input.task.clone(),
        candidate: input.candidate.clone(),
        configuration: input.configuration.clone(),
        input: input.digest()?,
        expires_ms: scope.expires_ms,
        scope: policy::hash(
            &json!({"selection":scope.request,"sources":scope.sources,"artifacts":scope.artifacts,"expiresMs":scope.expires_ms}),
        ),
        entries: vec![],
        chunks: vec![],
    };
    let mut used = 0usize;
    for item in &input.items {
        let loaded: Result<Vec<u8>> = match &item.source {
            Source::File { path } => {
                if !scope.sources.contains(path) {
                    Err("context_source_not_permitted")
                } else if forbidden_path(path) {
                    Err("sensitive_context_path")
                } else {
                    tree.bytes
                        .get(path)
                        .cloned()
                        .ok_or("context_source_missing")
                }
            }
            Source::Artifact { id } => {
                if !scope.artifacts.contains(id) {
                    Err("context_artifact_not_permitted")
                } else {
                    store.get(id.as_str(), 65536)
                }
            }
        };
        // Lack of authorization is an input error, never silently legitimized as an omission.
        if matches!(
            loaded,
            Err("context_source_not_permitted" | "context_artifact_not_permitted")
        ) {
            return Err(loaded.err().unwrap());
        }
        let mut entry = SelectionEntry {
            source: item.source.clone(),
            reason: item.reason.clone(),
            sha256: None,
            selected_sha256: None,
            total_bytes: 0,
            selected_bytes: 0,
            truncated: false,
            omitted: None,
        };
        let bytes = match loaded {
            Ok(b) => b,
            Err(e) if !item.required => {
                entry.omitted = Some(e.into());
                result.entries.push(entry);
                continue;
            }
            Err(e) => return Err(e),
        };
        entry.total_bytes = bytes.len();
        entry.sha256 = Some(crate::blueprint::semantic::sha(&bytes));
        let valid = if crate::snapshot::sensitive_bytes(&bytes) {
            Err("sensitive_context_content")
        } else if bytes.contains(&0) {
            Err("binary_context_unsupported")
        } else {
            std::str::from_utf8(&bytes).map_err(|_| "binary_context_unsupported")
        };
        let text = match valid {
            Ok(s) => s,
            Err(e) if !item.required => {
                entry.sha256 = None;
                entry.omitted = Some(e.into());
                result.entries.push(entry);
                continue;
            }
            Err(e) => return Err(e),
        };
        let mut end = text.len().min(item.max_bytes);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        if item.required && end < text.len() {
            return Err("required_context_truncated");
        }
        let mut offset = 0;
        let mut first = true;
        let mut budget_omission = false;
        while first || offset < end {
            first = false;
            let mut len = (end - offset).min(2048);
            while !text.is_char_boundary(offset + len) {
                len -= 1;
            }
            let chunk = loop {
                let c=json!({"trust":"untrusted_data","source":item.source,"sha256":entry.sha256,"reason":item.reason,"offsetBytes":offset,"text":&text[offset..offset+len]}).to_string();
                if c.len() <= 4096 {
                    break c;
                }
                len /= 2;
                while !text.is_char_boundary(offset + len) {
                    len -= 1;
                }
                if len == 0 {
                    return Err("context_metadata_limit");
                }
            };
            if used + chunk.len() > input.max_bytes || result.chunks.len() >= input.max_items {
                if item.required {
                    return Err("required_context_budget_exceeded");
                }
                budget_omission = true;
                break;
            }
            used += chunk.len();
            result.chunks.push(chunk);
            offset += len;
        }
        entry.selected_bytes = offset;
        entry.selected_sha256 = Some(crate::blueprint::semantic::sha(&bytes[..offset]));
        entry.truncated = offset < bytes.len() || budget_omission;
        if entry.truncated {
            entry.omitted = Some(
                if budget_omission {
                    "context_budget"
                } else {
                    "item_byte_limit"
                }
                .into(),
            );
        }
        result.entries.push(entry);
    }
    scope.validate(input)?;
    if candidate::read(lease)?.digest() != input.candidate.as_str() {
        return Err("context_candidate_mismatch");
    }
    Ok(result)
}
