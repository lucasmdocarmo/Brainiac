#![cfg(target_os = "macos")]
use brainiac_core::{
    artifact_store::Store,
    authority::Effect,
    checks::{self, Adapter, Check, Execution, Options, Phase, Status},
    executor::{Control, RunResult},
    journal::{Admission, Journal},
    policy::*,
    protocol::records::*,
    snapshot,
    workspace::{Lease, Manager},
};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::AtomicBool,
};
#[path = "support/native.rs"]
mod native;
use native::tools;
fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let e = entry.unwrap();
        if e.file_type().unwrap().is_dir() {
            copy(&e.path(), &to.join(e.file_name()));
        } else {
            fs::copy(e.path(), to.join(e.file_name())).unwrap();
        }
    }
}
struct Fixture {
    _tmp: tempfile::TempDir,
    project: PathBuf,
    work: PathBuf,
    state: PathBuf,
}
impl Fixture {
    fn new(adapter: Adapter, change: impl FnOnce(&Path)) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("project");
        let work = tmp.path().join("work");
        let state = tmp.path().join("state");
        let store = tmp.path().join("store");
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("examples/targets")
            .join(if adapter == Adapter::Cargo {
                "rust"
            } else {
                "cpp"
            });
        copy(&fixture, &project);
        change(&project);
        git2::Repository::init(&project).unwrap();
        for p in [&work, &state, &store] {
            fs::create_dir(p).unwrap();
        }
        // Fixture-owned bundle selects Cargo workspace members explicitly.
        let bundle = tmp.path().join("bundle");
        copy(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("examples"),
            &bundle,
        );
        fs::write(bundle.join("policies/source.json"),r#"{"apiVersion":"brainiac-snapshot-policy/v1","include":["src","parser","Cargo.toml","Cargo.lock","rust-toolchain.toml",".cargo","CMakeLists.txt","CMakePresets.json"],"exclude":[]}"#).unwrap();
        let bp = if adapter == Adapter::Cargo {
            "blueprints/rust-feature.json"
        } else {
            "blueprints/cpp-feature.json"
        };
        let bp_path = bundle.join(bp);
        let mut blueprint: serde_json::Value =
            serde_json::from_slice(&fs::read(&bp_path).unwrap()).unwrap();
        blueprint["governance"] = serde_json::json!({"checks":"verification.json","skills":"governance/skills-native.json"});
        fs::write(&bp_path, serde_json::to_vec(&blueprint).unwrap()).unwrap();
        fs::write(bundle.join("verification.json"),serde_json::to_vec(&serde_json::json!({"apiVersion":"brainiac-verification-profile/v1","id":"native-fixture","risk":"standard","toolchain":tools().digest(),"requirements":[{"id":"REQ-001","checks":["build","behavior-tests"]}],"optionalChecks":[],"performanceRequired":false})).unwrap()).unwrap();
        let receipt = snapshot::capture(&snapshot::Inputs {
            project: &project,
            bundle: &bundle,
            blueprint: Path::new(bp),
            plan: Path::new("plans/feature.json"),
            policy: Path::new("policies/source.json"),
            store: &store,
        })
        .unwrap();
        let id = serde_json::to_value(receipt).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        Manager::open(&work)
            .unwrap()
            .create("test", &Store::open(&store).unwrap(), &id)
            .unwrap();
        Self {
            _tmp: tmp,
            project,
            work,
            state,
        }
    }
    fn lease(&self) -> Lease {
        Manager::open(&self.work).unwrap().claim("test").unwrap()
    }
}
fn options(adapter: Adapter, phase: Phase, name: &str, deps: Vec<ActionId>) -> Options {
    Options {
        api_version: "brainiac-check-options/v1".into(),
        adapter,
        phase,
        action: ActionId::try_from(format!("action:{name}")).unwrap(),
        task: TaskId::try_from("task:fixture".to_owned()).unwrap(),
        dependencies: deps,
        build_directory: if adapter == Adapter::Cargo {
            format!("{name}-out")
        } else {
            "out".into()
        },
        scratch_directory: if adapter == Adapter::Cargo {
            format!("{name}-tmp")
        } else {
            "tmp".into()
        },
        timeout_ms: 30000,
        output_limit: 65536,
        preset: if adapter == Adapter::CmakeCtest && phase == Phase::Configure {
            Some("fixture-debug".into())
        } else {
            None
        },
        arguments: vec![],
        explicit_tool: None,
    }
}
fn execute(f: &Fixture, lease: &Lease, o: &Options, j: &mut Journal) -> RunResult {
    let c = checks::plan(lease, o, tools()).unwrap();
    run_check(f, lease, o, j, &c).unwrap()
}
fn run_check(
    _f: &Fixture,
    lease: &Lease,
    o: &Options,
    j: &mut Journal,
    c: &Check,
) -> Result<RunResult, &'static str> {
    let a = c.action(o.action.clone(), o.task.clone());
    let scope = Scope {
        effects: vec![Effect::ReadSource, Effect::ExecuteProcess],
        resources: c.resources(),
        max_timeout_ms: 30000,
        approval_required: false,
        isolation: vec![
            Isolation::Filesystem,
            Isolation::Network,
            Isolation::ProcessTree,
        ],
    };
    let host = HostAuthority {
        id: GrantId::try_from("grant:test".to_owned()).unwrap(),
        revision: 1,
        expires_at_ms: u64::MAX,
        revoked: false,
        scope: scope.clone(),
    };
    let context = Context {
        host: &host,
        project: &scope,
        run: &scope,
        backend: &scope,
        snapshot: &c.candidate,
        configuration: &c.configuration,
        run_id: &c.run,
    };
    let decision = evaluate(&a, &context, None, 1);
    let review = Digest::try_from(decision.action_digest).unwrap();
    checks::run(
        j,
        lease,
        AttemptId::try_from(format!(
            "attempt:{}",
            o.action.as_str().trim_start_matches("action:")
        ))
        .unwrap(),
        Execution {
            check: c,
            action: &a,
        },
        &Admission {
            context: &context,
            approval: None,
            now_ms: 1,
        },
        &Control {
            cancel: &AtomicBool::new(false),
            reviewed_action: &review,
            secrets: &[],
        },
    )
}
fn diagnostic(r: &RunResult) -> String {
    format!(
        "{}\n{}",
        String::from_utf8_lossy(&r.stdout.bytes),
        String::from_utf8_lossy(&r.stderr.bytes)
    )
}
#[test]
fn real_rust_workspace_build_and_tests_preserve_pin_and_original() {
    let f = Fixture::new(Adapter::Cargo, |_| ());
    let lease = f.lease();
    let inventory = checks::inspect(&lease, Adapter::Cargo).unwrap();
    assert_eq!(inventory["declaredChannel"], "1.96.0");
    assert_eq!(inventory["packages"][0]["edition"], "2024");
    assert_eq!(inventory["packages"][0]["rustVersion"], "1.96");
    let before = fs::read(f.project.join("Cargo.lock")).unwrap();
    let mut j = Journal::open(&f.state).unwrap();
    let build = execute(
        &f,
        &lease,
        &options(Adapter::Cargo, Phase::Build, "build", vec![]),
        &mut j,
    );
    assert!(build.success, "{}", diagnostic(&build));
    let test = execute(
        &f,
        &lease,
        &options(Adapter::Cargo, Phase::Test, "test", vec![]),
        &mut j,
    );
    assert!(test.success, "{}", diagnostic(&test));
    assert_eq!(test.check.as_ref().unwrap().status, Status::Passed);
    verify_real(&f, &lease, &j);
    verify_native_skill_context(&f, &lease);
    assert!(test.check.unwrap().tests_run >= 2);
    assert_eq!(fs::read(f.project.join("Cargo.lock")).unwrap(), before);
    assert!(!f.project.join("target").exists());
    let mut reused = options(Adapter::Cargo, Phase::Test, "reused", vec![]);
    reused.build_directory = "test-out".into();
    let c = checks::plan(&lease, &reused, tools()).unwrap();
    assert_eq!(
        run_check(&f, &lease, &reused, &mut j, &c).err(),
        Some("fresh_cargo_directories_required")
    );
}
#[test]
fn real_cmake_preset_build_and_ctest_preserve_settings() {
    let f = Fixture::new(Adapter::CmakeCtest, |_| ());
    let lease = f.lease();
    let mut j = Journal::open(&f.state).unwrap();
    let configure = execute(
        &f,
        &lease,
        &options(Adapter::CmakeCtest, Phase::Configure, "configure", vec![]),
        &mut j,
    );
    assert!(configure.success, "{}", diagnostic(&configure));
    let build = execute(
        &f,
        &lease,
        &options(
            Adapter::CmakeCtest,
            Phase::Build,
            "build",
            vec![ActionId::try_from("action:configure".to_owned()).unwrap()],
        ),
        &mut j,
    );
    assert!(build.success, "{}", diagnostic(&build));
    let test = execute(
        &f,
        &lease,
        &options(
            Adapter::CmakeCtest,
            Phase::Test,
            "test",
            vec![ActionId::try_from("action:build".to_owned()).unwrap()],
        ),
        &mut j,
    );
    assert!(test.success, "{}", diagnostic(&test));
    assert_eq!(test.check.unwrap().tests_run, 1);
    verify_real(&f, &lease, &j);
    verify_native_skill_context(&f, &lease);
    let cache = fs::read_to_string(lease.root.join("build/out/CMakeCache.txt")).unwrap();
    assert!(cache.contains("CMAKE_BUILD_TYPE:STRING=Debug"));
    let commands = fs::read_to_string(lease.root.join("build/out/compile_commands.json")).unwrap();
    assert!(commands.contains("-std=c++17"));
    assert!(!f.project.join("CMakeCache.txt").exists());
}

