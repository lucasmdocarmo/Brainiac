use super::*;
/// A host-observed result. Construction does not execute or authorize any action.
pub struct ToolResult {
    pub call_id: String,
    pub output: String,
}
/// Opaque, request-bound follow-up. It can only be made from a normalized response;
/// its entire contents enter Request context before the next ledger reservation.
pub struct Continuation {
    request: Digest,
    route: Route,
    calls: Vec<Value>,
    results: Vec<ToolResult>,
    reasoning: Vec<ReasoningState>,
}
impl Continuation {
    pub fn attach(
        request: &mut reasoning::Request,
        response: &Response,
        results: Vec<ToolResult>,
    ) -> Result<Self> {
        if response.request != request.digest()?
            || response.error.is_some()
            || response.calls.is_empty()
            || response.calls.len() != results.len()
            || response.raw.len() != results.len()
        {
            return Err("provider_continuation_binding");
        }
        let mut calls = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for (call, raw) in response.calls.iter().zip(&response.raw) {
            let result = results
                .iter()
                .find(|r| r.call_id == call.id)
                .ok_or("provider_tool_result_missing")?;
            if !seen.insert(&result.call_id)
                || result.output.len() > 2048
                || result.output.contains('\0')
            {
                return Err("provider_tool_result_limit");
            }
            let frame = std::str::from_utf8(raw).map_err(|_| "invalid_provider_frame")?;
            calls.push(json!({"id":call.id,"name":tool_name(&call.tool),"arguments":{"frame":frame},"result":result.output}));
        }
        let context=json!({"schema":"brainiac-provider-tool-results/v1","previousRequest":response.request,"route":response.route,"reasoning":response.reasoning,"calls":calls}).to_string();
        if context.len() > 32768 || crate::snapshot::sensitive_bytes(context.as_bytes()) {
            return Err("provider_tool_result_limit");
        }
        let mut value = serde_json::to_value(&*request).map_err(|_| "invalid_reasoning_request")?;
        let mut rest = context.as_str();
        while !rest.is_empty() {
            let mut end = rest.len().min(4096);
            while !rest.is_char_boundary(end) {
                end -= 1;
            }
            value["context"]
                .as_array_mut()
                .ok_or("invalid_reasoning_request")?
                .push(Value::String(rest[..end].into()));
            rest = &rest[end..];
        }
        let next = reasoning::Request::read(
            serde_json::to_vec(&value)
                .map_err(|_| "invalid_reasoning_request")?
                .as_slice(),
        )?;
        let result = Self {
            request: next.digest()?,
            route: response.route.clone(),
            calls,
            results,
            reasoning: response.reasoning.clone(),
        };
        *request = next;
        Ok(result)
    }
    pub(super) fn apply(
        &self,
        payload: &mut Value,
        request: &reasoning::Request,
        route: &Route,
        api: Api,
    ) -> Result<()> {
        if request.digest()? != self.request || *route != self.route {
            return Err("provider_continuation_binding");
        }
        match api {
            Api::OpenAi => {
                let input = payload["input"]
                    .as_array_mut()
                    .ok_or("invalid_provider_payload")?;
                for (index, call) in self.calls.iter().enumerate() {
                    for state in self.reasoning.iter().filter(|s| s.before_call == index) {
                        input.push(json!({"type":"reasoning","id":state.id,"summary":[],"encrypted_content":state.encrypted_content}));
                    }
                    input.push(json!({"type":"function_call","call_id":call["id"],"name":call["name"],"arguments":call["arguments"].to_string()}));
                }
                for state in self
                    .reasoning
                    .iter()
                    .filter(|s| s.before_call == self.calls.len())
                {
                    input.push(json!({"type":"reasoning","id":state.id,"summary":[],"encrypted_content":state.encrypted_content}));
                }
                for result in &self.results {
                    input.push(json!({"type":"function_call_output","call_id":result.call_id,"output":result.output}));
                }
            }
            Api::Anthropic => {
                let messages = payload["messages"]
                    .as_array_mut()
                    .ok_or("invalid_provider_payload")?;
                let calls:Vec<_>=self.calls.iter().map(|c|json!({"type":"tool_use","id":c["id"],"name":c["name"],"input":c["arguments"]})).collect();
                let results:Vec<_>=self.results.iter().map(|r|json!({"type":"tool_result","tool_use_id":r.call_id,"content":r.output})).collect();
                messages.push(json!({"role":"assistant","content":calls}));
                messages.push(json!({"role":"user","content":results}));
            }
        }
        Ok(())
    }
}
