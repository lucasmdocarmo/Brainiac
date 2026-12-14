use super::*;
use std::collections::BTreeMap;
struct Block {
    kind: String,
    id: String,
    name: String,
    data: String,
    done: bool,
}
pub(super) struct Decoder {
    route: Route,
    started: bool,
    ended: bool,
    stop: Option<String>,
    blocks: BTreeMap<usize, Block>,
    usage: Usage,
}
impl Decoder {
    pub fn new(route: &Route) -> Self {
        Self {
            route: route.clone(),
            started: false,
            ended: false,
            stop: None,
            blocks: BTreeMap::new(),
            usage: Usage::default(),
        }
    }
    pub fn event(&mut self, v: Value, emit: &mut dyn FnMut(Event) -> Result<()>) -> Result<()> {
        if self.ended {
            return Err("provider_wire_after_terminal");
        }
        let kind = field(&v, "type")?;
        if kind == "ping" {
            return Ok(());
        }
        if kind == "error" {
            self.ended = true;
            return failure(error_class(field(&v["error"], "type")?), emit);
        }
        if kind == "message_start" {
            let m = &v["message"];
            if self.started
                || field(m, "type")? != "message"
                || field(m, "role")? != "assistant"
                || field(m, "model")? != self.route.model
                || m["content"] != json!([])
                || !super::super::name(field(m, "id")?)
            {
                return Err("provider_start_mismatch");
            }
            self.usage = usage(&m["usage"])?;
            self.started = true;
            return Ok(());
        }
        if !self.started {
            return Err("provider_wire_start_missing");
        }
        if self.stop.is_some() && kind != "message_stop" {
            return Err("provider_event_after_stop_reason");
        }
        match kind {
            "content_block_start" => {
                let n = index(&v, "index")?;
                let value = &v["content_block"];
                let kind = field(value, "type")?;
                if n != self.blocks.len() {
                    return Err("provider_duplicate_content_block");
                }
                let (id, name) = match kind {
                    "tool_use" => {
                        let name = field(value, "name")?;
                        let id = field(value, "id")?;
                        if !self.route.tools.contains(&tool_kind(name)?)
                            || !super::super::name(id)
                            || self.blocks.values().any(|b| b.id == id)
                            || value["input"] != json!({})
                        {
                            return Err("invalid_provider_tool_start");
                        }
                        (id, name)
                    }
                    "text" if field(value, "text")?.is_empty() => ("", ""),
                    _ => return Err("unsupported_anthropic_block"),
                };
                self.blocks.insert(
                    n,
                    Block {
                        kind: kind.into(),
                        id: id.into(),
                        name: name.into(),
                        data: String::new(),
                        done: false,
                    },
                );
            }
            "content_block_delta" => {
                let b = self
                    .blocks
                    .get_mut(&index(&v, "index")?)
                    .ok_or("provider_unknown_content_block")?;
                if b.done {
                    return Err("provider_content_already_done");
                }
                let d = &v["delta"];
                let key = match (b.kind.as_str(), field(d, "type")?) {
                    ("text", "text_delta") => "text",
                    ("tool_use", "input_json_delta") => "partial_json",
                    _ => return Err("unsupported_anthropic_delta"),
                };
                append(&mut b.data, field(d, key)?)?;
            }
            "content_block_stop" => {
                let b = self
                    .blocks
                    .get_mut(&index(&v, "index")?)
                    .ok_or("provider_unknown_content_block")?;
                if b.done {
                    return Err("provider_content_already_done");
                }
                b.done = true;
            }
            "message_delta" => {
                if self.blocks.values().any(|b| !b.done) {
                    return Err("provider_incomplete_content_block");
                }
                let next = usage(&v["usage"])?;
                if let Some(n) = next.input_tokens {
                    if self.usage.input_tokens.is_some_and(|old| n < old) {
                        return Err("provider_usage_regression");
                    }
                    self.usage.input_tokens = Some(n);
                }
                if let Some(n) = next.output_tokens {
                    if self.usage.output_tokens.is_some_and(|old| n < old) {
                        return Err("provider_usage_regression");
                    }
                    self.usage.output_tokens = Some(n);
                }
                self.stop = Some(field(&v["delta"], "stop_reason")?.into());
            }
            "message_stop" => {
                let stop = self.stop.as_deref().ok_or("provider_stop_reason_missing")?;
                self.ended = true;
                emit(Event::Usage {
                    usage: self.usage.clone(),
                })?;
                if !matches!(stop, "tool_use" | "end_turn" | "refusal") {
                    return failure(ErrorClass::InvalidRequest, emit);
                }
                let calls = self
                    .blocks
                    .values()
                    .filter(|b| b.kind == "tool_use")
                    .count();
                if (stop == "tool_use") != (calls > 0) {
                    return Err("provider_stop_reason_mismatch");
                }
                if stop == "refusal" {
                    emit(Event::Refusal {
                        reason: "Provider refused the request".into(),
                    })?;
                    return emit(Event::End {
                        reason: End::Refused,
                    });
                }
                if calls > 0 {
                    for b in self.blocks.values().filter(|b| b.kind == "tool_use") {
                        emit_call(&b.id, &b.name, &b.data, emit)?;
                    }
                    emit(Event::End {
                        reason: End::ToolCalls,
                    })?;
                } else {
                    let mut text = String::new();
                    for b in self.blocks.values() {
                        append(&mut text, &b.data)?;
                    }
                    emit(Event::Text { delta: text })?;
                    emit(Event::End {
                        reason: End::Completed,
                    })?;
                }
            }
            _ => return Err("unsupported_anthropic_event"),
        }
        Ok(())
    }
    pub fn finish(&self) -> Result<()> {
        if !self.ended {
            return Err("provider_wire_terminal_missing");
        }
        Ok(())
    }
}
