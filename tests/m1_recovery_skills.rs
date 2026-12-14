#![cfg(unix)]
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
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
    assert_eq!(
        serde_json::from_slice::<Value>(&out.stderr).unwrap()["error"],
        code
    );
}
fn bundle() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("review")).unwrap();
    for name in ["skill.json", "SKILL.md", "checks.md"] {
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("examples/skills/review")
                .join(name),
            root.path().join("review").join(name),
        )
        .unwrap();
    }
    root
}
fn check(root: &Path) -> Output {
    cli(&[
        "skill",
        "check",
        "--bundle",
        root.to_str().unwrap(),
        "--file",
        "review/skill.json",
    ])
}
fn read(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}
fn write(path: &Path, v: &Value) {
    fs::write(path, serde_json::to_vec(v).unwrap()).unwrap()
}
fn source_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn skill_schema_and_content_identities() {
    let root = bundle();
    let first = ok(check(root.path()));
    assert_eq!(first["packages"][0]["id"], "review.fixture");
    assert_eq!(first, ok(check(root.path())));
    let schema = ok(cli(&["skill", "schema"]));
    assert_eq!(schema, read(&source_root().join("schemas/skill-v1.json")));
    let entry = root.path().join("review/SKILL.md");
    fs::write(&entry, "Changed instructions").unwrap();
    assert_ne!(first["digest"], ok(check(root.path()))["digest"]);
    // Strings resembling shell operations remain inert bytes.
    let sentinel = root.path().join("must-not-exist");
    fs::write(entry, format!("$(touch {})\n", sentinel.display())).unwrap();
    ok(check(root.path()));
    assert!(!sentinel.exists());
}
#[test]
fn skill_schema_versions_references_and_limits_fail_closed() {
    let root = bundle();
    let path = root.path().join("review/skill.json");
    let original = read(&path);
    for (pointer, value, code) in [
        (
            "/apiVersion",
            json!("brainiac-skill/v2"),
            "unsupported_skill_identity",
        ),
        ("/version", json!("1.0"), "unsupported_skill_identity"),
        ("/entrypoint", json!("../outside.md"), "unsafe_skill_path"),
        ("/entrypoint", json!("/tmp/outside.md"), "unsafe_skill_path"),
        (
            "/entrypoint",
            json!("missing.md"),
            "unreadable_skill_reference",
        ),
        (
            "/entrypoint",
            json!("script.sh"),
            "unsupported_skill_content",
        ),
        (
            "/references/0/references",
            json!(["checks.md"]),
            "skill_reference_cycle",
        ),
        (
            "/references/0/references",
            json!(["unknown.md"]),
            "missing_skill_reference",
        ),
        (
            "/requestedTools/0/id",
            json!("deploy"),
            "unsupported_skill_tool",
        ),
        (
            "/requestedTools/0/contract",
            json!("2"),
            "unsupported_skill_tool",
        ),
        (
            "/expectedOutputs/0/kind",
            json!("secret"),
            "unsupported_skill_output",
        ),
        (
            "/applicability/languages",
            json!(["python"]),
            "invalid_document",
        ),
    ] {
        let mut altered = original.clone();
        *altered.pointer_mut(pointer).unwrap() = value;
        write(&path, &altered);
        denied(check(root.path()), code);
    }
    let mut unknown = original.clone();
    unknown["execute"] = json!("anything");
    write(&path, &unknown);
    denied(check(root.path()), "invalid_document");
    let raw = serde_json::to_string(&original)
        .unwrap()
        .replacen("{", "{\"id\":\"duplicate\",", 1);
    fs::write(&path, raw).unwrap();
    denied(check(root.path()), "invalid_document");
    write(&path, &original);
    fs::write(root.path().join("review/checks.md"), vec![b'a'; 65537]).unwrap();
    denied(check(root.path()), "skill_file_limit");
}
#[test]
fn package_paths_links_and_dependencies_are_bounded() {
    let root = bundle();
    let manifest = root.path().join("review/skill.json");
    let mut original = read(&manifest);
    fs::create_dir(root.path().join("base")).unwrap();
    let mut dependency = original.clone();
    dependency["id"] = json!("base.fixture");
    write(&root.path().join("base/skill.json"), &dependency);
    for file in ["SKILL.md", "checks.md"] {
        fs::copy(
            root.path().join("review").join(file),
            root.path().join("base").join(file),
        )
        .unwrap();
    }
    original["dependencies"] =
        json!([{"manifest":"base/skill.json","id":"base.fixture","version":"1.0.0"}]);
    write(&manifest, &original);
    let first = ok(check(root.path()));
    assert_eq!(first["packages"].as_array().unwrap().len(), 2);
    fs::write(root.path().join("base/checks.md"), "changed dependency").unwrap();
    assert_ne!(first["digest"], ok(check(root.path()))["digest"]);
    dependency["dependencies"] =
        json!([{"manifest":"review/skill.json","id":"review.fixture","version":"1.0.0"}]);
    write(&root.path().join("base/skill.json"), &dependency);
    denied(check(root.path()), "skill_dependency_cycle");
    dependency["dependencies"] = json!([]);
    write(&root.path().join("base/skill.json"), &dependency);
    original["dependencies"][0]["version"] = json!("2.0.0");
    write(&manifest, &original);
    denied(check(root.path()), "skill_dependency_mismatch");
    original["dependencies"] = json!([]);
    write(&manifest, &original);
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("note.md"), "secret").unwrap();
    fs::remove_file(root.path().join("review/checks.md")).unwrap();
    std::os::unix::fs::symlink(
        outside.path().join("note.md"),
        root.path().join("review/checks.md"),
    )
    .unwrap();
    denied(check(root.path()), "unreadable_skill_reference");
    fs::remove_file(root.path().join("review/checks.md")).unwrap();
    fs::hard_link(
        outside.path().join("note.md"),
        root.path().join("review/checks.md"),
    )
    .unwrap();
    denied(check(root.path()), "hardlinked_skill_reference");
}
#[test]
fn skill_requests_never_widen_operator_permissions() {
    let root = bundle();
    let manifest = root.path().join("review/skill.json");
    let mut skill = read(&manifest);
    skill["requestedTools"] = json!([{"id":"patch","contract":"1"}]);
    write(&manifest, &skill);
    let report = ok(check(root.path()));
    assert_eq!(report["packages"][0]["requestedTools"], json!(["patch"]));
    let mut request = read(&source_root().join("examples/control/request.json"));
    request["proposal"]["operation"] = json!({"patch/v1":{"diff":request["artifact"]}});
    request["proposal"]["effects"] = json!(["read_source", "patch_source"]);
    request["resources"]
        .as_array_mut()
        .unwrap()
        .push(json!({"area":"source_patch","name":"src/main.rs"}));
    let path = root.path().join("request.json");
    write(&path, &request);
    let context = source_root().join("examples/control/context.json");
    let before = fs::read(&context).unwrap();
    let decision = ok(cli(&[
        "policy",
        "check",
        "--request",
        path.to_str().unwrap(),
        "--context",
        context.to_str().unwrap(),
    ]));
    assert_eq!(decision["decision"]["allowed"], false);
    assert_eq!(decision["decision"]["reason"], "outside_authority");
    assert_eq!(fs::read(context).unwrap(), before);
}
#[test]
fn journal_cli_recovery_is_repeatable_and_rejects_unknown_schema() {
    let root = tempfile::tempdir().unwrap();
    let first = ok(cli(&[
        "journal",
        "recover",
        "--root",
        root.path().to_str().unwrap(),
    ]));
    let second = ok(cli(&[
        "journal",
        "recover",
        "--root",
        root.path().to_str().unwrap(),
    ]));
    assert_eq!(first["attempts"], json!([]));
    assert_eq!(
        second["generation"].as_i64().unwrap(),
        first["generation"].as_i64().unwrap() + 1
    );
    let db = rusqlite::Connection::open(root.path().join("state.db")).unwrap();
    db.execute_batch("PRAGMA user_version=99").unwrap();
    drop(db);
    denied(
        cli(&[
            "journal",
            "recover",
            "--root",
            root.path().to_str().unwrap(),
        ]),
        "unsupported_journal_schema",
    );
}

#[test]
fn aggregate_skill_content_limit_is_enforced() {
    let root = bundle();
    let manifest = root.path().join("review/skill.json");
    let mut m = read(&manifest);
    let refs: Vec<_> = (0..17)
        .map(|n| {
            let file = format!("part{n}.md");
            fs::write(root.path().join("review").join(&file), vec![b'x'; 65536]).unwrap();
            json!({"path":file,"references":[]})
        })
        .collect();
    m["references"] = json!(refs);
    write(&manifest, &m);
    denied(check(root.path()), "skill_bundle_limit");
}
