use std::io::{self, Write};
use std::process::ExitCode;

fn protocol_check() -> ExitCode {
    use brainiac_core::protocol::{ErrorCode, Message, encode, read_message};

    let result = read_message(io::stdin().lock()).and_then(|message| encode(&message));
    match result {
        Ok(frame) => {
            let mut output = io::stdout().lock();
            let written = output.write_all(&frame).and_then(|()| output.flush());
            ExitCode::from(u8::from(written.is_err()))
        }
        Err(code) => {
            let frame = encode(&Message::Error(code)).expect("fixed-size error frame");
            let written = io::stderr().lock().write_all(&frame);
            ExitCode::from(if written.is_err() || code == ErrorCode::InputError {
                1
            } else {
                2
            })
        }
    }
}

fn document(value: &serde_json::Value, success: bool, compact: bool, code: u8) -> ExitCode {
    let mut stream: Box<dyn Write> = if success {
        Box::new(io::stdout().lock())
    } else {
        Box::new(io::stderr().lock())
    };
    let result = if compact {
        serde_json::to_writer(&mut stream, value)
    } else {
        serde_json::to_writer_pretty(&mut stream, value)
    };
    if result.is_err() || writeln!(stream).and_then(|()| stream.flush()).is_err() {
        return ExitCode::from(1);
    }
    ExitCode::from(code)
}

fn project_command(args: &[&std::ffi::OsStr], compact: bool) -> Option<ExitCode> {
    use brainiac_core::{blueprint, discovery};
    use serde_json::json;
    use std::path::Path;
    #[cfg(unix)]
    if let Some(result) = brainiac_core::local_commands::command(args) {
        return Some(match result {
            Ok(value) => {
                let code = if ((value["schema"] == "brainiac-provider-replay/v1"
                    || value["schema"] == "brainiac-provider-live-result/v1")
                    && value["success"] != true)
                    || (value["schema"] == "brainiac-provider/v1"
                        && value["termination"] == "failed")
                    || ((value["schema"] == "brainiac-completion/v1"
                        || value["schema"] == "brainiac-delivery-receipt/v1")
                        && value["status"] != "verified")
                    || ((value["schema"] == "brainiac-command-result/v1"
                        || value["schema"] == "brainiac-check-result/v1")
                        && value["success"] != true)
                    || ((value["report"]["schema"] == "brainiac-feature-plan-result/v1"
                        || value["report"]["schema"] == "brainiac-task-plan-result/v1")
                        && value["report"]["status"] != "draft")
                    || (value["report"]["schema"] == "brainiac-verification-report/v1"
                        && value["report"]["checksSatisfied"] != true)
                    || (value["schema"] == "brainiac-workflow-report/v1"
                        && !matches!(
                            value["guard"]["kind"].as_str(),
                            Some("ready" | "tasks_satisfied")
                        ))
                    || (value["schema"] == "brainiac-workflow-step/v1"
                        && !matches!(
                            value["workflow"]["guard"]["kind"].as_str(),
                            Some("ready" | "tasks_satisfied")
                        ))
                    || (value["schema"] == "brainiac-script-replay/v1"
                        && value["invalidOutput"] == true)
                {
                    3
                } else {
                    0
                };
                document(&value, true, compact, code)
            }
            Err(code) => document(
                &json!({"schema":"brainiac-diagnostic/v1","error":code}),
                false,
                compact,
                2,
            ),
        });
    }
    #[cfg(unix)]
    if let Some(status) = semantic_or_snapshot(args, compact) {
        return Some(status);
    }
    let output = match args {
        [cmd, op] if *cmd == "blueprint" && *op == "schema" => {
            serde_json::to_value(blueprint::schema()).expect("serializable schema")
        }
        [cmd, op, flag, file] if *cmd == "blueprint" && *op == "validate" && *flag == "--file" => {
            let result = blueprint_file(Path::new(file));
            let bp = match result {
                Ok(bp) => bp,
                Err(e) => {
                    return Some(document(
                        &json!({"error":e.code,"line":e.line,"column":e.column}),
                        false,
                        compact,
                        if e.code == "read_failed" { 1 } else { 2 },
                    ));
                }
            };
            json!({"schema":"brainiac-blueprint-check/v1","stage":"structural","name":bp.name(),"digestScheme":blueprint::DIGEST_SCHEME,"sha256":bp.digest()})
        }
        [cmd, flag, root, rest @ ..]
            if *cmd == "inspect"
                && *flag == "--project"
                && (rest.is_empty() || matches!(rest,[policy] if *policy=="--require-clean")) =>
        {
            match discovery::inspect(Path::new(root), !rest.is_empty()) {
                Ok(report) => serde_json::to_value(report).expect("serializable inventory"),
                Err(e) => return Some(document(&json!({"error":e.0}), false, compact, 2)),
            }
        }
        _ => return None,
    };
    Some(document(&output, true, compact, 0))
}

