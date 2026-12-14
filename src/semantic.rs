//! Validates declarations against the built-in feature contracts. No dispatch.
use super::{DirtyPolicy, MAX_BYTES, Project, ProjectBlueprint};
use crate::bounded_fs;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    num::NonZeroU32,
    path::{Path, PathBuf},
};

#[derive(Debug, Serialize)]
pub struct Diagnostic {
    pub code: &'static str,
    pub location: String,
}
impl Diagnostic {
    pub(crate) fn at(code: &'static str, location: impl Into<String>) -> Self {
        Self {
            code,
            location: location.into(),
        }
    }
}
type Result<T> = std::result::Result<T, Diagnostic>;
pub(crate) fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
// Called only after strict typed decoding (including duplicate-field rejection).
fn canonical_sha(bytes: &[u8]) -> String {
    let mut value: serde_json::Value = serde_json::from_slice(bytes).expect("validated JSON");
    value.sort_all_objects();
    sha(&serde_json::to_vec(&value).expect("JSON value"))
}
fn check(ok: bool, code: &'static str, at: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(Diagnostic::at(code, at))
    }
}
pub(crate) fn decode<T: DeserializeOwned>(bytes: &[u8], at: &str) -> Result<T> {
    check(
        bytes.len() <= MAX_BYTES && crate::protocol::check_depth(bytes).is_ok(),
        "document_limit_or_syntax",
        at,
    )?;
    serde_json::from_slice(bytes).map_err(|e| {
        Diagnostic::at(
            "invalid_document",
            format!("{at}:{}:{}", e.line(), e.column()),
        )
    })
}
pub(crate) fn identifier(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.'))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Workflow {
    api_version: String,
    kind: String,
    metadata: Identity,
    steps: Vec<Step>,
    repair: Option<Repair>,
    completion: Completion,
}
#[derive(Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Identity {
    id: String,
    version: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Step {
    id: String,
    action: String,
    action_contract: String,
    depends_on: Vec<String>,
    #[serde(default)]
    inputs: Vec<Output>,
    effects: Option<Vec<String>>,
    when: Option<Guard>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Output {
    step: String,
    output: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, tag = "predicate", rename_all = "kebab-case")]
