//! Frozen verification profiles and journal-backed check evaluation.
use crate::{
    artifact_store::{Result, Store},
    blueprint::semantic,
    candidate,
    checks::{Adapter, Check, Phase},
    evidence,
    governance::{self, Frozen},
    journal::{Journal, State},
    policy,
    protocol::records::*,
    workspace::Lease,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
#[derive(Serialize, Deserialize, schemars::JsonSchema, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    DocsOnly,
    Standard,
    Elevated,
}
#[derive(Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Requirement {
    pub id: String,
    pub checks: Vec<String>,
}
#[derive(Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Profile {
    pub api_version: String,
    pub id: String,
    pub risk: Risk,
    #[schemars(with = "String")]
    pub toolchain: Digest,
    pub requirements: Vec<Requirement>,
    pub optional_checks: Vec<String>,
    pub performance_required: bool,
}
impl Profile {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        let p: Self = governance::decode(bytes)?;
        if p.api_version != "brainiac-verification-profile/v1"
            || !semantic::identifier(&p.id)
            || p.requirements.is_empty()
            || p.requirements.len() > 64
            || p.optional_checks.len() > 64
        {
            return Err("invalid_verification_profile");
        }
        let mut ids = BTreeSet::new();
        for r in &p.requirements {
            if !semantic::identifier(&r.id)
                || !ids.insert(&r.id)
                || r.checks.is_empty()
                || r.checks.len() > 32
                || r.checks.iter().any(|id| !semantic::identifier(id))
                || r.checks.iter().collect::<BTreeSet<_>>().len() != r.checks.len()
            {
                return Err("invalid_requirement_checks");
            }
        }
        if p.optional_checks.iter().any(|id| !semantic::identifier(id))
            || p.optional_checks.iter().collect::<BTreeSet<_>>().len() != p.optional_checks.len()
        {
            return Err("invalid_optional_checks");
        }
        Ok(p)
    }
}
#[derive(Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Request {
    #[schemars(with = "BTreeMap<String,String>")]
    #[serde(deserialize_with = "governance::unique_map")]
    pub actions: BTreeMap<String, ActionId>,
}
impl Request {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        governance::decode(bytes)
    }
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub id: String,
    pub required: bool,
    pub requirements: Vec<String>,
    pub status: String,
    pub reason: String,
    pub evidence: Option<String>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub schema: &'static str,
    pub run: String,
    pub candidate: String,
    pub configuration: String,
    pub profile: String,
    pub request: String,
    pub checks_satisfied: bool,
    pub changed_paths: Vec<String>,
    pub checks: Vec<Row>,
}
#[derive(Serialize)]
pub struct Receipt {
    pub id: String,
    pub report: Report,
}
pub(crate) fn observed(
    j: &Journal,
    lease: &Lease,
    p: &Profile,
    kind: &str,
    id: &ActionId,
    current: &str,
) -> (String, String, Option<String>) {
    let fail = |s: &str, r: &str| (s.into(), r.into(), None);
    let run = RunId::try_from(format!("run:{}", lease.record.run)).expect("run ID");
    let Ok((attempt, a)) = j.recorded_action(&run, id) else {
        return fail("missing", "action_not_recorded");
    };
    if a.proposal.snapshot.as_str() != current
        || a.configuration.as_str() != lease.record.configuration
        || a.tool != p.toolchain
    {
        return fail("stale", "candidate_configuration_or_toolchain_changed");
    }
    let Ok(bytes) = j.artifacts().get(a.artifact.as_str(), 65536) else {
        return fail("invalid_evidence", "check_spec_unavailable");
    };
    let Ok(c) = Check::read(&bytes) else {
        return fail("unsupported", "not_a_native_check");
    };
    let phase = match kind {
        "build" => Phase::Build,
        "behavior-tests" => Phase::Test,
        "configure" => Phase::Configure,
        _ => return fail("unsupported", "check_adapter_not_implemented"),
    };
    if c.phase != phase
        || c.digest() != a.artifact
        || c.operation() != a.proposal.operation
        || c.candidate != a.proposal.snapshot
        || c.configuration != a.configuration
        || c.toolchain.digest() != p.toolchain
        || c.run != run
    {
        return fail("invalid_evidence", "check_identity_mismatch");
    }
    match attempt.state {
        State::Prepared => return fail("missing", "not_executed"),
        State::Running | State::OutcomeUnknown => {
            return fail("outcome_unknown", "execution_not_reconciled");
        }
        State::Rejected => return fail("rejected", "admission_refused"),
        State::Cancelled => return fail("cancelled", "execution_cancelled"),
        _ => (),
    }
    let Some(receipt) = attempt.evidence else {
        return fail("missing", "no_evidence");
    };
    let Ok(m) = evidence::verify(
        j.artifacts(),
        &receipt,
        &evidence::Binding {
            candidate: a.proposal.snapshot.clone(),
            configuration: a.configuration.clone(),
            tool: a.tool.clone(),
        },
    ) else {
        return fail("invalid_evidence", "evidence_verification_failed");
    };
    if m.attempt.as_str() != attempt.id
        || m.producer != "native-command"
        || m.kind != evidence::Kind::Check
        || m.redacted
        || m.truncated
    {
        return fail("invalid_evidence", "incomplete_or_wrong_provenance");
    }
    let Ok(bytes) = j.artifacts().get(m.payload.as_str(), evidence::MAX_PAYLOAD) else {
        return fail("invalid_evidence", "payload_unavailable");
    };
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return fail("invalid_evidence", "invalid_result");
    };
    if v["schema"] != "brainiac-check-result/v1"
        || v["check"]["adapter"] != serde_json::to_value(c.adapter).unwrap()
        || v["check"]["phase"] != serde_json::to_value(c.phase).unwrap()
    {
        return fail("invalid_evidence", "wrong_check_result");
    }
    let status = v["check"]["status"].as_str().unwrap_or("unsupported");
    if status != "passed" {
        return (
            if matches!(
                status,
                "compile_failed"
                    | "tests_failed"
                    | "configure_failed"
                    | "dependency_unavailable"
                    | "toolchain_incompatible"
                    | "no_tests"
                    | "unsupported_output"
                    | "cancelled"
                    | "timed_out"
                    | "output_incomplete"
            ) {
                status.into()
            } else {
                "unsupported".into()
            },
            "native_check_did_not_pass".into(),
            Some(receipt),
        );
    }
    if v["success"] != true
        || v["exit_code"] != 0
        || v["timed_out"] != false
        || v["cancelled"] != false
        || ["stdout", "stderr"]
            .iter()
            .any(|k| v[k]["truncated"] != false || v[k]["withheld"] != false)
        || (phase == Phase::Test && v["check"]["tests_run"].as_u64().unwrap_or(0) == 0)
        || !j
            .verified(&AttemptId::try_from(attempt.id).expect("journal ID"))
            .unwrap_or(false)
    {
        return fail("invalid_evidence", "passing_result_not_verified");
    }
    (
        "passed".into(),
        "verified_native_check".into(),
        Some(receipt),
    )
}
pub fn evaluate(store: &Store, lease: &Lease, j: &Journal, r: &Request) -> Result<Receipt> {
    let frozen = Frozen::load(store, lease)?;
    let bytes = frozen.config(false)?;
    let p = Profile::read(bytes)?;
    let plan_bytes = frozen
        .archive
        .configuration_files
        .get(&frozen.archive.plan)
        .ok_or("missing_frozen_plan")?;
    let plan: serde_json::Value = governance::decode(plan_bytes)?;
    let requirements: BTreeSet<_> = plan["requirements"]
        .as_array()
        .ok_or("invalid_frozen_plan")?
        .iter()
        .map(|v| v.as_str().ok_or("invalid_frozen_plan"))
        .collect::<Result<_>>()?;
    if requirements != p.requirements.iter().map(|r| r.id.as_str()).collect() {
        return Err("requirement_profile_coverage_mismatch");
    }
    let tree = candidate::read(lease)?;
    let current = tree.digest();
    let before: BTreeMap<_, _> = frozen
        .archive
        .files
        .iter()
        .map(|f| {
            (
                f.path.to_string_lossy().into_owned(),
                (semantic::sha(&f.bytes), f.executable),
            )
        })
        .collect();
    let names: BTreeSet<_> = before.keys().chain(tree.files.keys()).collect();
    let changed: Vec<_> = names
        .into_iter()
        .filter(|name| {
            before.get(*name).map(|(sha, x)| (sha.as_str(), *x))
                != tree
                    .files
                    .get(*name)
                    .map(|f| (f.sha256.as_str(), f.executable))
        })
        .cloned()
        .collect();
    let docs = changed.iter().all(|name| {
        (name.starts_with("docs/") || !name.contains('/'))
            && matches!(
                Path::new(name).extension().and_then(|s| s.to_str()),
                Some("md" | "rst" | "txt")
            )
            && Path::new(name).file_name().and_then(|s| s.to_str()) != Some("CMakeLists.txt")
            && !tree.files.get(name).is_some_and(|f| f.executable)
            && !before.get(name).is_some_and(|(_, x)| *x)
    });
    if p.risk == Risk::DocsOnly && !docs {
        return Err("docs_only_profile_has_code_changes");
    }
    let mut required: BTreeSet<String> = frozen.blueprint.required_checks().into_iter().collect();
    required.extend(["build".into(), "behavior-tests".into()]);
    if p.risk == Risk::Elevated {
        required.insert("sanitizer".into());
    }
    if p.performance_required {
        required.insert("benchmark".into());
    }
    let mut coverage: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for requirement in &p.requirements {
        for check in &requirement.checks {
            required.insert(check.clone());
            coverage
                .entry(check.clone())
                .or_default()
                .push(requirement.id.clone());
        }
    }
    let names: BTreeSet<_> = required.iter().chain(&p.optional_checks).cloned().collect();
    if names.len() > 64 || r.actions.len() > 64 || r.actions.keys().any(|id| !names.contains(id)) {
        return Err("unexpected_evaluation_action");
    }
    let language = frozen.blueprint.language();
    let mut checks = Vec::new();
    for id in names {
        let mandatory = required.contains(&id);
        let requirements = coverage.get(&id).cloned().unwrap_or_default();
        let (status, reason, evidence) = if p.risk == Risk::DocsOnly
            && requirements.is_empty()
            && matches!(id.as_str(), "build" | "behavior-tests" | "configure")
        {
            (
                "not_applicable".into(),
                "only_nonexecutable_documentation_changed".into(),
                None,
            )
        } else if id == "requirement-coverage" {
            match crate::supervisor::observed_coverage(store, lease, j) {
                Ok(report) => (
                    "passed".into(),
                    "native_requirement_coverage".into(),
                    Some(governance::save(j.artifacts(), &report)?),
                ),
                Err(code) => ("missing".into(), code.into(), None),
            }
        } else if id == "review" {
            match crate::supervisor::observed_review(
                j,
                &format!("run:{}", lease.record.run),
                &current,
                &lease.record.configuration,
                &p.toolchain,
            ) {
                Ok(receipt) => (
                    "passed".into(),
                    "host_attested_independent_review".into(),
                    Some(receipt),
                ),
                Err(code) => ("missing".into(), code.into(), None),
            }
        } else if !matches!(id.as_str(), "build" | "behavior-tests" | "configure")
            || (language == "rust" && id == "configure")
        {
            (
                "unsupported".into(),
                "check_adapter_not_implemented".into(),
                None,
            )
        } else if let Some(action) = r.actions.get(&id) {
            let result = observed(j, lease, &p, &id, action, &current);
            // The current language, not a submitted result label, selects the adapter.
            if let Ok((_, a)) = j.recorded_action(
                &RunId::try_from(format!("run:{}", lease.record.run)).unwrap(),
                action,
            ) {
                let adapter = if language == "rust" {
                    Adapter::Cargo
                } else {
                    Adapter::CmakeCtest
                };
                if a.proposal.operation
                    != (Operation::Check {
                        adapter: adapter.name().into(),
                        profile: adapter.profile().into(),
                    })
                {
                    ("unsupported".into(), "wrong_language_adapter".into(), None)
                } else {
                    result
                }
            } else {
                result
            }
        } else {
            ("missing".into(), "no_action_selected".into(), None)
        };
        checks.push(Row {
            id,
            required: mandatory,
            requirements,
            status,
            reason,
            evidence,
        });
    }
    let checks_satisfied = checks
        .iter()
        .all(|c| !c.required || matches!(c.status.as_str(), "passed" | "not_applicable"));
    let report = Report {
        schema: "brainiac-verification-report/v1",
        run: format!("run:{}", lease.record.run),
        candidate: current,
        configuration: lease.record.configuration.clone(),
        profile: semantic::sha(bytes),
        request: policy::hash(r),
        checks_satisfied,
        changed_paths: changed,
        checks,
    };
    let id = governance::save(j.artifacts(), &report)?;
    Ok(Receipt { id, report })
}
