//! Structural project manifest validation. Decoding never resolves paths or runs adapters.
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, io::Read, num::NonZeroU32};

pub const MAX_BYTES: usize = 65536;
pub const DIGEST_SCHEME: &str = "brainiac-blueprint-sha256/v1";

#[derive(Debug)]
pub struct Problem {
    pub code: &'static str,
    pub line: usize,
    pub column: usize,
}
impl Problem {
    fn simple(code: &'static str) -> Self {
        Self {
            code,
            line: 0,
            column: 0,
        }
    }
    fn invalid(e: serde_json::Error) -> Self {
        Self {
            code: "invalid_blueprint",
            line: e.line(),
            column: e.column(),
        }
    }
}

#[derive(Debug, Deserialize, Serialize, JsonSchema, PartialEq, Eq, Ord, PartialOrd)]
#[serde(transparent)]
struct Text(
    #[serde(deserialize_with = "nonempty")]
    #[schemars(length(min = 1))]
    String,
);
fn nonempty<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let value = String::deserialize(d)?;
    if value.is_empty() {
        return Err(serde::de::Error::custom("empty string"));
    }
    Ok(value)
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(transparent)]
struct Names(
    #[serde(deserialize_with = "unique")]
    #[schemars(extend("uniqueItems" = true))]
    Vec<Text>,
);
fn unique<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Text>, D::Error> {
    let values = Vec::<Text>::deserialize(d)?;
    let mut seen = BTreeSet::new();
    if values.iter().any(|v| !seen.insert(v)) {
        return Err(serde::de::Error::custom("duplicate identity"));
    }
    Ok(values)
}

macro_rules! choices {
    ($name:ident { $($v:ident => $s:literal),+ }) => {
        #[derive(Debug,Deserialize,Serialize,JsonSchema)]
        enum $name { $(#[serde(rename=$s)] $v),+ }
    }
}
choices!(Version { V1 => "brainiac/v1" });
choices!(Kind { Project => "ProjectBlueprint" });
choices!(Preserve { Project => "preserve-project" });
choices!(DirtyPolicy { Snapshot => "snapshot-with-exclusions", Clean => "clean-only" });
choices!(Workspace { Isolated => "isolated" });
choices!(Permission { Deny => "deny", Approval => "approval", Allow => "allow" });
choices!(SourceAccess { Restricted => "read-only-unless-separately-granted" });
choices!(Binding { CandidateAndConfig => "candidate-and-configuration-digest" });
choices!(PerfPolicy { Conditional => "only-when-required" });

macro_rules! object {
    ($name:ident { $($f:ident: $t:ty),+ $(,)? }) => {
        #[derive(Debug,Deserialize,Serialize,JsonSchema)]
        #[serde(deny_unknown_fields,rename_all="camelCase")]
        struct $name { $($f:$t),+ }
    }
}
object!(Metadata {
    name: Text,
    revision: NonZeroU32
});
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(
    tag = "language",
    rename_all = "lowercase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum Project {
    Cpp {
        root: Text,
        toolchain_policy: Preserve,
        dirty_tree_policy: DirtyPolicy,
        new_project_default_standard: Text,
    },
    Rust {
        root: Text,
        toolchain_policy: Preserve,
        dirty_tree_policy: DirtyPolicy,
        edition_policy: Preserve,
        msrv_policy: Preserve,
    },
}
object!(Workflow {
    id: Text,
    version: Text,
    definition: Text
});
object!(BuildTest {
    id: Text,
    contract: Text,
    profile: Text
});
object!(Reasoning {
    id: Text,
    contract: Text
});
object!(Adapters {
    build_test: BuildTest,
    reasoning: Reasoning
});
object!(Execution {
    workspace: Workspace,
    concurrent_mutations: NonZeroU32,
    repair_limit: u32,
    wall_time_seconds: NonZeroU32,
    required_isolation: Names
});
object!(Policy {
    requested_effects: Names,
    network: Permission,
    dependency_installation: Permission,
    remote_publication: Permission,
    deployment: Permission,
    source_patch_paths: Names,
    process_writable_paths: Names,
    process_source_access: SourceAccess
});
object!(Verification {
    required: Names,
    evidence_binding: Binding,
    performance: PerfPolicy
});
object!(Artifacts { required: Names });

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Governance {
    pub checks: Option<String>,
    pub skills: Option<String>,
}
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ProjectBlueprint {
    api_version: Version,
    kind: Kind,
    metadata: Metadata,
    project: Project,
    workflow: Workflow,
    adapters: Adapters,
    execution: Execution,
    policy: Policy,
    verification: Verification,
    artifacts: Artifacts,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub governance: Option<Governance>,
}
impl ProjectBlueprint {
    pub fn read(reader: impl Read) -> Result<Self, Problem> {
        let mut bytes = Vec::new();
        reader
            .take((MAX_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|_| Problem::simple("read_failed"))?;
        if bytes.len() > MAX_BYTES {
            return Err(Problem::simple("too_large"));
        }
        crate::protocol::check_depth(&bytes).map_err(|e| {
            Problem::simple(if e == crate::protocol::ErrorCode::TooDeep {
                "too_deep"
            } else {
                "invalid_blueprint"
            })
        })?;
        #[derive(Deserialize)]
        struct Header {
            #[serde(rename = "apiVersion")]
            version: String,
        }
        let header: Header = serde_json::from_slice(&bytes).map_err(Problem::invalid)?;
        if header.version != "brainiac/v1" {
            return Err(Problem::simple("unsupported_version"));
        }
        let bp: Self = serde_json::from_slice(&bytes).map_err(Problem::invalid)?;
        if bp.adapters.build_test.id == bp.adapters.reasoning.id {
            return Err(Problem::simple("duplicate_adapter_id"));
        }
        Ok(bp)
    }
    pub fn canonical_bytes(&self) -> Vec<u8> {
        // Sort recursively, independently of serde_json's map storage features.
        let mut value = serde_json::to_value(self).expect("serializable manifest");
        value.sort_all_objects();
        serde_json::to_vec(&value).expect("serializable JSON")
    }
    pub fn digest(&self) -> String {
        format!("{:x}", Sha256::digest(self.canonical_bytes()))
    }
    pub fn language(&self) -> &'static str {
        match self.project {
            Project::Cpp { .. } => "cpp",
            Project::Rust { .. } => "rust",
        }
    }
    pub fn required_checks(&self) -> Vec<String> {
        self.verification
            .required
            .0
            .iter()
            .map(|v| v.0.clone())
            .collect()
    }
    pub fn planning_limits(&self) -> (u32, u32) {
        (
            self.execution.wall_time_seconds.get(),
            self.execution.repair_limit,
        )
    }
    pub fn name(&self) -> &str {
        &self.metadata.name.0
    }
}
pub fn schema() -> schemars::Schema {
    schemars::schema_for!(ProjectBlueprint)
}

#[cfg(unix)]
#[path = "semantic.rs"]
pub mod semantic;
