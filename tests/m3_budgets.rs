#![cfg(unix)]
use brainiac_core::{
    control::Control,
    provider::{budget::*, *},
    reasoning::{self, Backend as _},
};
use serde_json::json;
use std::{
    collections::BTreeMap,
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};
fn request() -> reasoning::Request {
    reasoning::Request::read(json!({"apiVersion":reasoning::REQUEST_VERSION,"run":"run:budget","task":"task:implement","candidate":"0".repeat(64),"configuration":"1".repeat(64),"purpose":"act","prompt":"Propose typed actions only","context":[]}).to_string().as_bytes()).unwrap()
}
fn config() -> Config {
    Config {
        api_version: "brainiac-provider-budget/v1".into(),
        roles: BTreeMap::from([(
            "implementer".into(),
            vec![
                Route {
                    provider: "fixture".into(),
                    model: "primary".into(),
                    tools: vec![Tool::Action, Tool::StructuredReply],
                },
                Route {
                    provider: "fixture".into(),
                    model: "fallback".into(),
                    tools: vec![Tool::StructuredReply],
                },
            ],
        )]),
        allow_fallback: true,
        limits: Limits {
            max_turns: 4,
            max_requests: 4,
            max_concurrency: 1,
            wall_time_ms: 60000,
            request_time_ms: 1000,
            output_bytes: 16384,
            request_output_bytes: 4096,
            observed_tokens: None,
        },
    }
}
fn open(path: &std::path::Path, c: Config) -> Ledger {
    Ledger::open(path, "run:budget".to_string().try_into().unwrap(), c).unwrap()
}
struct TestTransport {
    calls: usize,
    fail_first: bool,
    usage: Usage,
    delay: bool,
}
impl Transport for TestTransport {
    fn stream(
        &mut self,
        r: &reasoning::Request,
        route: &Route,
        c: &Control<'_>,
        emit: &mut dyn FnMut(Event) -> Result<(), &'static str>,
    ) -> Result<(), &'static str> {
        self.calls += 1;
        if self.delay {
            c.wait(Duration::from_millis(50))?;
        }
        emit(Event::Start {
            request: r.digest()?.as_str().into(),
            provider: route.provider.clone(),
            model: route.model.clone(),
        })?;
        emit(Event::Usage {
            usage: self.usage.clone(),
        })?;
        if self.fail_first && self.calls == 1 {
            emit(Event::Error {
                class: ErrorClass::Unavailable,
            })?;
            emit(Event::End {
                reason: End::Failed,
            })?;
        } else {
            emit(Event::Refusal {
                reason: "No authorized action".into(),
            })?;
            emit(Event::End {
                reason: End::Refused,
            })?;
        }
        Ok(())
    }
}
fn transport() -> TestTransport {
    TestTransport {
        calls: 0,
        fail_first: false,
        usage: Usage::default(),
        delay: false,
    }
}
fn ctrl(c: &AtomicBool) -> Control<'_> {
    Control {
        cancel: c,
        deadline: Instant::now() + Duration::from_secs(5),
    }
}
#[test]
fn fallback_is_a_new_charged_route_and_persists_without_quality_claims() {
    let tmp = tempfile::tempdir().unwrap();
    let ledger = open(tmp.path(), config());
    let mut t = transport();
    t.fail_first = true;
    let mut backend = brainiac_core::provider::budget::Backend {
        transport: t,
        ledger,
        role: "implementer".into(),
    };
    let r = request();
    let cancel = AtomicBool::new(false);
    backend.generate(&r, &ctrl(&cancel)).unwrap();
    assert_eq!(backend.transport.calls, 2);
    let report = backend.ledger.report().unwrap();
    assert_eq!(report["requests"], 2);
    assert_eq!(report["entries"][1]["route"]["model"], "fallback");
    assert_eq!(report["entries"][1]["qualityEquivalent"], false);
    assert!(report["totalTokens"].is_null());
    assert_eq!(report["costStatus"], "incomplete_or_delayed");
    drop(backend);
    assert_eq!(open(tmp.path(), config()).report().unwrap()["requests"], 2);
}
#[test]
fn request_turn_concurrency_output_and_configuration_limits_are_durable() {
    let r = request();
    for mode in 0..3 {
        let tmp = tempfile::tempdir().unwrap();
        let mut c = config();
        if mode == 0 {
            c.limits.max_requests = 1;
        } else if mode == 1 {
            c.limits.max_turns = 1;
        } else {
            c.limits.output_bytes = 4096;
        }
        let mut ledger = open(tmp.path(), c.clone());
        let p = ledger.begin(&r, "implementer", 0).unwrap();
        assert!(ledger.begin(&r, "implementer", 0).is_err());
        ledger.finish(p, None).unwrap();
        assert!(ledger.begin(&r, "implementer", 0).is_err());
        drop(ledger);
        let mut ledger = open(tmp.path(), c.clone());
        assert!(ledger.begin(&r, "implementer", 0).is_err());
        drop(ledger);
        c.limits.max_requests = 2;
        assert!(Ledger::open(tmp.path(), r.run.clone(), c).is_err());
    }
}
#[test]
fn interrupted_requests_retain_reservations_and_old_permits_are_fenced() {
    let tmp = tempfile::tempdir().unwrap();
    let r = request();
    let mut ledger = open(tmp.path(), config());
    let old = ledger.begin(&r, "implementer", 0).unwrap();
    drop(ledger);
    let mut ledger = open(tmp.path(), config());
    assert_eq!(
        ledger.report().unwrap()["entries"][0]["status"],
        "interrupted"
    );
    assert_eq!(
        ledger.finish(old, None).err(),
        Some("stale_provider_permit")
    );
    assert_eq!(
        ledger
            .begin(&r, "implementer", 0)
            .err()
            .map(|e| e.to_string()),
        Some("provider_interrupted_request_unresolved".into())
    );
    assert_eq!(ledger.report().unwrap()["requests"], 1);
}
#[test]
fn usage_threshold_and_unknown_usage_stop_further_dispatch() {
    for known in [true, false] {
        let tmp = tempfile::tempdir().unwrap();
        let mut c = config();
        c.limits.observed_tokens = Some(10);
        let ledger = open(tmp.path(), c);
        let mut t = transport();
        if known {
            t.usage = Usage {
                input_tokens: Some(8),
                output_tokens: Some(3),
                cost_microunits: Some(20),
                currency: Some("USD".into()),
            };
        }
        let mut b = brainiac_core::provider::budget::Backend {
            transport: t,
            ledger,
            role: "implementer".into(),
        };
        let cancel = AtomicBool::new(false);
        b.generate(&request(), &ctrl(&cancel)).unwrap();
        assert!(b.generate(&request(), &ctrl(&cancel)).is_err());
        assert_eq!(b.transport.calls, 1);
        let report = b.ledger.report().unwrap();
        if known {
            assert_eq!(report["totalTokens"], 11);
            assert_eq!(report["observedCostsByCurrency"]["USD"], 20);
        } else {
            assert!(report["totalTokens"].is_null());
        }
    }
}
#[test]
fn deadlines_cancellation_and_fallback_cannot_bypass_limits_or_tools() {
    let mut c = config();
    c.roles.get_mut("implementer").unwrap()[0].tools = vec![Tool::Action];
    assert_eq!(c.validate().err(), Some("provider_fallback_expands_tools"));
    let tmp = tempfile::tempdir().unwrap();
    let mut c = config();
    c.limits.request_time_ms = 5;
    let ledger = open(tmp.path(), c);
    let mut t = transport();
    t.delay = true;
    let mut b = brainiac_core::provider::budget::Backend {
        transport: t,
        ledger,
        role: "implementer".into(),
    };
    let cancel = AtomicBool::new(false);
    assert!(b.generate(&request(), &ctrl(&cancel)).is_err());
    assert!(b.transport.calls <= 1);
    assert_eq!(
        b.ledger.report().unwrap()["entries"][0]["status"],
        "transport_error"
    );
    cancel.store(true, std::sync::atomic::Ordering::Release);
    assert!(b.generate(&request(), &ctrl(&cancel)).is_err());
    assert_eq!(b.ledger.report().unwrap()["requests"], 1);
    assert!(b.ledger.begin(&request(), "implementer", 1).is_err());
    assert!(b.ledger.begin(&request(), "reviewer", 0).is_err());
}