enum Guard {
    Present { value: Output },
    Passed { value: Output },
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Repair {
    from: String,
    to: String,
    max_attempts: NonZeroU32,
    preserve_attempt_evidence: bool,
    invalidate_downstream: Vec<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Completion {
    predicate: String,
    model_assertion_sufficient: bool,
}

struct Contract {
    inputs: &'static [&'static str],
    outputs: &'static [&'static str],
    effects: &'static [&'static str],
    gates: &'static [&'static str],
}
fn contract(action: &str) -> Option<Contract> {
    let (inputs, outputs, effects, gates): (&[_], &[_], &[_], &[_]) = match action {
        "repository.inspect" => (
            &[][..],
            &["inventory"][..],
            &["repository.read"][..],
            &[][..],
        ),
        "engineering.specify" => (
            &["inventory"],
            &["requirements", "plan"],
            &["artifact.write"],
            &[],
        ),
        "engineering.design" => (&["requirements"], &["design"], &["artifact.write"], &[]),
        "engineering.implement" => (&["design"], &["patch"], &["workspace.patch"], &[]),
        "engineering.verify" => (
            &["patch"],
            &["check-results"],
            &["process.build", "process.test", "artifact.write"],
            &["build", "behavior-tests"],
        ),
        "engineering.review" => (
            &["check-results"],
            &["review"],
            &["artifact.write"],
            &["review"],
        ),
        "engineering.deliver" => (
            &["review", "requirements", "plan", "patch", "check-results"],
            &["delivery-manifest"],
            &["artifact.write"],
            &["requirement-coverage"],
        ),
        _ => return None,
    };
    Some(Contract {
        inputs,
        outputs,
        effects,
        gates,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Plan {
    api_version: String,
    #[serde(rename = "revision")]
    _revision: NonZeroU32,
    workflow_sha256: String,
    requirements: Vec<String>,
    tasks: Vec<Task>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Task {
    step: String,
    requirements: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub schema: &'static str,
    pub blueprint_sha256: String,
    pub workflow_sha256: String,
    pub plan_sha256: Option<String>,
    pub order: Vec<String>,
}
pub(crate) struct Bundle {
    pub report: Report,
    pub files: BTreeMap<PathBuf, Vec<u8>>,
    pub clean_only: bool,
}
pub(crate) fn read_config(root: &File, path: &Path) -> Result<Vec<u8>> {
    check(
        path.to_str().is_some() && !path.iter().any(|p| p.eq_ignore_ascii_case(".git")),
        "unsafe_configuration_path",
        "bundle",
    )?;
    let file = bounded_fs::open_relative(root, path, false)
        .map_err(|_| Diagnostic::at("unreadable_reference", path.display().to_string()))?;
    use std::os::unix::fs::MetadataExt;
    check(
        file.metadata().is_ok_and(|m| m.nlink() == 1),
        "hardlinked_configuration",
        "bundle",
    )?;
    bounded_fs::bytes(&file, MAX_BYTES)
        .map_err(|_| Diagnostic::at("configuration_read_limit", path.display().to_string()))
}
pub(crate) fn resolve(base: &Path, path: &Path) -> Result<PathBuf> {
    check(
        path.to_str().is_some(),
        "unsupported_path_encoding",
        "bundle",
    )?;
    bounded_fs::relative(base, path)
        .ok_or_else(|| Diagnostic::at("outside_bundle", path.display().to_string()))
}
pub fn validate(root: &Path, blueprint: &Path, plan: Option<&Path>) -> Result<Report> {
    let root =
        bounded_fs::directory(root).map_err(|_| Diagnostic::at("unreadable_bundle", "bundle"))?;
    Ok(load(&root, blueprint, plan)?.report)
}
pub(crate) fn load(root: &File, blueprint: &Path, plan: Option<&Path>) -> Result<Bundle> {
    let path = resolve(Path::new(""), blueprint)?;
    let bytes = read_config(root, &path)?;
    let bp = ProjectBlueprint::read(bytes.as_slice())
        .map_err(|e| Diagnostic::at(e.code, path.display().to_string()))?;
    let workflow_path = resolve(path.parent().unwrap(), Path::new(&bp.workflow.definition.0))?;
    let workflow = read_config(root, &workflow_path)?;
    let wf: Workflow = decode(&workflow, "workflow")?;
    let order = graph(&bp, &wf)?;
    let workflow_sha256 = canonical_sha(&workflow);
    let mut files = BTreeMap::from([(path, bytes), (workflow_path, workflow)]);
    let plan_sha256 = if let Some(plan) = plan {
        let path = resolve(Path::new(""), plan)?;
        let data = read_config(root, &path)?;
        let p: Plan = decode(&data, "plan")?;
        validate_plan(&p, &workflow_sha256, &order)?;
        let digest = canonical_sha(&data);
        files.insert(path, data);
        Some(digest)
    } else {
        None
    };
    crate::governance::capture(root, &bp, &mut files)?;
    let clean_only = matches!(
        bp.project,
        Project::Cpp {
            dirty_tree_policy: DirtyPolicy::Clean,
            ..
        } | Project::Rust {
            dirty_tree_policy: DirtyPolicy::Clean,
            ..
        }
    );
    Ok(Bundle {
        report: Report {
            schema: "brainiac-semantic-check/v1",
            blueprint_sha256: bp.digest(),
            workflow_sha256,
            plan_sha256,
            order,
        },
        files,
        clean_only,
    })
}
fn valid_list(values: &[String]) -> bool {
    values.iter().all(|v| identifier(v))
        && values.iter().collect::<BTreeSet<_>>().len() == values.len()
}
fn validate_plan(plan: &Plan, digest: &str, order: &[String]) -> Result<()> {
    check(
        plan.api_version == "brainiac-plan/v1" && plan.workflow_sha256 == digest,
        "plan_workflow_mismatch",
        "plan",
    )?;
    check(
        !plan.requirements.is_empty() && valid_list(&plan.requirements),
        "invalid_requirements",
        "plan.requirements",
    )?;
    let mut steps = BTreeSet::new();
    let mut coverage = BTreeSet::new();
    for task in &plan.tasks {
        check(
            order.contains(&task.step) && steps.insert(&task.step),
            "invalid_plan_step",
            &task.step,
        )?;
        check(
            !task.requirements.is_empty()
                && valid_list(&task.requirements)
                && task
                    .requirements
                    .iter()
                    .all(|r| plan.requirements.contains(r)),
            "invalid_task_requirement",
            &task.step,
        )?;
        coverage.extend(&task.requirements);
    }
    check(
        steps.len() == order.len() && coverage.len() == plan.requirements.len(),
        "incomplete_plan",
        "plan.tasks",
    )
}

fn declarations(bp: &ProjectBlueprint) -> Result<()> {
    let (root, adapter, profile) = match &bp.project {
        Project::Cpp { root, .. } => (root, "cmake-ctest", "project-declared-cmake"),
        Project::Rust { root, .. } => (root, "cargo", "project-declared-cargo"),
    };
    check(root.0 == ".", "explicit_target_required", "project.root")?;
    let build = &bp.adapters.build_test;
    let reasoning = &bp.adapters.reasoning;
    check(
        build.id.0 == adapter && build.contract.0 == "1" && build.profile.0 == profile,
        "unsupported_adapter",
        "adapters.buildTest",
    )?;
    check(
        reasoning.id.0 == "scripted" && reasoning.contract.0 == "1",
        "unsupported_adapter",
        "adapters.reasoning",
    )?;
    check(
        bp.execution.concurrent_mutations.get() == 1
            && bp
                .execution
                .required_isolation
                .0
                .iter()
                .all(|v| matches!(v.0.as_str(), "filesystem" | "process-tree" | "network")),
        "unsupported_capability",
        "execution",
    )?;
    check(
        bp.policy.requested_effects.0.iter().all(|e| {
            matches!(
                e.0.as_str(),
                "repository.read"
                    | "workspace.patch"
                    | "process.build"
                    | "process.test"
                    | "artifact.write"
            )
        }),
        "unsupported_effect",
        "policy.requestedEffects",
    )?;
    for pattern in bp
        .policy
        .source_patch_paths
        .0
        .iter()
        .chain(&bp.policy.process_writable_paths.0)
    {
        let path = pattern.0.strip_suffix("/**").unwrap_or(&pattern.0);
        check(
            path.split('/').all(|s| {
                identifier(s) && !matches!(s, "." | "..") && !s.eq_ignore_ascii_case(".git")
            }),
            "invalid_scope_pattern",
            "policy",
        )?;
    }
    for source in &bp.policy.source_patch_paths.0 {
        let source = source.0.trim_end_matches("/**").to_ascii_lowercase();
        for writable in &bp.policy.process_writable_paths.0 {
            let writable = writable.0.trim_end_matches("/**").to_ascii_lowercase();
            check(
                !Path::new(&source).starts_with(&writable)
                    && !Path::new(&writable).starts_with(&source),
                "overlapping_write_scopes",
                "policy",
            )?;
        }
    }
    Ok(())
}

fn graph(bp: &ProjectBlueprint, w: &Workflow) -> Result<Vec<String>> {
    declarations(bp)?;
    check(
        identifier(&w.metadata.id)
            && identifier(&w.metadata.version)
            && w.api_version == "brainiac-workflow/v1"
            && w.kind == "WorkflowDefinition"
            && w.metadata.id == bp.workflow.id.0
            && w.metadata.version == bp.workflow.version.0,
        "workflow_identity_mismatch",
        "workflow.metadata",
    )?;
    check(
        w.completion.predicate == "all-required-evidence-current-and-passing"
            && !w.completion.model_assertion_sufficient,
        "unsupported_completion",
        "workflow.completion",
    )?;
    check(
        !w.steps.is_empty() && w.steps.len() <= 128,
        "step_limit",
        "workflow.steps",
    )?;
    let mut steps = BTreeMap::new();
    for step in &w.steps {
        check(
            identifier(&step.id) && steps.insert(step.id.as_str(), step).is_none(),
            "invalid_step_id",
            &step.id,
        )?;
    }
    for step in &w.steps {
        check(
            valid_list(&step.depends_on)
                && step
                    .depends_on
                    .iter()
                    .all(|d| steps.contains_key(d.as_str())),
            "invalid_dependency",
            &step.id,
        )?;
    }
    let mut ancestors: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let mut order = Vec::new();
    let mut artifacts = BTreeSet::new();
    let mut gates = BTreeSet::new();
    let mut conditional = BTreeSet::new();
    while order.len() < steps.len() {
        let previous = order.len();
        for (&id, step) in &steps {
            if ancestors.contains_key(id)
                || !step
                    .depends_on
                    .iter()
                    .all(|d| ancestors.contains_key(d.as_str()))
            {
                continue;
            }
            let mut before = BTreeSet::new();
            for dep in &step.depends_on {
                before.insert(dep.as_str());
                before.extend(&ancestors[dep.as_str()]);
            }
            let c = contract(&step.action).ok_or_else(|| Diagnostic::at("unknown_action", id))?;
            check(
                step.action_contract == "1",
                "unsupported_action_version",
                id,
            )?;
            if let Some(effects) = &step.effects {
                check(
                    valid_list(effects)
                        && effects.len() == c.effects.len()
                        && effects.iter().all(|e| c.effects.contains(&e.as_str())),
                    "incompatible_action_effects",
                    id,
                )?;
            }
            check(
                c.effects
                    .iter()
                    .all(|e| bp.policy.requested_effects.0.iter().any(|v| v.0 == *e)),
                "missing_declared_effect",
                id,
            )?;
            if c.effects.contains(&"process.build") || c.effects.contains(&"process.test") {
                check(
                    ["filesystem", "process-tree", "network"]
                        .iter()
                        .all(|name| {
                            bp.execution
                                .required_isolation
                                .0
                                .iter()
                                .any(|v| v.0 == *name)
                        })
                        && !bp.policy.process_writable_paths.0.is_empty(),
                    "missing_process_capability",
                    id,
                )?;
            }
            if c.effects.contains(&"workspace.patch") {
                check(
                    !bp.policy.source_patch_paths.0.is_empty(),
                    "missing_patch_scope",
                    id,
                )?;
            }
            let reference = |r: &Output| -> Result<()> {
                check(before.contains(r.step.as_str()), "output_not_upstream", id)?;
                let producer =
                    contract(&steps[r.step.as_str()].action).expect("validated upstream");
                check(
                    producer.outputs.contains(&r.output.as_str()),
                    "unknown_output",
                    id,
                )
            };
            let mut provided = BTreeSet::new();
            for input in &step.inputs {
                reference(input)?;
                check(
                    c.inputs.contains(&input.output.as_str())
                        && provided.insert(input.output.as_str()),
                    "incompatible_input",
                    id,
                )?;
            }
            check(c.inputs.len() == provided.len(), "missing_input", id)?;
            if let Some(guard) = &step.when {
                let value = match guard {
                    Guard::Present { value } | Guard::Passed { value } => value,
                };
                reference(value)?;
                check(
                    !matches!(guard, Guard::Passed { .. }) || value.output == "check-results",
                    "invalid_predicate_type",
                    id,
                )?;
            }
            if step.when.is_some() || before.iter().any(|s| conditional.contains(s)) {
                conditional.insert(id);
            } else {
                artifacts.extend(c.outputs.iter().copied());
                gates.extend(c.gates.iter().copied());
            }
            ancestors.insert(id, before);
            order.push(id.to_owned());
        }
        check(
            previous != order.len(),
            "dependency_cycle",
            "workflow.steps",
        )?;
    }
    check(
        bp.verification
            .required
            .0
            .iter()
            .all(|v| gates.contains(v.0.as_str()))
            && bp
                .artifacts
                .required
                .0
                .iter()
                .all(|v| artifacts.contains(v.0.as_str())),
        "missing_required_evidence",
        "verification",
    )?;
    if let Some(r) = &w.repair {
        let downstream: BTreeSet<_> = ancestors
            .iter()
            .filter(|(id, a)| **id != r.from && a.contains(r.to.as_str()))
            .map(|(&id, _)| id)
            .collect();
        let invalidate: BTreeSet<_> = r.invalidate_downstream.iter().map(String::as_str).collect();
        check(
            steps.get(r.from.as_str()).is_some_and(|s| {
                s.action == "engineering.verify"
                    && s.inputs
                        .iter()
                        .any(|input| input.output == "patch" && input.step == r.to)
            }) && steps
                .get(r.to.as_str())
                .is_some_and(|s| s.action == "engineering.implement")
                && ancestors
                    .get(r.from.as_str())
                    .is_some_and(|a| a.contains(r.to.as_str()))
                && r.max_attempts.get() <= bp.execution.repair_limit
                && r.preserve_attempt_evidence
                && downstream == invalidate
                && valid_list(&r.invalidate_downstream),
            "invalid_repair",
            "workflow.repair",
        )?;
    }
    Ok(order)
}
