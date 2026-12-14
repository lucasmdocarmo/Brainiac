//! The kit, embedded when the binary was built, and the daily commands that use it:
//! `init` (put it into a project), `skills`, `skill show` and `doctor`.
//!
//! `init` writes only inside the project, never through a symbolic link, never over a file that
//! differs from the kit's, and plans every write before it makes the first one. It produces the
//! same tree as `eng/install-kit.sh`; a test compares the two.
use crate::help::Paint;
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

include!(concat!(env!("OUT_DIR"), "/kit_files.rs"));

type Result<T> = std::result::Result<T, &'static str>;

const LOCK: &str = ".claude/brainiac/kit.lock.json";
const SETTINGS: &str = ".claude/settings.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lang {
    Cpp,
    Rust,
}

impl Lang {
    pub fn parse(id: &str) -> Option<Self> {
        match id {
            "cpp" => Some(Self::Cpp),
            "rust" => Some(Self::Rust),
            _ => None,
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Self::Cpp => "cpp",
            Self::Rust => "rust",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Cpp => "C++",
            Self::Rust => "Rust",
        }
    }
    fn paint(self, paint: Paint, text: &str) -> String {
        match self {
            Self::Cpp => paint.cpp(text),
            Self::Rust => paint.rust(text),
        }
    }
}

pub struct Skill {
    pub name: String,
    pub language: Lang,
    pub description: String,
    /// Paths inside the skill's folder.
    pub files: Vec<String>,
}

fn bytes(path: &str) -> Option<&'static [u8]> {
    FILES.iter().find(|f| f.0 == path).map(|f| f.1)
}

fn text(path: &str) -> Result<&'static str> {
    std::str::from_utf8(bytes(path).ok_or("kit_not_embedded")?).map_err(|_| "invalid_kit_file")
}

/// The kit version and every `(path under kit/, owner)` of `kit/manifest.json`.
fn manifest() -> Result<(String, Vec<(String, String)>)> {
    let value: Value =
        serde_json::from_str(text("manifest.json")?).map_err(|_| "invalid_kit_manifest")?;
    let version = value["version"].as_str().ok_or("invalid_kit_manifest")?;
    let files = value["files"]
        .as_array()
        .ok_or("invalid_kit_manifest")?
        .iter()
        .map(|f| {
            Some((
                f["path"].as_str()?.to_owned(),
                f["owner"].as_str()?.to_owned(),
            ))
        })
        .collect::<Option<Vec<_>>>()
        .ok_or("invalid_kit_manifest")?;
    Ok((version.to_owned(), files))
}

pub fn version() -> Result<String> {
    Ok(manifest()?.0)
}

/// The `description` of a skill's front matter, on one line.
fn description(skill: &str) -> String {
    let mut lines = skill.lines();
    if lines.next() != Some("---") {
        return String::new();
    }
    let mut out = String::new();
    let mut inside = false;
    for line in lines {
        if line == "---" {
            break;
        }
        if let Some(rest) = line.strip_prefix("description:") {
            inside = true;
            let rest = rest.trim();
            if !matches!(rest, "" | ">" | "|" | ">-" | "|-") {
                out.push_str(rest);
            }
        } else if inside && line.starts_with(' ') {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(line.trim());
        } else {
            inside = false;
        }
    }
    out.trim_matches(['"', '\'']).to_owned()
}

/// The kit's skills, sorted by language and then by name.
pub fn skills() -> Result<Vec<Skill>> {
    let mut out: Vec<Skill> = Vec::new();
    for (path, owner) in manifest()?.1 {
        let Some(rest) = path.strip_prefix(".claude/skills/") else {
            continue;
        };
        let (Some((name, file)), Some(language)) = (rest.split_once('/'), Lang::parse(&owner))
        else {
            continue;
        };
        match out.iter_mut().find(|s| s.name == name) {
            Some(skill) => skill.files.push(file.to_owned()),
            None => out.push(Skill {
                name: name.to_owned(),
                language,
                description: String::new(),
                files: vec![file.to_owned()],
            }),
        }
    }
    for skill in &mut out {
        skill.description = description(text(&format!(".claude/skills/{}/SKILL.md", skill.name))?);
        skill.files.sort();
    }
    out.sort_by(|a, b| (a.language, &a.name).cmp(&(b.language, &b.name)));
    Ok(out)
}

