#![cfg(target_os = "macos")]
#[path = "support/native.rs"]
mod native;
#[path = "support/workflow.rs"]
mod support;
use brainiac_core::{
    checks::{self, Adapter, Options, Phase},
    control,
    protocol::records::*,
    reasoning, review,
    supervisor::{Guard, Packet, Supervisor, Work},
};
use serde_json::{Value, json};
use std::{
    fs,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use support::*;
fn patch_packet(s: &Supervisor, lang: &str, name: &str, content: String) -> Packet {
    let mut p = edit(s, lang);
    if let Work::Patch(change) = &mut p.work {
        change.changes[0].after = Some(content);
        p.action.artifact = change.digest();
        p.action.proposal.operation = Operation::Patch {
            diff: change.digest(),
        };
    }
    p.action.proposal.id = format!("action:{name}").try_into().unwrap();
    p
}
fn check(s: &mut Supervisor, lang: &str, phase: Phase, name: &str, deps: Vec<ActionId>) -> Value {
    let t = s
        .next()
        .unwrap_or_else(|e| panic!("{e}: {}", s.report().unwrap()));
    let o = Options {
        api_version: "brainiac-check-options/v1".into(),
        adapter: if lang == "rust" {
            Adapter::Cargo
        } else {
            Adapter::CmakeCtest
        },
        phase,
        dependencies: deps,
        action: format!("action:{name}").try_into().unwrap(),
        task: t.task().clone(),
        build_directory: if lang == "rust" {
            format!("{name}-out")
        } else {
            "out".into()
        },
        scratch_directory: if lang == "rust" {
            format!("{name}-tmp")
        } else {
            "tmp".into()
        },
        timeout_ms: 30000,
        output_limit: 65536,
        preset: if phase == Phase::Configure {
            Some("fixture-debug".into())
        } else {
            None
        },
        arguments: vec![],
        explicit_tool: None,
    };
    let c = checks::plan(s.lease(), &o, native::tools()).unwrap();
    let p = Packet {
        api_version: "brainiac-workflow-packet/v1".into(),
        sequence: t.sequence(),
        task: t.task().clone(),
        action: c.action(o.action, o.task),
        work: Work::Check(Box::new(c)),
        script: None,
    };
    let result = run(s, &p, false).unwrap();
    if phase != Phase::Test && result["workflow"]["guard"]["failure"] == "check_failed" {
        panic!("native setup failed: {}", s.diagnose().unwrap());
    }
    result
}
fn checks(s: &mut Supervisor, lang: &str, round: &str) -> Value {
    let mut deps = vec![];
    if lang == "cpp" {
        check(
            s,
            lang,
            Phase::Configure,
            &format!("{round}-configure"),
            vec![],
        );
        deps = vec![format!("action:{round}-configure").try_into().unwrap()];
    }
    check(s, lang, Phase::Build, &format!("{round}-build"), deps);
    check(
        s,
        lang,
        Phase::Test,
        &format!("{round}-test"),
        vec![format!("action:{round}-build").try_into().unwrap()],
    )
}
fn source(s: &Supervisor, lang: &str) -> String {
    fs::read_to_string(s.lease().root.join("source").join(if lang == "rust" {
        "parser/src/lib.rs"
    } else {
        "src/parser_tests.cpp"
    }))
    .unwrap()
}
fn seed_failure(s: &mut Supervisor, lang: &str) -> String {
    let p = design(s, "design");
    run(s, &p, false).unwrap();
    let correct = source(s, lang);
    // Alter implementation, keep all original boundary tests and their oracles.
    let broken = if lang == "rust" {
        correct.replace(
            "if input.is_empty()",
            "if input.is_empty() || input == \"1\"",
        )
    } else {
        correct.replace(
            "if (input.empty())",
            "if (input.empty() || input == \"000000000000000000000001\")",
        )
    };
    // Rust's leading-zero boundary also exercises this seeded behavioral defect.
    let broken = broken.replace("input == \"1\"", "input == \"000000000000000000000001\"");
    assert_ne!(correct, broken);
    let p = patch_packet(s, lang, "broken", broken);
    run(s, &p, false).unwrap();
    let r = checks(s, lang, "before");
    assert_eq!(r["workflow"]["guard"]["failure"], "check_failed", "{r}");
    correct
}
fn cli(
    f: &fixture::Fixture,
    j: &std::path::Path,
    op: &str,
    extra: &[(&str, &std::path::Path)],
    code: i32,
) -> Value {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_brainiac"));
    command
        .args(["workflow", op, "--root"])
        .arg(&f.work)
        .args(["--run", "test", "--journal"])
        .arg(j)
        .arg("--store")
        .arg(&f.store);
    for (flag, path) in extra {
        command.arg(flag).arg(path);
    }
    let output = command.output().unwrap();
    assert_eq!(
        output.status.code(),
        Some(code),
        "{} {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}
fn authority(r: &reasoning::Request) -> review::Authority {
    review::Authority::attest(
        "test-host".into(),
        "review-session".into(),
        "implementation-session".into(),
        r.digest().unwrap(),
        u64::MAX,
    )
    .unwrap()
}
#[test]
fn real_rust_cpp_failure_repair_and_independent_review_preserve_evidence() {
    for lang in ["rust", "cpp"] {
        let (f, j, id) = setup(lang);
        let mut s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
        s.activate(&id).unwrap();
        let correct = seed_failure(&mut s, lang);
        let d = s.diagnose().unwrap();
        assert_eq!(d["class"], "tests_failed");
        let failed_receipt = d["evidence"].as_str().unwrap().to_string();
        let failed_bytes = brainiac_core::artifact_store::Store::open(&j.join("artifacts"))
            .unwrap()
            .get(&failed_receipt, 65536)
            .unwrap();
        if lang == "rust" {
            let proof = j.join("artifacts").join(&failed_receipt);
            let withheld = f.tmp.path().join("withheld-failure");
            fs::rename(&proof, &withheld).unwrap();
            assert!(s.diagnose().is_err());
            let seq = s.report().unwrap()["sequence"].as_u64().unwrap();
            assert_eq!(
                s.retry(
                    &"task:verify".to_string().try_into().unwrap(),
                    brainiac_core::supervisor::Failure::CheckFailed,
                    "Missing diagnostics must not unlock an ordinary retry",
                    seq
                )
                .err(),
                Some("repair_required")
            );
            fs::rename(&withheld, &proof).unwrap();
        }
        let seq = s.report().unwrap()["sequence"].as_u64().unwrap();
        if lang == "cpp" {
            drop(s);
            assert_eq!(cli(&f, &j, "diagnose", &[], 0)["class"], "tests_failed");
            let decision = f.tmp.path().join("repair.json");
            fs::write(&decision,serde_json::to_vec(&json!({"sequence":seq,"reason":"Native boundary failure requires a corrected implementation"})).unwrap()).unwrap();
            cli(&f, &j, "repair", &[("--file", &decision)], 0);
            s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
        } else {
            s.repair(
                seq,
                "Native boundary failure requires a corrected implementation",
            )
            .unwrap();
        }
        let t = s.next().unwrap();
        let request = s.request(&t).unwrap();
        assert!(request.context.join("\n").contains("tests_failed"));
        let p = patch_packet(&s, lang, "repair", correct);
        run(&mut s, &p, false).unwrap();
        let r = checks(&mut s, lang, "after");
        assert_eq!(r["workflow"]["guard"]["kind"], "review_required", "{r}");
        let mut request = s.review_request().unwrap();
        if lang == "rust" {
            let a = authority(&request);
            let mut bad = fixture::script(
                &request,
                json!({"schema":reasoning::REPLY_VERSION,"body":{"review_draft":{"summary":"Invalid source link","findings":[{"id":"F0","path":"missing.cpp","line":1,"description":"Unknown file","recommendation":"Inspect it"}],"uncertainty":[]}}}),
            );
            assert_eq!(
                s.review(&a, &mut bad, &AtomicBool::new(false), 1000).err(),
                Some("review_finding_path_missing")
            );
            request = s.review_request().unwrap();
        }
        assert_eq!(request.purpose, reasoning::Purpose::Review);
        assert!(request.context.join("\n").contains("parse_bounded"));
        assert!(
            review::Authority::attest(
                "host".into(),
                "same".into(),
                "same".into(),
                request.digest().unwrap(),
                u64::MAX
            )
            .is_err()
        );
        let a = authority(&request);
        let path = if lang == "rust" {
            "parser/src/lib.rs"
        } else {
            "src/parser_tests.cpp"
        };
        let draft = json!({"summary":"Review exact candidate against observed boundary tests","findings":[{"id":"F1","path":path,"line":1,"description":"Verify caller bound behavior","recommendation":"Confirm existing boundary tests exercise the caller-selected maximum"}],"uncertainty":if lang=="rust"{json!(["One boundary needs explicit reinspection"])}else{json!([])}});
        let mut script = fixture::script(
            &request,
            json!({"schema":reasoning::REPLY_VERSION,"body":{"review_draft":draft}}),
        );
        let expired = review::Authority::attest(
            "host".into(),
            "review".into(),
            "implement".into(),
            request.digest().unwrap(),
            0,
        )
        .unwrap();
        assert_eq!(
            s.review(&expired, &mut script, &AtomicBool::new(false), 1000)
                .err(),
            Some("review_authority_mismatch")
        );
        assert_eq!(script.remaining(), 1);
        let r = if lang == "cpp" {
            let grant = f.tmp.path().join("review-grant.json");
            let input = f.tmp.path().join("review-input.json");
            fs::write(&grant, serde_json::to_vec(&a).unwrap()).unwrap();
            let raw = json!({"apiVersion":"brainiac-script/v1","name":"review","steps":[{"request":request.digest().unwrap(),"output":serde_json::to_string(&json!({"schema":reasoning::REPLY_VERSION,"body":{"review_draft":draft}})).unwrap()}]});
            fs::write(
                &input,
                serde_json::to_vec(&json!({"script":raw.to_string(),"timeout_ms":1000})).unwrap(),
            )
            .unwrap();
            drop(s);
            assert_eq!(
                cli(&f, &j, "review-prepare", &[], 0)["requestDigest"],
                request.digest().unwrap().as_str()
            );
            let r = cli(
                &f,
                &j,
                "review",
                &[("--file", &input), ("--grant", &grant)],
                3,
            );
            s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
            r
        } else {
            s.review(&a, &mut script, &AtomicBool::new(false), 1000)
                .unwrap()
        };
        assert_eq!(r["guard"]["kind"], "review_blocked");
        let receipt = r["guard"]["receipt"].as_str().unwrap().to_string();
        let dispositions=vec![review::Disposition{finding:"F1".into(),rationale:"False positive: exact unchanged test suite covers caller-selected bound and the repaired candidate passed it".into()}];
        let a = authority(&s.review_request().unwrap());
        assert_eq!(
            s.dispose_review(&a, &receipt, dispositions.clone()).err(),
            Some("review_disposition_authority_required")
        );
        let binding = review::disposition_digest(&receipt, &dispositions);
        let a = a.authorize_dispositions(binding);
        let mut forged = dispositions.clone();
        forged[0].rationale = "Changed after host authorization".into();
        assert_eq!(
            s.dispose_review(&a, &receipt, forged).err(),
            Some("review_disposition_authority_required")
        );
        let r = if lang == "cpp" {
            let input = f.tmp.path().join("dispositions.json");
            let grant = f.tmp.path().join("disposition-grant.json");
            fs::write(
                &input,
                serde_json::to_vec(&json!({"receipt":receipt,"dispositions":dispositions}))
                    .unwrap(),
            )
            .unwrap();
            fs::write(&grant, serde_json::to_vec(&a).unwrap()).unwrap();
            let hash = std::process::Command::new(env!("CARGO_BIN_EXE_brainiac"))
                .args(["workflow", "disposition-digest", "--file"])
                .arg(&input)
                .output()
                .unwrap();
            assert!(hash.status.success());
            assert_eq!(
                serde_json::from_slice::<Value>(&hash.stdout).unwrap()["digest"],
                review::disposition_digest(&receipt, &dispositions).as_str()
            );
            drop(s);
            let r = cli(
                &f,
                &j,
                "review-dispose",
                &[("--file", &input), ("--grant", &grant)],
                0,
            );
            s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
            r
        } else {
            s.dispose_review(&a, &receipt, dispositions).unwrap()
        };
        let r = if lang == "rust" {
            assert_eq!(r["guard"]["kind"], "review_blocked");
            let request = s.review_request().unwrap();
            let a = authority(&request);
            let mut script = fixture::script(
                &request,
                json!({"schema":reasoning::REPLY_VERSION,"body":{"review_draft":{"summary":"Reinspection resolved the stated uncertainty against exact source and evidence","findings":[],"uncertainty":[]}}}),
            );
            s.review(&a, &mut script, &AtomicBool::new(false), 1000)
                .unwrap()
        } else {
            r
        };
        assert_eq!(r["guard"]["kind"], "tasks_satisfied");
        let current = r["state"]["candidate"].as_str().unwrap().to_string();
        let config = s.lease().record.configuration.clone();
        drop(s);
        let journal = brainiac_core::journal::Journal::open(&j).unwrap();
        let tool = native::tools().digest();
        assert!(
            brainiac_core::supervisor::observed_review(
                &journal, "run:test", &current, &config, &tool
            )
            .is_ok()
        );

        assert_eq!(
            journal.artifacts().get(&failed_receipt, 65536).unwrap(),
            failed_bytes
        );
        drop(journal);
        let s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
        let path = s.lease().root.join("source").join(if lang == "rust" {
            "parser/src/lib.rs"
        } else {
            "src/parser_tests.cpp"
        });
        fs::write(
            &path,
            fs::read_to_string(&path).unwrap() + "\n// Later source revision invalidates review.\n",
        )
        .unwrap();
        let changed = brainiac_core::candidate::read(s.lease()).unwrap().digest();
        assert_ne!(changed, current);
        assert_eq!(s.report().err(), Some("workflow_candidate_drift"));
        drop(s);
        let journal = brainiac_core::journal::Journal::open(&j).unwrap();
        assert!(
            brainiac_core::supervisor::observed_review(
                &journal, "run:test", &changed, &config, &tool
            )
            .is_err()
        );
    }
}
#[test]
fn repair_stops_on_no_progress_and_repeated_native_failure() {
    for mode in [0, 1, 2] {
        let repeat = mode == 1;
        let (f, j, mut id) = setup("rust");
        if mode == 2 {
            let lease = f.lease();
            let input = f.input(&lease);
            let mut draft = fixture::draft();
            draft["tasks"][2]["budget"]["wallTimeSeconds"] = json!(180);
            draft["tasks"][2]["budget"]["maxAttempts"] = json!(1);
            id = f.run(&lease, &input, draft).id;
        }
        let mut s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
        s.activate(&id).unwrap();
        seed_failure(&mut s, "rust");
        let seq = s.report().unwrap()["sequence"].as_u64().unwrap();
        let result = s.repair(seq, "Attempt bounded correction").unwrap();
        if mode == 2 {
            assert_eq!(result["guard"]["reason"], "repair_budget_exhausted");
            assert!(s.next().is_err());
            continue;
        }
        let mut content = source(&s, "rust");
        if repeat {
            content.push_str("\n// Incorrect repair leaves the defect.\n");
        }
        let p = patch_packet(&s, "rust", "repair", content);
        let r = run(&mut s, &p, false).unwrap();
        if repeat {
            checks(&mut s, "rust", "repeat");
            let seq = s.report().unwrap()["sequence"].as_u64().unwrap();
            s.repair(seq, "Do not repeat the same failure indefinitely")
                .unwrap();
        } else {
            assert_eq!(r["workflow"]["guard"]["reason"], "repair_no_progress");
        }
        assert!(matches!(s.guard().unwrap(), Guard::Stopped { .. }));
        assert!(s.next().is_err());
        drop(s);
        let s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
        assert!(matches!(s.guard().unwrap(), Guard::Stopped { .. }));
    }
}
struct Delayed {
    script: reasoning::Scripted,
}
impl reasoning::Backend for Delayed {
    fn generate(
        &mut self,
        r: &reasoning::Request,
        c: &control::Control<'_>,
    ) -> Result<Vec<u8>, &'static str> {
        c.wait(Duration::from_secs(2))?;
        reasoning::Backend::generate(&mut self.script, r, c)
    }
}
#[test]
fn active_reasoning_cancel_deadline_and_idle_run_cancel_survive_restart() {
    for deadline in [false, true] {
        let (f, j, id) = setup("rust");
        let mut s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
        s.activate(&id).unwrap();
        let t = s.next().unwrap();
        let r = s.request(&t).unwrap();
        let p = design(&s, "unused");
        let mut backend = Delayed {
            script: fixture::script(
                &r,
                json!({"schema":"brainiac-protocol/v1","body":{"request":p.action.proposal}}),
            ),
        };
        let cancel = AtomicBool::new(false);
        let start = Instant::now();
        std::thread::scope(|scope| {
            if !deadline {
                scope.spawn(|| {
                    std::thread::sleep(Duration::from_millis(25));
                    cancel.store(true, Ordering::Release);
                });
            }
            let result = s.reason(&t, &mut backend, &cancel, 100).unwrap();
            assert_eq!(
                result["workflow"]["guard"]["reason"],
                if deadline {
                    "deadline_exceeded"
                } else {
                    "cancelled"
                }
            );
        });
        assert!(start.elapsed() < Duration::from_secs(1));
        assert_eq!(backend.script.remaining(), 1);
        drop(s);
        let mut s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
        assert!(s.next().is_err());
        assert_eq!(s.activate(&id).err(), Some("workflow_stopped"));
    }
    let (f, j, id) = setup("cpp");
    let mut s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
    s.activate(&id).unwrap();
    assert_eq!(s.cancel(0, "stale").err(), Some("stale_workflow_cursor"));
    let seq = s.report().unwrap()["sequence"].as_u64().unwrap();
    drop(s);
    let decision = f.tmp.path().join("cancel.json");
    fs::write(
        &decision,
        serde_json::to_vec(&json!({"sequence":seq,"reason":"Operator stopped the run"})).unwrap(),
    )
    .unwrap();
    assert_eq!(
        cli(&f, &j, "cancel", &[("--file", &decision)], 3)["guard"]["reason"],
        "cancelled"
    );
    assert_eq!(cli(&f, &j, "status", &[], 3)["guard"]["kind"], "stopped");
}
#[test]
fn workflow_cancels_active_native_process_group_and_preserves_terminal_state() {
    let (f, j, id) = setup("rust");
    let mut s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
    s.activate(&id).unwrap();
    let p = design(&s, "design");
    run(&mut s, &p, false).unwrap();
    let p = edit(&s, "rust");
    run(&mut s, &p, false).unwrap();
    let mut p = sleep_packet(&s, "cancel-active");
    // Native test fixture recursively starts the same reviewed executable.
    if let Work::Command(c) = &mut p.work {
        let tool =
            brainiac_core::toolchain::Tool::inspect(&std::env::current_exe().unwrap()).unwrap();
        c.executable = tool.path;
        c.executable_sha256 = tool.sha256.clone();
        c.argv = vec!["--exact".into(), "tree_child".into(), "--ignored".into()];
        p.action.tool = tool.sha256;
        p.action.artifact = c.digest();
        p.action.proposal.operation = Operation::Command { spec: c.digest() };
    }
    let child_marker = s.lease().root.join("build/out/child.pid");
    let cancel = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let end = Instant::now() + Duration::from_secs(10);
            while !child_marker.exists() {
                assert!(Instant::now() < end);
                std::thread::sleep(Duration::from_millis(5));
            }
            cancel.store(true, Ordering::Release);
        });
        let r = run_with_cancel(&mut s, &p, false, &cancel).unwrap();
        if r["workflow"]["guard"]["reason"] != "cancelled" {
            let db = rusqlite::Connection::open(j.join("state.db")).unwrap();
            let evidence: String = db
                .query_row(
                    "SELECT evidence FROM attempts WHERE action='action:cancel-active'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            let store = brainiac_core::artifact_store::Store::open(&j.join("artifacts")).unwrap();
            let m: Value = serde_json::from_slice(&store.get(&evidence, 65536).unwrap()).unwrap();
            let v: Value = serde_json::from_slice(
                &store.get(m["payload"].as_str().unwrap(), 1048576).unwrap(),
            )
            .unwrap();
            for key in ["stdout", "stderr"] {
                let bytes: Vec<u8> = serde_json::from_value(v[key]["bytes"].clone()).unwrap();
                eprintln!("{key}: {}", String::from_utf8_lossy(&bytes));
            }
        }
        assert_eq!(r["workflow"]["guard"]["reason"], "cancelled", "{r}");
    });
    drop(s);
    let s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
    assert!(matches!(s.guard().unwrap(), Guard::Stopped { .. }));
    let db = rusqlite::Connection::open(j.join("state.db")).unwrap();
    let (state, external): (String, String) = db
        .query_row(
            "SELECT state,external_identity FROM attempts WHERE action='action:cancel-active'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(state, "cancelled");
    let group: i32 = external
        .strip_prefix("process-group:")
        .unwrap()
        .parse()
        .unwrap();
    assert!(group > 1);
    // SAFETY: signal zero observes absence; it does not signal the numeric identity.
    assert_eq!(unsafe { libc::kill(-group, 0) }, -1);
    assert_eq!(
        std::io::Error::last_os_error().raw_os_error(),
        Some(libc::ESRCH)
    );
}

