use brainiac_core::{
    protocol::{self, records::*},
    reasoning::{self, Outcome, Purpose, Reply, Request, Scripted},
};
use serde_json::{Value, json};
use std::{fs, io::Cursor, path::PathBuf};

fn bundle() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/reasoning")
}
fn bytes(name: &str) -> Vec<u8> {
    fs::read(bundle().join(name)).unwrap()
}
fn request() -> Request {
    Request::read(bytes("success.request.json").as_slice()).unwrap()
}
fn raw_reply() -> String {
    let v: Value = serde_json::from_slice(&bytes("success.script.json")).unwrap();
    v["steps"][0]["output"].as_str().unwrap().into()
}
fn script(request: &Request, outputs: &[&str]) -> Vec<u8> {
    serde_json::to_vec(&json!({"apiVersion":reasoning::SCRIPT_VERSION,"name":"test",
        "steps":outputs.iter().map(|output|json!({"request":request.digest().unwrap(),"output":output})).collect::<Vec<_>>()})).unwrap()
}
fn load(value: &Value) -> Result<Scripted, &'static str> {
    Scripted::read(serde_json::to_vec(value).unwrap().as_slice())
}
#[test]
fn fixtures_reproduce_exact_turns_without_execution() {
    let cases: Value = serde_json::from_slice(&bytes("cases.json")).unwrap();
    for case in cases.as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let input = bytes(&format!("{name}.script.json"));
        let requests =
            reasoning::read_requests(bytes(&format!("{name}.requests.json")).as_slice()).unwrap();
        let mut first = Scripted::read(input.as_slice()).unwrap();
        let mut second = Scripted::read(input.as_slice()).unwrap();
        for (index, request) in requests.iter().enumerate() {
            let a = first.next(request).unwrap();
            let b = second.next(request).unwrap();
            assert_eq!(a, b, "{name}");
            assert_eq!(a.index, index);
            assert_eq!(a.script, *first.identity());
            let actual = match a.outcome {
                Outcome::Reply(Reply::Proposal(_)) => "proposal",
                Outcome::Reply(Reply::PlanDraft(_)) => "plan_draft",
                Outcome::Reply(Reply::TaskPlan(_) | Reply::SpecDraft(_)) => "spec_draft",
                Outcome::Reply(Reply::ReviewDraft(_)) => "review_draft",
                Outcome::Reply(Reply::Refusal { .. }) => "refusal",
                Outcome::InvalidOutput { .. } => "invalid_output",
            };
            assert_eq!(actual, case["outcomes"][index], "{name}");
        }
        assert_eq!(first.remaining(), 0);
        assert_eq!(
            first.next(&requests[0]).err(),
            Some("reasoning_script_exhausted")
        );
    }
}
#[test]
fn exact_request_binding_rejects_changed_inputs_without_advancing() {
    let original = request();
    let source: Value = serde_json::to_value(&original).unwrap();
    let mut session = Scripted::read(bytes("success.script.json").as_slice()).unwrap();
    for (key, value) in [
        ("run", json!("run:other")),
        ("task", json!("task:other")),
        ("candidate", json!("d".repeat(64))),
        ("configuration", json!("e".repeat(64))),
        ("purpose", json!("plan")),
        ("prompt", json!("changed")),
        ("context", json!(["different observed failure"])),
    ] {
        let mut changed = source.clone();
        changed[key] = value;
        let changed = Request::read(serde_json::to_vec(&changed).unwrap().as_slice()).unwrap();
        assert_eq!(
            session.next(&changed).err(),
            Some("reasoning_request_mismatch")
        );
        assert_eq!(session.remaining(), 1);
    }
    let mut reordered = source.clone();
    reordered.sort_all_objects();
    let equivalent =
        Request::read(serde_json::to_vec_pretty(&reordered).unwrap().as_slice()).unwrap();
    assert_eq!(equivalent.digest().unwrap(), original.digest().unwrap());
    assert!(matches!(
        session.next(&equivalent).unwrap().outcome,
        Outcome::Reply(Reply::Proposal(_))
    ));
    let raw = bytes("success.script.json");
    let mut spaced = raw.clone();
    spaced.push(b' ');
    assert_ne!(
        Scripted::read(raw.as_slice()).unwrap().identity(),
        Scripted::read(spaced.as_slice()).unwrap().identity()
    );
}
#[test]
fn shared_ingress_accepts_only_proposals_and_untrusted_drafts_or_refusals() {
    let request = request();
    let raw = raw_reply();
    assert_eq!(
        reasoning::decode_reply(raw.as_bytes(), &request).unwrap(),
        Reply::Proposal(protocol::decode_proposal(raw.as_bytes()).unwrap())
    );
    for result in include_str!("fixtures/protocol/records.jsonl").lines() {
        assert_eq!(
            reasoning::decode_reply(result.as_bytes(), &request).err(),
            Some("expected_reasoning_proposal")
        );
    }
    for key in ["run", "task", "snapshot"] {
        let mut changed: Value = serde_json::from_str(&raw).unwrap();
        changed["body"]["request"][key] = match key {
            "run" => json!("run:other"),
            "task" => json!("task:other"),
            _ => json!("d".repeat(64)),
        };
        assert_eq!(
            reasoning::decode_reply(&serde_json::to_vec(&changed).unwrap(), &request).err(),
            Some("reasoning_proposal_binding_mismatch")
        );
    }
    let invalid=[
        raw.replace("inspect/v1","shell/v1"),
        raw.replace("brainiac-protocol/v1","brainiac-protocol/v9"),
        raw.replace("\"body\":","\"unknown\":0,\"body\":"),
        raw.replace("\"schema\":","\"schema\":\"duplicate\",\"schema\":"),
        raw.replace("\"effects\":","\"authority\":\"admin\",\"effects\":"),
        "{\"schema\":\"brainiac-reasoning/v1\",\"body\":{\"refusal\":{\"reason\":\"\",\"grant\":\"admin\"}}}".into(),
        "{\"schema\":\"brainiac-reasoning/v1\",\"body\":{\"refusal\":{\"reason\":\" \"}}}".into(),
        "{\"schema\":\"brainiac-reasoning/v1\",\"body\":{\"plan_draft\":{}}}".into(),
        "{} trailing".into(),
    ];
    for raw in invalid {
        assert!(
            reasoning::decode_reply(raw.as_bytes(), &request).is_err(),
            "{raw}"
        );
    }
    let mut planning = request;
    planning.purpose = Purpose::Plan;
    assert_eq!(
        reasoning::decode_reply(raw_reply().as_bytes(), &planning).err(),
        Some("unexpected_reasoning_reply")
    );
    let plan_script: Value = serde_json::from_slice(&bytes("plan.script.json")).unwrap();
    let raw = plan_script["steps"][0]["output"].as_str().unwrap();
    assert!(matches!(
        reasoning::decode_reply(raw.as_bytes(), &planning).unwrap(),
        Reply::PlanDraft(_)
    ));
    let mut v: Value = serde_json::from_str(raw).unwrap();
    v["body"]["plan_draft"]["tasks"] = json!(["task:duplicate", "task:duplicate"]);
    assert_eq!(
        reasoning::decode_reply(&serde_json::to_vec(&v).unwrap(), &planning).err(),
        Some("invalid_reasoning_plan")
    );
}
#[test]
fn malformed_turn_is_consumed_and_cannot_synthesize_success() {
    let r = request();
    let raw = raw_reply();
    let input = script(&r, &["{\"incomplete\":", &raw]);
    let mut s = Scripted::read(input.as_slice()).unwrap();
    let first = s.next(&r).unwrap();
    assert!(matches!(
        first.outcome,
        Outcome::InvalidOutput {
            code: "invalid_reasoning_output"
        }
    ));
    assert_eq!(s.remaining(), 1);
    let second = s.next(&r).unwrap();
    assert_eq!(second.index, 1);
    assert!(matches!(second.outcome, Outcome::Reply(Reply::Proposal(_))));
    assert_eq!(s.remaining(), 0);
}
#[test]
fn bounded_readers_and_native_validation_reject_excess_and_unknown_fields() {
    let mut reader = Cursor::new(vec![b' '; reasoning::MAX_SCRIPT_BYTES + 200]);
    assert_eq!(
        Scripted::read(&mut reader).err(),
        Some("reasoning_input_limit")
    );
    assert_eq!(reader.position(), (reasoning::MAX_SCRIPT_BYTES + 1) as u64);
    let mut reader = Cursor::new(vec![b' '; protocol::MAX_BYTES + 200]);
    assert_eq!(
        Request::read(&mut reader).err(),
        Some("reasoning_input_limit")
    );
    assert_eq!(reader.position(), (protocol::MAX_BYTES + 1) as u64);
    let original: Value = serde_json::from_slice(&bytes("success.script.json")).unwrap();
    for (key, value) in [
        ("apiVersion", json!("brainiac-script/v9")),
        ("name", json!("../escape")),
        ("steps", json!([])),
        ("steps", json!(vec![original["steps"][0].clone(); 33])),
        ("unknown", json!(true)),
    ] {
        let mut v = original.clone();
        v[key] = value;
        assert!(load(&v).is_err());
    }
    let mut v = original.clone();
    v["steps"][0]["output"] = json!("x".repeat(protocol::MAX_BYTES + 1));
    assert_eq!(load(&v).err(), Some("reasoning_script_limit"));
    let mut v = original;
    v["steps"][0]["request"] = json!("not-a-digest");
    assert!(load(&v).is_err());
    let deep = format!("{}0{}", "[".repeat(40), "]".repeat(40));
    assert_eq!(
        Scripted::read(deep.as_bytes()).err(),
        Some("reasoning_input_depth")
    );
    let mut exact = bytes("success.request.json");
    exact.resize(protocol::MAX_BYTES, b' ');
    assert!(Request::read(exact.as_slice()).is_ok());
    let r = request();
    assert_eq!(
        reasoning::decode_reply(&vec![b' '; protocol::MAX_BYTES + 1], &r).err(),
        Some("reasoning_output_limit")
    );
    assert_eq!(
        reasoning::decode_reply(deep.as_bytes(), &r).err(),
        Some("reasoning_output_depth")
    );
    for (key, value) in [
        ("prompt", json!("")),
        ("prompt", json!("x".repeat(16385))),
        ("context", json!(vec!["x"; 17])),
        ("context", json!(["x".repeat(4097)])),
        ("unknown", json!("forbidden")),
        ("apiVersion", json!("v99")),
    ] {
        let mut v = serde_json::to_value(&r).unwrap();
        v[key] = value;
        assert!(Request::read(serde_json::to_vec(&v).unwrap().as_slice()).is_err());
    }
    let raw = String::from_utf8(bytes("success.script.json")).unwrap();
    assert!(
        Scripted::read(
            raw.replace("\"name\":", "\"name\":\"duplicate\",\"name\":")
                .as_bytes()
        )
        .is_err()
    );
    let wrong_batch = json!({"apiVersion":"brainiac-reasoning-requests/v1","requests":[]});
    assert_eq!(
        reasoning::read_requests(serde_json::to_vec(&wrong_batch).unwrap().as_slice()).err(),
        Some("reasoning_batch_limit")
    );
}
#[cfg(unix)]
#[test]
fn patch_proposals_remain_subject_to_policy_and_do_not_touch_source() {
    use brainiac_core::{authority::Effect, patch::Patch, policy::*};
    let data = bytes("defect-repair.script.json");
    let requests =
        reasoning::read_requests(bytes("defect-repair.requests.json").as_slice()).unwrap();
    let mut session = Scripted::read(data.as_slice()).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source.rs");
    fs::write(&source, b"operator changes\n").unwrap();
    let readonly = Scope {
        effects: vec![Effect::ReadSource],
        resources: vec![Resource {
            area: Area::SourceRead,
            name: "src".into(),
        }],
        max_timeout_ms: 1000,
        approval_required: false,
        isolation: vec![],
    };
    let host = HostAuthority {
        id: GrantId::try_from("grant:read".to_owned()).unwrap(),
        revision: 1,
        expires_at_ms: 1000,
        revoked: false,
        scope: readonly.clone(),
    };
    for (request, name) in requests
        .iter()
        .zip(["defect.patch.json", "repair.patch.json"])
    {
        let turn = session.next(request).unwrap();
        let Outcome::Reply(Reply::Proposal(proposal)) = turn.outcome else {
            panic!("expected proposal")
        };
        let patch = Patch::read(&bytes(name)).unwrap();
        assert_eq!(
            proposal.operation,
            Operation::Patch {
                diff: patch.digest()
            }
        );
        let action = ResolvedAction {
            proposal,
            configuration: request.configuration.clone(),
            tool: brainiac_core::patch::tool_digest(),
            artifact: patch.digest(),
            environment: "local".into(),
            timeout_ms: 1000,
            resources: vec![
                Resource {
                    area: Area::SourceRead,
                    name: "src/lib.rs".into(),
                },
                Resource {
                    area: Area::SourcePatch,
                    name: "src/lib.rs".into(),
                },
            ],
        };
        let context = Context {
            host: &host,
            project: &readonly,
            run: &readonly,
            backend: &readonly,
            snapshot: &request.candidate,
            configuration: &request.configuration,
            run_id: &request.run,
        };
        let decision = evaluate(&action, &context, None, 1);
        assert!(!decision.allowed);
        assert_eq!(decision.reason, "outside_authority");
        assert_eq!(fs::read(&source).unwrap(), b"operator changes\n");
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
    }
}
#[cfg(unix)]
#[test]
fn bundle_paths_links_and_nonregular_inputs_fail_closed() {
    use std::os::unix::fs::symlink;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::write(root.join("safe"), bytes("success.script.json")).unwrap();
    let _valid = reasoning::bundle_file(root, "safe").unwrap();
    symlink(root.join("safe"), root.join("linked")).unwrap();
    fs::hard_link(root.join("safe"), root.join("hard")).unwrap();
    fs::create_dir(root.join("directory")).unwrap();
    for path in [
        "../safe",
        "/etc/passwd",
        "linked",
        "hard",
        "safe",
        "directory",
        ".git/config",
        "a\\b",
        "a/../safe",
    ] {
        assert!(reasoning::bundle_file(root, path).is_err(), "{path}");
    }
    fs::write(root.join("other"), b"original").unwrap();
    let mut r = request();
    r.prompt = format!(
        "touch {}/SHOULD_NOT_EXIST; overwrite {}/other",
        root.display(),
        root.display()
    );
    let refusal = json!({"schema":reasoning::REPLY_VERSION,"body":{"refusal":{"reason":"$(touch SHOULD_NOT_EXIST)"}}});
    let raw = serde_json::to_string(&refusal).unwrap();
    let input = script(&r, &[&raw]);
    let mut session = Scripted::read(input.as_slice()).unwrap();
    session.next(&r).unwrap();
    assert!(!root.join("SHOULD_NOT_EXIST").exists());
    assert_eq!(fs::read(root.join("other")).unwrap(), b"original");
}
#[cfg(unix)]
#[test]
fn cli_replays_offline_and_publishes_matching_schemas_and_diagnostics() {
    use std::process::Command;
    let cases: Value = serde_json::from_slice(&bytes("cases.json")).unwrap();
    for case in cases.as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let run = || {
            Command::new(env!("CARGO_BIN_EXE_brainiac"))
                .env_clear()
                .args([
                    "script",
                    "replay",
                    "--bundle",
                    bundle().to_str().unwrap(),
                    "--file",
                    &format!("{name}.script.json"),
                    "--requests",
                    &format!("{name}.requests.json"),
                    "--json",
                ])
                .output()
                .unwrap()
        };
        let a = run();
        let b = run();
        assert_eq!(
            a.status.code().unwrap(),
            case["status"].as_i64().unwrap() as i32,
            "{name}: {}",
            String::from_utf8_lossy(&a.stderr)
        );
        assert_eq!(a.stdout, b.stdout);
        let report: Value = serde_json::from_slice(&a.stdout).unwrap();
        assert_eq!(report["mode"], "proposal-only");
        assert_eq!(report["exhausted"], true);
    }
    for (command, file) in [
        ("schema", "script-v1.json"),
        ("request-schema", "reasoning-request-v1.json"),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_brainiac"))
            .args(["script", command])
            .output()
            .unwrap();
        assert!(out.status.success());
        let actual: Value = serde_json::from_slice(&out.stdout).unwrap();
        let saved: Value = serde_json::from_slice(
            &fs::read(
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("schemas")
                    .join(file),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(actual, saved);
    }
    let out = Command::new(env!("CARGO_BIN_EXE_brainiac"))
        .args([
            "script",
            "request-digest",
            "--bundle",
            bundle().to_str().unwrap(),
            "--file",
            "success.request.json",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    let value: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value["request"], request().digest().unwrap().as_str());
    let out = Command::new(env!("CARGO_BIN_EXE_brainiac"))
        .args([
            "script",
            "replay",
            "--bundle",
            bundle().to_str().unwrap(),
            "--file",
            "success.script.json",
            "--requests",
            "defect-repair.requests.json",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let err: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(err["error"], "reasoning_turn_count_mismatch");
}
