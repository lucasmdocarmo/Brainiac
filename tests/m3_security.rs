#![cfg(unix)]
use brainiac_core::{
    control::Control,
    provider::{self, security::*, *},
    reasoning::{self, Backend as _},
};
use serde_json::json;
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
const TOKEN: &str = "testonly-private-credential-123456";
fn request() -> reasoning::Request {
    reasoning::Request::read(json!({"apiVersion":reasoning::REQUEST_VERSION,"run":"run:security","task":"task:implement","candidate":"0".repeat(64),"configuration":"1".repeat(64),"purpose":"act","prompt":"Propose typed actions","context":[]}).to_string().as_bytes()).unwrap()
}
fn route() -> Route {
    Route {
        provider: "fixture".into(),
        model: "primary".into(),
        tools: vec![Tool::StructuredReply],
    }
}
fn config() -> Config {
    Config {
        api_version: security::VERSION.into(),
        mode: Mode::Live,
        max_request_bytes: 65536,
        destinations: vec![Destination {
            provider: "fixture".into(),
            endpoint: "https://api.example.test/v1/messages".into(),
            credential: "fixture-key".into(),
        }],
    }
}
fn control(cancel: &AtomicBool) -> Control<'_> {
    Control {
        cancel,
        deadline: Instant::now() + Duration::from_secs(5),
    }
}
struct Files {
    _tmp: tempfile::TempDir,
    private: PathBuf,
    project: PathBuf,
}
impl Files {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let private = root.join("private");
        let project = root.join("project");
        fs::create_dir(&private).unwrap();
        fs::create_dir(&project).unwrap();
        fs::set_permissions(&private, fs::Permissions::from_mode(0o700)).unwrap();
        fs::write(private.join("fixture-key"), TOKEN).unwrap();
        fs::set_permissions(
            private.join("fixture-key"),
            fs::Permissions::from_mode(0o600),
        )
        .unwrap();
        Self {
            _tmp: tmp,
            private,
            project,
        }
    }
    fn vault(&self) -> Vault {
        Vault::open(&self.private, &[&self.project]).unwrap()
    }
}
struct Probe {
    calls: Arc<AtomicUsize>,
    mode: &'static str,
}
impl Connector for Probe {
    fn stream(
        &mut self,
        destination: &AuthorizedDestination<'_>,
        credential: &Credential,
        r: &reasoning::Request,
        route: &Route,
        c: &Control<'_>,
        emit: &mut dyn FnMut(Event) -> Result<(), &'static str>,
    ) -> Result<(), ErrorClass> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        assert_eq!(
            destination.endpoint(),
            "https://api.example.test/v1/messages"
        );
        assert_eq!(credential.header_value(), TOKEN.as_bytes());
        assert!(!serde_json::to_string(r).unwrap().contains(TOKEN));
        assert_eq!(
            destination.redirect("https://evil.example.test/v1/messages"),
            Err("provider_redirect_denied")
        );
        assert_eq!(
            destination.redirect(destination.endpoint()),
            Err("provider_redirect_denied")
        );
        if self.mode == "error" {
            return Err(ErrorClass::Authentication);
        }
        let start = Event::Start {
            request: r.digest().unwrap().as_str().into(),
            provider: route.provider.clone(),
            model: route.model.clone(),
        };
        emit(start).map_err(|_| ErrorClass::InvalidRequest)?;
        if self.mode == "ignore-error" {
            let _ = emit(Event::Text {
                delta: "x".repeat(65536),
            });
            let _ = emit(Event::End {
                reason: End::Completed,
            });
            return Ok(());
        }
        if self.mode == "cancel" {
            c.cancel.store(true, Ordering::Release);
        }
        let reason = if matches!(self.mode, "echo" | "fragment" | "escaped" | "failed") {
            TOKEN
        } else {
            "No authorized action"
        };
        let mut raw =
            json!({"schema":reasoning::REPLY_VERSION,"body":{"refusal":{"reason":reason}}})
                .to_string();
        if self.mode == "escaped" {
            raw = raw.replace(
                TOKEN,
                &TOKEN
                    .chars()
                    .map(|ch| format!("\\u{:04x}", ch as u32))
                    .collect::<String>(),
            );
        }
        if self.mode == "fragment" {
            for ch in raw.chars() {
                emit(Event::Text {
                    delta: ch.to_string(),
                })
                .map_err(|_| ErrorClass::InvalidRequest)?;
            }
        } else {
            emit(Event::Text { delta: raw }).map_err(|_| ErrorClass::InvalidRequest)?;
        }
        let end = if self.mode == "failed" {
            emit(Event::Error {
                class: ErrorClass::Disconnected,
            })
            .map_err(|_| ErrorClass::InvalidRequest)?;
            End::Failed
        } else {
            End::Completed
        };
        emit(Event::End { reason: end }).map_err(|_| ErrorClass::InvalidRequest)
    }
}
fn guarded(f: &Files, c: Config, mode: &'static str) -> (Guarded<Probe>, Arc<AtomicUsize>) {
    let calls = Arc::new(AtomicUsize::new(0));
    (
        Guarded::new(
            c,
            f.vault(),
            Probe {
                calls: calls.clone(),
                mode,
            },
        )
        .unwrap(),
        calls,
    )
}
#[test]
fn credentials_are_separate_and_only_validated_output_is_released() {
    let f = Files::new();
    let (mut g, calls) = guarded(&f, config(), "ok");
    let cancel = AtomicBool::new(false);
    let response = receive(&mut g, &request(), &route(), 65536, &control(&cancel)).unwrap();
    let value = serde_json::to_string(&response).unwrap();
    assert!(!value.contains(TOKEN));
    assert!(!value.contains("fixture-key"));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(matches!(
        reasoning::decode_reply(&response.single_reply().unwrap(), &request()).unwrap(),
        reasoning::Reply::Refusal { .. }
    ));
}
#[test]
fn offline_no_egress_and_unlisted_providers_deny_before_secret_access() {
    let f = Files::new();
    fs::remove_file(f.private.join("fixture-key")).unwrap();
    for mode in [Mode::Offline, Mode::NoEgress, Mode::Live] {
        let mut c = config();
        c.mode = mode;
        if mode == Mode::Live {
            c.destinations.clear();
        }
        let (mut g, calls) = guarded(&f, c, "ok");
        let cancel = AtomicBool::new(false);
        let err = receive(&mut g, &request(), &route(), 65536, &control(&cancel))
            .err()
            .unwrap();
        assert_eq!(
            err,
            if mode == Mode::Live {
                "provider_destination_denied"
            } else {
                "provider_egress_denied"
            }
        );
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }
}
#[test]
fn unsafe_urls_ambiguous_routes_and_secret_references_are_rejected() {
    for url in [
        "http://api.example.test/v1/messages",
        "https://api.example.test.evil@evil.test/a",
        "https://api.example.test:443/a",
        "https://api.example.test/a?token=x",
        "https://api.example.test/a#x",
        "https://api.example.test/%2e%2e/a",
        "https://api.example.test/../a",
        "https://127.0.0.1/a",
        "https://[::1]/a",
        "https://api.example.test./a",
        "https://API.example.test/a",
        "https://api.example.test//a",
        "https://api.example.test\\evil/a",
    ] {
        let mut c = config();
        c.destinations[0].endpoint = url.into();
        assert!(c.validate().is_err(), "{url}");
    }
    for reference in [
        "../key",
        "/key",
        "ENV:OPENAI_API_KEY",
        "fixture/key",
        "",
        "sk-proj-12345678901234567890",
    ] {
        let mut c = config();
        c.destinations[0].credential = reference.into();
        assert!(c.validate().is_err());
    }
    let mut c = config();
    c.destinations.push(c.destinations[0].clone());
    assert!(c.validate().is_err());
    let mut r = route();
    r.model = "sk-proj-12345678901234567890".into();
    assert!(r.validate().is_err());
}
#[test]
fn private_files_reject_missing_links_permissions_oversize_and_header_injection() {
    for mode in [
        "missing",
        "symlink",
        "hardlink",
        "public",
        "root-public",
        "oversize",
        "short",
        "newline",
        "directory",
    ] {
        let f = Files::new();
        let file = f.private.join("fixture-key");
        let (mut g, calls) = guarded(&f, config(), "ok");
        match mode {
            "missing" => fs::remove_file(&file).unwrap(),
            "symlink" => {
                fs::remove_file(&file).unwrap();
                symlink(f.project.join("outside"), &file).unwrap();
            }
            "hardlink" => fs::hard_link(&file, f.project.join("alias")).unwrap(),
            "public" => fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap(),
            "root-public" => {
                fs::set_permissions(&f.private, fs::Permissions::from_mode(0o755)).unwrap()
            }
            "oversize" => fs::write(&file, "a".repeat(4097)).unwrap(),
            "short" => fs::write(&file, "tiny").unwrap(),
            "newline" => fs::write(&file, format!("{TOKEN}\r\nX-Header: unsafe")).unwrap(),
            "directory" => {
                fs::remove_file(&file).unwrap();
                fs::create_dir(&file).unwrap();
            }
            _ => unreachable!(),
        }
        let cancel = AtomicBool::new(false);
        let err = receive(&mut g, &request(), &route(), 65536, &control(&cancel))
            .err()
            .unwrap();
        assert!(!err.contains(TOKEN));
        assert_eq!(calls.load(Ordering::SeqCst), 0, "{mode}");
    }
}
#[test]
fn vault_roots_must_be_private_separate_and_without_links() {
    let f = Files::new();
    assert_eq!(
        Vault::open(&f.private, &[&f.private]).err(),
        Some("credential_root_overlap")
    );
    assert_eq!(
        Vault::open(&f.private, &[]).err(),
        Some("invalid_credential_root")
    );
    assert_eq!(
        Vault::open(&f.private, &[f.private.parent().unwrap()]).err(),
        Some("credential_root_overlap")
    );
    let alias = f.project.join("alias");
    symlink(&f.private, &alias).unwrap();
    assert!(Vault::open(&alias, &[&f.project]).is_err());
    let child = f.private.join("state");
    fs::create_dir(&child).unwrap();
    assert_eq!(
        Vault::open(&f.private, &[&child]).err(),
        Some("credential_root_overlap")
    );
}
#[test]
fn input_secrets_size_and_cancellation_block_connector_dispatch() {
    for mode in [
        "literal",
        "signature",
        "limit",
        "cancel",
        "deadline",
        "route",
    ] {
        let f = Files::new();
        let mut c = config();
        let mut r = request();
        let mut selected = route();
        match mode {
            "literal" => r.prompt = TOKEN.into(),
            "signature" => r.context = vec![concat!("sk-ant-", "12345678901234567890").into()],
            "limit" => c.max_request_bytes = 10,
            "route" => selected.model = TOKEN.into(),
            _ => (),
        }
        let (mut g, calls) = guarded(&f, c, "ok");
        let cancel = AtomicBool::new(mode == "cancel");
        let mut ctrl = control(&cancel);
        if mode == "deadline" {
            ctrl.deadline = Instant::now() - Duration::from_millis(1);
        }
        assert!(
            receive(&mut g, &r, &selected, 65536, &ctrl).is_err(),
            "{mode}"
        );
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }
}
#[test]
fn echoed_fragmented_escaped_credentials_and_errors_release_no_events() {
    for mode in [
        "echo",
        "fragment",
        "escaped",
        "error",
        "ignore-error",
        "cancel",
    ] {
        let f = Files::new();
        let (mut g, calls) = guarded(&f, config(), mode);
        let cancel = AtomicBool::new(false);
        let mut events = vec![];
        let err = g
            .stream(&request(), &route(), &control(&cancel), &mut |e| {
                events.push(e);
                Ok(())
            })
            .err()
            .unwrap();
        assert!(!err.contains(TOKEN));
        assert!(events.is_empty(), "{mode}");
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
}
#[test]
fn failed_stream_withholds_partial_text_and_retains_classified_failure() {
    let f = Files::new();
    let (mut g, _) = guarded(&f, config(), "failed");
    let cancel = AtomicBool::new(false);
    let result = receive(&mut g, &request(), &route(), 65536, &control(&cancel)).unwrap();
    assert_eq!(result.error, Some(ErrorClass::Disconnected));
    assert!(result.reply.is_none());
    assert!(!serde_json::to_string(&result).unwrap().contains(TOKEN));
}
#[test]
fn budget_preflight_prevents_secret_routes_from_entering_durable_records() {
    let f = Files::new();
    let (g, calls) = guarded(&f, config(), "ok");
    let ledger = f.project.join("ledger");
    fs::create_dir(&ledger).unwrap();
    let mut r = route();
    r.model = TOKEN.into();
    let c = provider::budget::Config {
        api_version: "brainiac-provider-budget/v1".into(),
        roles: std::collections::BTreeMap::from([("implementer".into(), vec![r])]),
        allow_fallback: false,
        limits: provider::budget::Limits {
            max_turns: 2,
            max_requests: 2,
            max_concurrency: 1,
            wall_time_ms: 60000,
            request_time_ms: 5000,
            output_bytes: 65536,
            request_output_bytes: 32768,
            observed_tokens: None,
        },
    };
    let ledger = provider::budget::Ledger::open(&ledger, request().run.clone(), c).unwrap();
    let mut backend = provider::budget::Backend {
        transport: g,
        ledger,
        role: "implementer".into(),
    };
    let cancel = AtomicBool::new(false);
    assert_eq!(
        backend.generate(&request(), &control(&cancel)).err(),
        Some("sensitive_provider_input")
    );
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert_no_secret(&f.project);
}
fn assert_no_secret(path: &Path) {
    for entry in fs::read_dir(path).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            assert_no_secret(&path);
        } else {
            assert!(
                !fs::read(path)
                    .unwrap()
                    .windows(TOKEN.len())
                    .any(|s| s == TOKEN.as_bytes())
            );
        }
    }
}
#[test]
fn egress_schema_is_published_and_configuration_round_trips_without_credentials() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_brainiac"))
        .args(["provider", "egress-schema"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let schema = serde_json::to_value(schemars::schema_for!(Config)).unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap(),
        schema
    );
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(
            &fs::read(
                Path::new(env!("CARGO_MANIFEST_DIR")).join("schemas/provider-egress-v1.json")
            )
            .unwrap()
        )
        .unwrap(),
        schema
    );
    let bytes = serde_json::to_vec(&config()).unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains(TOKEN));
    assert!(Config::read(&bytes).is_ok());
    assert!(Config::read(br#"{"apiVersion":"brainiac-provider-egress/v1","mode":"live","maxRequestBytes":65536,"destinations":[],"apiKey":"not-allowed"}"#).is_err());
}

#[cfg(target_os = "macos")]
#[path = "support/actions.rs"]
mod actions;
#[cfg(target_os = "macos")]
#[test]
fn provider_credentials_do_not_reach_native_children_or_evidence() {
    // Separate parent avoids mutating the multithreaded test runner's environment.
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "credential_parent", "--nocapture"])
        .env("OPENAI_API_KEY", TOKEN)
        .env("ANTHROPIC_API_KEY", TOKEN)
        .env("HTTPS_PROXY", TOKEN)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{} {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !out.stdout
            .windows(TOKEN.len())
            .any(|s| s == TOKEN.as_bytes())
    );
    assert!(
        !out.stderr
            .windows(TOKEN.len())
            .any(|s| s == TOKEN.as_bytes())
    );
}
#[cfg(target_os = "macos")]
#[test]
#[ignore = "isolated environment parent driven by provider credential test"]
fn credential_parent() {
    use actions::*;
    use brainiac_core::{
        authority::Effect, executor, journal::Journal, protocol::records::Operation,
    };
    assert_eq!(std::env::var("OPENAI_API_KEY").unwrap(), TOKEN);
    let f = actions::Fixture::new();
    let files = Files::new();
    let (mut transport, _) = guarded(&files, config(), "ok");
    let cancel = AtomicBool::new(false);
    receive(
        &mut transport,
        &request(),
        &route(),
        65536,
        &control(&cancel),
    )
    .unwrap();
    let exe = std::env::current_exe().unwrap();
    let argv = vec![
        "--ignored".into(),
        "--exact".into(),
        "credential_child".into(),
        "--nocapture".into(),
    ];
    let private = files.private.join("fixture-key");
    // Positive control proves the same child can observe the dummy key outside isolation.
    let out = std::process::Command::new(&exe)
        .args(&argv)
        .env("BRAINIAC_CONTROL", "1")
        .env("BRAINIAC_PRIVATE", &private)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let spec = executor::CommandSpec {
        api_version: "brainiac-command/v1".into(),
        executable_sha256: digest(&fs::read(&exe).unwrap()),
        executable: exe,
        argv,
        env: std::collections::BTreeMap::from([(
            "BRAINIAC_PRIVATE".into(),
            private.to_str().unwrap().into(),
        )]),
        source_reads: vec!["src".into()],
        build_directory: "out".into(),
        scratch_directory: "tmp".into(),
        cwd: "build".into(),
        timeout_ms: 3000,
        output_limit: 4096,
        isolation: "macos-reviewed-cooperative/v1".into(),
    };
    let lease = f.lease();
    let action = action(
        &lease,
        "command",
        Operation::Command {
            spec: spec.digest(),
        },
        spec.digest(),
        spec.executable_sha256.clone(),
        spec.resources(),
        vec![Effect::ReadSource, Effect::ExecuteProcess],
        spec.timeout_ms,
    );
    let mut journal = Journal::open(&f.state).unwrap();
    let result = admitted(&action, &host(), |ad| {
        executor::execute(
            &mut journal,
            &lease,
            attempt(),
            &spec,
            &action,
            ad,
            &executor::Control {
                cancel: &cancel,
                reviewed_action: &hash(&action),
                secrets: &[],
            },
        )
    })
    .unwrap();
    assert!(
        result.success,
        "{}",
        String::from_utf8_lossy(&result.stderr.bytes)
    );
    assert!(String::from_utf8_lossy(&result.stdout.bytes).contains("credential isolation passed"));
    assert!(!serde_json::to_string(&result).unwrap().contains(TOKEN));
    assert_no_secret(&f.state);
    assert_no_secret(&f.work);
}
#[cfg(target_os = "macos")]
#[test]
#[ignore = "reviewed child driven by provider credential test"]
fn credential_child() {
    let positive = std::env::var_os("BRAINIAC_CONTROL").is_some();
    for name in ["OPENAI_API_KEY", "ANTHROPIC_API_KEY", "HTTPS_PROXY"] {
        if positive {
            assert_eq!(std::env::var(name).unwrap(), TOKEN);
        } else {
            assert!(std::env::var_os(name).is_none());
        }
    }
    let file = std::env::var("BRAINIAC_PRIVATE").unwrap();
    if positive {
        assert_eq!(fs::read(file).unwrap(), TOKEN.as_bytes());
    } else {
        assert!(fs::read(file).is_err());
    }
    println!("credential isolation passed");
}

