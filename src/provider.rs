//! Provider-neutral, proposal-only transport boundary. No network implementation here.
use crate::{
    artifact_store::Result, control::Control, policy, protocol::records::Digest, reasoning,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const VERSION: &str = "brainiac-provider/v1";
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Tool {
    Action,
    StructuredReply,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Route {
    pub provider: String,
    pub model: String,
    pub tools: Vec<Tool>,
}
impl Route {
    pub fn validate(&self) -> Result<()> {
        if !name(&self.provider)
            || !name(&self.model)
            || crate::snapshot::sensitive_bytes(self.provider.as_bytes())
            || crate::snapshot::sensitive_bytes(self.model.as_bytes())
            || self.tools.is_empty()
            || self.tools.len() > 2
            || self.tools.iter().collect::<BTreeSet<_>>().len() != self.tools.len()
        {
            return Err("invalid_provider_route");
        }
        Ok(())
    }
}
fn name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-:/".contains(&c))
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Usage {
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    /// Provider-observed cost only. No local price or inferred conversion.
    pub cost_microunits: Option<u64>,
    pub currency: Option<String>,
}
impl Usage {
    fn validate(&self) -> Result<()> {
        if self.cost_microunits.is_some() != self.currency.is_some()
            || self
                .currency
                .as_ref()
                .is_some_and(|s| s.len() != 3 || !s.bytes().all(|b| b.is_ascii_uppercase()))
        {
            return Err("invalid_provider_usage");
        }
        Ok(())
    }
    fn advance(&self, next: &Self) -> Result<()> {
        next.validate()?;
        for (a, b) in [
            (self.input_tokens, next.input_tokens),
            (self.output_tokens, next.output_tokens),
            (self.cost_microunits, next.cost_microunits),
        ] {
            if a.is_some_and(|a| b.is_none_or(|b| b < a)) {
                return Err("provider_usage_regression");
            }
        }
        if self.currency.is_some() && self.currency != next.currency {
            return Err("provider_currency_changed");
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ErrorClass {
    RateLimited,
    Unavailable,
    Authentication,
    InvalidRequest,
    Disconnected,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum End {
    Completed,
    ToolCalls,
    Refused,
    Failed,
}
/// Opaque provider state only; no readable chain of thought or execution authority.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ReasoningState {
    pub id: String,
    pub encrypted_content: String,
    pub before_call: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "event", deny_unknown_fields, rename_all = "snake_case")]
pub enum Event {
    Start {
        request: String,
        provider: String,
        model: String,
    },
    ReasoningState {
        state: ReasoningState,
    },
    Text {
        delta: String,
    },
    ToolStart {
        id: String,
        tool: Tool,
    },
    ToolDelta {
        id: String,
        delta: String,
    },
    ToolEnd {
        id: String,
    },
    Usage {
        usage: Usage,
    },
    Refusal {
        reason: String,
    },
    Error {
        class: ErrorClass,
    },
    End {
        reason: End,
    },
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Call {
    pub id: String,
    pub tool: Tool,
    pub reply: reasoning::Reply,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Response {
    pub schema: &'static str,
    pub request: Digest,
    pub route: Route,
    pub usage: Usage,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reasoning: Vec<ReasoningState>,
    pub output_bytes: usize,
    pub calls: Vec<Call>,
    pub reply: Option<reasoning::Reply>,
    pub termination: End,
    pub error: Option<ErrorClass>,
    #[serde(skip)]
    raw: Vec<Vec<u8>>,
}
struct PartialCall {
    tool: Tool,
    bytes: String,
    ended: bool,
}
/// A stream is unpublished until a matching terminal event and transport EOF.
/// Any parsing/limit error poisons it; a caller cannot ignore an error then finish.
pub struct Stream<'a> {
    request: &'a reasoning::Request,
    route: &'a Route,
    limit: usize,
    bytes: usize,
    events: usize,
    started: bool,
    poisoned: bool,
    text: String,
    calls: BTreeMap<String, PartialCall>,
    order: Vec<String>,
    usage: Usage,
    reasoning: Vec<ReasoningState>,
    refusal: Option<String>,
    error: Option<ErrorClass>,
    end: Option<End>,
}
impl<'a> Stream<'a> {
    pub fn new(request: &'a reasoning::Request, route: &'a Route, limit: usize) -> Result<Self> {
        request.digest()?;
        route.validate()?;
        if limit == 0 || limit > 65536 {
            return Err("invalid_provider_output_limit");
        }
        Ok(Self {
            request,
            route,
            limit,
            bytes: 0,
            events: 0,
            started: false,
            poisoned: false,
            text: String::new(),
            calls: BTreeMap::new(),
            order: vec![],
            usage: Usage::default(),
            reasoning: vec![],
            refusal: None,
            error: None,
            end: None,
        })
    }
    pub fn push(&mut self, event: Event, control: &Control<'_>) -> Result<()> {
        if self.poisoned {
            return Err("provider_stream_poisoned");
        }
        let result = self.accept(event, control);
        if result.is_err() {
            self.poisoned = true;
        }
        result
    }
    fn accept(&mut self, event: Event, control: &Control<'_>) -> Result<()> {
        control.check()?;
        self.events += 1;
        let encoded = serde_json::to_vec(&event).map_err(|_| "invalid_provider_event")?;
        self.bytes = self
            .bytes
            .checked_add(encoded.len())
            .ok_or("provider_output_limit")?;
        if self.events > 1024 || self.bytes > self.limit {
            return Err("provider_output_limit");
        }
        if crate::snapshot::sensitive_bytes(&encoded) {
            return Err("sensitive_provider_output");
        }
        if self.end.is_some() {
            return Err("provider_event_after_terminal");
        }
        if self.error.is_some()
            && !matches!(
                event,
                Event::Usage { .. }
                    | Event::End {
                        reason: End::Failed
                    }
            )
        {
            return Err("provider_event_after_error");
        }
        match event {
            Event::Start {
                request,
                provider,
                model,
            } => {
                if self.started
                    || request != self.request.digest()?.as_str()
                    || provider != self.route.provider
                    || model != self.route.model
                {
                    return Err("provider_start_mismatch");
                }
                self.started = true;
            }
            _ if !self.started => return Err("provider_start_missing"),
            Event::Text { delta } => {
                if !self.calls.is_empty() || self.refusal.is_some() {
                    return Err("ambiguous_provider_output");
                }
                self.text.push_str(&delta);
            }
            Event::ToolStart { id, tool } => {
                if !name(&id)
                    || self.calls.len() >= 16
                    || self.calls.contains_key(&id)
                    || !self.route.tools.contains(&tool)
                    || !self.text.is_empty()
                    || self.refusal.is_some()
                {
                    return Err("invalid_provider_tool_start");
                }
                self.order.push(id.clone());
                self.calls.insert(
                    id,
                    PartialCall {
                        tool,
                        bytes: String::new(),
                        ended: false,
                    },
                );
            }
            Event::ToolDelta { id, delta } => {
                let c = self.calls.get_mut(&id).ok_or("provider_unknown_call")?;
                if c.ended {
                    return Err("provider_call_already_ended");
                }
                c.bytes.push_str(&delta);
            }
            Event::ToolEnd { id } => {
                let c = self.calls.get_mut(&id).ok_or("provider_unknown_call")?;
                if c.ended {
                    return Err("provider_call_already_ended");
                }
                c.ended = true;
            }
            Event::ReasoningState { state } => {
                if self.route.provider != "openai"
                    || !name(&state.id)
                    || state.encrypted_content.is_empty()
                    || state.encrypted_content.len() > 32768
                    || state.before_call != self.order.len()
                    || self.reasoning.len() >= 16
                    || self.reasoning.iter().any(|s| s.id == state.id)
                {
                    return Err("invalid_provider_reasoning_state");
                }
                self.reasoning.push(state);
            }
            Event::Usage { usage } => {
                self.usage.advance(&usage)?;
                self.usage = usage;
            }
            Event::Refusal { reason } => {
                if reason.trim().is_empty()
                    || reason.len() > 2048
                    || self.refusal.is_some()
                    || !self.text.is_empty()
                    || !self.calls.is_empty()
                {
                    return Err("invalid_provider_refusal");
                }
                self.refusal = Some(reason);
            }
            Event::Error { class } => {
                self.error = Some(class);
            }
            Event::End { reason } => {
                self.end = Some(reason);
            }
        }
        Ok(())
    }
    pub fn finish(self, control: &Control<'_>) -> Result<Response> {
        control.check()?;
        if self.poisoned {
            return Err("provider_stream_poisoned");
        }
        let end = self.end.ok_or("provider_terminal_missing")?;
        let mut response = Response {
            schema: VERSION,
            request: self.request.digest()?,
            route: self.route.clone(),
            usage: self.usage,
            reasoning: vec![],
            output_bytes: self.bytes,
            calls: vec![],
            reply: None,
            termination: end,
            error: self.error,
            raw: vec![],
        };
        if end == End::Failed {
            if self.error.is_none() {
                return Err("provider_error_missing");
            }
            return Ok(response); // Never expose partial proposals after a failed stream.
        }
        if self.error.is_some() {
            return Err("provider_terminal_mismatch");
        }
        response.reasoning = self.reasoning;
        match end {
            End::Completed
                if !self.text.is_empty() && self.calls.is_empty() && self.refusal.is_none() =>
            {
                let bytes = self.text.into_bytes();
                let reply = reasoning::decode_reply(&bytes, self.request)?;
                ensure_tool(&reply, self.route)?;
                response.reply = Some(reply);
                response.raw.push(bytes);
            }
            End::ToolCalls
                if !self.calls.is_empty() && self.text.is_empty() && self.refusal.is_none() =>
            {
                let mut actions = BTreeSet::new();
                for id in self.order {
                    let c = &self.calls[&id];
                    if !c.ended {
                        return Err("provider_call_incomplete");
                    }
                    let reply = reasoning::decode_reply(c.bytes.as_bytes(), self.request)?;
                    if matches!(reply, reasoning::Reply::Proposal(_)) != (c.tool == Tool::Action) {
                        return Err("provider_tool_reply_mismatch");
                    }
                    if let reasoning::Reply::Proposal(ref p) = reply
                        && !actions.insert(p.id.as_str().to_owned())
                    {
                        return Err("provider_duplicate_action");
                    }
                    response.calls.push(Call {
                        id,
                        tool: c.tool.clone(),
                        reply,
                    });
                    response.raw.push(c.bytes.as_bytes().to_vec());
                }
            }
            End::Refused if self.refusal.is_some() => {
                let reason = self.refusal.unwrap();
                let bytes=serde_json::to_vec(&serde_json::json!({"schema":reasoning::REPLY_VERSION,"body":{"refusal":{"reason":reason}}})).map_err(|_|"invalid_provider_refusal")?;
                response.reply = Some(reasoning::decode_reply(&bytes, self.request)?);
                response.raw.push(bytes);
            }
            _ => return Err("provider_terminal_mismatch"),
        }
        if response
            .raw
            .iter()
            .any(|bytes| crate::snapshot::sensitive_bytes(bytes))
        {
            return Err("sensitive_provider_output");
        }
        Ok(response)
    }
}
fn ensure_tool(reply: &reasoning::Reply, route: &Route) -> Result<()> {
    let tool = if matches!(reply, reasoning::Reply::Proposal(_)) {
        Tool::Action
    } else {
        Tool::StructuredReply
    };
    if !route.tools.contains(&tool) {
        return Err("provider_tool_not_permitted");
    }
    Ok(())
}

/// Adapter must emit exactly one stream, poll cancellation, drain before return,
/// and return only after EOF. No implicit reconnect/retry; the host budgets a new
/// request. Credential-capable adapters use security::Guarded; HTTP implementations follow separately.
pub trait Transport {
    /// Buffered wrappers override this to enforce the host limit while collecting,
    /// rather than waiting until they replay events to the outer assembler.
    fn stream_bounded(
        &mut self,
        request: &reasoning::Request,
        route: &Route,
        limit: usize,
        control: &Control<'_>,
        emit: &mut dyn FnMut(Event) -> Result<()>,
    ) -> Result<()> {
        let _ = limit;
        self.stream(request, route, control, emit)
    }
    /// Local checks only: no network or external effects. Called before ledger serialization.
    fn preflight(
        &mut self,
        _: &reasoning::Request,
        route: &Route,
        control: &Control<'_>,
    ) -> Result<()> {
        control.check()?;
        route.validate()
    }
    fn stream(
        &mut self,
        request: &reasoning::Request,
        route: &Route,
        control: &Control<'_>,
        emit: &mut dyn FnMut(Event) -> Result<()>,
    ) -> Result<()>;
}
pub fn receive(
    transport: &mut impl Transport,
    request: &reasoning::Request,
    route: &Route,
    limit: usize,
    control: &Control<'_>,
) -> Result<Response> {
    control.check()?;
    transport.preflight(request, route, control)?;
    let mut stream = Stream::new(request, route, limit)?;
    transport.stream_bounded(request, route, limit, control, &mut |event| {
        stream.push(event, control)
    })?;
    stream.finish(control)
}
impl Response {
    /// The current supervisor admits one proposal per turn. Parallel proposals
    /// can be inspected but are never silently executed or discarded.
    pub fn single_reply(&self) -> Result<Vec<u8>> {
        if self.error.is_some() {
            return Err("provider_request_failed");
        }
        if self.raw.len() != 1 {
            return Err("provider_parallel_requires_host_scheduling");
        }
        Ok(self.raw[0].clone())
    }
}
pub struct Backend<T> {
    pub transport: T,
    pub route: Route,
    pub output_limit: usize,
    pub last_response: Option<Response>,
}
impl<T: Transport> reasoning::Backend for Backend<T> {
    fn generate(&mut self, request: &reasoning::Request, control: &Control<'_>) -> Result<Vec<u8>> {
        self.last_response = None;
        let response = receive(
            &mut self.transport,
            request,
            &self.route,
            self.output_limit,
            control,
        )?;
        let result = response.single_reply();
        self.last_response = Some(response);
        result
    }
}
/// Offline conformance transport. This type cannot connect to a provider.
#[derive(Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Fixture {
    pub api_version: String,
    pub events: Vec<Event>,
}
impl Fixture {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > 262144 || crate::protocol::check_depth(bytes).is_err() {
            return Err("provider_fixture_limit");
        }
        let f: Self = serde_json::from_slice(bytes).map_err(|_| "invalid_provider_fixture")?;
        if f.api_version != VERSION || f.events.len() > 1024 {
            return Err("invalid_provider_fixture");
        }
        Ok(f)
    }
}
impl Transport for Fixture {
    fn stream(
        &mut self,
        _: &reasoning::Request,
        _: &Route,
        control: &Control<'_>,
        emit: &mut dyn FnMut(Event) -> Result<()>,
    ) -> Result<()> {
        for event in &self.events {
            control.check()?;
            emit(event.clone())?;
        }
        Ok(())
    }
}
pub fn route_digest(route: &Route) -> Result<String> {
    route.validate()?;
    Ok(policy::hash(route))
}

pub mod budget;

pub mod security;

pub mod direct;