pub fn skills_document(language: Option<Lang>) -> Result<Value> {
    let list: Vec<Value> = skills()?
        .iter()
        .filter(|s| language.is_none_or(|l| l == s.language))
        .map(|s| json!({"name": s.name, "language": s.language.id(), "description": s.description}))
        .collect();
    Ok(json!({"schema": "brainiac-kit-skills/v1", "version": version()?, "skills": list}))
}

/// One skill: its document for `--json`, and the raw `SKILL.md` for a reader.
pub fn skill(name: &str) -> Result<(Value, &'static [u8])> {
    let all = skills()?;
    let skill = all.iter().find(|s| s.name == name).ok_or("unknown_skill")?;
    let path = format!(".claude/skills/{name}/SKILL.md");
    Ok((
        json!({
            "schema": "brainiac-kit-skill/v1",
            "name": skill.name,
            "language": skill.language.id(),
            "description": skill.description,
            "files": skill.files,
            "text": text(&path)?,
        }),
        bytes(&path).ok_or("kit_not_embedded")?,
    ))
}

/// The languages a project uses: what an installed kit recorded, else what its build files say.
/// The build files are the ones the kit's hooks look for (`hooks/lib/repo-lang.sh`).
pub fn detect(project: &Path) -> BTreeSet<Lang> {
    let mut found: BTreeSet<Lang> = lock(project)
        .map(|l| l.languages.into_iter().collect())
        .unwrap_or_default();
    if found.is_empty() {
        const CPP: [&str; 6] = [
            "CMakeLists.txt",
            "CMakePresets.json",
            "meson.build",
            "conanfile.txt",
            "conanfile.py",
            "vcpkg.json",
        ];
        if CPP.iter().any(|f| project.join(f).exists()) {
            found.insert(Lang::Cpp);
        }
        if project.join("Cargo.toml").exists() {
            found.insert(Lang::Rust);
        }
    }
    found
}

struct Lock {
    version: String,
    languages: Vec<Lang>,
    /// Empty: every skill of the languages.
    skills: BTreeSet<String>,
}

fn lock(project: &Path) -> Option<Lock> {
    let value: Value = serde_json::from_slice(&fs::read(project.join(LOCK)).ok()?).ok()?;
    if value["schema"] != "brainiac-kit-lock/v1" {
        return None;
    }
    let names = |key: &str| -> Vec<String> {
        value[key]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    };
    Some(Lock {
        version: value["version"].as_str()?.to_owned(),
        languages: names("languages")
            .iter()
            .filter_map(|l| Lang::parse(l))
            .collect(),
        skills: names("skills").into_iter().collect(),
    })
}