#[test]
fn egress_cli_checks_only_configuration_and_never_echoes_invalid_input() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("config.json");
    fs::write(&file, serde_json::to_vec(&config()).unwrap()).unwrap();
    let run = || {
        std::process::Command::new(env!("CARGO_BIN_EXE_brainiac"))
            .args(["provider", "egress-check", "--file"])
            .arg(&file)
            .output()
            .unwrap()
    };
    let out = run();
    assert!(out.status.success());
    let result: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(result["credentialsResolved"], false);
    assert_eq!(result["dispatched"], false);
    fs::write(&file, format!("{{\"apiKey\":\"{TOKEN}\"}}")).unwrap();
    let out = run();
    assert_eq!(out.status.code(), Some(2));
    assert!(!String::from_utf8_lossy(&out.stderr).contains(TOKEN));
    assert!(out.stdout.is_empty());
}

#[test]
fn smaller_request_output_limit_stops_guarded_collection_before_terminal() {
    struct Counting {
        attempts: Arc<AtomicUsize>,
    }
    impl Connector for Counting {
        fn stream(
            &mut self,
            _: &AuthorizedDestination<'_>,
            _: &Credential,
            r: &reasoning::Request,
            route: &Route,
            _: &Control<'_>,
            emit: &mut dyn FnMut(Event) -> Result<(), &'static str>,
        ) -> Result<(), ErrorClass> {
            emit(Event::Start {
                request: r.digest().unwrap().as_str().into(),
                provider: route.provider.clone(),
                model: route.model.clone(),
            })
            .map_err(|_| ErrorClass::InvalidRequest)?;
            for _ in 0..100 {
                self.attempts.fetch_add(1, Ordering::SeqCst);
                emit(Event::Text {
                    delta: "x".repeat(100),
                })
                .map_err(|_| ErrorClass::InvalidRequest)?;
            }
            Err(ErrorClass::Disconnected)
        }
    }
    let files = Files::new();
    let attempts = Arc::new(AtomicUsize::new(0));
    let mut guarded = Guarded::new(
        config(),
        files.vault(),
        Counting {
            attempts: attempts.clone(),
        },
    )
    .unwrap();
    let cancel = AtomicBool::new(false);
    assert!(receive(&mut guarded, &request(), &route(), 256, &control(&cancel)).is_err());
    assert_eq!(attempts.load(Ordering::SeqCst), 1);
}
