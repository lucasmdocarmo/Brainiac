use super::*;
use std::collections::BTreeMap;
struct Part {
    kind: String,
    text: String,
    text_done: bool,
    done: bool,
}
struct Item {
    id: String,
    kind: String,
    call_id: String,
    name: String,
    arguments: String,
    arguments_done: bool,
    parts: BTreeMap<usize, Part>,
    done: Option<Value>,
}
pub(super) struct Decoder {
    route: Route,
    id: Option<String>,
    sequence: Option<u64>,
    items: BTreeMap<usize, Item>,
    ended: bool,
}
impl Decoder {
    pub fn new(route: &Route) -> Self {
        Self {
            route: route.clone(),
            id: None,
            sequence: None,
            items: BTreeMap::new(),
            ended: false,
        }
    }
    fn response(&self, v: &Value) -> Result<()> {
        if Some(field(v, "id")?) != self.id.as_deref() || field(v, "model")? != self.route.model {
            return Err("provider_response_identity_changed");
        }
        Ok(())
    }
    fn item(&mut self, v: &Value) -> Result<&mut Item> {
        let item = self
            .items
            .get_mut(&index(v, "output_index")?)
            .ok_or("provider_unknown_output_item")?;
        if field(v, "item_id")? != item.id || item.done.is_some() {
            return Err("provider_output_item_mismatch");
        }
        Ok(item)
    }
    pub fn event(&mut self, v: Value, emit: &mut dyn FnMut(Event) -> Result<()>) -> Result<()> {
        if self.ended {
            return Err("provider_wire_after_terminal");
        }
        let seq = v
            .get("sequence_number")
            .and_then(Value::as_u64)
            .ok_or("provider_sequence_missing")?;
        if self.sequence.is_some_and(|old| seq <= old) {
            return Err("provider_sequence_regression");
        }
        self.sequence = Some(seq);
        let kind = field(&v, "type")?;
        if kind == "error" {
            self.ended = true;
            return failure(error_class(field(&v, "code")?), emit);
        }
        if kind == "response.created" {
            let r = &v["response"];
            if self.id.is_some()
                || field(r, "model")? != self.route.model
                || field(r, "status")? != "in_progress"
                || r["output"] != json!([])
            {
                return Err("provider_start_mismatch");
            }
            let id = field(r, "id")?;
            if !super::super::name(id) {
                return Err("invalid_provider_response_id");
            }
            self.id = Some(id.into());
            return Ok(());
        }
        if self.id.is_none() {
            return Err("provider_wire_start_missing");
        }
        match kind {
            "response.in_progress" => {
                self.response(&v["response"])?;
                if field(&v["response"], "status")? != "in_progress" {
                    return Err("provider_status_mismatch");
                }
            }
            "response.output_item.added" => {
                let n = index(&v, "output_index")?;
                let value = &v["item"];
                let id = field(value, "id")?;
                let kind = field(value, "type")?;
                if n != self.items.len()
                    || !super::super::name(id)
                    || self.items.values().any(|i| i.id == id)
                {
                    return Err("provider_duplicate_output_item");
                }
                let (call_id, name) = match kind {
                    "function_call" => {
                        let call = field(value, "call_id")?;
                        let name = field(value, "name")?;
                        let tool = tool_kind(name)?;
                        if !self.route.tools.contains(&tool)
                            || !field(value, "arguments")?.is_empty()
                            || !super::super::name(call)
                            || self.items.values().any(|i| i.call_id == call)
                        {
                            return Err("invalid_provider_function_call");
                        }
                        (call, name)
                    }
                    "message"
                        if field(value, "role")? == "assistant"
                            && value["content"] == json!([]) =>
                    {
                        ("", "")
                    }
                    "reasoning" if value["summary"] == json!([]) => ("", ""),
                    _ => return Err("unsupported_provider_output_item"),
                };
                self.items.insert(
                    n,
                    Item {
                        id: id.into(),
                        kind: kind.into(),
                        call_id: call_id.into(),
                        name: name.into(),
                        arguments: String::new(),
                        arguments_done: false,
                        parts: BTreeMap::new(),
                        done: None,
                    },
                );
            }
            "response.function_call_arguments.delta" => {
                let item = self.item(&v)?;
                if item.kind != "function_call" || item.arguments_done {
                    return Err("provider_arguments_state");
                }
                append(&mut item.arguments, field(&v, "delta")?)?;
            }
            "response.function_call_arguments.done" => {
                let item = self.item(&v)?;
                if item.kind != "function_call"
                    || item.arguments_done
                    || field(&v, "arguments")? != item.arguments
                {
                    return Err("provider_arguments_mismatch");
                }
                item.arguments_done = true;
            }
            "response.content_part.added" => {
                let item = self.item(&v)?;
                let n = index(&v, "content_index")?;
                let part = &v["part"];
                let kind = field(part, "type")?;
                if item.kind != "message"
                    || n != item.parts.len()
                    || !matches!(kind, "output_text" | "refusal")
                {
                    return Err("unsupported_provider_content_part");
                }
                let text = field(part, if kind == "refusal" { "refusal" } else { "text" })?;
                if !text.is_empty() {
                    return Err("provider_nonempty_initial_content");
                }
                item.parts.insert(
                    n,
                    Part {
                        kind: kind.into(),
                        text: String::new(),
                        text_done: false,
                        done: false,
                    },
                );
            }
            "response.output_text.delta"
            | "response.refusal.delta"
            | "response.output_text.done"
            | "response.refusal.done"
            | "response.content_part.done" => {
                let item = self.item(&v)?;
                let part = item
                    .parts
                    .get_mut(&index(&v, "content_index")?)
                    .ok_or("provider_unknown_content_part")?;
                if part.done {
                    return Err("provider_content_already_done");
                }
                if kind == "response.content_part.done" {
                    let p = &v["part"];
                    let key = if part.kind == "refusal" {
                        "refusal"
                    } else {
                        "text"
                    };
                    if !part.text_done
                        || field(p, "type")? != part.kind
                        || field(p, key)? != part.text
                    {
                        return Err("provider_content_mismatch");
                    }
                    part.done = true;
                } else {
                    let refusal = kind.starts_with("response.refusal.");
                    if refusal != (part.kind == "refusal") || part.text_done {
                        return Err("provider_content_type_mismatch");
                    }
                    if kind.ends_with(".delta") {
                        append(&mut part.text, field(&v, "delta")?)?;
                    } else {
                        if field(&v, if refusal { "refusal" } else { "text" })? != part.text {
                            return Err("provider_content_mismatch");
                        }
                        part.text_done = true;
                    }
                }
            }
            "response.output_item.done" => {
                let item = self
                    .items
                    .get_mut(&index(&v, "output_index")?)
                    .ok_or("provider_unknown_output_item")?;
                let value = &v["item"];
                if item.done.is_some()
                    || field(value, "id")? != item.id
                    || field(value, "type")? != item.kind
                {
                    return Err("provider_output_item_mismatch");
                }
                match item.kind.as_str() {
                    "function_call"
                        if item.arguments_done
                            && field(value, "call_id")? == item.call_id
                            && field(value, "name")? == item.name
                            && field(value, "arguments")? == item.arguments => {}
                    "message" => {
                        let content = value["content"]
                            .as_array()
                            .ok_or("invalid_provider_content")?;
                        if field(value, "role")? != "assistant" || content.len() != item.parts.len()
                        {
                            return Err("provider_content_mismatch");
                        }
                        for (n, p) in &item.parts {
                            if !p.done
                                || field(&content[*n], "type")? != p.kind
                                || field(
                                    &content[*n],
                                    if p.kind == "refusal" {
                                        "refusal"
                                    } else {
                                        "text"
                                    },
                                )? != p.text
                            {
                                return Err("provider_content_mismatch");
                            }
                        }
                    }
                    "reasoning" if value["summary"] == json!([]) => (),
                    _ => return Err("provider_incomplete_output_item"),
                }
                item.done = Some(value.clone());
            }
            "response.completed" | "response.failed" | "response.incomplete" => {
                let r = &v["response"];
                self.response(r)?;
                emit(Event::Usage {
                    usage: usage(&r["usage"])?,
                })?;
                self.ended = true;
                if kind != "response.completed" {
                    if field(r, "status")?
                        != if kind == "response.failed" {
                            "failed"
                        } else {
                            "incomplete"
                        }
                    {
                        return Err("provider_status_mismatch");
                    }
                    return failure(
                        if kind == "response.failed" {
                            error_class(r["error"]["code"].as_str().unwrap_or(""))
                        } else {
                            ErrorClass::InvalidRequest
                        },
                        emit,
                    );
                }
                if field(r, "status")? != "completed" {
                    return Err("provider_status_mismatch");
                }
                let output = r["output"].as_array().ok_or("invalid_provider_output")?;
                if output.len() != self.items.len()
                    || self
                        .items
                        .iter()
                        .any(|(n, i)| i.done.as_ref() != Some(&output[*n]))
                {
                    return Err("provider_terminal_output_mismatch");
                }
                let mut text = String::new();
                let mut refusal = String::new();
                let mut calls = 0;
                for item in self.items.values() {
                    if item.kind == "reasoning" {
                        let value = item
                            .done
                            .as_ref()
                            .ok_or("provider_incomplete_output_item")?;
                        emit(Event::ReasoningState {
                            state: ReasoningState {
                                id: item.id.clone(),
                                encrypted_content: field(value, "encrypted_content")?.into(),
                                before_call: calls,
                            },
                        })?;
                    }
                    if item.kind == "function_call" {
                        calls += 1;
                        emit_call(&item.call_id, &item.name, &item.arguments, emit)?;
                    }
                    for p in item.parts.values() {
                        append(
                            if p.kind == "refusal" {
                                &mut refusal
                            } else {
                                &mut text
                            },
                            &p.text,
                        )?;
                    }
                }
                if !refusal.is_empty() {
                    if calls > 0 {
                        return Err("ambiguous_provider_refusal");
                    }
                    emit(Event::Refusal { reason: refusal })?;
                    emit(Event::End {
                        reason: End::Refused,
                    })?;
                } else if calls > 0 {
                    emit(Event::End {
                        reason: End::ToolCalls,
                    })?;
                } else {
                    emit(Event::Text { delta: text })?;
                    emit(Event::End {
                        reason: End::Completed,
                    })?;
                }
            }
            _ => return Err("unsupported_openai_event"),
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
