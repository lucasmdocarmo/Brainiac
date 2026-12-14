//! Bounded SSE framing over arbitrary byte chunks; UTF-8 is checked after framing.
use crate::artifact_store::Result;
use serde_json::Value;

pub(super) struct Sse {
    pending: Vec<u8>,
    event: Option<String>,
    data: Vec<u8>,
    bytes: usize,
    events: usize,
    max_bytes: usize,
    max_events: usize,
}
impl Sse {
    pub fn new(max_bytes: usize, max_events: usize) -> Self {
        Self {
            pending: vec![],
            event: None,
            data: vec![],
            bytes: 0,
            events: 0,
            max_bytes,
            max_events,
        }
    }
    pub fn feed(&mut self, bytes: &[u8], emit: &mut dyn FnMut(Value) -> Result<()>) -> Result<()> {
        self.bytes = self
            .bytes
            .checked_add(bytes.len())
            .ok_or("provider_wire_limit")?;
        if self.bytes > self.max_bytes {
            return Err("provider_wire_limit");
        }
        for &byte in bytes {
            if byte != b'\n' {
                if self.pending.len() >= 131072 {
                    return Err("provider_sse_line_limit");
                }
                self.pending.push(byte);
                continue;
            }
            let mut line = std::mem::take(&mut self.pending);
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            if line.is_empty() {
                if self.data.is_empty() {
                    self.event = None;
                    continue;
                }
                self.events += 1;
                if self.events > self.max_events {
                    return Err("provider_wire_event_limit");
                }
                self.data.pop(); // joined data lines carry one final newline
                crate::protocol::check_depth(&self.data).map_err(|_| "provider_sse_json_depth")?;
                let value: Value =
                    serde_json::from_slice(&self.data).map_err(|_| "invalid_provider_sse_json")?;
                if let Some(event) = self.event.take()
                    && value.get("type").and_then(Value::as_str) != Some(event.as_str())
                {
                    return Err("provider_sse_event_mismatch");
                }
                self.data.clear();
                emit(value)?;
                continue;
            }
            let line = std::str::from_utf8(&line).map_err(|_| "invalid_provider_sse_utf8")?;
            if line.starts_with(':') {
                continue;
            }
            let (key, value) = line.split_once(':').unwrap_or((line, ""));
            let value = value.strip_prefix(' ').unwrap_or(value);
            match key {
                "event" if self.event.is_none() && value.len() <= 128 => {
                    self.event = Some(value.into())
                }
                "data" => {
                    if self.data.len() + value.len() + 1 > 131072 {
                        return Err("provider_sse_event_limit");
                    }
                    self.data.extend_from_slice(value.as_bytes());
                    self.data.push(b'\n');
                }
                "id" => (), // no reconnect or Last-Event-ID behavior
                _ => return Err("unsupported_provider_sse_field"),
            }
        }
        Ok(())
    }
    pub fn finish(&self) -> Result<()> {
        if !self.pending.is_empty() || !self.data.is_empty() || self.event.is_some() {
            return Err("provider_sse_truncated");
        }
        Ok(())
    }
}
