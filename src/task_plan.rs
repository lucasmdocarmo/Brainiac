//! Dependency task proposals, not executable authority or completion evidence.
#[cfg(unix)]
use crate::feature_spec::Method;
use crate::protocol::records::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
#[cfg(unix)]
pub mod planner;
type Result<T> = std::result::Result<T, &'static str>;
fn text(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= 2048 && !s.contains('\0')
}
fn name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}
fn unique<T: Ord>(v: &[T]) -> bool {
    v.len() <= 64 && v.iter().collect::<BTreeSet<_>>().len() == v.len()
}
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Input {
    pub api_version: String,
    #[schemars(with = "String")]
    pub id: PlanId,
    #[schemars(with = "String")]
    pub task: TaskId,
    #[schemars(with = "String")]
    pub specification: Digest,
    #[schemars(with = "Option<String>")]
    pub previous: Option<Digest>,
    pub reason: String,
    #[schemars(with = "Vec<String>")]
    pub evidence: Vec<Digest>,
    pub skills: Vec<String>,
}
impl Input {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        let i: Self = decode(bytes)?;
        i.validate()?;
        Ok(i)
    }
    pub fn validate(&self) -> Result<()> {
        if self.api_version != "brainiac-task-plan-input/v1"
            || !text(&self.reason)
            || !unique(&self.evidence)
            || !unique(&self.skills)
            || self.skills.iter().any(|s| !name(s))
        {
            return Err("invalid_task_plan_input");
        }
        bounded(self)
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Designer,
    Implementer,
    Tester,
    Reviewer,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Output {
    Design,
    Patch,
    CheckResults,
    Review,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Budget {
    pub wall_time_seconds: u32,
    pub max_attempts: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Check {
    pub id: String,
    pub kind: String,
    #[schemars(with = "Option<String>")]
    pub requirement: Option<RequirementId>,
    pub acceptance: Vec<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Task {
    #[schemars(with = "String")]
    pub id: TaskId,
    pub title: String,
    pub role: Role,
    #[schemars(with = "Vec<String>")]
    pub depends_on: Vec<TaskId>,
    pub budget: Budget,
    pub required_outputs: Vec<Output>,
    #[schemars(with = "Vec<String>")]
    pub requirements: Vec<RequirementId>,
    pub checks: Vec<Check>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Draft {
    pub api_version: String,
    pub tasks: Vec<Task>,
}
impl Draft {
    pub fn validate(&self) -> Result<Vec<TaskId>> {
        if self.api_version != "brainiac-task-plan-draft/v1"
            || self.tasks.is_empty()
            || self.tasks.len() > 64
        {
            return Err("invalid_task_plan_draft");
        }
        let mut tasks = BTreeMap::new();
        let mut checks = BTreeSet::new();
        for t in &self.tasks {
            let output = match t.role {
                Role::Designer => Output::Design,
                Role::Implementer => Output::Patch,
                Role::Tester => Output::CheckResults,
                Role::Reviewer => Output::Review,
            };
            if tasks.insert(t.id.clone(), t).is_some()
                || !text(&t.title)
                || !unique(&t.depends_on)
                || t.depends_on.contains(&t.id)
                || !unique(&t.requirements)
                || t.requirements.is_empty()
                || t.budget.wall_time_seconds == 0
                || t.budget.max_attempts == 0
                || t.required_outputs != vec![output]
                || t.checks.len() > 64
            {
                return Err("invalid_plan_task");
            }
            for c in &t.checks {
                if !name(&c.id)
                    || !name(&c.kind)
                    || !checks.insert(&c.id)
                    || !unique(&c.acceptance)
                    || c.acceptance.iter().any(|s| !name(s))
                    || (!matches!(t.role, Role::Tester | Role::Reviewer))
                    || (matches!(
                        c.kind.as_str(),
                        "build" | "behavior-tests" | "sanitizer" | "benchmark"
                    ) && t.role != Role::Tester)
                    || (c.kind == "review" && t.role != Role::Reviewer)
                    || (c.requirement.is_none() && !c.acceptance.is_empty())
                {
                    return Err("invalid_plan_check");
                }
            }
        }
        if self
            .tasks
            .iter()
            .any(|t| t.depends_on.iter().any(|d| !tasks.contains_key(d)))
        {
            return Err("unknown_task_dependency");
        }
        let mut order = Vec::new();
        while order.len() < tasks.len() {
            let before = order.len();
            for (id, t) in &tasks {
                if !order.contains(id) && t.depends_on.iter().all(|d| order.contains(d)) {
                    order.push(id.clone());
                }
            }
            if order.len() == before {
                return Err("task_dependency_cycle");
            }
        }
        bounded(self)?;
        Ok(order)
    }
    #[cfg(unix)]
    pub(crate) fn ancestors(&self, id: &TaskId) -> BTreeSet<TaskId> {
        let mut seen = BTreeSet::new();
        let mut pending = vec![id.clone()];
        while let Some(id) = pending.pop() {
            if let Some(t) = self.tasks.iter().find(|t| t.id == id) {
                for d in &t.depends_on {
                    if seen.insert(d.clone()) {
                        pending.push(d.clone());
                    }
                }
            }
        }
        seen
    }
    #[cfg(unix)]
    pub(crate) fn coverage(
        &self,
        spec: &crate::feature_spec::Draft,
        required: &BTreeSet<String>,
        wall: u32,
        retries: u32,
    ) -> Result<Vec<TaskId>> {
        let order = self.validate()?;
        let reqs: BTreeMap<_, _> = spec.requirements.iter().map(|r| (&r.id, r)).collect();
        let mut cost = 0u64;
        let mut kinds = BTreeSet::new();
        let mut covered = BTreeSet::new();
        for t in &self.tasks {
            cost = cost
                .checked_add(
                    u64::from(t.budget.wall_time_seconds) * u64::from(t.budget.max_attempts),
                )
                .ok_or("plan_budget_exceeded")?;
            if t.budget.max_attempts.saturating_sub(1) > retries || cost > u64::from(wall) {
                return Err("plan_budget_exceeded");
            }
            if t.requirements.iter().any(|r| !reqs.contains_key(r)) {
                return Err("unknown_plan_requirement");
            }
            let ancestors = self.ancestors(&t.id);
            if matches!(t.role, Role::Tester | Role::Reviewer) {
                for r in &t.requirements {
                    let implementers: Vec<_> = self
                        .tasks
                        .iter()
                        .filter(|p| p.role == Role::Implementer && p.requirements.contains(r))
                        .collect();
                    if implementers.is_empty()
                        || implementers.iter().any(|p| !ancestors.contains(&p.id))
                    {
                        return Err("check_requires_upstream_implementation");
                    }
                }
            }

            for c in &t.checks {
                kinds.insert(c.kind.clone());
                if let Some(r) = &c.requirement {
                    let req = reqs.get(r).ok_or("unknown_check_requirement")?;
                    if !t.requirements.contains(r) {
                        return Err("check_requirement_not_in_task");
                    }
                    for id in &c.acceptance {
                        let a = req
                            .acceptance
                            .iter()
                            .find(|a| &a.id == id)
                            .ok_or("unknown_acceptance_criterion")?;
                        let kind = match a.method {
                            Method::Test => "behavior-tests",
                            Method::Inspection => "review",
                            Method::Analysis => "requirement-coverage",
                            Method::Benchmark => "benchmark",
                        };
                        if c.kind != kind {
                            return Err("acceptance_check_method_mismatch");
                        }
                        if !self.tasks.iter().any(|p| {
                            p.role == Role::Implementer
                                && p.requirements.contains(r)
                                && ancestors.contains(&p.id)
                        }) {
                            return Err("check_requires_upstream_implementation");
                        }
                        covered.insert((r.clone(), id.clone()));
                    }
                }
                if c.kind == "review"
                    && self
                        .tasks
                        .iter()
                        .filter(|p| p.role == Role::Tester)
                        .any(|p| !ancestors.contains(&p.id))
                {
                    return Err("review_requires_upstream_checks");
                }
            }
        }
        if !required.is_subset(&kinds) {
            return Err("missing_protected_check");
        }
        for r in spec.requirements.iter().filter(|r| r.mandatory) {
            if !self
                .tasks
                .iter()
                .any(|t| t.role == Role::Implementer && t.requirements.contains(&r.id))
            {
                return Err("missing_requirement_task");
            }
            if r.acceptance.is_empty()
                || r.acceptance
                    .iter()
                    .any(|a| !covered.contains(&(r.id.clone(), a.id.clone())))
            {
                return Err("missing_requirement_check_coverage");
            }
        }
        Ok(order)
    }
}
fn bounded(v: &impl Serialize) -> Result<()> {
    if serde_json::to_vec(v)
        .map_err(|_| "invalid_task_plan")?
        .len()
        > 65536
    {
        Err("task_plan_limit")
    } else {
        Ok(())
    }
}
fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    if bytes.len() > 65536 || crate::protocol::check_depth(bytes).is_err() {
        return Err("task_plan_limit");
    }
    serde_json::from_slice(bytes).map_err(|_| "invalid_task_plan")
}
