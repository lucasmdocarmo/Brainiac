#![cfg(unix)]
//! The daily commands: help, init, skills, skill show and doctor.
use serde_json::Value;
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicU32, Ordering},
};

const CPP: &str = "\u{1b}[38;5;33m";
const RUST: &str = "\u{1b}[38;5;208m";

fn run_env(args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_brainiac"));
    c.args(args)
        .env_remove("NO_COLOR")
        .env_remove("CLICOLOR_FORCE");
    for (k, v) in env {
        c.env(k, v);
    }
    c.output().unwrap()
}
fn run(args: &[&str]) -> Output {
    run_env(args, &[])
}
fn out(o: &Output) -> String {
    String::from_utf8(o.stdout.clone()).unwrap()
}
fn err(o: &Output) -> String {
    String::from_utf8(o.stderr.clone()).unwrap()
}
fn json(o: &Output) -> Value {
    serde_json::from_slice(&o.stdout).unwrap()
}
/// The refusal code: from the JSON diagnostic, or from the text form `Refused (code): hint`.
fn diagnostic(o: &Output) -> String {
    let text = err(o);
    assert!(o.stdout.is_empty());
    if let Ok(v) = serde_json::from_str::<Value>(&text) {
        assert_eq!(v["schema"], "brainiac-diagnostic/v1");
        assert!(v["hint"].as_str().is_some_and(|h| !h.is_empty()));
        return v["error"].as_str().unwrap().to_owned();
    }
    let rest = text.strip_prefix("Refused (").unwrap();
    assert!(rest.trim_end().lines().count() == 1 && rest.contains("): "));
    rest.split_once(')').unwrap().0.to_owned()
}
/// A fresh directory `<temp>/brainiac-daily-<pid>-<n>/<name>`.
fn scratch(name: &str) -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir()
        .join(format!(
            "brainiac-daily-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ))
        .join(name);
    fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}
fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

#[test]
fn help_is_a_grouped_overview_that_starts_with_the_daily_commands() {
    for args in [&[][..], &["--help"], &["help"]] {
        let o = run(args);
        assert!(o.status.success());
        assert!(o.stderr.is_empty());
        let text = out(&o);
        assert!(text.contains("Usage: brainiac"));
        let daily = text.find("Daily use").unwrap();
        let engine = text.find("Engine").unwrap();
        assert!(daily < engine);
        for word in [
            "init",
            "skills",
            "skill show",
            "doctor",
            "workflow",
            "patch",
        ] {
            assert!(text.contains(word), "{word}");
        }
        // The overview fits a screen; the long forms are under `help <command>`.
        assert!(text.lines().count() <= 60, "{}", text.lines().count());
        assert!(!text.contains("--journal DIR"));
        assert!(
            !text.contains('\u{1b}'),
            "no colour when the output is not a terminal"
        );
    }
}

#[test]
fn help_for_one_command_gives_every_form_with_what_it_does() {
    let o = run(&["help", "workflow"]);
    assert!(o.status.success());
    let text = out(&o);
    assert!(text.contains(
        "brainiac workflow start --root DIR --run ID --journal DIR --store DIR --plan SHA256"
    ));
    assert!(text.contains("Starts a run from an accepted task plan"));
    assert!(text.contains("review-dispose"));
    assert!(!text.contains("brainiac patch"));
    let paid = out(&run(&["help", "provider"]));
    assert!(paid.contains("Paid"));
    let unknown = run(&["help", "nosuch"]);
    assert_eq!(unknown.status.code(), Some(2));
    assert!(unknown.stdout.is_empty());
    assert!(err(&unknown).starts_with("Invalid arguments. Run brainiac --help.\n"));
}

#[test]
fn every_listed_command_is_explained_by_help() {
    let list = json(&run(&["--json"]));
    let all: String = ["help", "init", "skills", "skill", "doctor"]
        .iter()
        .chain(
            [
                "provider",
                "context",
                "protocol",
                "blueprint",
                "inspect",
                "snapshot",
                "policy",
                "workspace",
                "evidence",
                "journal",
                "candidate",
                "patch",
                "command",
                "check",
                "script",
                "toolchain",
                "verify",
                "spec",
                "plan",
                "workflow",
            ]
            .iter(),
        )
        .map(|w| out(&run(&["help", w])))
        .collect();
    for command in list["commands"].as_array().unwrap() {
        let command = command.as_str().unwrap();
        if command.starts_with("--") {
            continue;
        }
        let (word, op) = command.split_once(' ').unwrap_or((command, ""));
        assert!(
            all.lines().any(|l| {
                let l = l.trim_start();
                l.starts_with(&format!("brainiac {word}")) && l.contains(op)
            }),
            "`{command}` has no usage line under help"
        );
    }
}

#[test]
fn a_command_with_wrong_arguments_shows_that_commands_usage() {
    let o = run(&["skill"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(o.stdout.is_empty());
    let text = err(&o);
    assert!(text.starts_with("Invalid arguments. Run brainiac --help.\n"));
    assert!(text.contains("brainiac skill show NAME"));
    assert!(text.contains("brainiac skill check --bundle DIR --file REL"));
    assert!(!text.contains("brainiac workflow"));
    // An unknown word and the JSON form keep the short answers.
    assert_eq!(
        err(&run(&["bogus"])),
        "Invalid arguments. Run brainiac --help.\n"
    );
    assert_eq!(
        err(&run(&["skill", "--json"])),
        "{\"schema\":\"brainiac-cli/v1\",\"error\":\"invalid_arguments\"}\n"
    );
}

#[test]
fn colour_marks_the_two_languages_and_is_off_unless_a_terminal_or_forced() {
    let plain = out(&run(&["skills"]));
    assert!(!plain.contains('\u{1b}'));
    let forced = out(&run_env(&["skills"], &[("CLICOLOR_FORCE", "1")]));
    assert!(forced.contains(&format!("{CPP}cpp-testing")));
    assert!(forced.contains(&format!("{RUST}rust-idioms")));
    assert!(!forced.contains(&format!("{RUST}cpp-testing")));
    let help = out(&run_env(&["--help"], &[("CLICOLOR_FORCE", "1")]));
    assert!(help.contains(&format!("{CPP}C++")));
    assert!(help.contains(&format!("{RUST}Rust")));
    // NO_COLOR wins over forcing, and JSON is never coloured.
    let off = out(&run_env(
        &["skills"],
        &[("CLICOLOR_FORCE", "1"), ("NO_COLOR", "1")],
    ));
    assert!(!off.contains('\u{1b}'));
    let doc = out(&run_env(&["skills", "--json"], &[("CLICOLOR_FORCE", "1")]));
    assert!(!doc.contains('\u{1b}'));
}

#[test]
fn skills_lists_the_kit_by_language() {
    let all = json(&run(&["skills", "--json"]));
    assert_eq!(all["schema"], "brainiac-kit-skills/v1");
    assert_eq!(all["version"], env!("CARGO_PKG_VERSION"));
    let skills = all["skills"].as_array().unwrap();
    let count = |lang: &str| skills.iter().filter(|s| s["language"] == lang).count();
    assert_eq!((skills.len(), count("cpp"), count("rust")), (35, 23, 12));
    assert!(
        skills
            .iter()
            .all(|s| s["description"].as_str().is_some_and(|d| d.len() > 20))
    );
    let rust = json(&run(&["skills", "--lang", "rust", "--json"]));
    assert_eq!(rust["skills"].as_array().unwrap().len(), 12);
    let text = out(&run(&["skills", "--lang", "cpp"]));
    assert!(text.contains("cpp-testing") && !text.contains("rust-idioms"));
    assert_eq!(run(&["skills", "--lang", "go"]).status.code(), Some(2));
}

#[test]
fn skill_show_prints_one_skill_for_a_chat_or_an_agent() {
    let o = run(&["skill", "show", "cpp-testing"]);
    assert!(o.status.success());
    assert_eq!(
        o.stdout,
        fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/kit/.claude/skills/cpp-testing/SKILL.md"
        ))
        .unwrap()
    );
    let doc = json(&run(&["skill", "show", "rust-idioms", "--json"]));
    assert_eq!(doc["schema"], "brainiac-kit-skill/v1");
    assert_eq!(doc["language"], "rust");
    assert!(
        doc["text"]
            .as_str()
            .unwrap()
            .starts_with("---\nname: rust-idioms")
    );
    assert!(
        doc["files"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f == "SKILL.md")
    );
    let unknown = run(&["skill", "show", "nosuch"]);
    assert_eq!(unknown.status.code(), Some(2));
    assert_eq!(diagnostic(&unknown), "unknown_skill");
}

#[test]
fn init_detects_the_language_installs_and_is_repeatable() {
    let p = scratch("orders");
    fs::write(p.join("Cargo.toml"), "[package]\nname = \"orders\"\n").unwrap();
    let first = run(&["init", "--project", s(&p), "--json"]);
    assert!(first.status.success(), "{}", err(&first));
    let doc = json(&first);
    assert_eq!(doc["schema"], "brainiac-kit-install/v1");
    assert_eq!(doc["languages"], serde_json::json!(["rust"]));
    assert!(doc["copied"].as_u64().unwrap() > 100);
    assert_eq!(doc["kept"], serde_json::json!([]));
    for file in [
        ".claude/brainiac/BRAINIAC.md",
        ".claude/brainiac/rust.md",
        ".claude/brainiac/kit.lock.json",
        ".claude/settings.json",
        ".claude/skills/rust-idioms/SKILL.md",
        ".claude/rules/rust",
        "AGENTS.md",
        "CLAUDE.md",
    ] {
        assert!(p.join(file).exists(), "{file}");
    }
    for absent in [
        ".claude/brainiac/cpp.md",
        ".claude/skills/cpp-testing",
        ".claude/.claude-plugin",
        ".claude/hooks/hooks.json",
    ] {
        assert!(!p.join(absent).exists(), "{absent}");
    }
    // The settings run each hook with `bash FILE`, so a hook keeps the mode it has in the kit.
    let hook = ".claude/hooks/pre-bash-guard.sh";
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("kit").join(hook);
    assert_eq!(fs::read(p.join(hook)).unwrap(), fs::read(&shipped).unwrap());
    assert_eq!(
        p.join(hook).metadata().unwrap().permissions().mode() & 0o111,
        shipped.metadata().unwrap().permissions().mode() & 0o111
    );
    assert!(
        fs::read_to_string(p.join("AGENTS.md"))
            .unwrap()
            .contains("orders")
    );

    // A second run copies nothing, and a file the user changed is kept and named.
    fs::write(p.join(".claude/brainiac/rust.md"), "mine\n").unwrap();
    let again = json(&run(&["init", "--project", s(&p), "--json"]));
    assert_eq!(again["copied"], 0);
    assert_eq!(again["languages"], serde_json::json!(["rust"]));
    assert_eq!(
        again["kept"],
        serde_json::json!([".claude/brainiac/rust.md"])
    );
    assert_eq!(
        fs::read_to_string(p.join(".claude/brainiac/rust.md")).unwrap(),
        "mine\n"
    );

    // The text form names the language and says what to do next.
    let text = out(&run(&["init", "--project", s(&p)]));
    assert!(text.contains("Rust") && text.contains("kept"));
}

#[test]
fn init_writes_what_the_shell_installer_writes() {
    let installer = concat!(env!("CARGO_MANIFEST_DIR"), "/eng/install-kit.sh");
    for lang in ["cpp", "rust", "both"] {
        let shell = scratch("proj");
        let cli = scratch("proj");
        for dir in [&shell, &cli] {
            fs::write(dir.join("AGENTS.md"), "# Mine\n\nKeep this.\n").unwrap();
        }
        let o = Command::new("bash")
            .args([installer, "--project", s(&shell), "--lang", lang])
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", err(&o));
        let o = run(&["init", "--project", s(&cli), "--lang", lang]);
        assert!(o.status.success(), "{}", err(&o));
        let diff = Command::new("diff")
            .args(["-r", s(&shell), s(&cli)])
            .output()
            .unwrap();
        assert!(diff.status.success(), "{lang}: {}", out(&diff));
        // Both leave an installed tree alone on a second run.
        let again = json(&run(&[
            "init",
            "--project",
            s(&shell),
            "--lang",
            lang,
            "--json",
        ]));
        assert_eq!(again["copied"], 0, "{lang}");
    }
}

#[test]
fn init_with_named_skills_installs_only_those_skills() {
    let p = scratch("engine");
    let o = run(&[
        "init",
        "--project",
        s(&p),
        "--skill",
        "cpp-testing",
        "--skill",
        "cpp-debugging",
        "--json",
    ]);
    assert!(o.status.success(), "{}", err(&o));
    let doc = json(&o);
    assert_eq!(doc["languages"], serde_json::json!(["cpp"]));
    assert_eq!(
        doc["skills"],
        serde_json::json!(["cpp-debugging", "cpp-testing"])
    );
    let installed: Vec<_> = fs::read_dir(p.join(".claude/skills"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(installed.len(), 2, "{installed:?}");
    assert!(p.join(".claude/rules/cpp").exists());
    assert!(p.join(".claude/hooks/pre-bash-guard.sh").exists());
    // The health check knows the selection and does not call the other skills missing.
    assert!(run(&["doctor", "--project", s(&p)]).status.success());

    let q = scratch("other");
    let bad = run(&["init", "--project", s(&q), "--skill", "nosuch", "--json"]);
    assert_eq!(bad.status.code(), Some(2));
    assert_eq!(diagnostic(&bad), "unknown_skill");
    let wrong = run(&[
        "init",
        "--project",
        s(&q),
        "--lang",
        "rust",
        "--skill",
        "cpp-testing",
    ]);
    assert_eq!(diagnostic(&wrong), "skill_language_mismatch");
    assert!(fs::read_dir(&q).unwrap().next().is_none());
}

#[test]
fn init_refuses_before_writing_anything() {
    // No language marker and none named.
    let p = scratch("empty");
    let o = run(&["init", "--project", s(&p)]);
    assert_eq!(o.status.code(), Some(2));
    assert_eq!(diagnostic(&o), "language_not_detected");
    assert!(fs::read_dir(&p).unwrap().next().is_none());
    // A dry run reports and writes nothing.
    let dry = json(&run(&[
        "init",
        "--project",
        s(&p),
        "--lang",
        "both",
        "--dry-run",
        "--json",
    ]));
    assert_eq!(dry["dryRun"], true);
    assert!(dry["copied"].as_u64().unwrap() > 300);
    assert!(fs::read_dir(&p).unwrap().next().is_none());
    // Not a directory; the Brainiac repository itself; a .claude that is a link out of the project.
    let missing = p.join("nowhere");
    assert_eq!(
        diagnostic(&run(&["init", "--project", s(&missing), "--lang", "cpp"])),
        "project_not_a_directory"
    );
    assert_eq!(
        diagnostic(&run(&[
            "init",
            "--project",
            env!("CARGO_MANIFEST_DIR"),
            "--lang",
            "rust"
        ])),
        "project_is_brainiac_repository"
    );
    let outside = scratch("outside");
    std::os::unix::fs::symlink(&outside, p.join(".claude")).unwrap();
    assert_eq!(
        diagnostic(&run(&["init", "--project", s(&p), "--lang", "cpp"])),
        "unsafe_project_path"
    );
    assert!(fs::read_dir(&outside).unwrap().next().is_none());
    assert_eq!(
        run(&["init", "--project", s(&p), "--lang", "go"])
            .status
            .code(),
        Some(2)
    );
}

#[test]
fn init_uses_the_current_directory_when_no_project_is_named() {
    let p = scratch("here");
    fs::write(p.join("CMakeLists.txt"), "project(here)\n").unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_brainiac"))
        .args(["init", "--json"])
        .current_dir(&p)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(json(&o)["languages"], serde_json::json!(["cpp"]));
    assert!(p.join(".claude/skills/cpp-testing/SKILL.md").exists());
}

#[test]
fn doctor_reports_a_missing_kit_a_healthy_one_and_a_broken_one() {
    let p = scratch("svc");
    let none = run(&["doctor", "--project", s(&p), "--json"]);
    assert_eq!(none.status.code(), Some(3));
    assert_eq!(json(&none)["status"], "not_installed");

    assert!(
        run(&["init", "--project", s(&p), "--lang", "both"])
            .status
            .success()
    );
    let ok = run(&["doctor", "--project", s(&p), "--json"]);
    assert_eq!(ok.status.code(), Some(0), "{}", out(&ok));
    let doc = json(&ok);
    assert_eq!(doc["schema"], "brainiac-kit-doctor/v1");
    assert_eq!(doc["status"], "ok");
    assert_eq!(doc["languages"], serde_json::json!(["cpp", "rust"]));
    assert_eq!(doc["files"]["missing"], serde_json::json!([]));
    assert!(
        doc["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["name"] == "cargo")
    );

    // A changed file is reported and is not a problem; a missing hook is.
    fs::write(p.join(".claude/brainiac/cpp.md"), "mine\n").unwrap();
    let modified = run(&["doctor", "--project", s(&p), "--json"]);
    assert_eq!(modified.status.code(), Some(0));
    assert_eq!(
        json(&modified)["files"]["modified"],
        serde_json::json!([".claude/brainiac/cpp.md"])
    );
    fs::remove_file(p.join(".claude/hooks/pre-bash-guard.sh")).unwrap();
    let broken = run(&["doctor", "--project", s(&p), "--json"]);
    assert_eq!(broken.status.code(), Some(3));
    let doc = json(&broken);
    assert_eq!(doc["status"], "problems");
    assert_eq!(
        doc["files"]["missing"],
        serde_json::json!([".claude/hooks/pre-bash-guard.sh"])
    );
    assert!(
        doc["hooks"]["missing"]
            .as_array()
            .unwrap()
            .iter()
            .any(|h| h == ".claude/hooks/pre-bash-guard.sh")
    );
    let text = run(&["doctor", "--project", s(&p)]);
    assert_eq!(text.status.code(), Some(3));
    assert!(out(&text).contains("pre-bash-guard.sh"));
}