fn lock_text(version: &str, languages: &BTreeSet<Lang>, skills: &BTreeSet<String>) -> String {
    let quoted = |items: Vec<&str>| {
        items
            .iter()
            .map(|i| format!("\"{i}\""))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut out = format!(
        "{{\n  \"schema\": \"brainiac-kit-lock/v1\",\n  \"version\": \"{version}\",\n  \"languages\": [{}]",
        quoted(languages.iter().map(|l| l.id()).collect())
    );
    if !skills.is_empty() {
        out.push_str(&format!(
            ",\n  \"skills\": [{}]",
            quoted(skills.iter().map(String::as_str).collect())
        ));
    }
    out.push_str("\n}");
    out
}

/// The kit files a project gets: `(path in the project, bytes, executable)`.
fn selection(
    languages: &BTreeSet<Lang>,
    chosen: &BTreeSet<String>,
) -> Result<Vec<(String, &'static [u8], bool)>> {
    let mut out = Vec::new();
    for (path, owner) in manifest()?.1 {
        if owner != "core" && !Lang::parse(&owner).is_some_and(|l| languages.contains(&l)) {
            continue;
        }
        // Used only when the kit is loaded as a plugin.
        if path.starts_with(".claude/.claude-plugin/") || path == ".claude/hooks/hooks.json" {
            continue;
        }
        let target = if path.starts_with(".claude/") {
            path.as_str()
        } else if let Some(rest) = path.strip_prefix("repo/") {
            rest
        } else {
            continue;
        };
        if let Some(rest) = path.strip_prefix(".claude/skills/")
            && !chosen.is_empty()
            && !rest
                .split_once('/')
                .is_some_and(|(name, _)| chosen.contains(name))
        {
            continue;
        }
        let entry = FILES
            .iter()
            .find(|f| f.0 == path)
            .ok_or("kit_not_embedded")?;
        out.push((target.to_owned(), entry.1, entry.2));
    }
    Ok(out)
}

enum Existing {
    Absent,
    File(Vec<u8>),
    Other,
}

struct Install {
    project: PathBuf,
    copied: u64,
    same: u64,
    kept: Vec<String>,
    notes: Vec<String>,
    writes: Vec<(String, Vec<u8>, bool)>,
}

impl Install {
    /// What is at `relative` now. Refuses a path that leaves the project through a link or that
    /// passes through something that is not a directory.
    fn existing(&self, relative: &str) -> Result<Existing> {
        let mut path = self.project.clone();
        let mut parts = relative.split('/').peekable();
        while let Some(part) = parts.next() {
            path.push(part);
            let Ok(meta) = fs::symlink_metadata(&path) else {
                return Ok(Existing::Absent);
            };
            if parts.peek().is_some() {
                if !meta.is_dir() {
                    return Err("unsafe_project_path");
                }
            } else if meta.is_file() {
                return fs::read(&path)
                    .map(Existing::File)
                    .map_err(|_| "project_read_failed");
            } else {
                return Ok(Existing::Other);
            }
        }
        Ok(Existing::Other)
    }
    fn write(&mut self, relative: &str, content: Vec<u8>, executable: bool) {
        self.copied += 1;
        self.writes.push((relative.to_owned(), content, executable));
    }
    /// A kit file: copied when absent, counted when identical, kept when the project's differs.
    fn place(&mut self, relative: &str, content: &[u8], executable: bool) -> Result<()> {
        match self.existing(relative)? {
            Existing::Absent => self.write(relative, content.to_vec(), executable),
            Existing::File(now) if now == content => self.same += 1,
            _ => self.kept.push(relative.to_owned()),
        }
        Ok(())
    }
    fn apply(&self) -> Result<()> {
        for (relative, content, executable) in &self.writes {
            let path = self.project.join(relative);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|_| "project_write_failed")?;
            }
            fs::write(&path, content).map_err(|_| "project_write_failed")?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = if *executable { 0o755 } else { 0o644 };
                fs::set_permissions(&path, fs::Permissions::from_mode(mode))
                    .map_err(|_| "project_write_failed")?;
            }
            #[cfg(not(unix))]
            let _ = executable;
        }
        Ok(())
    }
}

fn template(name: &str) -> Result<&'static str> {
    Ok(text(&format!("templates/{name}"))?.trim_end_matches('\n'))
}

fn per_language(languages: &BTreeSet<Lang>, file: &str) -> Result<String> {
    Ok(languages
        .iter()
        .map(|l| template(&format!("{}/{file}", l.id())))
        .collect::<Result<Vec<_>>>()?
        .join("\n"))
}

fn language_name(languages: &BTreeSet<Lang>) -> String {
    languages
        .iter()
        .map(|l| l.label())
        .collect::<Vec<_>>()
        .join(" and ")
}

