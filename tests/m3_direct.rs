#![cfg(unix)]
use brainiac_core::{
    control::Control,
    provider::{direct::*, *},
    reasoning,
};
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};
fn request() -> reasoning::Request {
    reasoning::Request::read(include_bytes!("../examples/providers/request.json").as_slice())
        .unwrap()
}
fn route(provider: &str) -> Route {
    Route {
        provider: provider.into(),
        model: "test-model".into(),
        tools: vec![Tool::StructuredReply],
    }
}
fn options() -> Options {
    serde_json::from_slice(include_bytes!("../examples/providers/http-options.json")).unwrap()
}
fn control(cancel: &AtomicBool) -> Control<'_> {
    Control {
        cancel,
        deadline: Instant::now() + Duration::from_secs(5),
    }
}
fn wire(provider: &str, mode: &str) -> Vec<u8> {
    fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("examples/providers/wire/{provider}-{mode}.sse")),
    )
    .unwrap()
}
fn events(bytes: &[u8]) -> Vec<Value> {
    String::from_utf8_lossy(bytes)
        .lines()
        .filter_map(|l| l.strip_prefix("data: "))
        .map(|s| serde_json::from_str(s).unwrap())
        .collect()
}
fn encode(events: &[Value]) -> Vec<u8> {
    events
        .iter()
        .map(|v| format!("event: {}\ndata: {}\n\n", v["type"].as_str().unwrap(), v))
        .collect::<String>()
        .into_bytes()
}
fn decode(provider: &str, bytes: &[u8]) -> Result<Response, &'static str> {
    let cancel = AtomicBool::new(false);
    replay(
        bytes,
        &request(),
        &route(provider),
        &options(),
        &control(&cancel),
    )
}
#[test]
fn both_wire_protocols_replay_fragmented_client_calls_and_observed_usage() {
    for provider in ["openai", "anthropic"] {
        let response = decode(provider, &wire(provider, "tools")).unwrap();
        assert_eq!(response.calls.len(), 1);
        assert_eq!(response.calls[0].id, "call_fixture");
        assert_eq!(response.usage.input_tokens, Some(23));
        assert_eq!(response.usage.output_tokens, Some(17));
        assert_eq!(response.usage.cost_microunits, None);
        assert!(matches!(
            reasoning::decode_reply(&response.single_reply().unwrap(), &request()).unwrap(),
            reasoning::Reply::Refusal { .. }
        ));
        assert_eq!(response.reasoning.len(), usize::from(provider == "openai"));
        let text = decode(provider, &wire(provider, "text")).unwrap();
        assert!(text.reply.is_some());
    }
}
#[test]
fn requests_use_only_native_client_tools_and_explicit_model_limits() {
    for provider in ["openai", "anthropic"] {
        let r = request();
        let p = payload(&r, &route(provider), &options()).unwrap();
        assert_eq!(p["model"], "test-model");
        assert_eq!(p["stream"], true);
        assert_eq!(p["tools"].as_array().unwrap().len(), 1);
        assert_eq!(p["tools"][0]["name"], "brainiac_reply");
        assert!(!p.to_string().contains("api_key"));
        assert!(p.get("temperature").is_none());
        if provider == "openai" {
            assert_eq!(p["store"], false);
            assert_eq!(p["parallel_tool_calls"], false);
            assert_eq!(p["max_output_tokens"], 1024);
        } else {
            assert_eq!(p["max_tokens"], 1024);
            assert_eq!(p["tool_choice"]["disable_parallel_tool_use"], true);
        }
    }
    let mut o = options();
    o.anthropic_version = "invalid".into();
    assert!(o.validate().is_err());
}
#[test]
fn tool_results_are_bound_to_validated_calls_and_actual_followup_request() {
    for provider in ["openai", "anthropic"] {
        let response = decode(provider, &wire(provider, "tools")).unwrap();
        let mut r = request();
        let before = r.digest().unwrap();
        assert!(Continuation::attach(&mut r, &response, vec![]).is_err());
        assert_eq!(r.digest().unwrap(), before);
        let continuation = Continuation::attach(
            &mut r,
            &response,
            vec![ToolResult {
                call_id: "call_fixture".into(),
                output: "Validated refusal; no action executed".into(),
            }],
        )
        .unwrap();
        assert_ne!(r.digest().unwrap(), before);
        assert!(r.context.join("").contains("call_fixture"));
        let _connector = Direct::new(options())
            .unwrap()
            .with_continuation(continuation);
        // Untrusted context carrying the same JSON is ordinary data unless a host installs the opaque continuation.
        let p = payload(&r, &route(provider), &options()).unwrap();
        let list = if provider == "openai" {
            "input"
        } else {
            "messages"
        };
        assert_eq!(p[list].as_array().unwrap().len(), 1);
    }
}
#[test]
fn provider_limits_refusals_and_rate_limits_never_release_partial_proposals() {
    for provider in ["openai", "anthropic"] {
        let r = decode(provider, &wire(provider, "rate-limit")).unwrap();
        assert_eq!(r.error, Some(ErrorClass::RateLimited));
        assert!(r.calls.is_empty());
        let r = decode(
            provider,
            &wire(
                provider,
                if provider == "openai" {
                    "incomplete"
                } else {
                    "truncated"
                },
            ),
        )
        .unwrap();
        assert_eq!(r.error, Some(ErrorClass::InvalidRequest));
        assert!(r.calls.is_empty());
        assert_eq!(r.usage.output_tokens, Some(128));
        let bytes = wire(provider, "tools");
        assert!(decode(provider, &bytes[..bytes.len() - 1]).is_err());
        let mut list = events(&bytes);
        list.pop();
        assert!(decode(provider, &encode(&list)).is_err());
        let mut list = events(&bytes);
        list.push(list.last().unwrap().clone());
        assert!(decode(provider, &encode(&list)).is_err());
    }
}
#[test]
fn forged_model_unknown_hosted_tools_duplicate_ids_and_terminal_drift_fail() {
    for provider in ["openai", "anthropic"] {
        let bytes = String::from_utf8(wire(provider, "tools")).unwrap();
        for bad in [
            bytes.replace("test-model", "different-model"),
            bytes.replace("brainiac_reply", "web_search"),
            bytes.replace("call_fixture", "invalid call"),
        ] {
            assert!(
                decode(provider, bad.as_bytes()).is_err(),
                "provider: {provider}"
            );
        }
        let mut list = events(bytes.as_bytes());
        if provider == "openai" {
            list.last_mut().unwrap()["response"]["output"][1]["arguments"] = json!("{}");
        } else {
            let e = list
                .iter_mut()
                .find(|v| v["type"] == "content_block_start" && v["index"] == 1)
                .unwrap();
            e["content_block"]["type"] = json!("server_tool_use");
        }
        assert!(decode(provider, &encode(&list)).is_err());
    }
    let mut list = events(&wire("openai", "tools"));
    list[1]["sequence_number"] = json!(0);
    assert!(decode("openai", &encode(&list)).is_err());
    let mut list = events(&wire("anthropic", "tools"));
    let e = list
        .iter_mut()
        .find(|v| v["type"] == "message_delta")
        .unwrap();
    e["usage"]["output_tokens"] = json!(0);
    assert!(decode("anthropic", &encode(&list)).is_err());
}
#[test]
fn wire_size_event_depth_utf8_and_cancellation_limits_are_enforced() {
    for provider in ["openai", "anthropic"] {
        let bytes = wire(provider, "tools");
        let cancel = AtomicBool::new(false);
        let r = request();
        let route = route(provider);
        let mut o = options();
        o.max_wire_events = 1;
        assert!(replay(&bytes, &r, &route, &o, &control(&cancel)).is_err());
        o = options();
        o.max_wire_bytes = 1024;
        assert!(replay(&bytes, &r, &route, &o, &control(&cancel)).is_err());
        assert!(decode(provider, b"event: ping\ndata: \xff\n\n").is_err());
        assert!(decode(provider, b"event: other\ndata: {\"type\":\"ping\"}\n\n").is_err());
        cancel.store(true, std::sync::atomic::Ordering::Release);
        assert_eq!(
            replay(&bytes, &r, &route, &options(), &control(&cancel)).err(),
            Some("reasoning_cancelled")
        );
    }
}