#[test]
fn cancellation_before_dispatch_and_native_deadline_cannot_be_retried_as_success() {
    for active in [false, true] {
        let (f, j, id) = setup("rust");
        let mut s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
        s.activate(&id).unwrap();
        if active {
            let p = design(&s, "design");
            run(&mut s, &p, false).unwrap();
            let p = edit(&s, "rust");
            run(&mut s, &p, false).unwrap();
            let mut p = sleep_packet(&s, "deadline");
            if let Work::Command(c) = &mut p.work {
                c.timeout_ms = 100;
                p.action.timeout_ms = 100;
                p.action.artifact = c.digest();
                p.action.proposal.operation = Operation::Command { spec: c.digest() };
            }
            let r = run(&mut s, &p, false).unwrap();
            assert_eq!(r["workflow"]["guard"]["reason"], "deadline_exceeded");
        } else {
            let p = design(&s, "cancelled-before");
            let r = run_with_cancel(&mut s, &p, false, &AtomicBool::new(true)).unwrap();
            assert_eq!(r["workflow"]["guard"]["reason"], "cancelled");
            let db = rusqlite::Connection::open(j.join("state.db")).unwrap();
            let count: i64 = db
                .query_row("SELECT count(*) FROM attempts", [], |r| r.get(0))
                .unwrap();
            assert_eq!(count, 0);
        }
        drop(s);
        let mut s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
        assert!(s.next().is_err());
        let seq = s.report().unwrap()["sequence"].as_u64().unwrap();
        assert_eq!(
            s.retry(
                &"task:verify".to_string().try_into().unwrap(),
                brainiac_core::supervisor::Failure::CheckFailed,
                "Cannot resurrect stopped run",
                seq
            )
            .err(),
            Some("retry_not_eligible")
        );
    }
}