pub struct Init<'a> {
    pub project: &'a Path,
    /// Empty: read the languages from the project.
    pub languages: Vec<Lang>,
    /// Empty: every skill of the languages.
    pub skills: Vec<String>,
    pub dry_run: bool,
}

/// Puts the kit into a project and returns the `brainiac-kit-install/v1` report.
pub fn init(options: &Init) -> Result<Value> {
    if !options.project.is_dir() {
        return Err("project_not_a_directory");
    }
    let project = options
        .project
        .canonicalize()
        .map_err(|_| "project_not_a_directory")?;
    if project.join("kit/manifest.json").is_file() {
        return Err("project_is_brainiac_repository");
    }
    let version = version()?;
    let known = skills()?;
    let mut chosen = BTreeSet::new();
    let mut needed = BTreeSet::new();
    for name in &options.skills {
        let skill = known
            .iter()
            .find(|s| s.name == *name)
            .ok_or("unknown_skill")?;
        chosen.insert(skill.name.clone());
        needed.insert(skill.language);
    }
    let languages: BTreeSet<Lang> = if options.languages.is_empty() {
        let mut found = detect(&project);
        found.extend(&needed);
        found
    } else {
        let named: BTreeSet<Lang> = options.languages.iter().copied().collect();
        if !needed.is_subset(&named) {
            return Err("skill_language_mismatch");
        }
        named
    };
    if languages.is_empty() {
        return Err("language_not_detected");
    }
    let mut run = Install {
        project,
        copied: 0,
        same: 0,
        kept: Vec::new(),
        notes: Vec::new(),
        writes: Vec::new(),
    };

    for (target, content, executable) in selection(&languages, &chosen)? {
        run.place(&target, content, executable)?;
    }
    if run.kept.iter().any(|k| k == SETTINGS) {
        // Claude Code does not read this file; it is there to be merged by hand.
        let beside = ".claude/settings.brainiac.json";
        run.place(beside, bytes(SETTINGS).ok_or("kit_not_embedded")?, false)?;
        run.notes.push(format!(
            "Your {SETTINGS} was kept, so the kit's hooks are not wired yet. The kit's settings \
             are in {beside}: merge its \"permissions\" and \"hooks\" entries into yours."
        ));
    }

    // The lock: the hooks and `doctor` read it. An older one is replaced.
    let lock = lock_text(&version, &languages, &chosen);
    match run.existing(LOCK)? {
        Existing::File(now) if String::from_utf8_lossy(&now).trim_end_matches('\n') == lock => {
            run.same += 1;
        }
        Existing::Other => return Err("unsafe_project_path"),
        _ => run.write(LOCK, format!("{lock}\n").into_bytes(), false),
    }

    // AGENTS.md: created, or given the BRAINIAC section between its two markers.
    let name = run
        .project
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("project")
        .to_owned();
    let files = languages
        .iter()
        .map(|l| format!("`.claude/brainiac/{}.md`", l.id()))
        .collect::<Vec<_>>()
        .join(" and ");
    let imports: Vec<String> = languages
        .iter()
        .map(|l| format!("@.claude/brainiac/{}.md", l.id()))
        .collect();
    let section = template("AGENTS.section.md.template")?
        .replace("{{LANGUAGE}}", &language_name(&languages))
        .replace("{{LANGUAGE_FILES}}", &files)
        .replace("{{VERIFY}}", &per_language(&languages, "verify.md")?);
    match run.existing("AGENTS.md")? {
        Existing::Absent => {
            let agents = template("AGENTS.md.template")?
                .replace("{{NAME}}", &name)
                .replace("{{BRAINIAC}}", &section);
            run.write("AGENTS.md", format!("{agents}\n").into_bytes(), false);
        }
        Existing::File(now) => match String::from_utf8(now) {
            Ok(now) => {
                let old = now.trim_end_matches('\n');
                let (new, note) = if old
                    .split('\n')
                    .any(|l| l.starts_with("<!-- brainiac:begin"))
                {
                    let mut lines = Vec::new();
                    let mut skipping = false;
                    for line in old.split('\n') {
                        if line.starts_with("<!-- brainiac:begin") {
                            lines.push(section.as_str());
                            skipping = true;
                        } else if line.starts_with("<!-- brainiac:end -->") {
                            skipping = false;
                        } else if !skipping {
                            lines.push(line);
                        }
                    }
                    (
                        lines.join("\n").trim_end_matches('\n').to_owned(),
                        "replaced the BRAINIAC section of AGENTS.md",
                    )
                } else {
                    (
                        format!("{old}\n\n{section}"),
                        "added the BRAINIAC section at the end of AGENTS.md",
                    )
                };
                if new == old {
                    run.same += 1;
                } else {
                    run.write("AGENTS.md", format!("{new}\n").into_bytes(), false);
                    run.notes.push(format!(
                        "{}{note}",
                        if options.dry_run { "would have " } else { "" }
                    ));
                }
            }
            Err(_) => run.kept.push("AGENTS.md".into()),
        },
        Existing::Other => run.kept.push("AGENTS.md".into()),
    }

    // CLAUDE.md: created when there is none; an existing one is the user's.
    match run.existing("CLAUDE.md")? {
        Existing::Absent => {
            let commands =
                per_language(&languages, "commands.md")?.replace("{{PRESET}}", "<preset>");
            let claude = template("CLAUDE.md.template")?
                .replace("{{NAME}}", &name)
                .replace("{{LANGUAGE}}", &language_name(&languages))
                .replace(
                    "{{STACK}}",
                    "<the language standard or edition, the build system, the main libraries>",
                )
                .replace("{{LANGUAGE_IMPORTS}}", &imports.join("\n"))
                .replace("{{COMMANDS}}", &commands)
                .replace("{{RUN}}", "# <how to run the program>")
                .replace("{{LAYOUT}}", "<the top-level folders and what each holds>")
                .replace(
                    "{{NOTES_HINT}}",
                    &per_language(&languages, "notes-hint.md")?,
                )
                .replace(
                    "{{REVIEW_HINT}}",
                    &per_language(&languages, "review-hint.md")?,
                );
            run.write("CLAUDE.md", format!("{claude}\n").into_bytes(), false);
        }
        Existing::File(now) => {
            let now = String::from_utf8_lossy(&now).into_owned();
            let missing: Vec<&str> = ["@AGENTS.md", "@.claude/brainiac/BRAINIAC.md"]
                .into_iter()
                .chain(imports.iter().map(String::as_str))
                .filter(|wanted| !now.split('\n').any(|l| l == *wanted))
                .collect();
            if missing.is_empty() {
                run.same += 1;
            } else {
                run.notes.push(format!(
                    "CLAUDE.md is yours and was not changed. Add these lines to it so Claude \
                     Code loads the kit: {}",
                    missing.join("  ")
                ));
            }
        }
        Existing::Other => run.kept.push("CLAUDE.md".into()),
    }

    if !options.dry_run {
        run.apply()?;
    }
    Ok(json!({
        "schema": "brainiac-kit-install/v1",
        "version": version,
        "project": run.project.to_string_lossy(),
        "languages": languages.iter().map(|l| l.id()).collect::<Vec<_>>(),
        "skills": if chosen.is_empty() { Value::Null } else { json!(chosen) },
        "dryRun": options.dry_run,
        "copied": run.copied,
        "same": run.same,
        "kept": run.kept,
        "notes": run.notes,
    }))
}