#[test]
fn cli_wire_replay_and_http_schemas_match_checked_in_contracts() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for provider in ["openai", "anthropic"] {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_brainiac"))
            .current_dir(root)
            .args([
                "provider",
                "wire-replay",
                "--file",
                &format!("examples/providers/wire/{provider}-tools.sse"),
                "--request",
                "examples/providers/request.json",
                "--route",
                &format!("examples/providers/{provider}-route.json"),
                "--config",
                "examples/providers/http-options.json",
            ])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(v["calls"][0]["id"], "call_fixture");
    }
    for (command, file) in [
        ("http-schema", "provider-http-v1.json"),
        ("live-schema", "provider-live-v1.json"),
        ("schema", "provider-events-v1.json"),
    ] {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_brainiac"))
            .args(["provider", command])
            .output()
            .unwrap();
        assert!(out.status.success());
        assert_eq!(
            serde_json::from_slice::<Value>(&out.stdout).unwrap(),
            serde_json::from_slice::<Value>(&fs::read(root.join("schemas").join(file)).unwrap())
                .unwrap()
        );
    }
}
#[test]
fn live_cli_requires_host_roots_and_explicit_egress_before_resolving_keys() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    for name in ["ledger", "vault", "project"] {
        fs::create_dir(root.join(name)).unwrap();
    }
    let mut config: Value = serde_json::from_slice(include_bytes!(
        "../examples/providers/openai-live.template.json"
    ))
    .unwrap();
    config["ledgerRoot"] = json!(root.join("ledger"));
    config["vaultRoot"] = json!(root.join("vault"));
    config["excludedRoots"] = json!([root.join("project")]);
    let file = root.join("config.json");
    fs::write(&file, config.to_string()).unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_brainiac"))
        .args(["provider", "smoke", "--file"])
        .arg(&file)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("provider_egress_denied"));
    assert!(fs::read_dir(root.join("ledger")).unwrap().next().is_none());
    let untrusted = root.join("project/config.json");
    fs::write(&untrusted, config.to_string()).unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_brainiac"))
        .args(["provider", "smoke", "--file"])
        .arg(untrusted)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("untrusted_provider_host_input"));
    config["budget"]["limits"]["maxRequests"] = json!(3);
    let c = live::LiveConfig::read(config.to_string().as_bytes()).unwrap();
    assert!(live::smoke_request(&c).is_err());
}