#[cfg(unix)]
fn semantic_or_snapshot(args: &[&std::ffi::OsStr], compact: bool) -> Option<ExitCode> {
    use brainiac_core::{blueprint::semantic, snapshot};
    use std::path::Path;
    let [cmd, op, rest @ ..] = args else {
        return None;
    };
    let cmd = cmd.to_str()?;
    let op = op.to_str()?;
    if !matches!(
        (cmd, op),
        ("blueprint", "check") | ("snapshot", "capture" | "verify")
    ) {
        return None;
    }
    let mut paths = std::collections::BTreeMap::new();
    for pair in rest.chunks(2) {
        let [flag, value] = pair else { return None };
        if paths.insert(flag.to_str()?, Path::new(value)).is_some() {
            return None;
        }
    }
    let bundle = paths.remove("--bundle")?;
    let file = paths.remove("--file")?;
    let plan = paths.remove("--plan");
    let result = if cmd == "blueprint" {
        if !paths.is_empty() {
            return None;
        }
        semantic::validate(bundle, file, plan).map(|r| serde_json::json!(r))
    } else {
        let input = snapshot::Inputs {
            project: paths.remove("--project")?,
            bundle,
            blueprint: file,
            plan: plan?,
            policy: paths.remove("--policy")?,
            store: paths.remove("--store")?,
        };
        let id = paths.remove("--id");
        if !paths.is_empty() {
            return None;
        }
        match (op, id) {
            ("capture", None) => snapshot::capture(&input),
            ("verify", Some(id)) => snapshot::verify(&input, id.to_str()?),
            _ => return None,
        }
        .map(|r| serde_json::json!(r))
    };
    Some(match result {
        Ok(value) => document(&value, true, compact, 0),
        Err(e) => document(
            &serde_json::json!({"schema":"brainiac-diagnostic/v1","error":e.code,"location":e.location}),
            false,
            compact,
            2,
        ),
    })
}

fn blueprint_file(
    path: &std::path::Path,
) -> Result<brainiac_core::blueprint::ProjectBlueprint, brainiac_core::blueprint::Problem> {
    use brainiac_core::blueprint::{Problem, ProjectBlueprint};
    let failure = || Problem {
        code: "read_failed",
        line: 0,
        column: 0,
    };
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32);
    }
    let file = options.open(path).map_err(|_| failure())?;
    if !file.metadata().map_err(|_| failure())?.is_file() {
        return Err(failure());
    }
    ProjectBlueprint::read(file)
}

/// Colour is for a person at a terminal: off when the output is piped or `NO_COLOR` is set.
/// `CLICOLOR_FORCE` turns it on for a pipe; `NO_COLOR` still wins.
fn paint() -> brainiac_core::help::Paint {
    use std::io::IsTerminal;
    let set = |name: &str| std::env::var_os(name).is_some_and(|v| !v.is_empty() && v != "0");
    let terminal =
        io::stdout().is_terminal() && std::env::var_os("TERM").is_none_or(|term| term != "dumb");
    brainiac_core::help::Paint(!set("NO_COLOR") && (set("CLICOLOR_FORCE") || terminal))
}

fn text(output: &str, code: u8) -> ExitCode {
    let written = writeln!(io::stdout().lock(), "{output}");
    ExitCode::from(if written.is_ok() { code } else { 1 })
}

/// The commands for everyday use: help, and the kit in a project. Text for a person,
/// a JSON document with `--json`. `None` leaves the arguments to the engine's commands.
fn daily(args: &[&std::ffi::OsStr], json: bool) -> Option<ExitCode> {
    use brainiac_core::help;
    let words: Vec<&str> = args.iter().map(|a| a.to_str()).collect::<Option<_>>()?;
    match words.as_slice() {
        [] | ["--help"] | ["help"] if !json => Some(text(&help::overview(paint()), 0)),
        ["help", word] if !json => help::topic(word, paint()).map(|t| text(&t, 0)),
        #[cfg(unix)]
        [command, rest @ ..] => kit_command(command, rest, json),
        _ => None,
    }
}

