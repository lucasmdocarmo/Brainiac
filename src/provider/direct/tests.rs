use super::*;
use crate::provider::security::{Config, Destination, Guarded, Mode, Vault};
use std::{
    fs,
    io::{Read, Write},
    net::{SocketAddr, TcpListener},
    os::unix::fs::PermissionsExt,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Instant,
};
const KEY: &str = "testonly-private-http-key-123456";
fn options() -> Options {
    serde_json::from_slice(include_bytes!(
        "../../../examples/providers/http-options.json"
    ))
    .unwrap()
}
fn request() -> reasoning::Request {
    reasoning::Request::read(include_bytes!("../../../examples/providers/request.json").as_slice())
        .unwrap()
}
fn route(provider: &str) -> Route {
    Route {
        provider: provider.into(),
        model: "test-model".into(),
        tools: vec![Tool::StructuredReply],
    }
}
fn wire(provider: &str) -> Vec<u8> {
    match provider {
        "openai" => include_bytes!("../../../examples/providers/wire/openai-tools.sse").to_vec(),
        _ => include_bytes!("../../../examples/providers/wire/anthropic-tools.sse").to_vec(),
    }
}
struct Server {
    address: SocketAddr,
    certificate: Vec<u8>,
    requests: Arc<Mutex<Vec<(String, Value)>>>,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Server {
    fn new(status: u16, body: Vec<u8>, delay: Duration, content_type: &str) -> Self {
        let rcgen::CertifiedKey { cert, key_pair } =
            rcgen::generate_simple_self_signed(vec!["api.example.test".into()]).unwrap();
        let certificate = cert.der().to_vec();
        let config = rustls::ServerConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![cert.der().clone()],
            rustls::pki_types::PrivatePkcs8KeyDer::from(key_pair.serialize_der()).into(),
        )
        .unwrap();
        let config = Arc::new(config);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        let requests = Arc::new(Mutex::new(vec![]));
        let seen = requests.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let done = stop.clone();
        let content_type = content_type.to_owned();
        let worker = thread::spawn(move || {
            while !done.load(Ordering::Acquire) {
                let socket = match listener.accept() {
                    Ok((s, _)) => s,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    Err(_) => break,
                };
                socket.set_nonblocking(false).unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                socket
                    .set_write_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut stream = rustls::StreamOwned::new(
                    rustls::ServerConnection::new(config.clone()).unwrap(),
                    socket,
                );
                let mut head = Vec::new();
                let mut byte = [0];
                while head.len() < 32768 && !head.ends_with(b"\r\n\r\n") {
                    if stream.read_exact(&mut byte).is_err() {
                        break;
                    }
                    head.push(byte[0]);
                }
                if !head.ends_with(b"\r\n\r\n") {
                    continue;
                }
                let head = String::from_utf8(head).unwrap();
                let length = head
                    .lines()
                    .find_map(|l| {
                        l.to_ascii_lowercase()
                            .strip_prefix("content-length: ")
                            .and_then(|v| v.parse::<usize>().ok())
                    })
                    .unwrap();
                assert!(length <= 262144);
                let mut data = vec![0; length];
                if stream.read_exact(&mut data).is_err() {
                    continue;
                }
                seen.lock()
                    .unwrap()
                    .push((head, serde_json::from_slice(&data).unwrap()));
                let until = Instant::now() + delay;
                while Instant::now() < until && !done.load(Ordering::Acquire) {
                    thread::sleep(Duration::from_millis(2));
                }
                if done.load(Ordering::Acquire) {
                    continue;
                }
                let header = format!(
                    "HTTP/1.1 {status} Fixture\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nLocation: https://api.example.test/redirected\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                if stream.write_all(header.as_bytes()).is_err() {
                    continue;
                }
                for chunk in body.chunks(7) {
                    if stream.write_all(chunk).is_err() {
                        break;
                    }
                }
                let _ = stream.flush();
            }
        });
        Self {
            address,
            certificate,
            requests,
            stop,
            worker: Some(worker),
        }
    }
    fn builder(&self, host: &str, trusted: bool) -> reqwest::ClientBuilder {
        let builder = client_builder().resolve(host, self.address);
        if trusted {
            builder.add_root_certificate(reqwest::Certificate::from_der(&self.certificate).unwrap())
        } else {
            builder
        }
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.worker.take().unwrap().join().unwrap();
    }
}
struct TestConnector {
    direct: Direct,
    builder: Option<reqwest::ClientBuilder>,
}
impl Connector for TestConnector {
    fn stream(
        &mut self,
        d: &AuthorizedDestination<'_>,
        s: &Credential,
        r: &reasoning::Request,
        route: &Route,
        c: &Control<'_>,
        emit: &mut dyn FnMut(Event) -> Result<()>,
    ) -> std::result::Result<(), ErrorClass> {
        self.direct
            .run(d, s, r, route, c, emit, self.builder.take().unwrap())
            .map_err(|_| ErrorClass::Disconnected)
    }
}
fn guarded(
    provider: &str,
    host: &str,
    builder: reqwest::ClientBuilder,
    continuation: Option<Continuation>,
) -> (tempfile::TempDir, Guarded<TestConnector>) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let vault = root.join("vault");
    let project = root.join("project");
    fs::create_dir(&vault).unwrap();
    fs::create_dir(&project).unwrap();
    fs::set_permissions(&vault, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(vault.join("api-key"), KEY).unwrap();
    fs::set_permissions(vault.join("api-key"), fs::Permissions::from_mode(0o600)).unwrap();
    let config = Config {
        api_version: security::VERSION.into(),
        mode: Mode::Live,
        max_request_bytes: 65536,
        destinations: vec![Destination {
            provider: provider.into(),
            endpoint: format!(
                "https://{host}/v1/{}",
                if provider == "openai" {
                    "responses"
                } else {
                    "messages"
                }
            ),
            credential: "api-key".into(),
        }],
    };
    let mut direct = Direct::new(options()).unwrap();
    if let Some(c) = continuation {
        direct = direct.with_continuation(c);
    }
    (
        tmp,
        Guarded::new(
            config,
            Vault::open(&vault, &[&project]).unwrap(),
            TestConnector {
                direct,
                builder: Some(builder),
            },
        )
        .unwrap(),
    )
}
fn control(cancel: &AtomicBool) -> Control<'_> {
    Control {
        cancel,
        deadline: Instant::now() + Duration::from_secs(5),
    }
}
#[test]
fn real_tls_client_posts_both_native_protocols_and_completes_tool_roundtrips() {
    for provider in ["openai", "anthropic"] {
        let server = Server::new(
            200,
            wire(provider),
            Duration::ZERO,
            "text/event-stream; charset=utf-8",
        );
        let (_tmp, mut g) = guarded(
            provider,
            "api.example.test",
            server.builder("api.example.test", true),
            None,
        );
        let cancel = AtomicBool::new(false);
        let mut request = request();
        let response =
            receive(&mut g, &request, &route(provider), 65536, &control(&cancel)).unwrap();
        assert_eq!(response.usage.output_tokens, Some(17));
        let c = Continuation::attach(
            &mut request,
            &response,
            vec![ToolResult {
                call_id: "call_fixture".into(),
                output: "Host validated the refusal; no action executed".into(),
            }],
        )
        .unwrap();
        let (_tmp2, mut g2) = guarded(
            provider,
            "api.example.test",
            server.builder("api.example.test", true),
            Some(c),
        );
        let response = receive(
            &mut g2,
            &request,
            &route(provider),
            65536,
            &control(&cancel),
        )
        .unwrap();
        assert_eq!(response.calls.len(), 1);
        let captured = server.requests.lock().unwrap();
        assert_eq!(captured.len(), 2);
        for (headers, payload) in captured.iter() {
            assert!(headers.starts_with(if provider == "openai" {
                "POST /v1/responses HTTP/1.1"
            } else {
                "POST /v1/messages HTTP/1.1"
            }));
            let headers = headers.to_ascii_lowercase();
            assert!(headers.contains(&format!(
                "{}: {}",
                if provider == "openai" {
                    "authorization"
                } else {
                    "x-api-key"
                },
                if provider == "openai" {
                    format!("bearer {KEY}")
                } else {
                    KEY.into()
                }
            )));
            assert!(!payload.to_string().contains(KEY));
            assert_eq!(payload["model"], "test-model");
            if provider == "anthropic" {
                assert!(headers.contains("anthropic-version: 2026-10-21"));
            }
        }
        if provider == "openai" {
            let input = captured[1].1["input"].as_array().unwrap();
            assert_eq!(input[1]["type"], "reasoning");
            assert_eq!(input[1]["encrypted_content"], "opaque-fixture-ciphertext");
            assert_eq!(input[2]["type"], "function_call");
            assert_eq!(input[3]["type"], "function_call_output");
        } else {
            let messages = &captured[1].1["messages"];
            assert_eq!(messages[1]["content"][0]["type"], "tool_use");
            assert_eq!(messages[2]["content"][0]["type"], "tool_result");
        }
        assert!(!serde_json::to_string(&response).unwrap().contains(KEY));
    }
}
#[test]
fn tls_rejects_unknown_ca_and_wrong_hostname_before_credentials_are_sent() {
    for (host, trusted) in [("api.example.test", false), ("wrong.example.test", true)] {
        let server = Server::new(200, wire("openai"), Duration::ZERO, "text/event-stream");
        let (_tmp, mut g) = guarded("openai", host, server.builder(host, trusted), None);
        let cancel = AtomicBool::new(false);
        assert_eq!(
            receive(
                &mut g,
                &request(),
                &route("openai"),
                65536,
                &control(&cancel)
            )
            .err(),
            Some("provider_transport_failed")
        );
        assert!(server.requests.lock().unwrap().is_empty());
    }
}
#[test]
fn http_errors_are_classified_without_redirects_retries_or_error_body_leaks() {
    for (status, class) in [
        (302, ErrorClass::InvalidRequest),
        (401, ErrorClass::Authentication),
        (403, ErrorClass::Authentication),
        (429, ErrorClass::RateLimited),
        (503, ErrorClass::Unavailable),
    ] {
        let server = Server::new(
            status,
            KEY.as_bytes().to_vec(),
            Duration::ZERO,
            "application/json",
        );
        let (_tmp, mut g) = guarded(
            "openai",
            "api.example.test",
            server.builder("api.example.test", true),
            None,
        );
        let cancel = AtomicBool::new(false);
        let response = receive(
            &mut g,
            &request(),
            &route("openai"),
            65536,
            &control(&cancel),
        )
        .unwrap();
        assert_eq!(response.error, Some(class));
        assert_eq!(server.requests.lock().unwrap().len(), 1);
        assert!(!serde_json::to_string(&response).unwrap().contains(KEY));
    }
}
#[test]
fn cancellation_and_deadline_drop_stalled_http_requests_and_drain_runtime() {
    for cancel_early in [false, true] {
        let server = Server::new(
            200,
            wire("openai"),
            Duration::from_secs(1),
            "text/event-stream",
        );
        let (_tmp, mut g) = guarded(
            "openai",
            "api.example.test",
            server.builder("api.example.test", true),
            None,
        );
        let cancel = AtomicBool::new(false);
        let started = Instant::now();
        let result = thread::scope(|scope| {
            if cancel_early {
                scope.spawn(|| {
                    thread::sleep(Duration::from_millis(80));
                    cancel.store(true, Ordering::Release);
                });
            }
            receive(
                &mut g,
                &request(),
                &route("openai"),
                65536,
                &Control {
                    cancel: &cancel,
                    deadline: Instant::now()
                        + Duration::from_millis(if cancel_early { 500 } else { 80 }),
                },
            )
        });
        assert_eq!(
            result.err(),
            Some(if cancel_early {
                "reasoning_cancelled"
            } else {
                "reasoning_deadline"
            })
        );
        assert!(started.elapsed() < Duration::from_millis(800));
        assert_eq!(server.requests.lock().unwrap().len(), 1);
    }
}
#[test]
fn http_wire_type_limits_and_secret_echoes_fail_closed() {
    for case in ["content-type", "oversize", "credential", "partial"] {
        let mut body = wire("anthropic");
        let content = if case == "content-type" {
            "text/html"
        } else {
            "text/event-stream"
        };
        if case == "oversize" {
            body = vec![b'x'; 262145];
        }
        if case == "partial" {
            body.truncate(body.len() - 20);
        }
        if case == "credential" {
            body = String::from_utf8(
                include_bytes!("../../../examples/providers/wire/anthropic-text.sse").to_vec(),
            )
            .unwrap()
            .replace("No authorized operation — ação", KEY)
            .into_bytes();
        }
        let server = Server::new(200, body, Duration::ZERO, content);
        let (_tmp, mut g) = guarded(
            "anthropic",
            "api.example.test",
            server.builder("api.example.test", true),
            None,
        );
        let cancel = AtomicBool::new(false);
        assert!(
            receive(
                &mut g,
                &request(),
                &route("anthropic"),
                65536,
                &control(&cancel)
            )
            .is_err(),
            "{case}"
        );
        assert_eq!(server.requests.lock().unwrap().len(), 1);
    }
}
#[test]
fn ignores_environment_proxies_and_credentials_in_separate_process() {
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--ignored",
            "--exact",
            "provider::direct::tests::environment_child",
            "--nocapture",
        ])
        .env("HTTPS_PROXY", "http://127.0.0.1:9")
        .env("ALL_PROXY", "http://127.0.0.1:9")
        .env("OPENAI_API_KEY", "wrong-environment-secret")
        .env("ANTHROPIC_API_KEY", "wrong-environment-secret")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{} {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
#[test]
#[ignore = "native environment fixture driven by parent test"]
fn environment_child() {
    assert_eq!(std::env::var("HTTPS_PROXY").unwrap(), "http://127.0.0.1:9");
    real_tls_client_posts_both_native_protocols_and_completes_tool_roundtrips();
}

#[test]
fn live_smoke_engine_echoes_bound_tool_receipts_and_charges_two_requests() {
    struct Model {
        continuation: Option<Continuation>,
        options: Options,
    }
    impl Transport for Model {
        fn stream(
            &mut self,
            r: &reasoning::Request,
            route: &Route,
            c: &Control<'_>,
            emit: &mut dyn FnMut(Event) -> Result<()>,
        ) -> Result<()> {
            c.check()?;
            let body = payload_with(r, route, &self.options, self.continuation.as_ref())?;
            let reason = if self.continuation.is_none() {
                "brainiac-smoke-start".into()
            } else {
                let result = if route.provider == "openai" {
                    body["input"].as_array().unwrap().last().unwrap()["output"]
                        .as_str()
                        .unwrap()
                } else {
                    body["messages"][2]["content"][0]["content"]
                        .as_str()
                        .unwrap()
                };
                serde_json::from_str::<Value>(result).unwrap()["receipt"]
                    .as_str()
                    .unwrap()
                    .to_owned()
            };
            emit(Event::Start {
                request: r.digest()?.as_str().into(),
                provider: route.provider.clone(),
                model: route.model.clone(),
            })?;
            emit(Event::ToolStart {
                id: "call_fixture".into(),
                tool: Tool::StructuredReply,
            })?;
            emit(Event::ToolDelta {
                id: "call_fixture".into(),
                delta:
                    json!({"schema":reasoning::REPLY_VERSION,"body":{"refusal":{"reason":reason}}})
                        .to_string(),
            })?;
            emit(Event::ToolEnd {
                id: "call_fixture".into(),
            })?;
            emit(Event::Usage {
                usage: Usage {
                    input_tokens: Some(2),
                    output_tokens: Some(3),
                    ..Usage::default()
                },
            })?;
            emit(Event::End {
                reason: End::ToolCalls,
            })
        }
    }
    for provider in ["openai", "anthropic"] {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        for name in ["ledger", "vault", "project"] {
            fs::create_dir(root.join(name)).unwrap();
        }
        let mut value: Value = serde_json::from_slice(include_bytes!(
            "../../../examples/providers/openai-live.template.json"
        ))
        .unwrap();
        value["ledgerRoot"] = json!(root.join("ledger"));
        value["vaultRoot"] = json!(root.join("vault"));
        value["excludedRoots"] = json!([root.join("project")]);
        value["egress"]["mode"] = json!("live");
        value["budget"]["roles"]["implementer"][0]["provider"] = json!(provider);
        let config = live::LiveConfig::read(value.to_string().as_bytes()).unwrap();
        let request = live::smoke_request(&config).unwrap();
        let out = live::run_with(config, request, true, |config, c| {
            Ok(Model {
                continuation: c,
                options: config.http.clone(),
            })
        })
        .unwrap();
        assert_eq!(out["success"], true);
        assert_eq!(out["budget"]["requests"], 2);
        assert_eq!(out["featureVerified"], false);
        assert_eq!(out["actionsExecuted"], false);
        assert_eq!(out["budget"]["totalTokens"], 10);
        let config = live::LiveConfig::read(value.to_string().as_bytes()).unwrap();
        let request = live::smoke_request(&config).unwrap();
        let out = live::run_with(config, request, true, |config, c| {
            Ok(Model {
                continuation: c,
                options: config.http.clone(),
            })
        })
        .unwrap();
        assert_eq!(out["success"], false);
        assert_eq!(out["budget"]["requests"], 2);
    }
}

#[test]
fn tool_result_credentials_are_checked_after_decoding_the_context_envelope() {
    let quote_key = "testonly-secret-with-quote-\"123456";
    let server = Server::new(200, wire("openai"), Duration::ZERO, "text/event-stream");
    let cancel = AtomicBool::new(false);
    let mut r = request();
    let response = replay(
        &wire("openai"),
        &r,
        &route("openai"),
        &options(),
        &control(&cancel),
    )
    .unwrap();
    let continuation = Continuation::attach(
        &mut r,
        &response,
        vec![ToolResult {
            call_id: "call_fixture".into(),
            output: quote_key.into(),
        }],
    )
    .unwrap();
    let (tmp, mut guard) = guarded(
        "openai",
        "api.example.test",
        server.builder("api.example.test", true),
        Some(continuation),
    );
    fs::write(tmp.path().join("vault/api-key"), quote_key).unwrap();
    // The context embeds JSON-escaped strings; the final structured payload must
    // be checked again after native tool-result decoding restores the literal.
    guard
        .preflight(&r, &route("openai"), &control(&cancel))
        .unwrap();
    assert_eq!(
        receive(&mut guard, &r, &route("openai"), 65536, &control(&cancel)).err(),
        Some("provider_transport_failed")
    );
    assert!(server.requests.lock().unwrap().is_empty());
}