fn replace(path: &Path, from: &str, to: &str) {
    let old = fs::read_to_string(path).unwrap();
    assert!(old.contains(from));
    fs::write(path, old.replace(from, to)).unwrap();
}
#[test]
fn rust_failure_classes_come_from_real_cargo_runs() {
    for (name, expected) in [
        ("compile", Status::CompileFailed),
        ("tests", Status::TestsFailed),
        ("dependency", Status::DependencyUnavailable),
        ("msrv", Status::ToolchainIncompatible),
    ] {
        let f = Fixture::new(Adapter::Cargo, |p| match name {
            "compile" => fs::write(p.join("parser/src/lib.rs"), "this does not compile").unwrap(),
            "tests" => replace(&p.join("parser/src/lib.rs"), "Some(1)", "Some(99)"),
            "dependency" => {
                let p = p.join("parser/Cargo.toml");
                let mut s = fs::read_to_string(&p).unwrap();
                s.push_str(
                    "\n[dependencies]\nbrainiac-intentionally-unavailable-fixture = \"=0.0.1\"\n",
                );
                fs::write(p, s).unwrap();
            }
            "msrv" => replace(&p.join("Cargo.toml"), "1.96", "1.99"),
            _ => unreachable!(),
        });
        let lease = f.lease();
        let mut j = Journal::open(&f.state).unwrap();
        let r = execute(
            &f,
            &lease,
            &options(Adapter::Cargo, Phase::Test, name, vec![]),
            &mut j,
        );
        assert!(!r.success, "{name}");
        assert_eq!(
            r.check.as_ref().unwrap().status,
            expected,
            "{name}: {}",
            diagnostic(&r)
        );
        assert!(
            !j.verified(&AttemptId::try_from(format!("attempt:{name}")).unwrap())
                .unwrap()
        );
        assert!(!f.project.join("target").exists());
    }
}
#[test]
fn missing_pins_tools_and_locks_fail_without_dispatch() {
    let f = Fixture::new(Adapter::Cargo, |_| ());
    let lease = f.lease();
    let o = options(Adapter::Cargo, Phase::Test, "test", vec![]);
    let mut t = tools();
    t.rust_channel = Some("1.95.0".into());
    assert_eq!(
        checks::plan(&lease, &o, t).err(),
        Some("toolchain_pin_mismatch")
    );
    let mut t = tools();
    t.tools.get_mut("cargo").unwrap().path = f.project.join("missing-cargo");
    assert_eq!(
        checks::plan(&lease, &o, t).err(),
        Some("toolchain_unavailable")
    );
    let f = Fixture::new(Adapter::Cargo, |p| {
        fs::remove_file(p.join("Cargo.lock")).unwrap()
    });
    let lease = f.lease();
    assert_eq!(
        checks::plan(&lease, &o, tools()).err(),
        Some("lockfile_required")
    );
    assert!(
        fs::read_dir(lease.root.join("build"))
            .unwrap()
            .next()
            .is_none()
    );
}
#[test]
fn cpp_compile_test_and_empty_suite_fail_with_explicit_commands() {
    for (name, expected) in [
        ("compile", Status::CompileFailed),
        ("tests", Status::TestsFailed),
        ("empty", Status::NoTests),
    ] {
        let f = Fixture::new(Adapter::CmakeCtest, |p| match name {
            "compile" => fs::write(p.join("src/parser_tests.cpp"), "does not compile").unwrap(),
            "tests" => replace(&p.join("src/parser_tests.cpp"), "return 0;", "return 1;"),
            "empty" => replace(
                &p.join("CMakeLists.txt"),
                "add_test(NAME parser_boundaries COMMAND parser_tests)",
                "# no tests registered",
            ),
            _ => unreachable!(),
        });
        let lease = f.lease();
        let mut j = Journal::open(&f.state).unwrap();
        let mut o = options(Adapter::CmakeCtest, Phase::Configure, "configure", vec![]);
        o.preset = None;
        o.explicit_tool = Some("cmake".into());
        o.arguments = vec![
            "-S".into(),
            lease.root.join("source").display().to_string(),
            "-B".into(),
            lease.root.join("build/out").display().to_string(),
            "-DCMAKE_BUILD_TYPE=Release".into(),
        ];
        let configure = execute(&f, &lease, &o, &mut j);
        assert!(configure.success, "{}", diagnostic(&configure));
        assert_eq!(
            configure.check.unwrap().build_metadata["cache"]["CMAKE_BUILD_TYPE:STRING"],
            "Release"
        );
        let build = execute(
            &f,
            &lease,
            &options(
                Adapter::CmakeCtest,
                Phase::Build,
                "build",
                vec![ActionId::try_from("action:configure".to_owned()).unwrap()],
            ),
            &mut j,
        );
        let r = if name == "compile" {
            build
        } else {
            assert!(build.success, "{}", diagnostic(&build));
            execute(
                &f,
                &lease,
                &options(
                    Adapter::CmakeCtest,
                    Phase::Test,
                    "test",
                    vec![ActionId::try_from("action:build".to_owned()).unwrap()],
                ),
                &mut j,
            )
        };
        assert!(!r.success, "{name}");
        assert_eq!(
            r.check.as_ref().unwrap().status,
            expected,
            "{name}: {}",
            diagnostic(&r)
        );
    }
}
#[test]
fn toolchain_scope_and_build_dependencies_are_mandatory() {
    let f = Fixture::new(Adapter::CmakeCtest, |_| ());
    let lease = f.lease();
    let mut j = Journal::open(&f.state).unwrap();
    let o = options(Adapter::CmakeCtest, Phase::Configure, "configure", vec![]);
    let c = checks::plan(&lease, &o, tools()).unwrap();
    let a = c.action(o.action.clone(), o.task.clone());
    let scope = Scope {
        effects: vec![Effect::ReadSource, Effect::ExecuteProcess],
        resources: c.command.resources(),
        max_timeout_ms: 30000,
        approval_required: false,
        isolation: vec![
            Isolation::Filesystem,
            Isolation::Network,
            Isolation::ProcessTree,
        ],
    };
    let host = HostAuthority {
        id: GrantId::try_from("grant:test".to_owned()).unwrap(),
        revision: 1,
        expires_at_ms: u64::MAX,
        revoked: false,
        scope: scope.clone(),
    };
    let context = Context {
        host: &host,
        project: &scope,
        run: &scope,
        backend: &scope,
        snapshot: &c.candidate,
        configuration: &c.configuration,
        run_id: &c.run,
    };
    let decision = evaluate(&a, &context, None, 1);
    let review = Digest::try_from(decision.action_digest).unwrap();
    let r = checks::run(
        &mut j,
        &lease,
        AttemptId::try_from("attempt:denied".to_owned()).unwrap(),
        Execution {
            check: &c,
            action: &a,
        },
        &Admission {
            context: &context,
            approval: None,
            now_ms: 1,
        },
        &Control {
            cancel: &AtomicBool::new(false),
            reviewed_action: &review,
            secrets: &[],
        },
    );
    assert!(r.is_err());
    assert!(
        fs::read_dir(lease.root.join("build"))
            .unwrap()
            .next()
            .is_none()
    );
    // Separate action identity after the persisted refusal.
    let configure = execute(
        &f,
        &lease,
        &options(Adapter::CmakeCtest, Phase::Configure, "allowed", vec![]),
        &mut j,
    );
    assert!(configure.success, "{}", diagnostic(&configure));
    let o = options(
        Adapter::CmakeCtest,
        Phase::Build,
        "build",
        vec![ActionId::try_from("action:allowed".to_owned()).unwrap()],
    );
    let c = checks::plan(&lease, &o, tools()).unwrap();
    let missing = options(Adapter::CmakeCtest, Phase::Build, "missing", vec![]);
    let absent = checks::plan(&lease, &missing, tools()).unwrap();
    assert_eq!(
        run_check(&f, &lease, &missing, &mut j, &absent).err(),
        Some("matching_check_dependency_required")
    );
    fs::write(lease.root.join("build/out/injected"), "changed").unwrap();
    // A valid predecessor is insufficient if generated build inputs changed.
    assert_eq!(
        run_check(&f, &lease, &o, &mut j, &c).err(),
        Some("stale_build_artifacts")
    );
}