#[cfg(unix)]
fn kit_command(command: &str, rest: &[&str], json: bool) -> Option<ExitCode> {
    use brainiac_core::kit::{self, Lang};
    use std::path::Path;
    let refuse = |code: &'static str| {
        let hint = match code {
            "language_not_detected" => {
                "no Cargo.toml or CMake, Meson, Conan or vcpkg file here; name the language: brainiac init --lang cpp|rust|both"
            }
            "unknown_skill" => "list the skills: brainiac skills",
            "skill_language_mismatch" => "a named skill belongs to a language --lang leaves out",
            "project_is_brainiac_repository" => {
                "this is the Brainiac repository itself; name the project that will use the kit"
            }
            "unsafe_project_path" => {
                "a path the kit would write passes through a link or a file; nothing was written"
            }
            _ => "run: brainiac help",
        };
        if json {
            return document(
                &serde_json::json!({"schema":"brainiac-diagnostic/v1","error":code,"hint":hint}),
                false,
                true,
                2,
            );
        }
        let written = writeln!(io::stderr().lock(), "Refused ({code}): {hint}");
        ExitCode::from(if written.is_ok() { 2 } else { 1 })
    };
    // --project DIR, --lang L, --skill NAME (repeatable), --dry-run; each command names the ones it takes.
    let mut project = None;
    let mut languages = Vec::new();
    let mut skills = Vec::new();
    let mut dry_run = false;
    let mut options = rest.iter();
    let positional = match (command, rest) {
        ("skill", ["show", name]) => {
            options = [].iter();
            Some(*name)
        }
        ("skill", _) => return None,
        _ => None,
    };
    while let Some(option) = options.next() {
        match (command, *option) {
            ("init" | "doctor", "--project") if project.is_none() => {
                project = Some(Path::new(options.next()?))
            }
            ("init" | "skills", "--lang") if languages.is_empty() => match *options.next()? {
                "both" if command == "init" => languages.extend([Lang::Cpp, Lang::Rust]),
                id => languages.push(Lang::parse(id)?),
            },
            ("init", "--skill") => skills.push((*options.next()?).to_owned()),
            ("init", "--dry-run") if !dry_run => dry_run = true,
            _ => return None,
        }
    }
    let here = Path::new(".");
    Some(match command {
        "skills" => match kit::skills_document(languages.first().copied()) {
            Ok(doc) if json => document(&doc, true, true, 0),
            Ok(doc) => text(&kit::render_skills(&doc, paint()), 0),
            Err(code) => refuse(code),
        },
        "skill" => match kit::skill(positional?) {
            Ok((doc, _)) if json => document(&doc, true, true, 0),
            Ok((_, raw)) => {
                let mut out = io::stdout().lock();
                let written = out.write_all(raw).and_then(|()| out.flush());
                ExitCode::from(u8::from(written.is_err()))
            }
            Err(code) => refuse(code),
        },
        "init" => {
            let options = kit::Init {
                project: project.unwrap_or(here),
                languages,
                skills,
                dry_run,
            };
            match kit::init(&options) {
                Ok(doc) if json => document(&doc, true, true, 0),
                Ok(doc) => text(&kit::render_init(&doc, paint()), 0),
                Err(code) => refuse(code),
            }
        }
        "doctor" => match kit::doctor(project.unwrap_or(here)) {
            Ok((doc, healthy)) if json => document(&doc, true, true, if healthy { 0 } else { 3 }),
            Ok((doc, healthy)) => text(
                &kit::render_doctor(&doc, paint()),
                if healthy { 0 } else { 3 },
            ),
            Err(code) => refuse(code),
        },
        _ => return None,
    })
}

fn main() -> ExitCode {
    if std::env::args_os().skip(1).eq(["protocol", "check"]) {
        return protocol_check();
    }
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let filtered: Vec<_> = args
        .iter()
        .filter(|s| *s != "--json")
        .map(|s| s.as_os_str())
        .collect();
    let flags = args.len() - filtered.len();
    if flags <= 1
        && let Some(status) =
            daily(&filtered, flags == 1).or_else(|| project_command(&filtered, flags == 1))
    {
        return status;
    }
    // Wrong arguments for a known command: say so, then show that command's forms.
    let usage = filtered
        .first()
        .and_then(|word| word.to_str())
        .filter(|_| flags == 0)
        .and_then(|word| brainiac_core::help::topic(word, brainiac_core::help::Paint(false)));
    let (written, status) = match brainiac_core::handle_cli(args) {
        Ok(output) => (writeln!(io::stdout().lock(), "{output}"), 0),
        Err(error) => (
            match usage {
                Some(usage) => writeln!(io::stderr().lock(), "{error}\n\n{usage}"),
                None => writeln!(io::stderr().lock(), "{error}"),
            },
            2,
        ),
    };
    ExitCode::from(if written.is_ok() { status } else { 1 })
}