#[test]
fn parallel_wire_calls_remain_proposals_and_duplicate_call_ids_are_refused() {
    for provider in ["openai", "anthropic"] {
        let mut list = events(&wire(provider, "tools"));
        let arguments = if provider == "openai" {
            list.last().unwrap()["response"]["output"][1]["arguments"]
                .as_str()
                .unwrap()
                .to_owned()
        } else {
            list.iter()
                .filter(|v| v["type"] == "content_block_delta" && v["index"] == 1)
                .map(|v| v["delta"]["partial_json"].as_str().unwrap())
                .collect::<String>()
        };
        if provider == "openai" {
            let mut terminal = list.pop().unwrap();
            let item = json!({"id":"fc_second","type":"function_call","call_id":"call_second","name":"brainiac_reply","arguments":arguments,"status":"completed"});
            let mut initial = item.clone();
            initial["arguments"] = json!("");
            initial["status"] = json!("in_progress");
            list.extend([json!({"type":"response.output_item.added","output_index":2,"item":initial}),json!({"type":"response.function_call_arguments.delta","output_index":2,"item_id":"fc_second","delta":arguments}),json!({"type":"response.function_call_arguments.done","output_index":2,"item_id":"fc_second","arguments":arguments}),json!({"type":"response.output_item.done","output_index":2,"item":item})]);
            terminal["response"]["output"]
                .as_array_mut()
                .unwrap()
                .push(item);
            list.push(terminal);
            for (n, v) in list.iter_mut().enumerate() {
                v["sequence_number"] = json!(n);
            }
        } else {
            let at = list
                .iter()
                .position(|v| v["type"] == "message_delta")
                .unwrap();
            list.splice(at..at,[json!({"type":"content_block_start","index":2,"content_block":{"type":"tool_use","id":"call_second","name":"brainiac_reply","input":{}}}),json!({"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":arguments}}),json!({"type":"content_block_stop","index":2})]);
        }
        let bytes = encode(&list);
        let result = decode(provider, &bytes).unwrap();
        assert_eq!(result.calls.len(), 2);
        assert_eq!(
            result.single_reply().err(),
            Some("provider_parallel_requires_host_scheduling")
        );
        let duplicate = String::from_utf8(bytes)
            .unwrap()
            .replace("call_second", "call_fixture");
        assert!(decode(provider, duplicate.as_bytes()).is_err());
    }
}
#[test]
fn missing_usage_stays_unknown_and_negative_observations_are_rejected() {
    for provider in ["openai", "anthropic"] {
        let mut list = events(&wire(provider, "tools"));
        for e in &mut list {
            if provider == "openai" && e["type"] == "response.completed" {
                e["response"]["usage"] = Value::Null;
            } else if e["type"] == "message_start" {
                e["message"]["usage"] = Value::Null;
            } else if e["type"] == "message_delta" {
                e["usage"] = Value::Null;
            }
        }
        let result = decode(provider, &encode(&list)).unwrap();
        assert_eq!(result.usage.input_tokens, None);
        assert_eq!(result.usage.output_tokens, None);
        assert_eq!(result.usage.cost_microunits, None);
        if provider == "openai" {
            list.last_mut().unwrap()["response"]["usage"] = json!({"output_tokens":-1});
        } else {
            list.iter_mut()
                .find(|e| e["type"] == "message_delta")
                .unwrap()["usage"] = json!({"output_tokens":-1});
        }
        assert!(decode(provider, &encode(&list)).is_err());
    }
}