#[test]
fn review_draft_is_only_observation_and_schema_matches_cli() {
    let (f, j, id) = setup("rust");
    let mut s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
    s.activate(&id).unwrap();
    let mut r = s.request(&s.next().unwrap()).unwrap();
    let clean = json!({"schema":reasoning::REPLY_VERSION,"body":{"review_draft":{"summary":"No finding in inspected candidate","findings":[],"uncertainty":["Behavior outside the supplied tests was not observed"]}}});
    assert_eq!(
        reasoning::decode_reply(&serde_json::to_vec(&clean).unwrap(), &r).err(),
        Some("unexpected_reasoning_reply")
    );
    r.purpose = reasoning::Purpose::Review;
    assert!(matches!(
        reasoning::decode_reply(&serde_json::to_vec(&clean).unwrap(), &r).unwrap(),
        reasoning::Reply::ReviewDraft(_)
    ));
    for (field, value) in [
        ("approved", json!(true)),
        ("reviewer", json!("trusted")),
        ("dispositions", json!([])),
    ] {
        let mut forged = clean.clone();
        forged["body"]["review_draft"][field] = value;
        assert!(reasoning::decode_reply(&serde_json::to_vec(&forged).unwrap(), &r).is_err());
    }
    let p = design(&s, "implementer-proposal");
    assert_eq!(
        reasoning::decode_reply(
            &serde_json::to_vec(
                &json!({"schema":"brainiac-protocol/v1","body":{"request":p.action.proposal}})
            )
            .unwrap(),
            &r
        )
        .err(),
        Some("unexpected_reasoning_reply")
    );
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_brainiac"))
        .args(["workflow", "review-schema"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        serde_json::from_slice::<Value>(
            &fs::read(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("schemas/review-draft-v1.json")
            )
            .unwrap()
        )
        .unwrap()
    );
}

#[test]
#[ignore = "native process-tree fixture driven by cancellation parent"]
fn tree_child() {
    if std::env::var_os("BRAINIAC_WF_LEAF").is_none() {
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "tree_child", "--ignored"])
            .env("BRAINIAC_WF_LEAF", "1")
            .spawn()
            .unwrap();
        fs::write("child.pid", child.id().to_string()).unwrap();
        child.wait().unwrap();
    } else {
        std::thread::sleep(Duration::from_secs(60));
    }
}