#[test]
fn generated_rust_tests_obey_source_host_network_and_execution_boundaries() {
    let f = Fixture::new(Adapter::Cargo, |p| {
        fs::write(p.join("private-sentinel"), "not captured").unwrap();
        let test = format!(
            r#"
#[cfg(test)] mod isolation {{
    #[test] fn capabilities() {{
        use std::{{fs, net::TcpListener, process::Command}};
        assert!(fs::read({original:?}).is_err());
        assert!(fs::write("Cargo.toml", "corrupt").is_err());
        assert!(std::env::var("USER").is_err());
        assert!(std::env::var("LOGNAME").is_err());
        let error = TcpListener::bind("127.0.0.1:0").unwrap_err();
        assert_eq!(error.raw_os_error(), Some(1));
        let error = Command::new("/usr/bin/true").status().unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied);
        fs::write(std::path::Path::new(&std::env::var("TMPDIR").unwrap()).join("allowed"), "scratch").unwrap();
        fs::write(std::path::Path::new(&std::env::var("CARGO_TARGET_DIR").unwrap()).join("allowed"), "build").unwrap();
    }}
}}
"#,
            original = p.join("private-sentinel").display().to_string()
        );
        let src = p.join("parser/src/lib.rs");
        fs::write(&src, fs::read_to_string(&src).unwrap() + &test).unwrap();
    });
    let lease = f.lease();
    let mut j = Journal::open(&f.state).unwrap();
    let r = execute(
        &f,
        &lease,
        &options(Adapter::Cargo, Phase::Test, "isolation", vec![]),
        &mut j,
    );
    assert!(r.success, "{}", diagnostic(&r));
    assert_eq!(r.check.unwrap().tests_run, 3);
    assert_eq!(
        fs::read_to_string(f.project.join("private-sentinel")).unwrap(),
        "not captured"
    );
}
#[test]
fn cli_schemas_planning_and_real_execution_are_consistent() {
    use serde_json::{Value, json};
    let f = Fixture::new(Adapter::Cargo, |_| ());
    let root = f._tmp.path();
    let write = |name: &str, value: Value| {
        let p = root.join(name);
        fs::write(&p, serde_json::to_vec(&value).unwrap()).unwrap();
        p
    };
    let tc = write("tools.json", json!(tools()));
    let bin = env!("CARGO_BIN_EXE_brainiac");
    for (cmd, op, name) in [
        ("check", "schema", "check-v1"),
        ("check", "options-schema", "check-options-v1"),
        ("toolchain", "schema", "toolchain-v1"),
    ] {
        let r = Command::new(bin).args([cmd, op]).output().unwrap();
        assert!(r.status.success());
        assert_eq!(
            serde_json::from_slice::<Value>(&r.stdout).unwrap(),
            serde_json::from_slice::<Value>(
                &fs::read(
                    Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("schemas/{name}.json"))
                )
                .unwrap()
            )
            .unwrap()
        );
    }
    for (name, args, expected_exit) in [
        ("cli", vec![], 0),
        ("empty", vec!["--".into(), "--ignored".into()], 3),
    ] {
        let mut o = options(Adapter::Cargo, Phase::Test, name, vec![]);
        o.arguments = args;
        let options = write("options.json", json!(o));
        let r = Command::new(bin)
            .args(["check", "plan", "--root"])
            .arg(&f.work)
            .args(["--run", "test", "--file"])
            .arg(options)
            .arg("--toolchain")
            .arg(&tc)
            .output()
            .unwrap();
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
        let v: Value = serde_json::from_slice(&r.stdout).unwrap();
        let c = Check::read(&serde_json::to_vec(&v["check"]).unwrap()).unwrap();
        let action = write("request.json", v["request"].clone());
        let spec = write("check.json", v["check"].clone());
        let scope = json!({"effects":["read_source","execute_process"],"resources":c.resources(),"max_timeout_ms":30000,"approval_required":false,"isolation":["filesystem","network","process_tree"]});
        let grant = write(
            "grant.json",
            json!({"grant":"grant:cli","revision":1,"expires_at_ms":u64::MAX,"revoked":false,"host":scope,"project":scope,"run":scope,"backend":scope,"snapshot":c.candidate,"configuration":c.configuration,"run_id":c.run,"action_digest":v["actionDigest"],"redactions":[],"reviewed_command":true}),
        );
        let r = Command::new(bin)
            .args(["check", "run", "--root"])
            .arg(&f.work)
            .args(["--run", "test", "--journal"])
            .arg(&f.state)
            .arg("--file")
            .arg(spec)
            .arg("--request")
            .arg(action)
            .arg("--grant")
            .arg(grant)
            .args(["--attempt", &format!("attempt:{name}")])
            .output()
            .unwrap();
        let result: Value = serde_json::from_slice(&r.stdout)
            .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&r.stderr)));
        assert_eq!(r.status.code(), Some(expected_exit), "{result}");
        assert_eq!(result["schema"], "brainiac-check-result/v1");
        assert_eq!(result["success"], expected_exit == 0);
    }
}

