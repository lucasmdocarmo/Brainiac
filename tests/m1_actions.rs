#![cfg(unix)]
#[path = "support/actions.rs"]
mod support;
use brainiac_core::{
    authority::Effect,
    candidate, evidence,
    executor::{self, CommandSpec, Control},
    journal::Journal,
    patch,
    protocol::records::*,
};
use std::{
    collections::BTreeMap,
    fs,
    sync::atomic::{AtomicBool, Ordering},
};
use support::*;
#[test]
fn patch_edits_adds_deletes_and_preserves_original_with_bound_evidence() {
    let f = Fixture::new();
    let lease = f.lease();
    let p = support::patch(&lease);
    let a = patch_action(&lease, &p);
    let result = apply(&f, &p, &lease).unwrap();
    assert_ne!(result.before, result.after);
    assert_eq!(candidate::read(&lease).unwrap().digest(), result.after);
    assert_eq!(
        fs::read(f.project.join("src/main.rs")).unwrap(),
        b"original\n"
    );
    assert_eq!(
        fs::read(lease.root.join("source/src/main.rs")).unwrap(),
        b"changed\n"
    );
    assert!(!lease.root.join("source/src/old.rs").exists());
    assert!(candidate::read(&lease).unwrap().files["src/new.rs"].executable);
    let j = Journal::open(&f.state).unwrap();
    assert!(j.verified(&attempt()).unwrap());
    let m = evidence::verify(
        j.artifacts(),
        &result.evidence,
        &evidence::Binding {
            candidate: a.proposal.snapshot,
            configuration: a.configuration,
            tool: a.tool,
        },
    )
    .unwrap();
    assert_eq!(m.kind, evidence::Kind::ActionResult);
    let intent: patch::Intent =
        serde_json::from_slice(&j.artifacts().get(&result.intent, 65536).unwrap()).unwrap();
    assert_eq!(
        j.artifacts()
            .get(intent.entries[0].before.as_ref().unwrap(), 65536)
            .unwrap(),
        b"original\n"
    );
}
#[test]
fn reconcile_refuses_a_patch_attempt_that_is_already_settled() {
    let f = Fixture::new();
    let lease = f.lease();
    let p = support::patch(&lease);
    apply(&f, &p, &lease).unwrap();
    let mut j = Journal::open(&f.state).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    assert_eq!(
        patch::reconcile(&mut j, &lease, &attempt(), now).err(),
        Some("reconciliation_required")
    );
    // A later change to the candidate must not make a settled attempt look unknown.
    fs::write(lease.root.join("source/src/main.rs"), "later change\n").unwrap();
    assert_eq!(
        patch::reconcile(&mut j, &lease, &attempt(), now).err(),
        Some("reconciliation_required")
    );
    assert!(j.verified(&attempt()).unwrap());
}
#[test]
fn patch_refusals_happen_before_source_mutation() {
    for case in [
        "stale", "hash", "path", "large", "binary", "denied", "symlink", "hardlink",
    ] {
        let f = Fixture::new();
        let lease = f.lease();
        let mut p = support::patch(&lease);
        match case {
            "stale" => p.base = digest(b"old"),
            "hash" => p.changes[1].before = Some(digest(b"missing")),
            "path" => p.changes[1].path = "../outside".into(),
            "large" => p.changes[1].after = Some("x".repeat(65536)),
            "binary" => p.changes[1].after = Some("\0".into()),
            _ => (),
        };
        let mut a = patch_action(&lease, &p);
        a.proposal.snapshot = p.base.clone();
        if case == "symlink" {
            std::os::unix::fs::symlink(&f.project, lease.root.join("source/src/link")).unwrap();
        }
        if case == "hardlink" {
            fs::hard_link(
                lease.root.join("source/src/main.rs"),
                lease.root.join("source/src/link"),
            )
            .unwrap();
        }
        let mut h = host();
        if case == "denied" {
            h.scope.effects.clear();
        }
        let mut j = Journal::open(&f.state).unwrap();
        assert!(
            admitted(&a, &h, |ad| patch::apply(
                &mut j,
                &lease,
                attempt(),
                &p,
                &a,
                ad
            ))
            .is_err(),
            "{case}"
        );
        assert_eq!(
            fs::read(lease.root.join("source/src/main.rs")).unwrap(),
            b"original\n",
            "{case}"
        );
        assert!(!lease.root.join("source/src/new.rs").exists(), "{case}");
        assert_eq!(
            fs::read(f.project.join("src/main.rs")).unwrap(),
            b"original\n"
        );
    }
}
#[cfg(target_os = "macos")]
fn spec(mode: &str) -> CommandSpec {
    let exe = std::env::current_exe().unwrap();
    CommandSpec {
        api_version: "brainiac-command/v1".into(),
        executable_sha256: digest(&fs::read(&exe).unwrap()),
        executable: exe,
        argv: vec![
            "--ignored".into(),
            "--exact".into(),
            "command_child".into(),
            "--nocapture".into(),
        ],
        env: BTreeMap::from([("BRAINIAC_MODE".into(), mode.into())]),
        source_reads: vec!["src".into()],
        build_directory: "out".into(),
        scratch_directory: "tmp".into(),
        cwd: "build".into(),
        timeout_ms: 3000,
        output_limit: 4096,
        isolation: "macos-reviewed-cooperative/v1".into(),
    }
}
#[cfg(target_os = "macos")]
fn execute(
    f: &Fixture,
    s: &CommandSpec,
    cancel: &AtomicBool,
    secrets: &[Vec<u8>],
) -> executor::RunResult {
    let lease = f.lease();
    let a = action(
        &lease,
        "command",
        Operation::Command { spec: s.digest() },
        s.digest(),
        s.executable_sha256.clone(),
        s.resources(),
        vec![Effect::ReadSource, Effect::ExecuteProcess],
        s.timeout_ms,
    );
    let mut j = Journal::open(&f.state).unwrap();
    let r = admitted(&a, &host(), |ad| {
        executor::execute(
            &mut j,
            &lease,
            attempt(),
            s,
            &a,
            ad,
            &Control {
                cancel,
                secrets,
                reviewed_action: &hash(&a),
            },
        )
    })
    .unwrap();
    assert_eq!(j.verified(&attempt()).unwrap(), r.success);
    r
}
#[cfg(target_os = "macos")]
#[test]
fn commands_capture_failures_deadlines_cancellation_and_bounded_private_output() {
    for mode in [
        "ok",
        "fail",
        "flood",
        "secret",
        "configured-secret",
        "hold",
        "cancel",
    ] {
        let f = Fixture::new();
        let mut s = spec(mode);
        let cancel = AtomicBool::new(false);
        if mode == "hold" {
            s.timeout_ms = 200;
        }
        let r = std::thread::scope(|scope| {
            if mode == "cancel" {
                scope.spawn(|| {
                    std::thread::sleep(std::time::Duration::from_millis(200));
                    cancel.store(true, Ordering::Release);
                });
            }
            execute(&f, &s, &cancel, &[b"private-value".to_vec()])
        });
        match mode {
            "ok" => {
                assert_eq!(r.exit_code, Some(0), "{:?}", r.stderr.bytes);
                assert!(String::from_utf8_lossy(&r.stdout.bytes).contains("fixture passed"));
            }
            "fail" => assert_eq!(r.exit_code, Some(7)),
            "flood" => {
                assert!(r.stdout.truncated || r.stderr.truncated);
                assert!(r.stdout.bytes.len() + r.stderr.bytes.len() <= 4096);
            }
            "secret" | "configured-secret" => {
                assert!(r.stdout.withheld);
                assert!(r.stdout.bytes.is_empty());
            }
            "hold" => {
                assert!(r.timed_out);
                assert_eq!(r.signal, Some(9));
            }
            "cancel" => {
                assert!(r.cancelled);
                assert_eq!(r.signal, Some(9));
            }
            _ => unreachable!(),
        }
        assert!(r.elapsed_ms < 5000);
        let state = Journal::open(&f.state)
            .unwrap()
            .attempt(&attempt())
            .unwrap()
            .state;
        assert_eq!(
            serde_json::to_value(state).unwrap(),
            if mode == "ok" {
                "succeeded"
            } else if mode == "cancel" {
                "cancelled"
            } else {
                "failed"
            }
        );
    }
}
#[cfg(target_os = "macos")]
#[test]
fn sandbox_denies_private_reads_source_writes_network_and_link_escape() {
    let f = Fixture::new();
    let private = f.tmp.path().join("private");
    fs::write(&private, "host private bytes").unwrap();
    let src = f.work.join("test/source/src/main.rs");
    let scratch = f.work.join("test/scratch/tmp");
    fs::create_dir(&scratch).unwrap();
    std::os::unix::fs::symlink(&private, scratch.join("escape")).unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let mut s = spec("isolation");
    for (k, v) in [
        ("BRAINIAC_PRIVATE", private.display().to_string()),
        ("BRAINIAC_SOURCE", src.display().to_string()),
        (
            "BRAINIAC_PORT",
            listener.local_addr().unwrap().port().to_string(),
        ),
    ] {
        s.env.insert(k.into(), v);
    }
    let control = std::process::Command::new(&s.executable)
        .args(&s.argv)
        .envs(&s.env)
        .env("BRAINIAC_CONTROL", "1")
        .env("TMPDIR", &scratch)
        .output()
        .unwrap();
    assert!(
        control.status.success(),
        "{}",
        String::from_utf8_lossy(&control.stderr)
    );
    let r = execute(&f, &s, &AtomicBool::new(false), &[]);
    assert_eq!(
        r.exit_code,
        Some(0),
        "{}",
        String::from_utf8_lossy(&r.stderr.bytes)
    );
    assert!(String::from_utf8_lossy(&r.stdout.bytes).contains("isolation passed"));
    assert_eq!(fs::read(&src).unwrap(), b"original\n");
    assert_eq!(fs::read(&private).unwrap(), b"host private bytes");
}
#[cfg(target_os = "macos")]
#[test]
#[ignore = "reviewed native subprocess fixture exercised by command executor tests"]
fn command_child() {
    use std::io::{Read, Write};
    let mode = std::env::var("BRAINIAC_MODE").unwrap();
    match mode.as_str() {
        "ok" => {
            assert!(std::env::var_os("CARGO_HOME").is_none());
            assert!(std::env::var_os("RUSTUP_HOME").is_none());
            assert_eq!(std::io::stdin().read(&mut [0]).unwrap(), 0);
            eprintln!("fixture stderr");
            println!("fixture passed");
        }
        "pipeline" => {
            assert!(std::env::var_os("BRAINIAC_PARENT_SECRET").is_none());
            assert_eq!(
                fs::read(std::env::var("BRAINIAC_SOURCE").unwrap()).unwrap(),
                b"changed\n"
            );
            fs::write("verified.txt", "checked patched candidate").unwrap();
            println!("candidate verified");
        }
        "tree-normal" | "tree-hold" | "tree-cancel" => {
            #[allow(clippy::zombie_processes)] // Deliberate orphan exercises supervisor cleanup.
            let child = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--ignored", "--exact", "command_child", "--nocapture"])
                .env("BRAINIAC_MODE", "leaf")
                .spawn()
                .unwrap();
            fs::write(
                std::path::Path::new(&std::env::var("TMPDIR").unwrap()).join("grandchild.pid"),
                child.id().to_string(),
            )
            .unwrap();
            if mode != "tree-normal" {
                std::thread::sleep(std::time::Duration::from_secs(20));
            }
        }
        "leaf" => std::thread::sleep(std::time::Duration::from_secs(20)),
        "fail" => std::process::exit(7),
        "flood" => {
            let b = vec![b'x'; 100_000];
            std::io::stdout().write_all(&b).unwrap();
            std::io::stderr().write_all(&b).unwrap();
        }
        "secret" => println!("{}", concat!("ghp_", "123456789012345678901234567890")),
        "configured-secret" => println!("private-value"),
        "hold" | "cancel" => std::thread::sleep(std::time::Duration::from_secs(20)),
        "isolation" => {
            let control = std::env::var_os("BRAINIAC_CONTROL").is_some();
            let private = std::env::var("BRAINIAC_PRIVATE").unwrap();
            let source = std::env::var("BRAINIAC_SOURCE").unwrap();
            let tmp = std::path::PathBuf::from(std::env::var("TMPDIR").unwrap());
            assert_eq!(fs::read(&private).is_ok(), control);
            assert_eq!(fs::read(tmp.join("escape")).is_ok(), control);
            assert_eq!(
                fs::OpenOptions::new().write(true).open(&source).is_ok(),
                control
            );
            let port: u16 = std::env::var("BRAINIAC_PORT").unwrap().parse().unwrap();
            assert_eq!(
                std::net::TcpStream::connect(("127.0.0.1", port)).is_ok(),
                control
            );
            fs::write(tmp.join("allowed"), "scratch allowed").unwrap();
            assert_eq!(fs::read(&source).unwrap(), b"original\n");
            println!("isolation passed");
        }
        _ => panic!("unknown mode"),
    }
}