fn on_path(tool: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|dir| {
            let file = dir.join(tool);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::metadata(&file)
                    .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            }
            #[cfg(not(unix))]
            {
                file.is_file()
            }
        })
    })
}

/// The hook scripts named by the strings of a settings document.
fn hooks_named(value: &Value, out: &mut BTreeSet<String>) {
    match value {
        Value::String(s) => {
            let mut rest = s.as_str();
            while let Some(at) = rest.find(".claude/hooks/") {
                let found: String = rest[at..]
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || "._/-".contains(*c))
                    .collect();
                rest = &rest[at + found.len()..];
                out.insert(found);
            }
        }
        Value::Array(items) => items.iter().for_each(|v| hooks_named(v, out)),
        Value::Object(map) => map.values().for_each(|v| hooks_named(v, out)),
        _ => (),
    }
}

/// Checks the kit in a project. Read-only. The flag says whether the kit is healthy.
pub fn doctor(project: &Path) -> Result<(Value, bool)> {
    if !project.is_dir() {
        return Err("project_not_a_directory");
    }
    let project = project
        .canonicalize()
        .map_err(|_| "project_not_a_directory")?;
    let kit_version = version()?;
    let Some(lock) = lock(&project) else {
        return Ok((
            json!({
                "schema": "brainiac-kit-doctor/v1",
                "project": project.to_string_lossy(),
                "status": "not_installed",
                "kitVersion": kit_version,
                "problems": ["no kit is installed here; run: brainiac init"],
            }),
            false,
        ));
    };
    let languages: BTreeSet<Lang> = lock.languages.iter().copied().collect();
    let run = Install {
        project: project.clone(),
        copied: 0,
        same: 0,
        kept: Vec::new(),
        notes: Vec::new(),
        writes: Vec::new(),
    };
    let (mut present, mut modified, mut missing) = (0u64, Vec::new(), Vec::new());
    let mut problems = Vec::new();
    for (target, content, _) in selection(&languages, &lock.skills)? {
        match run.existing(&target) {
            Ok(Existing::File(now)) if now == content => present += 1,
            Ok(Existing::Absent) => missing.push(target),
            _ => modified.push(target),
        }
    }
    if !missing.is_empty() {
        problems.push(format!(
            "{} kit file(s) are missing; run: brainiac init",
            missing.len()
        ));
    }
    let mut wired = BTreeSet::new();
    match fs::read(project.join(SETTINGS))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
    {
        Some(settings) => hooks_named(&settings, &mut wired),
        None => problems.push(format!("{SETTINGS} is missing or is not valid JSON")),
    }
    let unwired: Vec<&String> = wired
        .iter()
        .filter(|hook| !project.join(hook).is_file())
        .collect();
    if wired.is_empty() {
        problems.push(format!(
            "{SETTINGS} names no kit hook, so the guards do not run"
        ));
    }
    if !unwired.is_empty() {
        problems.push(format!(
            "{} hook(s) named by {SETTINGS} do not exist",
            unwired.len()
        ));
    }
    let mut tools = vec![
        ("jq", "hooks (they also work without it)"),
        ("git", "hooks and the engine"),
    ];
    if languages.contains(&Lang::Cpp) {
        tools.extend([
            ("cmake", "C++"),
            ("clang-format", "C++"),
            ("clang-tidy", "C++"),
        ]);
    }
    if languages.contains(&Lang::Rust) {
        tools.extend([
            ("cargo", "Rust"),
            ("rustfmt", "Rust"),
            ("cargo-clippy", "Rust"),
        ]);
    }
    let healthy = problems.is_empty();
    Ok((
        json!({
            "schema": "brainiac-kit-doctor/v1",
            "project": project.to_string_lossy(),
            "status": if healthy { "ok" } else { "problems" },
            "version": lock.version,
            "kitVersion": kit_version,
            "languages": languages.iter().map(|l| l.id()).collect::<Vec<_>>(),
            "skills": if lock.skills.is_empty() { Value::Null } else { json!(lock.skills) },
            "files": {"present": present, "modified": modified, "missing": missing},
            "hooks": {"wired": wired.len(), "missing": unwired},
            "tools": tools
                .iter()
                .map(|(name, used)| json!({"name": name, "for": used, "found": on_path(name)}))
                .collect::<Vec<_>>(),
            "problems": problems,
        }),
        healthy,
    ))
}