fn scripted_packet(s: &Supervisor, mut p: Packet) -> Packet {
    let r = s.request(&s.next().unwrap()).unwrap();
    let reply = brainiac_core::protocol::encode(&brainiac_core::protocol::Message::Request(
        serde_json::from_value(serde_json::to_value(&p.action.proposal).unwrap()).unwrap(),
    ))
    .unwrap();
    p.script = Some(json!({"apiVersion":"brainiac-script/v1","name":"offline-loop","steps":[{"request":r.digest().unwrap(),"output":String::from_utf8(reply).unwrap()}]}).to_string());
    p
}

#[test]
fn complete_offline_loops_export_apply_and_block_stale_or_missing_evidence() {
    for lang in ["rust", "cpp"] {
        let path = if lang == "rust" {
            "parser/src/lib.rs"
        } else {
            "src/parser_tests.cpp"
        };
        let mut correct = String::new();
        let f = fixture::Fixture::new_with(lang, |bundle, project| {
            let bp_path = bundle.join(format!("blueprints/{lang}-native-planning.json"));
            let mut bp: Value = serde_json::from_slice(&fs::read(&bp_path).unwrap()).unwrap();
            bp["governance"]["checks"] = json!("governance/verification.json");
            fixture::write(&bp_path, &bp);
            let mut profile = fixture::example("governance/verification.json");
            profile["toolchain"] = json!(native::tools().digest());
            fixture::write(&bundle.join("governance/verification.json"), &profile);
            let original = fs::read_to_string(project.join(path)).unwrap();
            // Add the exact caller-limit oracles from the feature specification.
            correct = if lang == "rust" {
                original.replace("fn boundaries() {", "fn boundaries() {\n        assert_eq!(parse_bounded(\"9\", 9), Some(9));\n        assert_eq!(parse_bounded(\"10\", 9), None);")
            } else {
                original.replace("if (parse_bounded(\"184", "if (parse_bounded(\"9\", 9) != 9 || parse_bounded(\"10\", 9).has_value() || parse_bounded(\"184")
            };
            // Pristine fixture has a missing feature but preserves the acceptance tests.
            let stub = if lang == "rust" {
                correct.replace("if input.is_empty()", "if true || input.is_empty()")
            } else {
                correct.replace("if (input.empty())", "if (true || input.empty())")
            };
            fs::write(project.join(path), stub).unwrap();
        });
        let original = fs::read(f.project.join(path)).unwrap();
        let j = f.tmp.path().join("journal");
        fs::create_dir(&j).unwrap();
        let id = {
            let l = f.lease();
            let input = f.input(&l);
            let mut d = fixture::draft();
            d["tasks"][2]["budget"]["wallTimeSeconds"] = json!(180);
            f.run(&l, &input, d).id
        };
        let mut s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
        s.activate(&id).unwrap();
        assert_eq!(s.completion().unwrap()["status"], "incomplete");
        assert_eq!(s.export().unwrap()["status"], "incomplete");
        let p = scripted_packet(&s, design(&s, "design"));
        run(&mut s, &p, false).unwrap();
        let broken = if lang == "rust" {
            correct.replace(
                "if input.is_empty()",
                "if input.len() == 20 || input.is_empty()",
            )
        } else {
            correct.replace(
                "if (input.empty())",
                "if (input.size() == 20 || input.empty())",
            )
        };
        let p = scripted_packet(&s, patch_packet(&s, lang, "broken", broken));
        let seq = p.sequence;
        run(&mut s, &p, false).unwrap();
        assert!(run(&mut s, &p, false).is_err()); // Duplicate packet cannot dispatch again.
        assert!(s.report().unwrap()["sequence"].as_u64().unwrap() > seq);
        assert_eq!(
            checks(&mut s, lang, "broken")["workflow"]["guard"]["failure"],
            "check_failed"
        );
        let failed = s.diagnose().unwrap()["evidence"]
            .as_str()
            .unwrap()
            .to_owned();
        let failed_bytes = brainiac_core::artifact_store::Store::open(&j.join("artifacts"))
            .unwrap()
            .get(&failed, 65536)
            .unwrap();
        assert_ne!(s.completion().unwrap()["status"], "verified");
        // Restart between the native failure and the repair decision.
        drop(s);
        s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
        let seq = s.report().unwrap()["sequence"].as_u64().unwrap();
        s.repair(seq, "Repair valid twenty-digit boundary rejection")
            .unwrap();
        let p = scripted_packet(&s, patch_packet(&s, lang, "fixed", correct.clone()));
        let mut denied: Packet = serde_json::from_value(serde_json::to_value(&p).unwrap()).unwrap();
        if let Work::Patch(ref mut change) = denied.work {
            change.changes[0].path = "../outside".into();
        }
        if let Work::Patch(ref change) = denied.work {
            assert!(brainiac_core::patch::preview(s.lease(), change).is_err());
        }
        run(&mut s, &p, false).unwrap();
        checks(&mut s, lang, "fixed");
        assert_ne!(s.completion().unwrap()["status"], "verified"); // Review is mandatory.
        let r = s.review_request().unwrap();
        let a = authority(&r);
        let mut script = fixture::script(
            &r,
            json!({"schema":reasoning::REPLY_VERSION,"body":{"review_draft":{"summary":"Checked exact parser source, overflow boundaries and native results","findings":[],"uncertainty":[]}}}),
        );
        s.review(&a, &mut script, &AtomicBool::new(false), 1000)
            .unwrap();
        let report = s.completion().unwrap();
        assert_eq!(report["status"], "verified", "{report}");
        let receipt = s.export().unwrap();
        assert_eq!(receipt["status"], "verified");
        let bundle: Value =
            serde_json::from_slice(&fs::read(receipt["path"].as_str().unwrap()).unwrap()).unwrap();
        assert!(!bundle["diff"].as_str().unwrap().is_empty());
        assert_eq!(
            bundle["completion"]["coverage"]["mappings"][1]["acceptance"],
            json!(["AC-boundaries", "AC-caller-limit"])
        );
        let copy = f.tmp.path().join("apply-target");
        fixture::copy(&f.project, &copy);
        let patch_file = f.tmp.path().join("delivery.patch");
        fs::write(&patch_file, bundle["diff"].as_str().unwrap()).unwrap();
        let applied = std::process::Command::new("git")
            .args(["apply", "--check"])
            .arg(&patch_file)
            .current_dir(&copy)
            .output()
            .unwrap();
        assert!(
            applied.status.success(),
            "{}",
            String::from_utf8_lossy(&applied.stderr)
        );
        assert!(
            std::process::Command::new("git")
                .arg("apply")
                .arg(&patch_file)
                .current_dir(&copy)
                .status()
                .unwrap()
                .success()
        );
        assert_eq!(fs::read_to_string(copy.join(path)).unwrap(), correct);
        assert_eq!(fs::read(f.project.join(path)).unwrap(), original);
        assert_eq!(
            brainiac_core::artifact_store::Store::open(&j.join("artifacts"))
                .unwrap()
                .get(&failed, 65536)
                .unwrap(),
            failed_bytes
        );
        // Removing current evidence fails closed even though successful state was saved.
        let check_id = report["verification"]["report"]["checks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["id"] == "behavior-tests")
            .unwrap()["evidence"]
            .as_str()
            .unwrap();
        let proof = j.join("artifacts").join(check_id);
        let bytes = fs::read(&proof).unwrap();
        fs::remove_file(&proof).unwrap();
        assert!(s.completion().is_err());
        fs::write(&proof, bytes).unwrap();
        drop(s);
        assert_eq!(cli(&f, &j, "complete", &[], 0)["status"], "verified");
        assert_eq!(cli(&f, &j, "export", &[], 0)["status"], "verified");
        s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
        fs::write(
            s.lease().root.join("source").join(path),
            correct + "\n// drift\n",
        )
        .unwrap();
        assert_eq!(s.export().err(), Some("workflow_candidate_drift"));
    }
}
fn task(id: &str) -> TaskId {
    id.to_string().try_into().unwrap()
}
/// A governed Rust fixture whose candidate starts with a seeded defect. Returns the fixture, the
/// journal, the plan id and the corrected source text.
fn governed() -> (fixture::Fixture, std::path::PathBuf, String, String) {
    let path = "parser/src/lib.rs";
    let mut correct = String::new();
    let f = fixture::Fixture::new_with("rust", |bundle, project| {
        let bp_path = bundle.join("blueprints/rust-native-planning.json");
        let mut bp: Value = serde_json::from_slice(&fs::read(&bp_path).unwrap()).unwrap();
        bp["governance"]["checks"] = json!("governance/verification.json");
        fixture::write(&bp_path, &bp);
        let mut profile = fixture::example("governance/verification.json");
        profile["toolchain"] = json!(native::tools().digest());
        fixture::write(&bundle.join("governance/verification.json"), &profile);
        let original = fs::read_to_string(project.join(path)).unwrap();
        correct = original.replace(
            "fn boundaries() {",
            "fn boundaries() {\n        assert_eq!(parse_bounded(\"9\", 9), Some(9));\n        assert_eq!(parse_bounded(\"10\", 9), None);",
        );
        let stub = correct.replace("if input.is_empty()", "if true || input.is_empty()");
        fs::write(project.join(path), stub).unwrap();
    });
    let j = f.tmp.path().join("journal");
    fs::create_dir(&j).unwrap();
    let id = {
        let l = f.lease();
        let input = f.input(&l);
        let mut d = fixture::draft();
        d["tasks"][2]["budget"]["wallTimeSeconds"] = json!(180);
        f.run(&l, &input, d).id
    };
    (f, j, id, correct)
}
#[test]
fn second_plain_review_cannot_clear_an_open_finding_on_the_same_candidate() {
    let (f, j, id, correct) = governed();
    let mut s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
    s.activate(&id).unwrap();
    let p = design(&s, "design");
    run(&mut s, &p, false).unwrap();
    let p = patch_packet(&s, "rust", "fixed", correct);
    run(&mut s, &p, false).unwrap();
    let r = checks(&mut s, "rust", "fixed");
    assert_eq!(r["workflow"]["guard"]["kind"], "review_required", "{r}");
    let request = s.review_request().unwrap();
    let mut script = fixture::script(
        &request,
        json!({"schema":reasoning::REPLY_VERSION,"body":{"review_draft":{"summary":"Found a real defect","findings":[{"id":"F1","path":"parser/src/lib.rs","line":1,"description":"Overflow is not rejected for the caller bound","recommendation":"Fix the bound check before delivery"}],"uncertainty":[]}}}),
    );
    let r = s
        .review(
            &authority(&request),
            &mut script,
            &AtomicBool::new(false),
            1000,
        )
        .unwrap();
    assert_eq!(r["guard"]["kind"], "review_blocked");
    let first = r["guard"]["receipt"].as_str().unwrap().to_string();
    // Same candidate, a fresh plain review grant (no disposition authority), a draft with no
    // findings: review-only authority must not make F1 disappear.
    let request = s.review_request().unwrap();
    let a = authority(&request);
    assert!(serde_json::to_value(&a).unwrap()["disposition"].is_null());
    let mut script = fixture::script(
        &request,
        json!({"schema":reasoning::REPLY_VERSION,"body":{"review_draft":{"summary":"Nothing to report","findings":[],"uncertainty":[]}}}),
    );
    assert_eq!(
        s.review(&a, &mut script, &AtomicBool::new(false), 1000)
            .err(),
        Some("review_findings_open")
    );
    let report = s.report().unwrap();
    assert_eq!(report["guard"]["kind"], "review_blocked");
    assert_eq!(report["guard"]["receipt"], first.as_str());
    assert_eq!(report["state"]["reviews"]["task:review"], first.as_str());
    assert_ne!(s.completion().unwrap()["status"], "verified");
}
#[test]
fn check_attempt_left_prepared_is_cancelled_by_recovery_and_the_run_reopens() {
    let (f, j, id) = setup("rust");
    let mut s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
    s.activate(&id).unwrap();
    // A policy-rejected attempt: it exists in the journal and is never verified.
    let p = design(&s, "rejected-design");
    run(&mut s, &p, true).unwrap();
    let seq = s.report().unwrap()["sequence"].as_u64().unwrap();
    s.retry(
        &task("task:design"),
        brainiac_core::supervisor::Failure::Authority,
        "Fresh grant issued",
        seq,
    )
    .unwrap();
    let p = design(&s, "design");
    run(&mut s, &p, false).unwrap();
    let p = edit(&s, "rust");
    run(&mut s, &p, false).unwrap();
    // A build check that names the rejected attempt as a dependency: `prepare` commits, `start`
    // refuses with dependency_incomplete, and the attempt stays prepared.
    check(
        &mut s,
        "rust",
        Phase::Build,
        "build",
        vec!["action:rejected-design".to_string().try_into().unwrap()],
    );
    drop(s);
    // Recovery cancels the prepared attempt ("nothing ran"); the run must stay usable.
    for _ in 0..2 {
        let s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
        let report = s.report().unwrap();
        assert_eq!(report["state"]["pending"], Value::Null, "{report}");
        assert_eq!(report["guard"]["failure"], "cancelled", "{report}");
    }
}