fn verify_real(f: &Fixture, lease: &Lease, j: &Journal) {
    let r = brainiac_core::verification::evaluate(
        &Store::open(&f._tmp.path().join("store")).unwrap(),
        lease,
        j,
        &brainiac_core::verification::Request {
            actions: BTreeMap::from([
                (
                    "build".into(),
                    ActionId::try_from("action:build".to_owned()).unwrap(),
                ),
                (
                    "behavior-tests".into(),
                    ActionId::try_from("action:test".to_owned()).unwrap(),
                ),
            ]),
        },
    )
    .unwrap();
    assert!(
        r.report
            .checks
            .iter()
            .filter(|c| matches!(c.id.as_str(), "build" | "behavior-tests"))
            .all(|c| c.status == "passed")
    );
    // Review and requirement-coverage gates in the original Blueprint stay mandatory.
    assert!(!r.report.checks_satisfied);
    for (id, status, reason) in [
        ("review", "missing", "review_missing"),
        (
            "requirement-coverage",
            "missing",
            "coverage_workflow_missing",
        ),
    ] {
        let row = r.report.checks.iter().find(|c| c.id == id).unwrap();
        assert!(row.required);
        assert_eq!(row.status, status);
        assert_eq!(row.reason, reason);
    }
}

// Original engineering packs are loaded in the same captured run that performs
// real native checks. Scripted proposals remain separate from journal evidence.
fn verify_native_skill_context(f: &Fixture, lease: &Lease) {
    use brainiac_core::{reasoning, skills::selection};
    let store = Store::open(&f._tmp.path().join("store")).unwrap();
    let candidate = brainiac_core::candidate::read(lease).unwrap().digest();
    let language = if lease.root.join("source/Cargo.toml").exists() {
        "rust"
    } else {
        "cpp"
    };
    for role in ["planner", "implementer", "tester", "reviewer"] {
        let task =
            brainiac_core::protocol::records::TaskId::try_from(format!("task:{role}")).unwrap();
        let selected = selection::select(
            &store,
            lease,
            &selection::Request {
                task: task.clone(),
                task_kind: "feature".into(),
                role: role.into(),
                explicit: vec![format!("native.{language}")],
            },
        )
        .unwrap();
        let mut request = reasoning::Request {
            api_version: reasoning::REQUEST_VERSION.into(),
            run: "run:test".to_owned().try_into().unwrap(),
            task: task.clone(),
            candidate: candidate.clone().try_into().unwrap(),
            configuration: lease.record.configuration.clone().try_into().unwrap(),
            purpose: reasoning::Purpose::Act,
            prompt: "Inspect the parser using the selected engineering guidance.".into(),
            context: vec![],
        };
        selected.lock.attach(&mut request).unwrap();
        let frame = serde_json::json!({"schema":"brainiac-protocol/v1","body":{"request":{"id":"action:skill-inspection","run":"run:test","task":task,"snapshot":candidate,"operation":{"inspect/v1":{"paths":["src"]}},"effects":["read_source"]}}});
        let mut script = reasoning::Scripted::read(serde_json::to_vec(&serde_json::json!({"apiVersion":"brainiac-script/v1","name":"native-skills","steps":[{"request":request.digest().unwrap(),"output":serde_json::to_string(&frame).unwrap()}]})).unwrap().as_slice()).unwrap();
        assert!(matches!(
            script.next(&request).unwrap().outcome,
            reasoning::Outcome::Reply(reasoning::Reply::Proposal(_))
        ));
        let lock: serde_json::Value =
            serde_json::from_slice(&store.get(&selected.id, 65536).unwrap()).unwrap();
        assert_eq!(lock["language"], language);
        assert!(
            lock["selected"]
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s["id"] == format!("native.{language}") && s["version"] == "1.0.0")
        );
        assert_eq!(
            candidate,
            brainiac_core::candidate::read(lease).unwrap().digest()
        );
    }
}
