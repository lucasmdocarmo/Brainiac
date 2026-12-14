use brainiac_core::blueprint::{self, ProjectBlueprint};
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

const CPP: &str = include_str!("../examples/blueprints/cpp-feature.json");
const RUST: &str = include_str!("../examples/blueprints/rust-feature.json");
fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_brainiac"))
        .args(args)
        .output()
        .unwrap()
}
fn output_json(out: Output) -> Value {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty());
    serde_json::from_slice(&out.stdout).unwrap()
}
#[test]
fn examples_schema_and_configuration_identity() {
    let schema = output_json(cli(&["blueprint", "schema"]));
    assert_eq!(
        schema,
        serde_json::from_str::<Value>(include_str!("../schemas/project-blueprint-v1.json"))
            .unwrap()
    );
    for (source, name, golden) in [
        (
            CPP,
            "cpp-feature",
            "e4612e48c0c8f7c37d3bcd540419b110d6ccc46c6b8c4890df68a4c6942be170",
        ),
        (
            RUST,
            "rust-feature",
            "4eb776d07da8f9e802d0c3b5b2f7173eb417ed744afe6d30816b9f70b63f59ad",
        ),
    ] {
        let bp = ProjectBlueprint::read(source.as_bytes()).unwrap();
        let reordered =
            serde_json::to_vec(&serde_json::from_str::<Value>(source).unwrap()).unwrap();
        assert_eq!(
            bp.canonical_bytes(),
            ProjectBlueprint::read(&reordered[..])
                .unwrap()
                .canonical_bytes()
        );
        assert_eq!(bp.digest(), golden);
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("examples/blueprints/{name}.json"));
        let report = output_json(cli(&[
            "blueprint",
            "validate",
            "--file",
            path.to_str().unwrap(),
            "--json",
        ]));
        assert_eq!(report["sha256"], golden);
        assert_eq!(report["stage"], "structural");
    }
    let mut altered: Value = serde_json::from_str(CPP).unwrap();
    altered["artifacts"]["required"]
        .as_array_mut()
        .unwrap()
        .swap(0, 1);
    let changed = ProjectBlueprint::read(&serde_json::to_vec(&altered).unwrap()[..]).unwrap();
    assert_ne!(
        changed.digest(),
        ProjectBlueprint::read(CPP.as_bytes()).unwrap().digest()
    );
}
#[test]
fn strict_blueprint_inputs_and_read_budget() {
    let cases = [
        (
            CPP.replace("brainiac/v1", "brainiac/v9"),
            "unsupported_version",
        ),
        (
            CPP.replace("\"isolated\"", "\"isolated\", \"command\":\"sh\""),
            "invalid_blueprint",
        ),
        (
            CPP.replace("\"revision\": 1", "\"revision\": 1,\"revision\":2"),
            "invalid_blueprint",
        ),
        (
            CPP.replace("\"cpp\"", "\"cpp\",\"language\":\"rust\""),
            "invalid_blueprint",
        ),
        (
            CPP.replace("\"revision\": 1", "\"revision\": -3"),
            "invalid_blueprint",
        ),
        (
            CPP.replace(
                "\"repository.read\"",
                "\"repository.read\", \"repository.read\"",
            ),
            "invalid_blueprint",
        ),
        (
            CPP.replace("cmake-ctest", "scripted"),
            "duplicate_adapter_id",
        ),
        (CPP.replace("cpp-feature", ""), "invalid_blueprint"),
        ("[".repeat(33), "too_deep"),
    ];
    for (input, code) in cases {
        assert_eq!(
            ProjectBlueprint::read(input.as_bytes()).unwrap_err().code,
            code
        )
    }
    let mut exact = CPP.as_bytes().to_owned();
    exact.resize(blueprint::MAX_BYTES, b' ');
    assert!(ProjectBlueprint::read(exact.as_slice()).is_ok());
    let mut large = std::io::Cursor::new(vec![b' '; blueprint::MAX_BYTES * 2]);
    assert_eq!(
        ProjectBlueprint::read(&mut large).unwrap_err().code,
        "too_large"
    );
    assert_eq!(large.position(), (blueprint::MAX_BYTES + 1) as u64);
    let bad = cli(&[
        "blueprint",
        "validate",
        "--file",
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/blueprint/truncated.input"
        ),
    ]);
    assert_eq!(bad.status.code(), Some(2));
    assert!(bad.stdout.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&bad.stderr).unwrap()["error"],
        "invalid_blueprint"
    );
}