fn strings(value: &Value) -> Vec<&str> {
    value
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default()
}

fn painted_languages(value: &Value, paint: Paint) -> String {
    let names: Vec<String> = strings(value)
        .iter()
        .filter_map(|id| Lang::parse(id))
        .map(|l| l.paint(paint, l.label()))
        .collect();
    names.join(" and ")
}

/// The skills as text: one block per language, each in its colour.
pub fn render_skills(document: &Value, paint: Paint) -> String {
    let empty = Vec::new();
    let list = document["skills"].as_array().unwrap_or(&empty);
    let mut out = format!(
        "{} kit {}: {} skills\n",
        paint.bold("Brainiac"),
        document["version"].as_str().unwrap_or(""),
        list.len()
    );
    for language in [Lang::Cpp, Lang::Rust] {
        let mine: Vec<&Value> = list
            .iter()
            .filter(|s| s["language"] == language.id())
            .collect();
        if mine.is_empty() {
            continue;
        }
        out.push_str(&format!(
            "\n{}\n",
            language.paint(paint, &format!("{} ({})", language.label(), mine.len()))
        ));
        for skill in mine {
            let name = skill["name"].as_str().unwrap_or("");
            let about = skill["description"].as_str().unwrap_or("");
            let short: String = if about.chars().count() > 84 {
                about.chars().take(83).chain(['…']).collect()
            } else {
                about.to_owned()
            };
            out.push_str(&format!(
                "  {}{} {}\n",
                language.paint(paint, name),
                " ".repeat(38usize.saturating_sub(name.len())),
                paint.dim(&short)
            ));
        }
    }
    out.push_str(&format!(
        "\n{}\n",
        paint.dim(
            "Use one: after `brainiac init`, type /<name> in Claude Code. \
             Anywhere else: brainiac skill show <name>"
        )
    ));
    out.trim_end_matches('\n').to_owned()
}

