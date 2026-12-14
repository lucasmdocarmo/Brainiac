#![cfg(unix)]
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::{Command, Output},
};

const BP: &str = "blueprints/rust-feature.json";
const WF: &str = "workflows/feature.json";
const PLAN: &str = "plans/feature.json";
const POLICY: &str = "policies/source.json";
fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_brainiac"))
        .args(args)
        .output()
        .unwrap()
}
fn ok(out: Output) -> Value {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty());
    serde_json::from_slice(&out.stdout).unwrap()
}
fn denied(out: Output, code: &str) {
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let e: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(e["error"], code, "{e}");
    assert!(e["location"].is_string())
}
fn fixture(base: &Path) -> PathBuf {
    let bundle = base.join("config");
    for name in [BP, "blueprints/cpp-feature.json", WF, PLAN, POLICY] {
        let path = bundle.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("examples")
                .join(name),
            path,
        )
        .unwrap();
    }
    bundle
}
fn parse(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}
fn put(path: &Path, value: &Value) {
    fs::write(path, serde_json::to_vec(value).unwrap()).unwrap()
}
fn check(bundle: &Path, bp: &str, plan: bool) -> Output {
    let mut args = vec![
        "blueprint",
        "check",
        "--bundle",
        bundle.to_str().unwrap(),
        "--file",
        bp,
    ];
    if plan {
        args.extend(["--plan", PLAN])
    }
    cli(&args)
}
#[test]
fn semantic_examples_and_plan_binding() {
    let dir = tempfile::tempdir().unwrap();
    let b = fixture(dir.path());
    for name in [BP, "blueprints/cpp-feature.json"] {
        let report = ok(check(&b, name, true));
        assert_eq!(
            report["order"],
            json!([
                "inspect",
                "specify",
                "design",
                "implement",
                "verify",
                "review",
                "deliver"
            ])
        );
    }
    let plan = parse(&b.join(PLAN));
    let wf = parse(&b.join(WF));
    put(&b.join(WF), &wf);
    ok(check(&b, BP, true));
    for (field, value, code) in [
        ("/workflowSha256", json!("stale"), "plan_workflow_mismatch"),
        ("/tasks", json!([]), "incomplete_plan"),
        ("/tasks/2/step", json!("inspect"), "invalid_plan_step"),
        (
            "/tasks/1/requirements",
            json!(["unknown"]),
            "invalid_task_requirement",
        ),
        (
            "/requirements",
            json!(["REQ-001", "REQ-002"]),
            "incomplete_plan",
        ),
    ] {
        let mut p = plan.clone();
        *p.pointer_mut(field).unwrap() = value;
        put(&b.join(PLAN), &p);
        denied(check(&b, BP, true), code)
    }
}
#[test]
fn graph_action_guard_effect_and_reference_failures() {
    let dir = tempfile::tempdir().unwrap();
    let b = fixture(dir.path());
    let wf = parse(&b.join(WF));
    for (field, value, code) in [
        ("/steps/0/dependsOn", json!(["deliver"]), "dependency_cycle"),
        (
            "/steps/4/dependsOn",
            json!(["missing"]),
            "invalid_dependency",
        ),
        ("/steps/4/id", json!("inspect"), "invalid_step_id"),
        ("/steps/0/action", json!("process.shell"), "unknown_action"),
        (
            "/steps/4/actionContract",
            json!("0"),
            "unsupported_action_version",
        ),
        (
            "/steps/5/inputs/0/output",
            json!("missing"),
            "unknown_output",
        ),
        (
            "/steps/5/inputs/0",
            json!({"step":"implement","output":"patch"}),
            "incompatible_input",
        ),
        (
            "/steps/5/inputs/0/step",
            json!("deliver"),
            "output_not_upstream",
        ),
        ("/steps/5/inputs", json!([]), "missing_input"),
        (
            "/repair/invalidateDownstream",
            json!(["review"]),
            "invalid_repair",
        ),
        (
            "/completion/modelAssertionSufficient",
            json!(true),
            "unsupported_completion",
        ),
    ] {
        let mut w = wf.clone();
        *w.pointer_mut(field).unwrap() = value;
        put(&b.join(WF), &w);
        denied(check(&b, BP, false), code)
    }
    for (key, v, code) in [
        (
            "when",
            json!({"predicate":"eval","value":"sh"}),
            "invalid_document",
        ),
        (
            "when",
            json!({"predicate":"passed","value":{"step":"implement","output":"patch"}}),
            "invalid_predicate_type",
        ),
        (
            "when",
            json!({"predicate":"passed","value":{"step":"verify","output":"check-results"}}),
            "missing_required_evidence",
        ),
        (
            "effects",
            json!(["process.test"]),
            "incompatible_action_effects",
        ),
    ] {
        let mut w = wf.clone();
        w["steps"][5][key] = v;
        put(&b.join(WF), &w);
        denied(check(&b, BP, false), code)
    }
    let mut w = wf.clone();
    let mut optional = w["steps"][5].clone();
    optional["id"] = json!("second-review");
    optional["when"] =
        json!({"predicate":"passed","value":{"step":"verify","output":"check-results"}});
    w["steps"].as_array_mut().unwrap().push(optional);
    w["repair"]["invalidateDownstream"]
        .as_array_mut()
        .unwrap()
        .push(json!("second-review"));
    put(&b.join(WF), &w);
    ok(check(&b, BP, false));
}
#[test]
fn bundle_and_capability_boundaries() {
    let dir = tempfile::tempdir().unwrap();
    let b = fixture(dir.path());
    let blueprint = parse(&b.join(BP));
    for (field, value, code) in [
        (
            "/workflow/definition",
            json!("../../escape.json"),
            "outside_bundle",
        ),
        (
            "/workflow/definition",
            json!("missing"),
            "unreadable_reference",
        ),
        (
            "/workflow/version",
            json!("2"),
            "workflow_identity_mismatch",
        ),
        (
            "/adapters/buildTest/id",
            json!("cmake-ctest"),
            "unsupported_adapter",
        ),
        (
            "/adapters/reasoning/id",
            json!("shell"),
            "unsupported_adapter",
        ),
        (
            "/execution/requiredIsolation",
            json!(["anything"]),
            "unsupported_capability",
        ),
        (
            "/policy/requestedEffects",
            json!(["sudo"]),
            "unsupported_effect",
        ),
        (
            "/policy/requestedEffects",
            json!(["repository.read"]),
            "missing_declared_effect",
        ),
        (
            "/policy/sourcePatchPaths",
            json!(["../**"]),
            "invalid_scope_pattern",
        ),
        (
            "/policy/processWritablePaths",
            json!(["src/tmp/**"]),
            "overlapping_write_scopes",
        ),
    ] {
        let mut bp = blueprint.clone();
        *bp.pointer_mut(field).unwrap() = value;
        put(&b.join(BP), &bp);
        denied(check(&b, BP, false), code)
    }
    put(&b.join(BP), &blueprint);
    let external = dir.path().join("external");
    fs::rename(b.join("workflows"), &external).unwrap();
    symlink(external, b.join("workflows")).unwrap();
    denied(check(&b, BP, false), "unreadable_reference");
}
fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .current_dir(root)
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@localhost",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    )
}
struct Target {
    _temp: tempfile::TempDir,
    project: PathBuf,
    bundle: PathBuf,
    store: PathBuf,
}
impl Target {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let p = temp.path().join("target");
        let b = fixture(temp.path());
        let s = temp.path().join("store");
        fs::create_dir_all(p.join("src")).unwrap();
        fs::create_dir(&s).unwrap();
        git(&p, &["init", "-q"]);
        fs::write(p.join(".gitignore"), "src/ignored*\n").unwrap();
        fs::write(p.join("Cargo.toml"), "[package]\nname='client'\n").unwrap();
        fs::write(p.join("src/main.rs"), "base\n").unwrap();
        git(&p, &["add", "."]);
        git(&p, &["commit", "-qm", "fixture"]);
        Self {
            _temp: temp,
            project: p,
            bundle: b,
            store: s,
        }
    }
    fn run(&self, op: &str, id: Option<&str>) -> Output {
        let mut a = vec![
            "snapshot",
            op,
            "--project",
            self.project.to_str().unwrap(),
            "--bundle",
            self.bundle.to_str().unwrap(),
            "--file",
            BP,
            "--plan",
            PLAN,
            "--policy",
            POLICY,
            "--store",
            self.store.to_str().unwrap(),
        ];
        if let Some(id) = id {
            a.extend(["--id", id])
        }
        cli(&a)
    }
}
#[test]
fn equivalent_configuration_path_spellings_give_the_same_snapshot() {
    let t = Target::new();
    let receipt = ok(t.run("capture", None));
    let spelled = |file: &str, plan: &str, policy: &str| {
        cli(&[
            "snapshot",
            "capture",
            "--project",
            t.project.to_str().unwrap(),
            "--bundle",
            t.bundle.to_str().unwrap(),
            "--file",
            file,
            "--plan",
            plan,
            "--policy",
            policy,
            "--store",
            t.store.to_str().unwrap(),
        ])
    };
    // The manifest must record the resolved paths: later commands look the Blueprint and the
    // plan up by those names, so a snapshot captured as `./x` must be the snapshot of `x`.
    for (file, plan, policy) in [
        ("./blueprints/rust-feature.json", PLAN, POLICY),
        ("plans/../blueprints/rust-feature.json", PLAN, POLICY),
        (BP, "./plans/feature.json", POLICY),
        (BP, PLAN, "./policies/source.json"),
    ] {
        assert_eq!(
            ok(spelled(file, plan, policy)),
            receipt,
            "{file} {plan} {policy}"
        );
    }
    denied(
        spelled("../config/blueprints/rust-feature.json", PLAN, POLICY),
        "outside_bundle",
    );
}
#[test]
fn credential_signature_matches_key_shapes_and_not_ordinary_identifiers() {
    let t = Target::new();
    let p = &t.project;
    // Identifiers that merely start like an AWS key id are source code, not credentials.
    fs::write(
        p.join("src/regions.rs"),
        "pub const ASIA_PACIFIC_TRADING_HOURS: u8 = 8;\nfn asian_handicap() {}\nconst AKIA_LOOKALIKE_NAME_IN_CODE: u8 = 1;\n",
    )
    .unwrap();
    // The key shape itself (prefix plus 16 upper-case letters or digits) is still refused,
    // whatever follows it. The fixtures are assembled with concat! so that no secret scanner
    // reads this file as a leak (tests/foundation.rs checks that).
    fs::write(
        p.join("src/aws.txt"),
        concat!("key = AKIA", "IOSFODNN7EXAMPLE\n"),
    )
    .unwrap();
    fs::write(
        p.join("src/sts.txt"),
        concat!("ASIA", "IOSFODNN7EXAMPLE-backup\n"),
    )
    .unwrap();
    let receipt = ok(t.run("capture", None));
    let excluded = |name: &str| {
        receipt["exclusions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["path"] == name)
            .map(|e| e["reason"].clone())
    };
    assert_eq!(excluded("src/regions.rs"), None, "{receipt}");
    assert_eq!(excluded("src/aws.txt"), Some(json!("credential_signature")));
    assert_eq!(excluded("src/sts.txt"), Some(json!("credential_signature")));
}
#[test]
fn dirty_bytes_config_modes_exclusions_and_immutable_history() {
    let t = Target::new();
    let p = &t.project;
    fs::write(p.join("src/main.rs"), "staged version").unwrap();
    git(p, &["add", "src/main.rs"]);
    fs::write(p.join("src/main.rs"), "working version").unwrap();
    for (path, data) in [
        ("src/untracked.rs", "unique untracked"),
        ("src/.env", "private-one"),
        ("src/ignored.log", "private-two"),
        ("src/leak.txt", concat!("ghp_", "0123456789abcdefghij")),
        ("src/customer.bin", "private-three"),
        ("outside", "private-four"),
    ] {
        fs::write(p.join(path), data).unwrap()
    }
    let mut policy = parse(&t.bundle.join(POLICY));
    policy["exclude"] = json!(["src/customer.bin"]);
    put(&t.bundle.join(POLICY), &policy);
    let index = fs::read(p.join(".git/index")).unwrap();
    let receipt = ok(t.run("capture", None));
    let id = receipt["id"].as_str().unwrap();
    assert_eq!(ok(t.run("capture", None)), receipt);
    assert_eq!(ok(t.run("verify", Some(id))), receipt);
    for (name, reason) in [
        ("src/.env", "sensitive_path"),
        ("src/ignored.log", "git_ignored"),
        ("src/customer.bin", "policy_excluded"),
        ("outside", "outside_selection"),
        ("src/leak.txt", "credential_signature"),
    ] {
        assert!(
            receipt["exclusions"]
                .as_array()
                .unwrap()
                .contains(&json!({"path":name,"reason":reason}))
        )
    }
    let archive = fs::read(t.store.join(id)).unwrap();
    let prefix = b"brainiac-snapshot/v1\n";
    let start = prefix.len() + 8;
    let size = u64::from_be_bytes(archive[prefix.len()..start].try_into().unwrap()) as usize;
    let manifest: Value = serde_json::from_slice(&archive[start..start + size]).unwrap();
    let mut offset = start + size;
    for group in ["source", "configuration"] {
        for e in manifest[group].as_array().unwrap() {
            let name = e["path"].as_str().unwrap();
            let n = e["size"].as_u64().unwrap() as usize;
            let root = if group == "source" { p } else { &t.bundle };
            assert_eq!(
                fs::read(root.join(name)).unwrap(),
                archive[offset..offset + n]
            );
            offset += n;
        }
    }
    assert_eq!(offset, archive.len());
    assert_eq!(receipt["configurationFiles"], 4);
    assert_eq!(receipt["sourceFiles"], 3);
    for marker in [
        "private-one",
        "private-two",
        "private-three",
        "private-four",
        concat!("ghp_", "0123456789abcdefghij"),
        "staged version",
    ] {
        assert!(
            !archive
                .windows(marker.len())
                .any(|s| s == marker.as_bytes())
        )
    }
    fs::write(p.join("src/.env"), "rotated").unwrap();
    ok(t.run("verify", Some(id)));
    fs::set_permissions(p.join("src/main.rs"), fs::Permissions::from_mode(0o755)).unwrap();
    denied(t.run("verify", Some(id)), "snapshot_stale");
    fs::set_permissions(p.join("src/main.rs"), fs::Permissions::from_mode(0o644)).unwrap();
    for file in ["Cargo.toml", "src/untracked.rs"] {
        let path = p.join(file);
        let before = fs::read(&path).unwrap();
        fs::write(&path, "changed").unwrap();
        denied(t.run("verify", Some(id)), "snapshot_stale");
        fs::write(path, before).unwrap();
    }
    let mut plan = parse(&t.bundle.join(PLAN));
    plan["revision"] = json!(2);
    put(&t.bundle.join(PLAN), &plan);
    denied(t.run("verify", Some(id)), "snapshot_stale");
    let new = ok(t.run("capture", None));
    assert_ne!(new["configurationSha256"], receipt["configurationSha256"]);
    assert_eq!(new["sourceSha256"], receipt["sourceSha256"]);
    assert_eq!(fs::read(t.store.join(id)).unwrap(), archive);
    assert_eq!(fs::read(p.join(".git/index")).unwrap(), index);
    assert_eq!(fs::read(p.join("src/main.rs")).unwrap(), b"working version");
}
#[test]
fn clean_policy_unsafe_paths_and_corruption_fail_closed() {
    let mut t = Target::new();
    let mut bp = parse(&t.bundle.join(BP));
    bp["project"]["dirtyTreePolicy"] = json!("clean-only");
    put(&t.bundle.join(BP), &bp);
    let clean = ok(t.run("capture", None));
    let id = clean["id"].as_str().unwrap();
    let artifact = t.store.join(id);
    fs::set_permissions(&artifact, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(&artifact, "corrupt").unwrap();
    denied(t.run("verify", Some(id)), "archive_digest_mismatch");
    denied(t.run("capture", None), "archive_digest_mismatch");
    assert_eq!(fs::read(&artifact).unwrap(), b"corrupt");
    fs::write(t.project.join("src/main.rs"), "dirty\n").unwrap();
    denied(t.run("capture", None), "clean_tree_required");
    bp["project"]["dirtyTreePolicy"] = json!("snapshot-with-exclusions");
    put(&t.bundle.join(BP), &bp);
    let link = t.project.join("src/link");
    symlink(t.bundle.join(PLAN), &link).unwrap();
    denied(t.run("capture", None), "unsupported_source_entry");
    fs::remove_file(&link).unwrap();
    fs::hard_link(t.bundle.join(PLAN), &link).unwrap();
    denied(t.run("capture", None), "hardlinked_configuration");
    t.store = t.project.clone();
    denied(t.run("capture", None), "store_inside_inputs");
}

#[test]
fn capture_limits_and_parallel_retries() {
    let t = Target::new();
    let captures = std::thread::scope(|s| {
        let a = s.spawn(|| ok(t.run("capture", None)));
        let b = s.spawn(|| ok(t.run("capture", None)));
        (a.join().unwrap(), b.join().unwrap())
    });
    assert_eq!(captures.0, captures.1);
    assert_eq!(fs::read_dir(&t.store).unwrap().count(), 1);
    let big = t.project.join("src/big");
    fs::File::create(&big)
        .unwrap()
        .set_len(8 * 1024 * 1024 + 1)
        .unwrap();
    denied(t.run("capture", None), "source_read_or_byte_limit");
    assert_eq!(fs::read_dir(&t.store).unwrap().count(), 1);
    fs::remove_file(big).unwrap();
    let src = t.project.join("src/main.rs");
    fs::remove_file(&src).unwrap();
    let receipt = ok(t.run("capture", None));
    assert!(
        receipt["exclusions"]
            .as_array()
            .unwrap()
            .contains(&json!({"path":"src/main.rs","reason":"absent_from_worktree"}))
    );
    assert!(!src.exists());
}

#[test]
fn target_cannot_supply_the_capture_policy_or_external_file_bytes() {
    let mut t = Target::new();
    let alias = t.project.join("src/alias");
    fs::hard_link(t.store.parent().unwrap().join("target/.gitignore"), &alias).unwrap();
    denied(t.run("capture", None), "hardlinked_source");
    fs::remove_file(alias).unwrap();
    fs::write(
        t.project.join("src/bad.txt"),
        concat!("-----BEGIN OPENSSH PRIVATE", " KEY-----\nfixture-data"),
    )
    .unwrap();
    let receipt = ok(t.run("capture", None));
    assert!(
        receipt["exclusions"]
            .as_array()
            .unwrap()
            .contains(&json!({"path":"src/bad.txt","reason":"credential_signature"}))
    );
    t.bundle = fixture(&t.project);
    denied(t.run("capture", None), "bundle_overlaps_project");
}