#[cfg(target_os = "macos")]
#[test]
fn descendants_are_stopped_on_parent_exit_deadline_and_cancel() {
    for mode in ["tree-normal", "tree-hold", "tree-cancel"] {
        let f = Fixture::new();
        let mut s = spec(mode);
        let cancel = AtomicBool::new(false);
        if mode == "tree-hold" {
            s.timeout_ms = 700;
        }
        let r = std::thread::scope(|scope| {
            if mode == "tree-cancel" {
                scope.spawn(|| {
                    let pid = f.work.join("test/scratch/tmp/grandchild.pid");
                    let until = std::time::Instant::now() + std::time::Duration::from_secs(4);
                    while !pid.exists() && std::time::Instant::now() < until {
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                    cancel.store(true, Ordering::Release);
                });
            }
            execute(&f, &s, &cancel, &[])
        });
        if mode == "tree-normal" {
            assert_eq!(r.exit_code, Some(0));
        }
        if mode == "tree-hold" {
            assert!(r.timed_out);
        }
        if mode == "tree-cancel" {
            assert!(r.cancelled);
        }
        let pid: i32 = fs::read_to_string(f.work.join("test/scratch/tmp/grandchild.pid"))
            .unwrap()
            .parse()
            .unwrap();
        assert!(pid > 1);
        let until = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            // SAFETY: signal zero observes this fixture's recorded PID only.
            if unsafe { libc::kill(pid, 0) } == -1
                && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
            {
                break;
            }
            assert!(
                std::time::Instant::now() < until,
                "descendant still present: {mode}"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}
#[cfg(target_os = "macos")]
#[test]
fn command_naming_a_missing_source_path_is_refused_before_it_is_journaled() {
    let f = Fixture::new();
    let lease = f.lease();
    let mut s = spec("ok");
    s.source_reads.push("src/typo.rs".into());
    let a = action(
        &lease,
        "typo",
        Operation::Command { spec: s.digest() },
        s.digest(),
        s.executable_sha256.clone(),
        s.resources(),
        vec![Effect::ReadSource, Effect::ExecuteProcess],
        s.timeout_ms,
    );
    let cancel = AtomicBool::new(false);
    {
        let mut j = Journal::open(&f.state).unwrap();
        let refused = admitted(&a, &host(), |ad| {
            executor::execute(
                &mut j,
                &lease,
                attempt(),
                &s,
                &a,
                ad,
                &Control {
                    cancel: &cancel,
                    secrets: &[],
                    reviewed_action: &hash(&a),
                },
            )
        });
        assert_eq!(refused.err(), Some("unsafe_command_source"));
        assert!(!lease.root.join("build/out").exists());
        // Nothing was journaled, so there is no attempt left in an unknown state.
        assert_eq!(j.report().unwrap()["attempts"], serde_json::json!([]));
    }
    drop(lease);
    // The journal is not blocked: a correct command runs next.
    assert!(execute(&f, &spec("ok"), &cancel, &[]).success);
}
#[cfg(target_os = "macos")]
#[test]
fn unsupported_and_unauthorized_commands_never_dispatch() {
    for case in [
        "hostile",
        "denied",
        "tool",
        "environment",
        "cancelled",
        "spec",
    ] {
        let f = Fixture::new();
        let lease = f.lease();
        let mut s = spec("ok");
        if case == "hostile" {
            s.isolation = "untrusted-session-escape/v1".into();
        }
        if case == "environment" {
            s.env
                .insert("DYLD_INSERT_LIBRARIES".into(), "/tmp/injected".into());
        }
        if case == "tool" {
            s.executable_sha256 = digest(b"wrong");
        }
        let mut a = action(
            &lease,
            "refuse",
            Operation::Command { spec: s.digest() },
            s.digest(),
            s.executable_sha256.clone(),
            s.resources(),
            vec![Effect::ReadSource, Effect::ExecuteProcess],
            s.timeout_ms,
        );
        if case == "spec" {
            a.artifact = digest(b"other");
        }
        let mut h = host();
        if case == "denied" {
            h.revoked = true;
        }
        let mut j = Journal::open(&f.state).unwrap();
        let cancel = AtomicBool::new(case == "cancelled");
        assert!(
            admitted(&a, &h, |ad| executor::execute(
                &mut j,
                &lease,
                attempt(),
                &s,
                &a,
                ad,
                &Control {
                    cancel: &cancel,
                    secrets: &[],
                    reviewed_action: &hash(&a),
                }
            ))
            .is_err(),
            "{case}"
        );
        assert!(!lease.root.join("build/out").exists(), "{case}");
    }
}
#[cfg(target_os = "macos")]
fn cli_command(
    f: &Fixture,
    kind: &str,
    specification: &impl serde::Serialize,
    a: &brainiac_core::policy::ResolvedAction,
    id: &str,
    expiry: u64,
) -> std::process::Command {
    use serde_json::json;
    let root = f.tmp.path();
    let input = root.join("input.json");
    let request = root.join("request.json");
    let grant = root.join("grant.json");
    fs::write(&input, serde_json::to_vec(specification).unwrap()).unwrap();
    fs::write(&request, serde_json::to_vec(a).unwrap()).unwrap();
    fs::write(
        &grant,
        serde_json::to_vec(&json!({
            "grant":"grant:cli","revision":1,"expires_at_ms":expiry,"revoked":false,
            "host":scope(),"project":scope(),"run":scope(),"backend":scope(),
            "snapshot":a.proposal.snapshot,"configuration":a.configuration,"run_id":a.proposal.run,
            "action_digest":hash(a),"redactions":[],"reviewed_command":true
        }))
        .unwrap(),
    )
    .unwrap();
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_brainiac"));
    command
        .args([
            kind,
            if kind == "patch" { "apply" } else { "run" },
            "--root",
            f.work.to_str().unwrap(),
            "--run",
            "test",
            "--journal",
            f.state.to_str().unwrap(),
            "--file",
            input.to_str().unwrap(),
            "--request",
            request.to_str().unwrap(),
            "--grant",
            grant.to_str().unwrap(),
            "--attempt",
            id,
            "--json",
        ])
        .env("BRAINIAC_PARENT_SECRET", "parent-only-value");
    command
}
#[cfg(target_os = "macos")]
#[test]
fn cli_m1_exit_patch_then_real_command_with_evidence_and_refusals() {
    let f = Fixture::new();
    let lease = f.lease();
    let p = support::patch(&lease);
    let mut a = patch_action(&lease, &p);
    drop(lease);
    let expired = cli_command(&f, "patch", &p, &a, "attempt:expired", 0)
        .output()
        .unwrap();
    assert!(!expired.status.success());
    assert_eq!(
        fs::read(f.work.join("test/source/src/main.rs")).unwrap(),
        b"original\n"
    );
    a.proposal.id = ActionId::try_from("action:authorized-patch".to_owned()).unwrap();
    let out = cli_command(&f, "patch", &p, &a, "attempt:patch", u64::MAX)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let result: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let lease = f.lease();
    assert_eq!(result["after"], candidate::read(&lease).unwrap().digest());
    let mut s = spec("pipeline");
    s.env.insert(
        "BRAINIAC_SOURCE".into(),
        lease.root.join("source/src/main.rs").display().to_string(),
    );
    let a = action(
        &lease,
        "verify",
        Operation::Command { spec: s.digest() },
        s.digest(),
        s.executable_sha256.clone(),
        s.resources(),
        vec![Effect::ReadSource, Effect::ExecuteProcess],
        s.timeout_ms,
    );
    drop(lease);
    let out = cli_command(&f, "command", &s, &a, "attempt:check", u64::MAX)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let r: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(r["exit_code"], 0);
    let j = Journal::open(&f.state).unwrap();
    for id in ["attempt:patch", "attempt:check"] {
        assert!(
            j.verified(&AttemptId::try_from(id.to_owned()).unwrap())
                .unwrap()
        );
    }
    assert_eq!(
        fs::read(f.project.join("src/main.rs")).unwrap(),
        b"original\n"
    );
}

#[test]
fn schemas_and_preview_are_reviewable_and_inert() {
    for cmd in ["patch", "command"] {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_brainiac"))
            .args([cmd, "schema"])
            .output()
            .unwrap();
        assert!(out.status.success());
        let actual: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        let saved: serde_json::Value = serde_json::from_slice(
            &fs::read(format!(
                "{}/schemas/{cmd}-v1.json",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap(),
        )
        .unwrap();
        assert_eq!(actual, saved);
    }
    let f = Fixture::new();
    let lease = f.lease();
    let p = support::patch(&lease);
    let before = candidate::read(&lease).unwrap().digest();
    let v = patch::preview(&lease, &p).unwrap();
    assert_eq!(v["changes"][0]["before"], "original\n");
    assert_eq!(v["changes"][0]["after"], "changed\n");
    assert_eq!(candidate::read(&lease).unwrap().digest(), before);
    assert_eq!(fs::read_dir(&f.state).unwrap().count(), 0);
}

#[cfg(target_os = "macos")]
#[test]
fn cli_signal_cancels_and_reports_nonzero_with_durable_result() {
    let f = Fixture::new();
    let lease = f.lease();
    let mut s = spec("tree-hold");
    s.timeout_ms = 5000;
    let a = action(
        &lease,
        "signal",
        Operation::Command { spec: s.digest() },
        s.digest(),
        s.executable_sha256.clone(),
        s.resources(),
        vec![Effect::ReadSource, Effect::ExecuteProcess],
        s.timeout_ms,
    );
    drop(lease);
    let child = cli_command(&f, "command", &s, &a, "attempt:signal", u64::MAX)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(4);
    while !f.work.join("test/scratch/tmp/grandchild.pid").exists() {
        assert!(
            std::time::Instant::now() < until,
            "CLI command never became ready"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    // SAFETY: this still-owned, unreaped CLI child receives the cancellation signal.
    assert_eq!(unsafe { libc::kill(child.id() as i32, libc::SIGINT) }, 0);
    let out = child.wait_with_output().unwrap();
    assert_eq!(
        out.status.code(),
        Some(3),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let r: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(r["cancelled"], true);
    assert_eq!(r["success"], false);
    let j = Journal::open(&f.state).unwrap();
    let id = AttemptId::try_from("attempt:signal".to_owned()).unwrap();
    assert!(!j.verified(&id).unwrap());
    assert_eq!(
        j.attempt(&id).unwrap().state,
        brainiac_core::journal::State::Cancelled
    );
    let m = evidence::verify(
        j.artifacts(),
        r["evidence"].as_str().unwrap(),
        &evidence::Binding {
            candidate: a.proposal.snapshot,
            configuration: a.configuration,
            tool: a.tool,
        },
    )
    .unwrap();
    assert_eq!(m.result, CheckResult::Failed);
    assert!(!m.redacted && !m.truncated);
}
