//! Untrusted structured specification proposals. Validation never grants authority.
use crate::protocol::records::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
#[cfg(unix)]
pub mod planner;
type Result<T> = std::result::Result<T, &'static str>;
fn text(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && s.len() <= max && !s.contains('\0')
}
fn name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}
fn strings(v: &[String], max: usize) -> bool {
    v.len() <= max
        && v.iter().all(|s| text(s, 2048))
        && v.iter().collect::<BTreeSet<_>>().len() == v.len()
}
fn refs(v: &[String]) -> bool {
    v.len() <= 64 && v.iter().all(|s| name(s)) && v.iter().collect::<BTreeSet<_>>().len() == v.len()
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Need {
    pub id: String,
    pub statement: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Input {
    pub api_version: String,
    #[schemars(with = "String")]
    pub id: SpecId,
    #[schemars(with = "String")]
    pub project: ProjectId,
    #[schemars(with = "String")]
    pub task: TaskId,
    pub revision: u64,
    pub request: String,
    /// Optional operator-authored anchors. With none, the entire request is one anchor.
    pub needs: Vec<Need>,
    pub non_goals: Vec<String>,
    pub constraints: Vec<String>,
    pub questions: Vec<Need>,
    pub skills: Vec<String>,
}
impl Input {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        let input: Self = decode(bytes)?;
        input.validate()?;
        Ok(input)
    }
    pub fn validate(&self) -> Result<()> {
        if self.api_version != "brainiac-feature-input/v1"
            || self.revision == 0
            || !text(&self.request, 8192)
            || self.needs.len() > 32
            || self.questions.len() > 32
            || !strings(&self.non_goals, 32)
            || !strings(&self.constraints, 32)
            || !refs(&self.skills)
        {
            return Err("invalid_feature_input");
        }
        for list in [&self.needs, &self.questions] {
            let mut ids = BTreeSet::new();
            if list
                .iter()
                .any(|n| !name(&n.id) || !text(&n.statement, 2048) || !ids.insert(&n.id))
            {
                return Err("invalid_feature_anchors");
            }
        }
        bounded(self)?;
        Ok(())
    }
    pub fn anchors(&self) -> Vec<Need> {
        if self.needs.is_empty() {
            vec![Need {
                id: "request".into(),
                statement: self.request.clone(),
            }]
        } else {
            self.needs.clone()
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    Test,
    Inspection,
    Analysis,
    Benchmark,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Acceptance {
    pub id: String,
    pub given: String,
    pub when: String,
    pub then: String,
    pub method: Method,
    pub oracle: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Requirement {
    #[schemars(with = "String")]
    pub id: RequirementId,
    pub description: String,
    pub mandatory: bool,
    pub user_needs: Vec<String>,
    pub assumptions: Vec<String>,
    pub acceptance: Vec<Acceptance>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Assumption {
    pub id: String,
    pub statement: String,
    pub consequence: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Gap {
    pub id: String,
    pub question: String,
    pub consequence: String,
    #[schemars(with = "Vec<String>")]
    pub requirements: Vec<RequirementId>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SettingChange {
    pub setting: String,
    pub proposed: String,
    pub reason: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Draft {
    pub api_version: String,
    pub scope: Vec<String>,
    pub non_goals: Vec<String>,
    pub proposed_constraints: Vec<String>,
    pub requirements: Vec<Requirement>,
    pub assumptions: Vec<Assumption>,
    pub gaps: Vec<Gap>,
    pub project_changes: Vec<SettingChange>,
}
impl Draft {
    pub fn validate(&self) -> Result<()> {
        if self.api_version != "brainiac-feature-draft/v1"
            || self.scope.is_empty()
            || self.non_goals.is_empty()
            || !strings(&self.scope, 32)
            || !strings(&self.non_goals, 32)
            || !strings(&self.proposed_constraints, 32)
            || self.requirements.is_empty()
            || self.requirements.len() > 64
            || self.assumptions.len() > 32
            || self.gaps.len() > 32
            || self.project_changes.len() > 32
        {
            return Err("invalid_feature_draft");
        }
        let mut ids = BTreeSet::new();
        let mut acceptance = BTreeSet::new();
        for r in &self.requirements {
            if !ids.insert(r.id.as_str())
                || !text(&r.description, 2048)
                || !refs(&r.user_needs)
                || !refs(&r.assumptions)
                || r.acceptance.len() > 16
            {
                return Err("invalid_feature_requirement");
            }
            for a in &r.acceptance {
                if !name(&a.id)
                    || !acceptance.insert(&a.id)
                    || [&a.given, &a.when, &a.then, &a.oracle]
                        .iter()
                        .any(|s| !text(s, 2048))
                {
                    return Err("invalid_acceptance_criterion");
                }
            }
        }
        let mut assumptions = BTreeSet::new();
        for a in &self.assumptions {
            if !name(&a.id)
                || !assumptions.insert(&a.id)
                || !text(&a.statement, 2048)
                || !text(&a.consequence, 2048)
            {
                return Err("invalid_feature_assumption");
            }
        }
        let mut gaps = BTreeSet::new();
        for g in &self.gaps {
            if !name(&g.id)
                || !gaps.insert(&g.id)
                || !text(&g.question, 2048)
                || !text(&g.consequence, 2048)
                || g.requirements.len() > 64
                || g.requirements
                    .iter()
                    .map(RequirementId::as_str)
                    .collect::<BTreeSet<_>>()
                    .len()
                    != g.requirements.len()
                || g.requirements.iter().any(|r| !ids.contains(r.as_str()))
            {
                return Err("invalid_feature_gap");
            }
        }
        for c in &self.project_changes {
            if !name(&c.setting) || !text(&c.proposed, 2048) || !text(&c.reason, 2048) {
                return Err("invalid_project_change");
            }
        }
        for r in &self.requirements {
            if r.assumptions.iter().any(|id| !assumptions.contains(id)) {
                return Err("unknown_requirement_assumption");
            }
        }
        bounded(self)?;
        Ok(())
    }
}
fn bounded(value: &impl Serialize) -> Result<()> {
    if serde_json::to_vec(value)
        .map_err(|_| "invalid_feature_document")?
        .len()
        > 65536
    {
        Err("feature_document_limit")
    } else {
        Ok(())
    }
}
fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    if bytes.len() > 65536 || crate::protocol::check_depth(bytes).is_err() {
        return Err("feature_document_limit");
    }
    serde_json::from_slice(bytes).map_err(|_| "invalid_feature_document")
}
