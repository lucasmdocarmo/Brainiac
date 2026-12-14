#![cfg(unix)]
use brainiac_core::{
    artifact_store::Store,
    authority::Effect,
    evidence::{self, Binding},
    policy::*,
    protocol::records::*,
    workspace::Manager,
};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output},
};
fn digest(c: char) -> Digest {
    Digest::try_from(c.to_string().repeat(64)).unwrap()
}
fn run_id() -> RunId {
    RunId::try_from("run:test".to_owned()).unwrap()
}
fn resource(area: Area, name: &str) -> Resource {
    Resource {
        area,
        name: name.into(),
    }
}
fn scope() -> Scope {
    Scope {
        effects: vec![
            Effect::ReadSource,
            Effect::PatchSource,
            Effect::ExecuteProcess,
        ],
        resources: vec![
            resource(Area::SourceRead, "src"),
            resource(Area::SourcePatch, "src"),
            resource(Area::BuildWrite, "out"),
            resource(Area::ScratchWrite, "tmp"),
        ],
        max_timeout_ms: 1000,
        approval_required: false,
        isolation: vec![
            Isolation::Filesystem,
            Isolation::Network,
            Isolation::ProcessTree,
        ],
    }
}
fn host() -> HostAuthority {
    HostAuthority {
        id: GrantId::try_from("grant:test".to_owned()).unwrap(),
        revision: 1,
        expires_at_ms: 10000,
        revoked: false,
        scope: scope(),
    }
}
fn action() -> ResolvedAction {
    ResolvedAction {
        proposal: ActionProposal {
            id: ActionId::try_from("action:test".to_owned()).unwrap(),
            task: TaskId::try_from("task:test".to_owned()).unwrap(),
            run: run_id(),
            snapshot: digest('a'),
            operation: Operation::Patch { diff: digest('c') },
            effects: vec![Effect::ReadSource, Effect::PatchSource],
        },
        configuration: digest('b'),
        tool: digest('d'),
        artifact: digest('c'),
        environment: "local".into(),
        resources: vec![
            resource(Area::SourceRead, "src/main.rs"),
            resource(Area::SourcePatch, "src/main.rs"),
        ],
        timeout_ms: 500,
    }
}
fn evaluate_with(
    a: &ResolvedAction,
    h: &HostAuthority,
    p: &Scope,
    r: &Scope,
    b: &Scope,
    approval: Option<&Approval>,
    now: u64,
) -> Decision {
    evaluate(
        a,
        &Context {
            host: h,
            project: p,
            run: r,
            backend: b,
            snapshot: &digest('a'),
            configuration: &digest('b'),
            run_id: &run_id(),
        },
        approval,
        now,
    )
}
#[test]
fn intersection_denials_and_approval_revalidation() {
    let s = scope();
    let mut h = host();
    let mut a = action();
    assert!(evaluate_with(&a, &h, &s, &s, &s, None, 10).allowed);
    let mut narrow = s.clone();
    narrow.resources.retain(|r| r.area != Area::SourcePatch);
    for index in 0..4 {
        h.scope = if index == 0 {
            narrow.clone()
        } else {
            s.clone()
        };
        let p = if index == 1 { &narrow } else { &s };
        let r = if index == 2 { &narrow } else { &s };
        let b = if index == 3 { &narrow } else { &s };
        assert_eq!(
            evaluate_with(&a, &h, p, r, b, None, 10).reason,
            "outside_authority"
        );
    }
    h.scope = s.clone();
    h.scope.approval_required = true;
    let pending = evaluate_with(&a, &h, &s, &s, &s, None, 10);
    assert_eq!(pending.reason, "approval_required");
    let approval = Approval::issue(
        ApprovalId::try_from("approval:one".to_owned()).unwrap(),
        "operator".into(),
        &pending,
        100,
    )
    .unwrap();
    assert!(evaluate_with(&a, &h, &s, &s, &s, Some(&approval), 99).allowed);
    assert_eq!(
        evaluate_with(&a, &h, &s, &s, &s, Some(&approval), 100).reason,
        "approval_expired"
    );
    a.environment = "production".into();
    assert_eq!(
        evaluate_with(&a, &h, &s, &s, &s, Some(&approval), 10).reason,
        "approval_binding_mismatch"
    );
    a = action();
    a.artifact = digest('e');
    a.proposal.operation = Operation::Patch { diff: digest('e') };
    assert_eq!(
        evaluate_with(&a, &h, &s, &s, &s, Some(&approval), 10).reason,
        "approval_binding_mismatch"
    );
    a = action();
    a.tool = digest('f');
    assert_eq!(
        evaluate_with(&a, &h, &s, &s, &s, Some(&approval), 10).reason,
        "approval_binding_mismatch"
    );
    a = action();
    h.revision += 1;
    assert_eq!(
        evaluate_with(&a, &h, &s, &s, &s, Some(&approval), 10).reason,
        "approval_binding_mismatch"
    );
    h.revoked = true;
    assert_eq!(
        evaluate_with(&a, &h, &s, &s, &s, Some(&approval), 10).reason,
        "host_grant_inactive"
    );
}
#[test]
fn action_resources_effects_and_process_scopes_are_enforced() {
    let s = scope();
    let h = host();
    for path in [
        "../secret",
        "src/../../secret",
        "/etc/passwd",
        "src/.git/config",
        "src\\secret",
    ] {
        let mut a = action();
        a.resources[1].name = path.into();
        assert_eq!(
            evaluate_with(&a, &h, &s, &s, &s, None, 1).reason,
            "invalid_resource"
        );
    }
    let mut a = action();
    a.resources[1].name = "src-other/main.rs".into();
    assert_eq!(
        evaluate_with(&a, &h, &s, &s, &s, None, 1).reason,
        "outside_authority"
    );
    a = action();
    a.proposal.effects.clear();
    assert_eq!(
        evaluate_with(&a, &h, &s, &s, &s, None, 1).reason,
        "underdeclared_effects"
    );
    a = action();
    a.configuration = digest('e');
    assert_eq!(
        evaluate_with(&a, &h, &s, &s, &s, None, 1).reason,
        "stale_action"
    );
    a = action();
    a.timeout_ms = 1001;
    assert_eq!(
        evaluate_with(&a, &h, &s, &s, &s, None, 1).reason,
        "outside_authority"
    );
    a = action();
    a.proposal.operation = Operation::Check {
        adapter: "cargo".into(),
        profile: "project-declared-cargo".into(),
    };
    a.proposal.effects = vec![Effect::ReadSource, Effect::ExecuteProcess];
    a.resources[1] = resource(Area::BuildWrite, "out");
    assert!(evaluate_with(&a, &h, &s, &s, &s, None, 1).allowed);
    let mut backend = s.clone();
    backend.isolation.clear();
    assert_eq!(
        evaluate_with(&a, &h, &s, &s, &backend, None, 1).reason,
        "isolation_unavailable"
    );
    a.proposal.effects.push(Effect::PatchSource);
    assert_eq!(
        evaluate_with(&a, &h, &s, &s, &s, None, 1).reason,
        "unsupported_action_effect"
    );
}
fn cli(args: &[&str], stdin: Option<&[u8]>) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_brainiac"))
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(bytes) = stdin {
        child.stdin.take().unwrap().write_all(bytes).unwrap()
    } else {
        drop(child.stdin.take())
    }
    child.wait_with_output().unwrap()
}
fn ok(out: Output) -> Value {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}
fn git(p: &Path, args: &[&str]) {
    let r = Command::new("git")
        .current_dir(p)
        .args(args)
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr))
}
struct Fixture {
    _tmp: tempfile::TempDir,
    project: PathBuf,
    store: PathBuf,
    work: PathBuf,
    id: String,
}
impl Fixture {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("target");
        let store = tmp.path().join("store");
        let work = tmp.path().join("work");
        fs::create_dir_all(project.join("src")).unwrap();
        fs::create_dir(&store).unwrap();
        fs::create_dir(&work).unwrap();
        fs::write(project.join("src/main.rs"), "user changes\n").unwrap();
        git(&project, &["init", "-q"]);
        let bundle = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
        let receipt = ok(cli(
            &[
                "snapshot",
                "capture",
                "--project",
                project.to_str().unwrap(),
                "--bundle",
                bundle.to_str().unwrap(),
                "--file",
                "blueprints/rust-feature.json",
                "--plan",
                "plans/feature.json",
                "--policy",
                "policies/source.json",
                "--store",
                store.to_str().unwrap(),
            ],
            None,
        ));
        Self {
            _tmp: tmp,
            project,
            store,
            work,
            id: receipt["id"].as_str().unwrap().into(),
        }
    }
}
#[test]
fn workspaces_preserve_original_and_claims_guard_cleanup() {
    let f = Fixture::new();
    let store = Store::open(&f.store).unwrap();
    let m = Manager::open(&f.work).unwrap();
    m.create("first", &store, &f.id).unwrap();
    m.create("second", &store, &f.id).unwrap();
    fs::write(f.work.join("first/source/src/main.rs"), "candidate\n").unwrap();
    assert_eq!(
        fs::read(f.project.join("src/main.rs")).unwrap(),
        b"user changes\n"
    );
    assert_eq!(
        fs::read(f.work.join("second/source/src/main.rs")).unwrap(),
        b"user changes\n"
    );
    let lease = m.claim("first").unwrap();
    assert_eq!(m.cleanup("first").err(), Some("workspace_busy"));
    assert_eq!(m.claim("first").err(), Some("workspace_busy"));
    assert!(m.create("first", &store, &f.id).is_err());
    drop(lease);
    m.cleanup("first").unwrap();
    m.cleanup("first").unwrap();
    assert!(f.work.join("first/owner.json").is_file());
    assert!(!f.work.join("first/source").exists());
    assert!(f.store.join(&f.id).is_file());
    assert!(m.cleanup("../target").is_err());
    let bad = Manager::open(&f.project).unwrap();
    assert_eq!(
        bad.create("bad", &store, &f.id).err(),
        Some("overlapping_workspace_boundary")
    );
    assert!(!f.project.join(".manager-lock").exists());
    std::os::unix::fs::symlink(&f.project, f.work.join("unowned")).unwrap();
    assert!(m.cleanup("unowned").is_err());
    std::os::unix::fs::symlink(&f.project, f.work.join("second/build/escape")).unwrap();
    m.cleanup("second").unwrap();
    assert!(f.project.join("src/main.rs").exists());
}
#[test]
fn separate_processes_cannot_claim_or_clean_active_workspace() {
    let f = Fixture::new();
    let store = Store::open(&f.store).unwrap();
    let m = Manager::open(&f.work).unwrap();
    m.create("active", &store, &f.id).unwrap();
    let ready = f.work.join("ready");
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "lease_child"])
        .env("BRAINIAC_TEST_WORK", &f.work)
        .env("BRAINIAC_TEST_READY", &ready)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !ready.exists() {
        assert!(std::time::Instant::now() < deadline);
        assert!(child.try_wait().unwrap().is_none());
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(m.cleanup("active").err(), Some("workspace_busy"));
    child.kill().unwrap();
    child.wait().unwrap();
    m.claim("active").unwrap();
    m.cleanup("active").unwrap();
}
#[test]
#[ignore = "subprocess fixture driven by separate_processes_cannot_claim_or_clean_active_workspace"]
fn lease_child() {
    let root = std::env::var_os("BRAINIAC_TEST_WORK").unwrap();
    let m = Manager::open(Path::new(&root)).unwrap();
    let _lease = m.claim("active").unwrap();
    fs::write(std::env::var_os("BRAINIAC_TEST_READY").unwrap(), b"ready").unwrap();
    let mut byte = [0];
    let _ = std::io::Read::read(&mut std::io::stdin(), &mut byte);
}
fn binding() -> Binding {
    Binding {
        candidate: digest('a'),
        configuration: digest('b'),
        tool: digest('c'),
    }
}
fn record(store: &Store, data: &[u8], secrets: &[Vec<u8>]) -> String {
    evidence::record(
        store,
        evidence::Metadata {
            binding: binding(),
            attempt: AttemptId::try_from("attempt:one".to_owned()).unwrap(),
            producer: "cargo".into(),
            kind: evidence::Kind::Check,
            result: CheckResult::Passed,
        },
        data,
        secrets,
    )
    .unwrap()
}
#[test]
fn evidence_is_bound_complete_and_immutable() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path()).unwrap();
    let id = record(&store, b"test result: passed", &[]);
    assert_eq!(record(&store, b"test result: passed", &[]), id);
    let m = evidence::verify(&store, &id, &binding()).unwrap();
    assert!(m.usable_as_pass());
    let changed = Binding {
        tool: digest('d'),
        ..binding()
    };
    assert_eq!(
        evidence::verify(&store, &id, &changed).err(),
        Some("evidence_binding_mismatch")
    );
    let secret = b"customer-secret".to_vec();
    let hidden = record(&store, &secret, std::slice::from_ref(&secret));
    let m = evidence::verify(&store, &hidden, &binding()).unwrap();
    assert!(m.redacted);
    assert!(!m.usable_as_pass());
    let big = vec![b'x'; evidence::MAX_PAYLOAD + 1];
    let cut = record(&store, &big, &[]);
    let m = evidence::verify(&store, &cut, &binding()).unwrap();
    assert!(m.truncated);
    assert!(!m.usable_as_pass());
    for entry in fs::read_dir(tmp.path()).unwrap() {
        let data = fs::read(entry.unwrap().path()).unwrap();
        assert!(!data.windows(secret.len()).any(|s| s == secret))
    }
    let m = evidence::verify(&store, &id, &binding()).unwrap();
    let payload = tmp.path().join(m.payload.as_str());
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&payload, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(&payload, b"test result: failed").unwrap();
    assert_eq!(
        evidence::verify(&store, &id, &binding()).err(),
        Some("artifact_digest_mismatch")
    );
    assert_eq!(
        store.put(b"test result: passed", 1024).err(),
        Some("artifact_digest_mismatch")
    );
    fs::remove_file(payload).unwrap();
    assert_eq!(
        evidence::verify(&store, &id, &binding()).err(),
        Some("artifact_unavailable")
    );
}
#[test]
fn cli_workspace_and_evidence_entry_points() {
    let f = Fixture::new();
    let result = ok(cli(
        &[
            "workspace",
            "create",
            "--root",
            f.work.to_str().unwrap(),
            "--run",
            "cli",
            "--store",
            f.store.to_str().unwrap(),
            "--snapshot",
            &f.id,
        ],
        None,
    ));
    assert_eq!(result["state"], "ready");
    assert_eq!(
        ok(cli(
            &[
                "workspace",
                "cleanup",
                "--root",
                f.work.to_str().unwrap(),
                "--run",
                "cli"
            ],
            None
        ))["state"],
        "cleaned"
    );
    let metadata = f.work.join("metadata.json");
    fs::write(&metadata,serde_json::to_vec(&json!({"binding":binding(),"attempt":"attempt:cli","producer":"cargo","kind":"check","result":"passed"})).unwrap()).unwrap();
    let expected = f.work.join("binding.json");
    fs::write(&expected, serde_json::to_vec(&binding()).unwrap()).unwrap();
    let r = ok(cli(
        &[
            "evidence",
            "record",
            "--store",
            f.store.to_str().unwrap(),
            "--metadata",
            metadata.to_str().unwrap(),
        ],
        Some(b"check passed"),
    ));
    let v = ok(cli(
        &[
            "evidence",
            "verify",
            "--store",
            f.store.to_str().unwrap(),
            "--id",
            r["id"].as_str().unwrap(),
            "--binding",
            expected.to_str().unwrap(),
        ],
        None,
    ));
    assert_eq!(v["usableAsPass"], true);
}

