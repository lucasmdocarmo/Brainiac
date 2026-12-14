//! Native skill contract validation. Content remains inert and tool requests
//! cannot change host authority. Frozen selection is implemented by selection.
pub mod selection;
use crate::{
    blueprint::semantic::{self, Diagnostic},
    bounded_fs, policy,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    os::unix::fs::MetadataExt,
    path::Path,
};
type Result<T> = std::result::Result<T, Diagnostic>;
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Manifest {
    api_version: String,
    id: String,
    version: String,
    entrypoint: String,
    references: Vec<Reference>,
    dependencies: Vec<Dependency>,
    applicability: Applicability,
    requested_tools: Vec<Tool>,
    expected_outputs: Vec<Output>,
    provenance: Provenance,
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Reference {
    path: String,
    references: Vec<String>,
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Dependency {
    manifest: String,
    id: String,
    version: String,
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "lowercase")]
enum Language {
    Cpp,
    Rust,
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Applicability {
    languages: Vec<Language>,
    tasks: Vec<String>,
    roles: Vec<String>,
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Tool {
    id: String,
    contract: String,
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Output {
    kind: String,
    contract: String,
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Provenance {
    author: String,
    source: String,
    reuse: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Package {
    pub id: String,
    pub version: String,
    pub digest: String,
    pub files: BTreeMap<String, String>,
    pub requested_tools: Vec<String>,
}
#[derive(Serialize)]
pub struct Report {
    pub schema: &'static str,
    pub packages: Vec<Package>,
    pub digest: String,
}
fn fail(code: &'static str, at: &str) -> Diagnostic {
    Diagnostic::at(code, at)
}
fn version(v: &str) -> bool {
    let parts: Vec<_> = v.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|s| {
            !s.is_empty()
                && (s.len() == 1 || !s.starts_with('0'))
                && s.parse::<u32>().is_ok()
                && s.bytes().all(|c| c.is_ascii_digit())
        })
}
fn names(values: &[String]) -> bool {
    !values.is_empty()
        && values.len() <= 64
        && values.iter().all(|v| semantic::identifier(v))
        && values.iter().collect::<BTreeSet<_>>().len() == values.len()
}
fn path(value: &str) -> Result<&Path> {
    if !policy::local_name(value) || value.split('/').count() > 16 {
        return Err(fail("unsafe_skill_path", value));
    }
    Ok(Path::new(value))
}
fn read(root: &File, name: &str) -> Result<Vec<u8>> {
    let f = bounded_fs::open_relative(root, path(name)?, false)
        .map_err(|_| fail("unreadable_skill_reference", name))?;
    if !f.metadata().is_ok_and(|m| m.nlink() == 1) {
        return Err(fail("hardlinked_skill_reference", name));
    }
    bounded_fs::bytes(&f, 65536).map_err(|_| fail("skill_file_limit", name))
}
pub fn schema() -> schemars::Schema {
    schemars::schema_for!(Manifest)
}
struct Validator {
    root: Option<File>,
    captured: BTreeMap<String, Vec<u8>>,
    visiting: BTreeSet<String>,
    complete: BTreeMap<String, Package>,
    identities: BTreeSet<String>,
    bytes: usize,
}
impl Validator {
    fn read(&mut self, name: &str) -> Result<Vec<u8>> {
        path(name)?;
        if let Some(bytes) = self.captured.get(name) {
            return Ok(bytes.clone());
        }
        let bytes = read(
            self.root
                .as_ref()
                .ok_or_else(|| fail("missing_frozen_skill_file", name))?,
            name,
        )?;
        self.captured.insert(name.into(), bytes.clone());
        Ok(bytes)
    }
    fn package(&mut self, manifest: &str) -> Result<()> {
        if self.complete.contains_key(manifest) {
            return Ok(());
        }
        if self.visiting.len() >= 32 || self.complete.len() + self.visiting.len() >= 32 {
            return Err(fail("skill_package_limit", manifest));
        }
        if !self.visiting.insert(manifest.into()) {
            return Err(fail("skill_dependency_cycle", manifest));
        }
        let bytes = self.read(manifest)?;
        self.bytes += bytes.len();
        if self.bytes > 1024 * 1024 {
            return Err(fail("skill_bundle_limit", manifest));
        }
        let m: Manifest = semantic::decode(&bytes, manifest)?;
        if m.api_version != "brainiac-skill/v1"
            || !semantic::identifier(&m.id)
            || !version(&m.version)
        {
            return Err(fail("unsupported_skill_identity", manifest));
        }
        if !self.identities.insert(m.id.clone()) {
            return Err(fail("duplicate_skill_identity", manifest));
        }
        if m.references.len() > 64
            || m.dependencies.len() > 32
            || m.requested_tools.len() > 32
            || m.expected_outputs.is_empty()
            || m.expected_outputs.len() > 32
        {
            return Err(fail("skill_contract_limit", manifest));
        }
        if m.applicability.languages.is_empty()
            || m.applicability.languages.len() > 2
            || !names(&m.applicability.tasks)
            || !names(&m.applicability.roles)
        {
            return Err(fail("invalid_skill_applicability", manifest));
        }
        let langs: Vec<_> = m
            .applicability
            .languages
            .iter()
            .map(|v| match v {
                Language::Cpp => "cpp",
                Language::Rust => "rust",
            })
            .collect();
        if langs.iter().collect::<BTreeSet<_>>().len() != langs.len() {
            return Err(fail("invalid_skill_applicability", manifest));
        }
        if m.provenance.author.is_empty()
            || m.provenance.source.is_empty()
            || m.provenance.reuse != "original"
        {
            return Err(fail("unsupported_skill_provenance", manifest));
        }
        let mut tools = BTreeSet::new();
        for tool in &m.requested_tools {
            if tool.contract != "1"
                || !matches!(tool.id.as_str(), "inspect" | "patch" | "check")
                || !tools.insert(tool.id.clone())
            {
                return Err(fail("unsupported_skill_tool", manifest));
            }
        }
        let mut outputs = BTreeSet::new();
        for output in &m.expected_outputs {
            if output.contract != "1"
                || !matches!(
                    output.kind.as_str(),
                    "requirements"
                        | "plan"
                        | "design"
                        | "patch"
                        | "check-results"
                        | "review"
                        | "delivery-manifest"
                )
                || !outputs.insert(&output.kind)
            {
                return Err(fail("unsupported_skill_output", manifest));
            }
        }
        let base = Path::new(manifest).parent().unwrap_or(Path::new(""));
        let mut references = BTreeMap::from([(m.entrypoint.clone(), Vec::new())]);
        for reference in &m.references {
            if references
                .insert(reference.path.clone(), reference.references.clone())
                .is_some()
            {
                return Err(fail("duplicate_skill_reference", manifest));
            }
        }
        if references
            .keys()
            .map(|p| p.to_lowercase())
            .collect::<BTreeSet<_>>()
            .len()
            != references.len()
        {
            return Err(fail("duplicate_skill_reference", manifest));
        }
        let mut visited = BTreeSet::new();
        while visited.len() < references.len() {
            let before = visited.len();
            for (name, deps) in &references {
                if deps.iter().any(|d| !references.contains_key(d)) {
                    return Err(fail("missing_skill_reference", name));
                }
                if deps.iter().collect::<BTreeSet<_>>().len() != deps.len() {
                    return Err(fail("duplicate_skill_reference", name));
                }
                if !visited.contains(name) && deps.iter().all(|d| visited.contains(d)) {
                    visited.insert(name.clone());
                }
            }
            if visited.len() == before {
                return Err(fail("skill_reference_cycle", manifest));
            }
        }
        let mut files = BTreeMap::new();
        files.insert(manifest.to_owned(), semantic::sha(&bytes));
        for name in references.keys() {
            path(name)?;
            if !name.ends_with(".md") {
                return Err(fail("unsupported_skill_content", name));
            }
            let full = base.join(name);
            let full = full
                .to_str()
                .ok_or_else(|| fail("unsafe_skill_path", name))?;
            let bytes = self.read(full)?;
            if std::str::from_utf8(&bytes).is_err() {
                return Err(fail("invalid_skill_text", name));
            }
            self.bytes += bytes.len();
            if self.bytes > 1024 * 1024 {
                return Err(fail("skill_bundle_limit", manifest));
            }
            files.insert(full.into(), semantic::sha(&bytes));
        }
        let mut dependency_digests = BTreeMap::new();
        for dep in &m.dependencies {
            // Dependency manifests are bundle-root-relative. All content remains
            // package-relative, so references never need parent traversal.
            path(&dep.manifest)?;
            self.package(&dep.manifest)?;
            let resolved = &self.complete[&dep.manifest];
            if resolved.id != dep.id
                || resolved.version != dep.version
                || dependency_digests
                    .insert(dep.manifest.clone(), resolved.digest.clone())
                    .is_some()
            {
                return Err(fail("skill_dependency_mismatch", manifest));
            }
        }
        let digest = policy::hash(&(&files, dependency_digests));
        self.visiting.remove(manifest);
        self.complete.insert(
            manifest.into(),
            Package {
                id: m.id,
                version: m.version,
                digest,
                files,
                requested_tools: tools.into_iter().collect(),
            },
        );
        Ok(())
    }
}
pub fn validate(root: &Path, manifest: &str) -> Result<Report> {
    path(manifest)?;
    let mut validator = Validator {
        root: Some(
            bounded_fs::directory(root).map_err(|_| fail("unreadable_skill_bundle", "bundle"))?,
        ),
        captured: BTreeMap::new(),
        visiting: BTreeSet::new(),
        complete: BTreeMap::new(),
        identities: BTreeSet::new(),
        bytes: 0,
    };
    validator.package(manifest)?;
    let packages: Vec<_> = validator.complete.into_values().collect();
    let digest = policy::hash(&packages);
    Ok(Report {
        schema: "brainiac-skill-check/v1",
        packages,
        digest,
    })
}
