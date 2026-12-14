//! Durable host-owned routing and accounting. Reservations precede transport entry.
use super::*;
use crate::{
    journal::{self, Journal},
    protocol::records::RunId,
};
use serde_json::{Value, json};
use std::{
    path::Path,
    time::{Duration, Instant},
};

#[derive(Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Limits {
    pub max_turns: u32,
    pub max_requests: u32,
    pub max_concurrency: u32,
    pub wall_time_ms: u64,
    pub request_time_ms: u64,
    pub output_bytes: u64,
    pub request_output_bytes: u32,
    /// Stops future dispatch at observed usage; cannot cap delayed provider billing.
    pub observed_tokens: Option<u64>,
}
#[derive(Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Config {
    pub api_version: String,
    #[serde(deserialize_with = "crate::governance::unique_map")]
    pub roles: BTreeMap<String, Vec<Route>>,
    pub allow_fallback: bool,
    pub limits: Limits,
}
impl Config {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        let c: Self = crate::governance::decode(bytes)?;
        c.validate()?;
        Ok(c)
    }
    pub fn validate(&self) -> Result<()> {
        let l = &self.limits;
        if self.api_version != "brainiac-provider-budget/v1"
            || self.roles.is_empty()
            || self.roles.len() > 4
            || l.max_requests == 0
            || l.max_requests > 256
            || l.max_turns == 0
            || l.max_turns > 256
            || l.max_concurrency == 0
            || l.max_concurrency > 8
            || l.wall_time_ms == 0
            || l.wall_time_ms > 86_400_000
            || l.request_time_ms == 0
            || l.request_time_ms > l.wall_time_ms
            || l.request_output_bytes < 256
            || l.request_output_bytes > 65536
            || l.output_bytes < u64::from(l.request_output_bytes)
            || l.output_bytes > 16 * 1024 * 1024
            || l.observed_tokens == Some(0)
        {
            return Err("invalid_provider_budget");
        }
        for (role, routes) in &self.roles {
            if !matches!(
                role.as_str(),
                "planner" | "implementer" | "tester" | "reviewer"
            ) || routes.is_empty()
                || routes.len() > 3
            {
                return Err("invalid_provider_roles");
            }
            let mut seen = BTreeSet::new();
            for route in routes {
                route.validate()?;
                if !seen.insert((&route.provider, &route.model))
                    || route.tools.iter().any(|t| !routes[0].tools.contains(t))
                {
                    return Err("provider_fallback_expands_tools");
                }
            }
        }
        Ok(())
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Entry {
    id: u64,
    request: String,
    role: String,
    route: Route,
    route_index: usize,
    status: String,
    usage: Usage,
    output_bytes: Option<usize>,
    reserved_bytes: u32,
    error: Option<ErrorClass>,
    quality_equivalent: bool,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct State {
    schema: String,
    run: String,
    config: String,
    #[serde(default)]
    transport: Option<String>,
    started_ms: u64,
    last_ms: u64,
    entries: Vec<Entry>,
}
/// Opaque owner-generation-bound request admission. Never loaded from model JSON.
pub struct Permit {
    id: u64,
    generation: i64,
    request: String,
    route: Route,
    limit: usize,
    deadline_ms: u64,
}
impl Permit {
    pub fn route(&self) -> &Route {
        &self.route
    }
    pub fn output_limit(&self) -> usize {
        self.limit
    }
}
/// Own a separate explicit host journal; never put this root in a target workspace.
pub struct Ledger {
    journal: Journal,
    state: State,
    config: Config,
    sequence: u64,
    poisoned: bool,
    transport_bound: bool,
}
impl Ledger {
    pub fn open(root: &Path, run: RunId, config: Config) -> Result<Self> {
        config.validate()?;
        let journal = Journal::open(root)?;
        let now = journal::now_ms()?;
        let digest = policy::hash(&config);
        let saved = journal.workflow(run.as_str())?;
        let (sequence, state) = match saved {
            Some((seq, bytes)) => {
                let s: State = serde_json::from_str(&bytes).map_err(|_| "invalid_budget_state")?;
                if s.schema != "brainiac-provider-ledger/v1"
                    || s.run != run.as_str()
                    || s.config != digest
                    || s.entries.len() > 256
                {
                    return Err("provider_budget_binding_mismatch");
                }
                (seq, s)
            }
            None => (
                0,
                State {
                    schema: "brainiac-provider-ledger/v1".into(),
                    run: run.as_str().into(),
                    config: digest,
                    transport: None,
                    started_ms: now,
                    last_ms: now,
                    entries: vec![],
                },
            ),
        };
        let mut ledger = Self {
            journal,
            state,
            config,
            sequence,
            poisoned: false,
            transport_bound: false,
        };
        let mut changed = sequence == 0;
        for entry in &mut ledger.state.entries {
            if entry.status == "active" {
                entry.status = "interrupted".into();
                changed = true;
            }
        }
        if changed {
            ledger.persist()?;
        }
        Ok(ledger)
    }
    /// Bind direct-transport policy before the first request; credential contents are excluded.
    pub fn bind_transport(&mut self, digest: &Digest) -> Result<()> {
        self.now()?;
        match &self.state.transport {
            Some(existing) if existing == digest.as_str() => {
                self.transport_bound = true;
                Ok(())
            }
            Some(_) => Err("provider_transport_configuration_changed"),
            None if !self.state.entries.is_empty() => Err("provider_transport_unbound_history"),
            None => {
                self.state.transport = Some(digest.as_str().into());
                self.persist()?;
                self.transport_bound = true;
                Ok(())
            }
        }
    }
    fn persist(&mut self) -> Result<()> {
        if self.poisoned {
            return Err("provider_ledger_reload_required");
        }
        let bytes = serde_json::to_string(&self.state).map_err(|_| "invalid_budget_state")?;
        match self
            .journal
            .save_workflow(&self.state.run, self.sequence, &bytes)
        {
            Ok(seq) => {
                self.sequence = seq;
                Ok(())
            }
            Err(e) => {
                self.poisoned = true;
                Err(e)
            }
        }
    }
    fn now(&self) -> Result<u64> {
        if self.poisoned {
            return Err("provider_ledger_reload_required");
        }
        let now = journal::now_ms()?;
        if now < self.state.last_ms || now < self.state.started_ms {
            return Err("provider_clock_rollback");
        }
        Ok(now)
    }
    pub fn begin(
        &mut self,
        request: &reasoning::Request,
        role: &str,
        route_index: usize,
    ) -> Result<Permit> {
        let digest = request.digest()?;
        if self.state.entries.iter().any(|e| e.status == "interrupted") {
            return Err("provider_interrupted_request_unresolved");
        }
        if self.state.transport.is_some() && !self.transport_bound {
            return Err("provider_transport_binding_required");
        }
        let now = self.now()?;
        let l = &self.config.limits;
        let role_ok = match request.purpose {
            reasoning::Purpose::Specify | reasoning::Purpose::Plan => role == "planner",
            reasoning::Purpose::Act => matches!(role, "planner" | "implementer" | "tester"),
            reasoning::Purpose::Review => role == "reviewer",
        };
        if request.run.as_str() != self.state.run || !role_ok {
            return Err("provider_request_role_mismatch");
        }
        let routes = self
            .config
            .roles
            .get(role)
            .ok_or("provider_role_unconfigured")?;
        let route = routes
            .get(route_index)
            .ok_or("provider_route_unconfigured")?
            .clone();
        if route_index > 0 {
            let previous = self
                .state
                .entries
                .last()
                .ok_or("provider_fallback_not_eligible")?;
            if !self.config.allow_fallback
                || previous.request != digest.as_str()
                || previous.role != role
                || previous.route_index + 1 != route_index
                || previous.status != "failed"
                || !matches!(
                    previous.error,
                    Some(
                        ErrorClass::RateLimited
                            | ErrorClass::Unavailable
                            | ErrorClass::Disconnected
                    )
                )
            {
                return Err("provider_fallback_not_eligible");
            }
        }
        let active = self
            .state
            .entries
            .iter()
            .filter(|e| e.status == "active")
            .count();
        if self.state.entries.len() >= l.max_requests as usize
            || self.state.entries.len() >= l.max_turns as usize
            || active >= l.max_concurrency as usize
            || now - self.state.started_ms >= l.wall_time_ms
        {
            return Err("provider_budget_exhausted");
        }
        if let Some(max) = l.observed_tokens {
            let mut used = 0u64;
            for e in &self.state.entries {
                let (Some(i), Some(o)) = (e.usage.input_tokens, e.usage.output_tokens) else {
                    return Err("provider_usage_unavailable");
                };
                used = used
                    .checked_add(i)
                    .and_then(|v| v.checked_add(o))
                    .ok_or("provider_usage_overflow")?;
            }
            if used >= max {
                return Err("provider_token_budget_exhausted");
            }
        }
        // Reserve worst-case output for every request; interrupted calls never refund it.
        let used: u64 = self
            .state
            .entries
            .iter()
            .map(|e| u64::from(e.reserved_bytes))
            .sum();
        if used + u64::from(l.request_output_bytes) > l.output_bytes {
            return Err("provider_output_budget_exhausted");
        }
        let id = self.state.entries.len() as u64 + 1;
        let permit = Permit {
            id,
            generation: self.journal.generation(),
            request: digest.as_str().into(),
            route: route.clone(),
            limit: l.request_output_bytes as usize,
            deadline_ms: (self.state.started_ms + l.wall_time_ms).min(now + l.request_time_ms),
        };
        self.state.entries.push(Entry {
            id,
            request: digest.as_str().into(),
            role: role.into(),
            route,
            route_index,
            status: "active".into(),
            usage: Usage::default(),
            output_bytes: None,
            reserved_bytes: l.request_output_bytes,
            error: None,
            quality_equivalent: false,
        });
        self.state.last_ms = now;
        self.persist()?;
        Ok(permit)
    }
    pub fn control<'a>(&self, permit: &Permit, parent: &'a Control<'_>) -> Result<Control<'a>> {
        self.validate_permit(permit)?;
        parent.check()?;
        let now = self.now()?;
        if now >= permit.deadline_ms {
            return Err("provider_deadline");
        }
        Ok(Control {
            cancel: parent.cancel,
            deadline: parent
                .deadline
                .min(Instant::now() + Duration::from_millis(permit.deadline_ms - now)),
        })
    }
    fn validate_permit(&self, p: &Permit) -> Result<usize> {
        if self.poisoned {
            return Err("provider_ledger_reload_required");
        }
        if p.generation != self.journal.generation() {
            return Err("stale_provider_permit");
        }
        let index = p.id.checked_sub(1).ok_or("invalid_provider_permit")? as usize;
        let e = self
            .state
            .entries
            .get(index)
            .ok_or("invalid_provider_permit")?;
        if e.status != "active" || e.request != p.request || e.route != p.route {
            return Err("stale_provider_permit");
        }
        Ok(index)
    }
    pub fn finish(&mut self, permit: Permit, response: Option<&Response>) -> Result<()> {
        let index = self.validate_permit(&permit)?;
        let now = self.now()?;
        if let Some(r) = response
            && (r.request.as_str() != permit.request
                || r.route != permit.route
                || r.output_bytes > permit.limit)
        {
            return Err("provider_result_binding_mismatch");
        }
        let entry = &mut self.state.entries[index];
        if let Some(r) = response {
            entry.usage = r.usage.clone();
            entry.output_bytes = Some(r.output_bytes);
            entry.error = r.error;
            entry.status = if now >= permit.deadline_ms {
                "late"
            } else if r.error.is_some() {
                "failed"
            } else {
                "completed"
            }
            .into();
        } else {
            entry.status = "transport_error".into();
        }
        self.state.last_ms = now;
        self.persist()?;
        if now >= permit.deadline_ms {
            return Err("provider_deadline");
        }
        Ok(())
    }
    pub fn report(&self) -> Result<Value> {
        self.now()?;
        let mut known = 0u64;
        let mut unavailable = 0usize;
        let mut costs: BTreeMap<String, u64> = BTreeMap::new();
        let mut cost_missing = 0usize;
        for e in &self.state.entries {
            known = known
                .checked_add(e.usage.input_tokens.unwrap_or(0))
                .and_then(|v| v.checked_add(e.usage.output_tokens.unwrap_or(0)))
                .ok_or("provider_usage_overflow")?;
            if e.usage.input_tokens.is_none() || e.usage.output_tokens.is_none() {
                unavailable += 1;
            }
            if let (Some(cost), Some(currency)) = (e.usage.cost_microunits, &e.usage.currency) {
                let v = costs.entry(currency.clone()).or_default();
                *v = v.checked_add(cost).ok_or("provider_usage_overflow")?;
            } else {
                cost_missing += 1;
            }
        }
        Ok(
            json!({"schema":"brainiac-provider-budget-report/v1","run":self.state.run,"config":self.state.config,"transportConfiguration":self.state.transport,"requests":self.state.entries.len(),"turns":self.state.entries.len(),"knownTokenSubtotal":known,"totalTokens":if unavailable==0{Some(known)}else{None},"usageUnavailableRequests":unavailable,"observedCostsByCurrency":costs,"costUnavailableRequests":cost_missing,"costStatus":if cost_missing>0{"incomplete_or_delayed"}else{"observed"},"entries":self.state.entries}),
        )
    }
}
/// Host wrapper persists routing/reservations before passing the request to the
/// proposal-only transport. Fallback retries count as fresh requests and turns.
pub struct Backend<T> {
    pub transport: T,
    pub ledger: Ledger,
    pub role: String,
}
/// Shared budgeted dispatch for proposal bridges and explicit native live calls.
pub fn receive_budgeted<T: Transport>(
    ledger: &mut Ledger,
    transport: &mut T,
    request: &reasoning::Request,
    role: &str,
    parent: &Control<'_>,
) -> Result<Response> {
    parent.check()?;
    let mut index = 0;
    loop {
        let route = ledger
            .config
            .roles
            .get(role)
            .and_then(|routes| routes.get(index))
            .ok_or("invalid_provider_role")?;
        transport.preflight(request, route, parent)?;
        let permit = ledger.begin(request, role, index)?;
        let result = match ledger.control(&permit, parent) {
            Ok(c) => receive(
                transport,
                request,
                permit.route(),
                permit.output_limit(),
                &c,
            ),
            Err(e) => Err(e),
        };
        let retry = result.as_ref().is_ok_and(|r| {
            matches!(
                r.error,
                Some(ErrorClass::RateLimited | ErrorClass::Unavailable | ErrorClass::Disconnected)
            )
        }) && ledger.config.allow_fallback
            && ledger.config.roles[role].len() > index + 1;
        ledger.finish(permit, result.as_ref().ok())?;
        parent.check()?;
        if retry {
            index += 1;
            continue;
        }
        return result;
    }
}
impl<T: Transport> reasoning::Backend for Backend<T> {
    fn generate(&mut self, request: &reasoning::Request, parent: &Control<'_>) -> Result<Vec<u8>> {
        receive_budgeted(
            &mut self.ledger,
            &mut self.transport,
            request,
            &self.role,
            parent,
        )?
        .single_reply()
    }
}