#[test]
fn cli_policy_refusals_are_typed_evidence_and_known_secrets_are_withheld() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path();
    let request = p.join("request.json");
    let context = p.join("context.json");
    fs::write(&request, serde_json::to_vec(&action()).unwrap()).unwrap();
    let mut host_scope = scope();
    host_scope.resources.clear();
    fs::write(
        &context,
        serde_json::to_vec(&json!({
            "grant":"grant:cli","revision":1,"expires_at_ms":1000,"revoked":false,
            "host":host_scope,"project":scope(),"run":scope(),"backend":scope(),
            "snapshot":digest('a'),"configuration":digest('b'),"run_id":run_id(),"now_ms":1
        }))
        .unwrap(),
    )
    .unwrap();
    let report = ok(cli(
        &[
            "policy",
            "check",
            "--request",
            request.to_str().unwrap(),
            "--context",
            context.to_str().unwrap(),
            "--store",
            p.to_str().unwrap(),
        ],
        None,
    ));
    assert_eq!(report["mode"], "diagnostic-only");
    assert_eq!(report["decision"]["reason"], "outside_authority");
    let expected = Binding {
        tool: digest('d'),
        ..binding()
    };
    let store = Store::open(p).unwrap();
    let m = evidence::verify(&store, report["evidence"].as_str().unwrap(), &expected).unwrap();
    assert_eq!(m.kind, evidence::Kind::PolicyDecision);
    assert_eq!(m.result, CheckResult::Failed);
    assert!(!m.usable_as_pass());
    let token = [b"ghp_".as_slice(), b"123456789012345678901234567890"].concat();
    let id = record(&store, &token, &[]);
    let m = evidence::verify(&store, &id, &binding()).unwrap();
    assert!(m.redacted);
    let data = store.get(m.payload.as_str(), 1024).unwrap();
    assert!(!data.windows(token.len()).any(|s| s == token));
}
#[test]
fn forged_snapshot_paths_are_rejected_before_workspace_mutation() {
    use sha2::{Digest as _, Sha256};
    let f = Fixture::new();
    let store = Store::open(&f.store).unwrap();
    let original = store.get(&f.id, 64 * 1024 * 1024).unwrap();
    let start = b"brainiac-snapshot/v1\n".len();
    let len = u64::from_be_bytes(original[start..start + 8].try_into().unwrap()) as usize;
    let header_end = start + 8 + len;
    let mut header: Value = serde_json::from_slice(&original[start + 8..header_end]).unwrap();
    header["source"][0]["path"] = json!("../../escape");
    let header = serde_json::to_vec(&header).unwrap();
    let mut malicious = original[..start].to_vec();
    malicious.extend_from_slice(&(header.len() as u64).to_be_bytes());
    malicious.extend_from_slice(&header);
    malicious.extend_from_slice(&original[header_end..]);
    let id = store.put(&malicious, 64 * 1024 * 1024).unwrap();
    assert_eq!(id, format!("{:x}", Sha256::digest(&malicious)));
    let manager = Manager::open(&f.work).unwrap();
    assert_eq!(
        manager.create("bad", &store, &id).err(),
        Some("unsafe_snapshot_entry")
    );
    assert_eq!(fs::read_dir(&f.work).unwrap().count(), 0);
}

#[test]
fn a_decision_cannot_be_recorded_against_a_changed_action() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path()).unwrap();
    let mut a = action();
    let s = scope();
    let h = host();
    let decision = evaluate_with(&a, &h, &s, &s, &s, None, 1);
    a.environment = "changed".into();
    assert_eq!(
        evidence::record_decision(
            &store,
            &a,
            &decision,
            AttemptId::try_from("attempt:changed".to_owned()).unwrap()
        )
        .err(),
        Some("decision_action_mismatch")
    );
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0);
}