/// The install report as text.
pub fn render_init(document: &Value, paint: Paint) -> String {
    let dry = document["dryRun"] == true;
    let mut out = format!(
        "{} kit {} for {} -> {}\n",
        paint.bold("Brainiac"),
        document["version"].as_str().unwrap_or(""),
        painted_languages(&document["languages"], paint),
        document["project"].as_str().unwrap_or("")
    );
    let kept = strings(&document["kept"]);
    let (copied, same) = (&document["copied"], &document["same"]);
    out.push_str(&if dry {
        format!(
            "   would copy {copied} files, {same} are already the same, {} of yours differ and would be kept\n",
            kept.len()
        )
    } else {
        format!(
            "   {copied} copied, {same} already the same, {} kept\n",
            kept.len()
        )
    });
    let skills = strings(&document["skills"]);
    if !skills.is_empty() {
        out.push_str(&format!("   skills: {}\n", skills.join(", ")));
    }
    for file in kept {
        out.push_str(&format!("   kept (yours differs from the kit's): {file}\n"));
    }
    for note in strings(&document["notes"]) {
        out.push_str(&format!("   {note}\n"));
    }
    if !dry {
        out.push_str(&paint.dim(
            "   Next: open the project in Claude Code and type /<skill>. List them: brainiac skills\n   \
             Check the install any time: brainiac doctor",
        ));
    }
    out.trim_end_matches('\n').to_owned()
}