#[test]
fn blueprint_keeps_references_inert() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("unexpected");
    let mut raw: Value = serde_json::from_str(RUST).unwrap();
    raw["workflow"]["definition"] = json!(format!("$(touch '{}')", marker.display()));
    let p = dir.path().join("project.json");
    fs::write(&p, serde_json::to_vec(&raw).unwrap()).unwrap();
    output_json(cli(&[
        "blueprint",
        "validate",
        "--file",
        p.to_str().unwrap(),
    ]));
    assert!(!marker.exists());
}

#[cfg(unix)]
mod inspection {
    use super::*;
    use git2::{IndexAddOption, Repository, Signature};
    use std::os::unix::fs::{PermissionsExt, symlink};
    fn signal<'a>(v: &'a Value, path: &str) -> &'a Value {
        v["observations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["path"] == path)
            .unwrap()
    }
    fn commit(repo: &Repository) -> git2::Oid {
        let mut index = repo.index().unwrap();
        index.add_all(["*"], IndexAddOption::DEFAULT, None).unwrap();
        index.write().unwrap();
        let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
        let author = Signature::now("Fixture", "fixture@example.invalid").unwrap();
        repo.commit(Some("HEAD"), &author, &author, "fixture", &tree, &[])
            .unwrap()
    }
    #[test]
    fn inspect_clean_dirty_and_preserve_worktree() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let repo = Repository::init(root).unwrap();
        fs::write(
            root.join("Cargo.toml"),
            "[package]\nname='demo'\nversion='0.1.0'\nedition='2021'\nrust-version='1.75'",
        )
        .unwrap();
        fs::write(
            root.join("rust-toolchain.toml"),
            "[toolchain]\nchannel='1.75.0'",
        )
        .unwrap();
        fs::create_dir_all(root.join(".github/workflows")).unwrap();
        fs::write(root.join(".github/workflows/ci.yml"), "name: Example").unwrap();
        fs::create_dir(root.join("tests")).unwrap();
        fs::write(root.join("tests/unit.rs"), "").unwrap();
        fs::write(root.join("main.tf"), "").unwrap();
        let head = commit(&repo).to_string();
        let index = root.join(".git/index");
        let bytes = fs::read(&index).unwrap();
        let time = fs::metadata(&index).unwrap().modified().unwrap();
        let path = root.to_str().unwrap();
        let clean = output_json(cli(&["inspect", "--project", path, "--require-clean"]));
        assert_eq!(clean["working_tree"], "clean");
        assert_eq!(clean["revision"], head);
        assert_eq!(signal(&clean, "Cargo.toml")["facts"]["edition"], "2021");
        assert_eq!(
            signal(&clean, "rust-toolchain.toml")["facts"]["channel"],
            "1.75.0"
        );
        for p in ["tests", "*.tf", ".github/workflows"] {
            assert_eq!(signal(&clean, p)["state"], "present")
        }
        assert_eq!(signal(&clean, "CMakeLists.txt")["state"], "absent");
        fs::write(root.join("tests/unit.rs"), "dirty fixture").unwrap();
        assert_eq!(
            output_json(cli(&["inspect", "--project", path]))["working_tree"],
            "dirty"
        );
        let denied = cli(&["inspect", "--project", path, "--require-clean"]);
        assert_eq!(denied.status.code(), Some(2));
        assert!(denied.stdout.is_empty());
        assert_eq!(
            fs::read(root.join("tests/unit.rs")).unwrap(),
            b"dirty fixture"
        );
        assert_eq!(fs::read(&index).unwrap(), bytes);
        assert_eq!(fs::metadata(index).unwrap().modified().unwrap(), time);
    }
    #[test]
    fn linked_worktree_and_staged_only_change() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("main");
        let repo = Repository::init(&root).unwrap();
        let presets = r#"{"version":6,"configurePresets":[{"name":"client","toolchainFile":"toolchains/client.cmake","environment":{"SECRET":"must-stay-private"}}],"testPresets":[{"name":"unit"}]}"#;
        fs::write(root.join("CMakePresets.json"), presets).unwrap();
        let head = commit(&repo);
        let linked = temp.path().join("linked");
        let _worktree = repo.worktree("linked", &linked, None).unwrap();
        let path = linked.to_str().unwrap();
        let report = output_json(cli(&["inspect", "--project", path, "--require-clean"]));
        assert_eq!(report["revision"], head.to_string());
        let facts = &signal(&report, "CMakePresets.json")["facts"];
        assert_eq!(
            facts["configure_presets"][0]["toolchainFile"],
            "toolchains/client.cmake"
        );
        assert_eq!(facts["test_presets"][0], "unit");
        assert!(!report.to_string().contains("must-stay-private"));
        fs::write(linked.join("CMakePresets.json"), "{}").unwrap();
        let linked_repo = Repository::open(&linked).unwrap();
        let mut index = linked_repo.index().unwrap();
        index.add_path(Path::new("CMakePresets.json")).unwrap();
        index.write().unwrap();
        let staged = fs::read(index.path().unwrap()).unwrap();
        assert_eq!(
            output_json(cli(&["inspect", "--project", path]))["working_tree"],
            "dirty"
        );
        assert_eq!(fs::read(index.path().unwrap()).unwrap(), staged);
        assert_eq!(
            fs::read_to_string(root.join("CMakePresets.json")).unwrap(),
            presets
        );
    }

    #[test]
    fn explicit_root_and_capability_limits() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        Repository::init(root).unwrap();
        let nested = root.join("child");
        fs::create_dir(&nested).unwrap();
        let out = cli(&["inspect", "--project", nested.to_str().unwrap()]);
        assert_eq!(out.status.code(), Some(2));
        // Model the common accidental home repository without touching the real HOME.
        let out = Command::new(env!("CARGO_BIN_EXE_brainiac"))
            .env("HOME", root)
            .args(["inspect", "--project", root.to_str().unwrap()])
            .output()
            .unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&out.stderr).unwrap()["error"],
            "unsafe_project_root"
        );
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("secret"), "private").unwrap();
        symlink(outside.path().join("secret"), root.join("Cargo.toml")).unwrap();
        symlink(outside.path(), root.join(".github")).unwrap();
        fs::write(
            root.join("CMakeLists.txt"),
            "message(FATAL_ERROR \"must never run\")",
        )
        .unwrap();
        fs::write(root.join("meson.build"), "").unwrap();
        fs::write(root.join("rust-toolchain.toml"), "[").unwrap();
        let restricted = root.join("Dockerfile");
        fs::write(&restricted, "").unwrap();
        fs::set_permissions(&restricted, fs::Permissions::from_mode(0o000)).unwrap();
        let v = output_json(cli(&["inspect", "--project", root.to_str().unwrap()]));
        assert_eq!(v["revision"], Value::Null);
        assert_eq!(v["working_tree"], "dirty");
        for p in [
            "Cargo.toml",
            ".github/workflows",
            "meson.build",
            "rust-toolchain.toml",
        ] {
            assert_eq!(signal(&v, p)["state"], "unsupported", "{p}")
        }
        assert_eq!(
            signal(&v, "CMakeLists.txt")["facts"]["candidate_build"],
            "cmake --build <configured-build-dir>"
        );
        if fs::File::open(&restricted).is_err() {
            assert_eq!(signal(&v, "Dockerfile")["state"], "unreadable")
        }
        assert!(!root.join("CMakeCache.txt").exists());
    }
}