#[test]
fn budget_cli_replay_records_usage_and_stops_at_persisted_request_limit() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("ledger");
    std::fs::create_dir(&root).unwrap();
    let mut c = config();
    c.limits.max_requests = 1;
    let r = request();
    let f = Fixture {
        api_version: VERSION.into(),
        events: vec![
            Event::Start {
                request: r.digest().unwrap().as_str().into(),
                provider: "fixture".into(),
                model: "primary".into(),
            },
            Event::Refusal {
                reason: "No permitted action".into(),
            },
            Event::End {
                reason: End::Refused,
            },
        ],
    };
    for (name, v) in [
        ("config", serde_json::to_value(&c).unwrap()),
        ("request", serde_json::to_value(&r).unwrap()),
        ("events", serde_json::to_value(&f).unwrap()),
    ] {
        std::fs::write(tmp.path().join(name), v.to_string()).unwrap();
    }
    for code in [0, 3] {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_brainiac"))
            .args(["provider", "replay", "--root"])
            .arg(&root)
            .args(["--run", "run:budget", "--config"])
            .arg(tmp.path().join("config"))
            .arg("--request")
            .arg(tmp.path().join("request"))
            .arg("--file")
            .arg(tmp.path().join("events"))
            .args(["--role", "implementer"])
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(code),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(v["budget"]["requests"], 1);
    }
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_brainiac"))
        .args(["provider", "budget-status", "--root"])
        .arg(&root)
        .args(["--run", "run:budget", "--config"])
        .arg(tmp.path().join("config"))
        .output()
        .unwrap();
    assert!(out.status.success());
}

#[test]
fn live_transport_policy_binding_is_durable_and_cannot_adopt_unbound_history() {
    use brainiac_core::protocol::records::Digest;
    let tmp = tempfile::tempdir().unwrap();
    let a = Digest::try_from("a".repeat(64)).unwrap();
    let b = Digest::try_from("b".repeat(64)).unwrap();
    let mut ledger = open(tmp.path(), config());
    ledger.bind_transport(&a).unwrap();
    drop(ledger);
    let mut ledger = open(tmp.path(), config());
    assert_eq!(
        ledger.begin(&request(), "implementer", 0).err().unwrap(),
        "provider_transport_binding_required"
    );
    ledger.bind_transport(&a).unwrap();
    assert_eq!(
        ledger.bind_transport(&b),
        Err("provider_transport_configuration_changed")
    );
    assert_eq!(
        ledger.report().unwrap()["transportConfiguration"],
        a.as_str()
    );
    let other = tempfile::tempdir().unwrap();
    let mut ledger = open(other.path(), config());
    let permit = ledger.begin(&request(), "implementer", 0).unwrap();
    ledger.finish(permit, None).unwrap();
    assert_eq!(
        ledger.bind_transport(&a),
        Err("provider_transport_unbound_history")
    );
}