/// The health report as text.
pub fn render_doctor(document: &Value, paint: Paint) -> String {
    let project = document["project"].as_str().unwrap_or("");
    if document["status"] == "not_installed" {
        return format!(
            "{} in {project}\n   {}",
            paint.bad("No Brainiac kit"),
            "Install it: brainiac init"
        );
    }
    let healthy = document["status"] == "ok";
    let mut out = format!(
        "{} kit {} for {} in {project}\n",
        paint.bold("Brainiac"),
        document["version"].as_str().unwrap_or(""),
        painted_languages(&document["languages"], paint)
    );
    if document["version"] != document["kitVersion"] {
        out.push_str(&format!(
            "   this brainiac carries kit {}; `brainiac init` adds new files and keeps yours\n",
            document["kitVersion"].as_str().unwrap_or("")
        ));
    }
    let files = &document["files"];
    out.push_str(&format!(
        "   files: {} as shipped, {} changed by you, {} missing\n",
        files["present"],
        strings(&files["modified"]).len(),
        strings(&files["missing"]).len()
    ));
    for file in strings(&files["missing"]) {
        out.push_str(&format!("      {} {file}\n", paint.bad("missing")));
    }
    for file in strings(&files["modified"]) {
        out.push_str(&format!("      changed {file}\n"));
    }
    out.push_str(&format!(
        "   hooks: {} wired in {SETTINGS}\n",
        document["hooks"]["wired"]
    ));
    for hook in strings(&document["hooks"]["missing"]) {
        out.push_str(&format!("      {} {hook}\n", paint.bad("missing")));
    }
    out.push_str("   tools on your PATH:\n");
    let empty = Vec::new();
    for tool in document["tools"].as_array().unwrap_or(&empty) {
        let found = tool["found"] == true;
        out.push_str(&format!(
            "      {} {}{} {}\n",
            if found {
                paint.good("found  ")
            } else {
                paint.dim("absent ")
            },
            tool["name"].as_str().unwrap_or(""),
            " ".repeat(13usize.saturating_sub(tool["name"].as_str().map_or(0, str::len))),
            paint.dim(&paint.languages(tool["for"].as_str().unwrap_or("")))
        ));
    }
    for problem in strings(&document["problems"]) {
        out.push_str(&format!("   {} {problem}\n", paint.bad("problem:")));
    }
    out.push_str(&if healthy {
        paint.good("   healthy")
    } else {
        paint.bad("   not healthy")
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_embedded_kit_holds_every_manifest_file_and_the_templates() {
        let (version, files) = manifest().unwrap();
        assert_eq!(version, env!("CARGO_PKG_VERSION"));
        for (path, _) in &files {
            assert!(bytes(path).is_some(), "{path}");
        }
        for name in ["AGENTS.md.template", "CLAUDE.md.template", "cpp/verify.md"] {
            assert!(template(name).is_ok(), "{name}");
        }
        // Paths are unique, so a lookup by path is unambiguous.
        let paths: BTreeSet<&str> = FILES.iter().map(|f| f.0).collect();
        assert_eq!(paths.len(), FILES.len());
    }

    #[test]
    fn a_description_is_read_from_plain_and_folded_front_matter() {
        assert_eq!(
            description("---\nname: a\ndescription: One line.\n---\nbody"),
            "One line."
        );
        assert_eq!(
            description("---\ndescription: >\n  Two\n  lines.\nname: a\n---\n"),
            "Two lines."
        );
        assert_eq!(description("no front matter"), "");
    }

    #[test]
    fn the_lock_lists_skills_only_when_some_were_chosen() {
        let both: BTreeSet<Lang> = [Lang::Rust, Lang::Cpp].into();
        assert_eq!(
            lock_text("1.0.0", &both, &BTreeSet::new()),
            "{\n  \"schema\": \"brainiac-kit-lock/v1\",\n  \"version\": \"1.0.0\",\n  \"languages\": [\"cpp\", \"rust\"]\n}"
        );
        assert!(
            lock_text("1.0.0", &both, &["b".to_owned(), "a".to_owned()].into())
                .contains("\"skills\": [\"a\", \"b\"]")
        );
    }

    #[test]
    fn hook_paths_are_found_in_any_string_of_the_settings() {
        let mut found = BTreeSet::new();
        hooks_named(
            &json!({"hooks": {"PreToolUse": [{"hooks": [{"command": "bash \"$CLAUDE_PROJECT_DIR/.claude/hooks/pre-bash-guard.sh\""}]}]}}),
            &mut found,
        );
        assert_eq!(
            found.into_iter().collect::<Vec<_>>(),
            [".claude/hooks/pre-bash-guard.sh"]
        );
    }
}
