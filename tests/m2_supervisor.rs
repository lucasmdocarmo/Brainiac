#![cfg(unix)]
#[path = "support/workflow.rs"]
mod support;
use brainiac_core::supervisor::{Failure, Guard, Packet, Supervisor, Work};
use serde_json::{Value, json};
use std::{fs, process::Command};
use support::*;
#[test]
fn deterministic_selection_policy_script_and_resume_keep_real_outputs() {
    let (f, j, id) = setup("rust");
    fs::write(
        f.work.join("test/supervisor-journal.pending"),
        "unpublished partial binding",
    )
    .unwrap();
    let mut s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
    s.activate(&id).unwrap();
    assert!(!s.lease().root.join("supervisor-journal.pending").exists());
    let old = s.next().unwrap();
    assert_eq!(old.task().as_str(), "task:design");
    assert!(Supervisor::open(&f.work, "test", &j, &f.store).is_err());
    let mut packet = design(&s, "design");
    let request = s.request(&old).unwrap();
    packet.script=Some(serde_json::to_string(&json!({"apiVersion":"brainiac-script/v1","name":"supervisor","steps":[{"request":request.digest().unwrap(),"output":serde_json::to_string(&json!({"schema":"brainiac-protocol/v1","body":{"request":packet.action.proposal}})).unwrap()}]})).unwrap());
    let v = run(&mut s, &packet, false).unwrap();
    assert_eq!(
        v["workflow"]["state"]["progress"]["task:design"]["status"],
        "satisfied"
    );
    assert_eq!(s.request(&old).err(), Some("stale_dispatch_ticket"));
    let next = s.next().unwrap();
    drop(s);
    let mut s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
    assert_eq!(s.request(&next).err(), Some("stale_dispatch_ticket"));
    assert_eq!(s.next().unwrap().task().as_str(), "task:implement");
    let packet = edit(&s, "rust");
    let original = fs::read(f.project.join("parser/src/lib.rs")).unwrap();
    let v = run(&mut s, &packet, false).unwrap();
    assert_eq!(v["workflow"]["guard"]["task"], "task:verify");
    assert_eq!(
        fs::read(f.project.join("parser/src/lib.rs")).unwrap(),
        original
    );
    assert_ne!(
        v["workflow"]["state"]["candidate"],
        packet.action.proposal.snapshot.as_str()
    );
    let history = rusqlite::Connection::open(j.join("state.db")).unwrap();
    let count: i64 = history
        .query_row("SELECT count(*) FROM workflow_events", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 5);
    drop(s);
    let other = f.tmp.path().join("other-state");
    fs::create_dir(&other).unwrap();
    assert_eq!(
        Supervisor::open(&f.work, "test", &other, &f.store)
            .err()
            .unwrap(),
        "supervisor_journal_mismatch"
    );
}
#[test]
fn missing_gates_wrong_task_stale_cursor_and_unknown_results_never_dispatch() {
    let (f, j, id) = setup("rust");
    let mut s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
    s.activate(&id).unwrap();
    let mut p = design(&s, "wrong");
    p.task = "task:review".to_string().try_into().unwrap();
    assert_eq!(
        run(&mut s, &p, false).err(),
        Some("workflow_packet_mismatch")
    );
    p = design(&s, "stale");
    p.sequence = 0;
    assert_eq!(
        run(&mut s, &p, false).err(),
        Some("workflow_packet_mismatch")
    );
    p = design(&s, "forged");
    let t = s.next().unwrap();
    let request = s.request(&t).unwrap();
    let result: Value = serde_json::from_str(
        include_str!("fixtures/protocol/records.jsonl")
            .lines()
            .next()
            .unwrap(),
    )
    .unwrap();
    p.script=Some(serde_json::to_string(&json!({"apiVersion":"brainiac-script/v1","name":"forged","steps":[{"request":request.digest().unwrap(),"output":serde_json::to_string(&result).unwrap()}]})).unwrap());
    let v = run(&mut s, &p, false).unwrap();
    assert_eq!(v["status"], "invalid_reasoning");
    assert_eq!(v["workflow"]["guard"]["failure"], "reasoning");
    assert!(s.next().is_err());
    let seq = v["workflow"]["sequence"].as_u64().unwrap();
    s.retry(
        t.task(),
        Failure::Reasoning,
        "Reject malformed model output and request a corrected proposal",
        seq,
    )
    .unwrap();
    let p = design(&s, "valid");
    run(&mut s, &p, false).unwrap();
    assert!(
        fs::read_dir(s.lease().root.join("build"))
            .unwrap()
            .next()
            .is_none()
    );
}
#[test]
fn authority_refusal_retry_class_and_attempt_budget_are_durable() {
    let (f, j, id) = setup("cpp");
    let mut s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
    s.activate(&id).unwrap();
    let p = design(&s, "denied");
    let v = run(&mut s, &p, true).unwrap();
    assert_eq!(v["workflow"]["guard"]["failure"], "authority");
    let seq = s.report().unwrap()["sequence"].as_u64().unwrap();
    assert_eq!(
        s.retry(&p.task, Failure::CheckFailed, "wrong class", seq)
            .err(),
        Some("retry_not_eligible")
    );
    s.retry(
        &p.task,
        Failure::Authority,
        "Host grant has been revalidated",
        seq,
    )
    .unwrap();
    assert_eq!(
        s.report().unwrap()["state"]["lastTransition"]["reason"],
        "Host grant has been revalidated"
    );
    drop(s);
    let mut s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
    let p = design(&s, "denied-again");
    run(&mut s, &p, true).unwrap();
    let seq = s.report().unwrap()["sequence"].as_u64().unwrap();
    assert_eq!(
        s.retry(&p.task, Failure::Authority, "Another attempt", seq)
            .err(),
        Some("task_retry_limit")
    );
}
#[test]
fn budgets_candidate_drift_and_missing_evidence_block_progress() {
    let (f, j, id) = setup("rust");
    let mut s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
    s.activate(&id).unwrap();
    let mut p = design(&s, "budget");
    p.action.timeout_ms = 60001;
    assert_eq!(
        run(&mut s, &p, false).err(),
        Some("workflow_budget_exceeded")
    );
    p = design(&s, "design");
    run(&mut s, &p, false).unwrap();
    let state = s.report().unwrap();
    let attempt = state["state"]["progress"]["task:design"]["outputs"][0]
        .as_str()
        .unwrap();
    let db = rusqlite::Connection::open(j.join("state.db")).unwrap();
    let proof: String = db
        .query_row(
            "SELECT evidence FROM attempts WHERE id=?1",
            [attempt],
            |r| r.get(0),
        )
        .unwrap();
    fs::remove_file(j.join("artifacts").join(proof)).unwrap();
    assert!(s.next().is_err());
    let (f, j, id) = setup("rust");
    let mut s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
    s.activate(&id).unwrap();
    fs::write(s.lease().root.join("source/parser/src/lib.rs"), "drift").unwrap();
    assert_eq!(s.next().err().unwrap(), "workflow_candidate_drift");
}
#[test]
fn revision_activation_preserves_history_and_resets_execution_without_budget_reset() {
    let (f, j, id) = setup("rust");
    let mut s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
    s.activate(&id).unwrap();
    let p = design(&s, "design");
    run(&mut s, &p, false).unwrap();
    let before = s.report().unwrap();
    drop(s);
    let new_id = {
        let l = f.lease();
        let mut input = f.input(&l);
        input.previous = Some(id.clone().try_into().unwrap());
        input.reason = "Refine the design task".into();
        let mut d = support::fixture::draft();
        d["tasks"][0]["title"] = json!("Refined design");
        f.run(&l, &input, d).id
    };
    let mut s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
    let after = s.activate(&new_id).unwrap();
    assert_eq!(after["state"]["epoch"], 2);
    assert_eq!(after["state"]["reservedMs"], before["state"]["reservedMs"]);
    assert_eq!(after["state"]["startedMs"], before["state"]["startedMs"]);
    assert_eq!(s.next().unwrap().task().as_str(), "task:design");
    assert_eq!(s.activate(&id).err(), Some("workflow_revision_mismatch"));
}
#[test]
fn cli_activation_next_step_and_retry_use_host_grants() {
    let (f, j, id) = setup("rust");
    let bin = env!("CARGO_BIN_EXE_brainiac");
    let base = |op: &str| {
        let mut c = Command::new(bin);
        c.args(["workflow", op, "--root"])
            .arg(&f.work)
            .args(["--run", "test", "--journal"])
            .arg(&j)
            .arg("--store")
            .arg(&f.store);
        c
    };
    let o = base("start").args(["--plan", &id]).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let o = base("next").output().unwrap();
    assert!(o.status.success());
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["ticket"]["task"], "task:design");
    let p = {
        let s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
        design(&s, "cli-design")
    };
    let packet = f.tmp.path().join("packet.json");
    support::fixture::write(&packet, &json!(&p));
    let a = &p.action;
    let scope = json!({"effects":a.proposal.effects,"resources":a.resources,"max_timeout_ms":1000,"approval_required":false,"isolation":[]});
    let grant = f.tmp.path().join("grant.json");
    support::fixture::write(
        &grant,
        &json!({"grant":"grant:cli","revision":1,"expires_at_ms":u64::MAX,"revoked":false,"host":scope,"project":scope,"run":scope,"backend":scope,"snapshot":a.proposal.snapshot,"configuration":a.configuration,"run_id":a.proposal.run,"action_digest":canonical_hash(a),"redactions":[],"reviewed_command":false}),
    );
    let o = base("step")
        .arg("--file")
        .arg(&packet)
        .arg("--grant")
        .arg(&grant)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(
        serde_json::from_slice::<Value>(&o.stdout).unwrap()["workflow"]["guard"]["task"],
        "task:implement"
    );
    assert_eq!(
        base("step")
            .arg("--file")
            .arg(&packet)
            .arg("--grant")
            .arg(&grant)
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
}
#[cfg(target_os = "macos")]
#[path = "support/native.rs"]
mod native;
#[cfg(target_os = "macos")]
#[test]
fn supervisor_runs_real_rust_cpp_checks_and_requires_independent_review() {
    use brainiac_core::checks::{self, Adapter, Options, Phase};
    for lang in ["rust", "cpp"] {
        let (f, j, id) = setup(lang);
        let mut s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
        s.activate(&id).unwrap();
        let p = design(&s, "design");
        run(&mut s, &p, false).unwrap();
        let p = edit(&s, lang);
        run(&mut s, &p, false).unwrap();
        let adapter = if lang == "rust" {
            Adapter::Cargo
        } else {
            Adapter::CmakeCtest
        };
        let mut deps = vec![];
        let phases = if lang == "rust" {
            vec![Phase::Build, Phase::Test]
        } else {
            vec![Phase::Configure, Phase::Build, Phase::Test]
        };
        for phase in phases {
            let name = match phase {
                Phase::Configure => "configure",
                Phase::Build => "build",
                Phase::Test => "test",
            };
            let t = s.next().unwrap();
            let options = Options {
                api_version: "brainiac-check-options/v1".into(),
                adapter,
                phase,
                dependencies: deps.clone(),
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
            let c = checks::plan(s.lease(), &options, native::tools()).unwrap();
            let a = c.action(options.action.clone(), options.task);
            let p = Packet {
                api_version: "brainiac-workflow-packet/v1".into(),
                sequence: t.sequence(),
                task: t.task().clone(),
                action: a,
                work: Work::Check(Box::new(c)),
                script: None,
            };
            let v = run(&mut s, &p, false).unwrap();
            assert_eq!(
                v["workflow"]["state"]["progress"]["task:verify"]["failure"],
                Value::Null,
                "{v}"
            );
            deps = vec![options.action];
        }
        assert!(matches!(s.guard().unwrap(), Guard::ReviewRequired { .. }));
        assert!(s.next().is_err());
        let r = s.report().unwrap();
        assert_eq!(r["state"]["progress"]["task:verify"]["status"], "satisfied");
        assert_eq!(r["guard"]["task"], "task:review");
    }
}

#[cfg(target_os = "macos")]
#[test]
fn failed_command_requires_classified_retry_and_cannot_satisfy_native_checks() {
    use brainiac_core::protocol::records::Operation;
    let (f, j, id) = setup("rust");
    let mut s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
    s.activate(&id).unwrap();
    let p = design(&s, "design");
    run(&mut s, &p, false).unwrap();
    let p = edit(&s, "rust");
    run(&mut s, &p, false).unwrap();
    for (name, arg) in [("fail", "not-a-number"), ("pass", "0")] {
        let mut p = sleep_packet(&s, name);
        if let Work::Command(c) = &mut p.work {
            c.argv = vec![arg.into()];
            c.timeout_ms = 1000;
            p.action.artifact = c.digest();
            p.action.proposal.operation = Operation::Command { spec: c.digest() };
            p.action.timeout_ms = 1000;
        }
        let r = run(&mut s, &p, false).unwrap();
        if name == "fail" {
            assert_eq!(r["workflow"]["guard"]["failure"], "check_failed");
            let seq = r["workflow"]["sequence"].as_u64().unwrap();
            s.retry(
                &p.task,
                Failure::CheckFailed,
                "Known quiescent command failure; use corrected arguments",
                seq,
            )
            .unwrap();
        } else {
            assert_eq!(
                r["workflow"]["state"]["progress"]["task:verify"]["status"],
                "pending"
            );
            assert_eq!(
                r["workflow"]["state"]["progress"]["task:verify"]["checks"],
                json!({})
            );
        }
    }
}
