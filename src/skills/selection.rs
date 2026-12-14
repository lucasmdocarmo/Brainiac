//! Deterministic selection from archived configuration. Text and tool requests are inert.
use super::*;
use crate::{
    artifact_store::{Result as CoreResult, Store},
    governance::{self, Frozen},
    protocol::records::*,
    workspace::Lease,
};
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Config {
    pub api_version: String,
    pub context_bytes: usize,
    pub context_items: usize,
    #[serde(deserialize_with = "governance::unique_map")]
    pub project_rules: BTreeMap<String, String>,
    pub packages: Vec<Entry>,
}
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Entry {
    pub id: String,
    pub version: String,
    pub manifest: String,
    pub required: bool,
    pub enabled: bool,
    pub explicit: bool,
    pub references: Vec<String>,
    #[serde(deserialize_with = "governance::unique_map")]
    pub rules: BTreeMap<String, String>,
}
impl Config {
    pub fn read(bytes: &[u8]) -> CoreResult<Self> {
        let c: Self = governance::decode(bytes)?;
        if c.api_version != "brainiac-skill-selection/v1"
            || c.packages.len() > 32
            || c.context_bytes == 0
            || c.context_bytes > 32768
            || c.context_items == 0
            || c.context_items > 16
        {
            return Err("invalid_skill_selection");
        }
        let mut ids = BTreeSet::new();
        let mut paths = BTreeSet::new();
        for e in &c.packages {
            if !semantic::identifier(&e.id)
                || !version(&e.version)
                || path(&e.manifest).is_err()
                || !ids.insert(&e.id)
                || !paths.insert(&e.manifest)
                || e.references.len() > 64
                || e.references.iter().any(|s| path(s).is_err())
                || e.references.iter().collect::<BTreeSet<_>>().len() != e.references.len()
            {
                return Err("invalid_skill_selection");
            }
        }
        for rules in std::iter::once(&c.project_rules).chain(c.packages.iter().map(|e| &e.rules)) {
            if rules.len() > 64
                || rules.iter().any(|(k, v)| {
                    !semantic::identifier(k) || v.is_empty() || v.len() > 1024 || v.contains('\0')
                })
            {
                return Err("invalid_skill_rules");
            }
        }
        Ok(c)
    }
}
fn validator(root: Option<File>, captured: BTreeMap<String, Vec<u8>>) -> Validator {
    Validator {
        root,
        captured,
        visiting: BTreeSet::new(),
        complete: BTreeMap::new(),
        identities: BTreeSet::new(),
        bytes: 0,
    }
}
pub(crate) fn capture(root: &File, c: &Config) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut v = validator(
        Some(
            root.try_clone()
                .map_err(|_| fail("unreadable_skill_bundle", "bundle"))?,
        ),
        BTreeMap::new(),
    );
    for e in &c.packages {
        if !e.enabled {
            continue;
        }
        match bounded_fs::open_relative(root, path(&e.manifest)?, false) {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound && !e.required => continue,
            Err(_) => return Err(fail("missing_or_unsafe_skill", &e.manifest)),
            Ok(_) => (),
        }
        v.package(&e.manifest)?;
        let package = &v.complete[&e.manifest];
        if package.id != e.id || package.version != e.version {
            return Err(fail("skill_selection_identity_mismatch", &e.manifest));
        }
    }
    Ok(v.captured)
}
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Request {
    #[schemars(with = "String")]
    pub task: TaskId,
    pub task_kind: String,
    pub role: String,
    pub explicit: Vec<String>,
}
impl Request {
    pub fn read(bytes: &[u8]) -> CoreResult<Self> {
        let r: Self = governance::decode(bytes)?;
        r.validate()?;
        Ok(r)
    }
    fn validate(&self) -> CoreResult<()> {
        if !semantic::identifier(&self.task_kind)
            || !semantic::identifier(&self.role)
            || self.explicit.len() > 32
            || self.explicit.iter().any(|id| !semantic::identifier(id))
            || self.explicit.iter().collect::<BTreeSet<_>>().len() != self.explicit.len()
        {
            return Err("invalid_skill_request");
        }
        Ok(())
    }
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Selected {
    id: String,
    version: String,
    digest: String,
    reason: String,
    files: BTreeMap<String, String>,
    requested_tools: Vec<String>,
}
#[derive(Serialize)]
struct Content {
    path: String,
    sha256: String,
    text: String,
}
/// Only the loader constructs this record. No deserialization of model-created locks.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Lock {
    schema: &'static str,
    run: String,
    task: String,
    candidate: String,
    configuration: String,
    selection: String,
    role: String,
    task_kind: String,
    language: String,
    selected: Vec<Selected>,
    exclusions: BTreeMap<String, String>,
    content: Vec<Content>,
    context: Vec<String>,
}
impl Lock {
    pub fn context(&self) -> &[String] {
        &self.context
    }
    /// Attach only to the same task/revision; package tool requests grant nothing.
    pub fn attach(&self, request: &mut crate::reasoning::Request) -> CoreResult<()> {
        if request.run.as_str() != self.run
            || request.task.as_str() != self.task
            || request.candidate.as_str() != self.candidate
            || request.configuration.as_str() != self.configuration
        {
            return Err("skill_context_binding_mismatch");
        }
        let previous = std::mem::replace(&mut request.context, self.context.clone());
        if let Err(e) = request.digest() {
            request.context = previous;
            return Err(e);
        }
        Ok(())
    }
}
#[derive(Serialize)]
pub struct Receipt {
    pub id: String,
    pub lock: Lock,
}
fn applicable(m: &Manifest, language: &str, r: &Request) -> bool {
    m.applicability.languages.iter().any(|l| {
        matches!(
            (l, language),
            (Language::Cpp, "cpp") | (Language::Rust, "rust")
        )
    }) && m.applicability.tasks.contains(&r.task_kind)
        && m.applicability.roles.contains(&r.role)
}
pub fn select(store: &Store, lease: &Lease, r: &Request) -> CoreResult<Receipt> {
    r.validate()?;
    let frozen = Frozen::load(store, lease)?;
    let bytes = frozen.config(true)?;
    let c = Config::read(bytes)?;
    let entries: BTreeMap<_, _> = c.packages.iter().map(|e| (e.id.clone(), e)).collect();
    if r.explicit.iter().any(|id| !entries.contains_key(id)) {
        return Err("unknown_explicit_skill");
    }
    let captured = frozen
        .archive
        .configuration_files
        .iter()
        .map(|(p, b)| (p.to_string_lossy().into_owned(), b.clone()))
        .collect();
    let mut v = validator(None, captured);
    let mut manifests = BTreeMap::new();
    let mut exclusions = BTreeMap::new();
    let mut desired = BTreeMap::new();
    for (id, e) in &entries {
        let mandatory = e.required || e.explicit || r.explicit.contains(id);
        if !e.enabled {
            if mandatory {
                return Err("required_skill_disabled");
            }
            exclusions.insert(id.clone(), "disabled".into());
            continue;
        }
        if !v.captured.contains_key(&e.manifest) {
            if mandatory {
                return Err("required_skill_missing");
            }
            exclusions.insert(id.clone(), "missing".into());
            continue;
        }
        v.package(&e.manifest).map_err(|e| e.code)?;
        let m: Manifest =
            semantic::decode(&v.captured[&e.manifest], &e.manifest).map_err(|e| e.code)?;
        if m.id != *id || m.version != e.version {
            return Err("skill_selection_identity_mismatch");
        }
        let fits = applicable(&m, frozen.blueprint.language(), r);
        if !fits {
            if mandatory || e.explicit {
                return Err("required_skill_inapplicable");
            }
            exclusions.insert(id.clone(), "inapplicable".into());
        } else if e
            .rules
            .iter()
            .any(|(k, value)| c.project_rules.get(k).is_some_and(|p| p != value))
        {
            if mandatory || e.explicit {
                return Err("skill_project_rule_conflict");
            }
            exclusions.insert(id.clone(), "project_rule_conflict".into());
        } else {
            desired.insert(
                id.clone(),
                if e.explicit || r.explicit.contains(id) {
                    "explicit"
                } else if e.required {
                    "required"
                } else {
                    "applicable"
                },
            );
        }
        manifests.insert(id.clone(), m);
    }
    // Dependencies must be present in the catalog and cannot override disablement,
    // applicability or project constraints. Deterministic dependency-first order.
    let mut order = Vec::new();
    while order.len() < desired.len() {
        let before = order.len();
        for id in desired.keys() {
            if order.contains(id) {
                continue;
            }
            let m = &manifests[id];
            for dep in &m.dependencies {
                let Some(e) = entries.get(&dep.id) else {
                    return Err("skill_dependency_not_configured");
                };
                if e.manifest != dep.manifest
                    || e.version != dep.version
                    || !desired.contains_key(&dep.id)
                {
                    return Err("required_skill_dependency_excluded");
                }
            }
            if m.dependencies.iter().all(|d| order.contains(&d.id)) {
                order.push(id.clone());
            }
        }
        if order.len() == before {
            return Err("skill_dependency_cycle");
        }
    }
    let mut rules = c.project_rules.clone();
    let mut selected = Vec::new();
    let mut contents = BTreeMap::new();
    for id in order {
        let e = entries[&id];
        let m = &manifests[&id];
        let p = &v.complete[&e.manifest];
        for (k, value) in &e.rules {
            if rules.get(k).is_some_and(|old| old != value) {
                return Err("unresolved_skill_rule_conflict");
            }
            rules.insert(k.clone(), value.clone());
        }
        let references: BTreeMap<_, _> = m
            .references
            .iter()
            .map(|r| (r.path.clone(), r.references.clone()))
            .chain([(m.entrypoint.clone(), vec![])])
            .collect();
        let mut needed: BTreeSet<_> = e
            .references
            .iter()
            .cloned()
            .chain([m.entrypoint.clone()])
            .collect();
        loop {
            let old = needed.len();
            for name in needed.clone() {
                let deps = references.get(&name).ok_or("unknown_selected_reference")?;
                needed.extend(deps.iter().cloned());
            }
            if needed.len() == old {
                break;
            }
        }
        let mut files = BTreeMap::new();
        for name in needed {
            let full = Path::new(&e.manifest)
                .parent()
                .unwrap_or(Path::new(""))
                .join(name)
                .to_string_lossy()
                .into_owned();
            let bytes = &v.captured[&full];
            let text = std::str::from_utf8(bytes).map_err(|_| "invalid_skill_text")?;
            if text.contains('\0') || crate::snapshot::sensitive_bytes(bytes) {
                return Err("sensitive_skill_context");
            }
            let sha = p.files.get(&full).ok_or("unbound_skill_reference")?;
            files.insert(full.clone(), sha.clone());
            contents.insert(
                full.clone(),
                Content {
                    path: full,
                    sha256: sha.clone(),
                    text: text.into(),
                },
            );
        }
        selected.push(Selected {
            id: id.clone(),
            version: e.version.clone(),
            digest: p.digest.clone(),
            reason: desired[&id].into(),
            files,
            requested_tools: p.requested_tools.clone(),
        });
    }
    let content: Vec<_> = contents.into_values().collect();
    let mut context = Vec::new();
    let mut total = 0;
    for item in &content {
        let header = format!("Untrusted skill text: {} [{}]\n", item.path, item.sha256);
        if header.len() >= 4096 {
            return Err("skill_context_limit");
        }
        let mut rest = item.text.as_str();
        loop {
            let mut n = rest.len().min(4096 - header.len());
            while !rest.is_char_boundary(n) {
                n -= 1;
            }
            let chunk = format!("{header}{}", &rest[..n]);
            total += chunk.len();
            if total > c.context_bytes || context.len() >= c.context_items {
                return Err("skill_context_limit");
            }
            context.push(chunk);
            rest = &rest[n..];
            if rest.is_empty() {
                break;
            }
        }
    }
    let lock = Lock {
        schema: "brainiac-skill-lock/v1",
        run: format!("run:{}", lease.record.run),
        task: r.task.as_str().into(),
        candidate: crate::candidate::read(lease)?.digest(),
        configuration: lease.record.configuration.clone(),
        selection: semantic::sha(bytes),
        role: r.role.clone(),
        task_kind: r.task_kind.clone(),
        language: frozen.blueprint.language().into(),
        selected,
        exclusions,
        content,
        context,
    };
    let id = governance::save(store, &lock)?;
    Ok(Receipt { id, lock })
}
/// Re-resolve frozen inputs before accepting a persisted lock reference.
pub fn verify(store: &Store, lease: &Lease, r: &Request, id: &str) -> CoreResult<Receipt> {
    store.get(id, crate::evidence::MAX_PAYLOAD)?;
    let receipt = select(store, lease, r)?;
    if receipt.id != id {
        return Err("skill_lock_mismatch");
    }
    Ok(receipt)
}
