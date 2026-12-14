//! Explicit host configuration for single live calls and a bounded no-action smoke test.
use super::*;
use crate::{
    journal, policy,
    protocol::records::RunId,
    provider::{budget, security},
};
use std::{
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
    time::Instant,
};
#[derive(Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct LiveConfig {
    pub api_version: String,
    #[schemars(with = "String")]
    pub run: RunId,
    pub role: String,
    pub ledger_root: PathBuf,
    pub vault_root: PathBuf,
    pub excluded_roots: Vec<PathBuf>,
    pub budget: budget::Config,
    pub egress: security::Config,
    pub http: Options,
}
impl LiveConfig {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > 65536 || crate::protocol::check_depth(bytes).is_err() {
            return Err("provider_live_config_limit");
        }
        let config: Self =
            serde_json::from_slice(bytes).map_err(|_| "invalid_provider_live_config")?;
        config.validate()?;
        Ok(config)
    }
    pub fn validate(&self) -> Result<()> {
        if self.api_version != "brainiac-provider-live/v1"
            || self.excluded_roots.is_empty()
            || self.excluded_roots.len() > 32
            || !self.budget.roles.contains_key(&self.role)
        {
            return Err("invalid_provider_live_config");
        }
        self.http.validate()?;
        self.budget.validate()?;
        self.egress.validate()?;
        for routes in self.budget.roles.values() {
            for route in routes {
                Api::from_route(route)?;
            }
        }
        Ok(())
    }
    fn validate_roots(&self) -> Result<()> {
        let directory = |p: &Path| -> Result<PathBuf> {
            if !p.is_absolute() || !p.is_dir() {
                return Err("provider_host_path_unavailable");
            }
            p.canonicalize()
                .map_err(|_| "provider_host_path_unavailable")
        };
        let ledger = directory(&self.ledger_root)?;
        let vault = directory(&self.vault_root)?;
        if ledger.starts_with(&vault) || vault.starts_with(&ledger) {
            return Err("provider_host_root_overlap");
        }
        for p in &self.excluded_roots {
            let p = directory(p)?;
            if ledger.starts_with(&p)
                || p.starts_with(&ledger)
                || vault.starts_with(&p)
                || p.starts_with(&vault)
            {
                return Err("provider_host_root_overlap");
            }
        }
        Ok(())
    }
    /// The CLI only accepts operator files outside every declared target/workspace.
    pub fn validate_paths(&self, configuration: &Path, request: Option<&Path>) -> Result<()> {
        self.validate()?;
        self.validate_roots()?;
        let canonical = |p: &Path| -> Result<PathBuf> {
            if !p.is_absolute() {
                return Err("provider_host_path_must_be_absolute");
            }
            p.canonicalize()
                .map_err(|_| "provider_host_path_unavailable")
        };
        let ledger = canonical(&self.ledger_root)?;
        let vault = canonical(&self.vault_root)?;
        if ledger.starts_with(&vault) || vault.starts_with(&ledger) {
            return Err("provider_host_root_overlap");
        }
        let configuration = configuration
            .canonicalize()
            .map_err(|_| "provider_host_path_unavailable")?;
        let request = request
            .map(|p| {
                p.canonicalize()
                    .map_err(|_| "provider_host_path_unavailable")
            })
            .transpose()?;
        for file in std::iter::once(&configuration).chain(request.iter()) {
            if file.starts_with(&vault) || file.starts_with(&ledger) {
                return Err("untrusted_provider_host_input");
            }
        }
        for p in &self.excluded_roots {
            let p = canonical(p)?;
            if ledger.starts_with(&p)
                || p.starts_with(&ledger)
                || configuration.starts_with(&p)
                || request.as_ref().is_some_and(|r| r.starts_with(&p))
            {
                return Err("untrusted_provider_host_input");
            }
        }
        Ok(())
    }
    fn transport(&self, continuation: Option<Continuation>) -> Result<security::Guarded<Direct>> {
        let mut excluded: Vec<_> = self.excluded_roots.iter().map(PathBuf::as_path).collect();
        excluded.push(&self.ledger_root);
        let vault = security::Vault::open(&self.vault_root, &excluded)?;
        let mut connector = Direct::new(self.http.clone())?;
        if let Some(previous) = continuation {
            connector = connector.with_continuation(previous);
        }
        security::Guarded::new(self.egress.clone(), vault, connector)
    }
}
pub fn smoke_request(config: &LiveConfig) -> Result<reasoning::Request> {
    config.validate()?;
    let route = &config.budget.roles[&config.role][0];
    if route.tools != vec![Tool::StructuredReply]
        || config.budget.allow_fallback
        || config.budget.limits.max_requests > 2
        || config.budget.limits.max_turns > 2
        || config.http.max_output_tokens > 1024
    {
        return Err("provider_smoke_scope_exceeded");
    }
    reasoning::Request::read(json!({"apiVersion":reasoning::REQUEST_VERSION,"run":config.run,"task":"task:provider-smoke","candidate":"0".repeat(64),"configuration":policy::hash(config),"purpose":"act","prompt":"This is a no-action client-tool transport test. Call brainiac_reply with a brainiac-reasoning/v1 refusal frame whose reason is brainiac-smoke-start. After a host tool result arrives, call brainiac_reply again with a refusal whose reason is exactly the receipt string in that tool result. Do not execute any operation.","context":[]}).to_string().as_bytes())
}
/// One generation with configured fallback, or two no-fallback calls for smoke.
/// This returns proposals; it never executes client-project actions.
pub fn run(config: LiveConfig, request: reasoning::Request, smoke: bool) -> Result<Value> {
    run_with(config, request, smoke, |config, continuation| {
        config.transport(continuation)
    })
}
pub(super) fn run_with<T: Transport>(
    config: LiveConfig,
    mut request: reasoning::Request,
    smoke: bool,
    mut make: impl FnMut(&LiveConfig, Option<Continuation>) -> Result<T>,
) -> Result<Value> {
    config.validate()?;
    config.validate_roots()?;
    if config.egress.mode != security::Mode::Live {
        return Err("provider_egress_denied");
    }
    if request.run != config.run {
        return Err("provider_run_mismatch");
    }
    if smoke && request.digest() != smoke_request(&config)?.digest() {
        return Err("provider_smoke_request_mismatch");
    }
    let config_digest =
        Digest::try_from(policy::hash(&config)).map_err(|_| "invalid_provider_configuration")?;
    let mut transport = make(&config, None)?;
    let route = config.budget.roles[&config.role][0].clone();
    let cancel = AtomicBool::new(false);
    let parent = Control {
        cancel: &cancel,
        deadline: Instant::now()
            + Duration::from_millis(config.budget.limits.wall_time_ms.min(600000)),
    };
    transport.preflight(&request, &route, &parent)?;
    let mut ledger = budget::Ledger::open(
        &config.ledger_root,
        config.run.clone(),
        config.budget.clone(),
    )?;
    ledger.bind_transport(&config_digest)?;
    let mut responses = Vec::new();
    let result = (|| -> Result<()> {
        let first =
            budget::receive_budgeted(&mut ledger, &mut transport, &request, &config.role, &parent)?;
        let failed = first.error.is_some();
        responses.push(first);
        if failed {
            return Err("provider_request_failed");
        }
        if !smoke {
            return Ok(());
        }
        if responses[0].calls.len() != 1
            || !matches!(&responses[0].calls[0].reply,reasoning::Reply::Refusal{reason} if reason=="brainiac-smoke-start")
        {
            return Err("provider_smoke_initial_reply_mismatch");
        }
        let receipt = policy::hash(
            &json!({"request":request.digest()?,"clock":journal::now_ms()?,"call":responses[0].calls[0].id}),
        );
        let results = vec![ToolResult {
            call_id: responses[0].calls[0].id.clone(),
            output: json!({"validation":"accepted","receipt":receipt,"actionExecuted":false})
                .to_string(),
        }];
        let continuation = Continuation::attach(&mut request, &responses[0], results)?;
        let mut second_transport = make(&config, Some(continuation))?;
        let second = budget::receive_budgeted(
            &mut ledger,
            &mut second_transport,
            &request,
            &config.role,
            &parent,
        )?;
        let success = second.error.is_none()
            && second.calls.len() == 1
            && matches!(&second.calls[0].reply,reasoning::Reply::Refusal{reason} if reason==&receipt);
        responses.push(second);
        if !success {
            return Err("provider_smoke_receipt_mismatch");
        }
        Ok(())
    })();
    Ok(
        json!({"schema":"brainiac-provider-live-result/v1","configuration":config_digest,"success":result.is_ok(),"diagnostic":result.err(),"smoke":smoke,"responses":responses,"budget":ledger.report()?,"actionsExecuted":false,"featureVerified":false}),
    )
}
