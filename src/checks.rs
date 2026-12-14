//! Single native build/test checks. Scheduling and feature completion remain
//! supervisor responsibilities; failed or unsupported checks cannot pass.
use crate::{
    artifact_store::Result,
    authority::Effect,
    candidate,
    executor::{self, CommandSpec, Control, RunResult},
    journal::{Admission, Journal},
    policy::{self, ResolvedAction, Resource},
    protocol::records::*,
    toolchain::Toolchain,
    workspace::Lease,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Adapter {
    Cargo,
    CmakeCtest,
}
impl Adapter {
    pub fn name(self) -> &'static str {
        match self {
            Self::Cargo => "cargo",
            Self::CmakeCtest => "cmake-ctest",
        }
    }
    pub fn profile(self) -> &'static str {
        match self {
            Self::Cargo => "project-declared-cargo",
            Self::CmakeCtest => "project-declared-cmake",
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Configure,
    Build,
    Test,
}
#[derive(Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Options {
    pub api_version: String,
    pub adapter: Adapter,
    pub phase: Phase,
    #[schemars(with = "Vec<String>")]
    pub dependencies: Vec<ActionId>,
    #[schemars(with = "String")]
    pub action: ActionId,
    #[schemars(with = "String")]
    pub task: TaskId,
    pub build_directory: String,
    pub scratch_directory: String,
    pub timeout_ms: u64,
    pub output_limit: usize,
    pub preset: Option<String>,
    /// Extra existing project arguments; no default optimization/language flags.
    pub arguments: Vec<String>,
    /// Explicit installed tool for a complete argument-array command.
    pub explicit_tool: Option<String>,
}
#[derive(Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Check {
    pub api_version: String,
    pub adapter: Adapter,
    pub phase: Phase,
    #[schemars(with = "Vec<String>")]
    pub dependencies: Vec<ActionId>,
    #[schemars(with = "String")]
    pub candidate: Digest,
    #[schemars(with = "String")]
    pub configuration: Digest,
    #[schemars(with = "String")]
    pub run: RunId,
    #[schemars(with = "Option<String>")]
    pub build_input: Option<Digest>,
    pub command: CommandSpec,
    pub toolchain: Toolchain,
    /// Static declarations; actual output remains the executed check evidence.
    pub observations: Value,
}
fn document<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    if bytes.len() > 65536 || crate::protocol::check_depth(bytes).is_err() {
        return Err("check_document_limit");
    }
    serde_json::from_slice(bytes).map_err(|_| "invalid_check_document")
}
impl Options {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        document(bytes)
    }
}
impl Check {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        let c: Self = document(bytes)?;
        c.validate()?;
        Ok(c)
    }
    pub fn digest(&self) -> Digest {
        Digest::try_from(policy::hash(self)).expect("SHA-256")
    }
    pub fn resources(&self) -> Vec<Resource> {
        self.command
            .resources()
            .into_iter()
            .chain(self.toolchain.resources())
            .collect()
    }
    pub fn operation(&self) -> Operation {
        Operation::Check {
            adapter: self.adapter.name().into(),
            profile: self.adapter.profile().into(),
        }
    }
    pub fn action(&self, id: ActionId, task: TaskId) -> ResolvedAction {
        ResolvedAction {
            proposal: ActionProposal {
                id,
                task,
                run: self.run.clone(),
                snapshot: self.candidate.clone(),
                operation: self.operation(),
                effects: vec![Effect::ReadSource, Effect::ExecuteProcess],
            },
            configuration: self.configuration.clone(),
            tool: self.toolchain.digest(),
            artifact: self.digest(),
            environment: "local".into(),
            resources: self.resources(),
            timeout_ms: self.command.timeout_ms,
        }
    }
    pub fn validate(&self) -> Result<()> {
        if self.api_version != "brainiac-check/v1"
            || (self.adapter == Adapter::Cargo && self.phase == Phase::Configure)
        {
            return Err("unsupported_check");
        }
        self.toolchain.validate()?;
        self.command.validate_mode(true)?;
        if !self.toolchain.tools.values().any(|t| {
            t.path == self.command.executable && t.sha256 == self.command.executable_sha256
        }) {
            return Err("unbound_check_tool");
        }
        if serde_json::to_vec(self).map_err(|_| "invalid_check")?.len() > 65536 {
            return Err("check_document_limit");
        }
        Ok(())
    }
}
fn text<'a>(tree: &'a candidate::Tree, name: &str) -> Result<Option<&'a str>> {
    tree.bytes
        .get(name)
        .map(|bytes| {
            if bytes.len() > 65536 {
                return Err("project_manifest_limit");
            }
            std::str::from_utf8(bytes).map_err(|_| "invalid_project_manifest")
        })
        .transpose()
}
pub fn inspect(lease: &Lease, adapter: Adapter) -> Result<Value> {
    let tree = candidate::read(lease)?;
    inspect_tree(&tree, adapter)
}
fn inspect_tree(tree: &candidate::Tree, adapter: Adapter) -> Result<Value> {
    match adapter {
        Adapter::Cargo => {
            let root: toml::Table =
                toml::from_str(text(tree, "Cargo.toml")?.ok_or("cargo_manifest_missing")?)
                    .map_err(|_| "invalid_cargo_manifest")?;
            if !root.contains_key("package") && !root.contains_key("workspace") {
                return Err("invalid_cargo_manifest");
            }
            let pin = match (
                text(tree, "rust-toolchain.toml")?,
                text(tree, "rust-toolchain")?,
            ) {
                (Some(_), Some(_)) => return Err("ambiguous_rust_toolchain"),
                (Some(s), None) => {
                    let t: toml::Table = toml::from_str(s).map_err(|_| "invalid_toolchain_pin")?;
                    t.get("toolchain")
                        .and_then(|v| v.get("channel"))
                        .and_then(toml::Value::as_str)
                        .ok_or("invalid_toolchain_pin")?
                        .to_owned()
                }
                (None, Some(s)) if s.trim().lines().count() == 1 => s.trim().to_owned(),
                (None, None) => String::new(),
                _ => return Err("invalid_toolchain_pin"),
            };
            let mut packages = Vec::new();
            for path in tree
                .bytes
                .keys()
                .filter(|s| s.as_str() == "Cargo.toml" || s.ends_with("/Cargo.toml"))
            {
                let doc: toml::Table =
                    toml::from_str(text(tree, path)?.ok_or("invalid_cargo_manifest")?)
                        .map_err(|_| "invalid_cargo_manifest")?;
                if let Some(package) = doc.get("package") {
                    let get = |key: &str| -> Value {
                        let declared = package.get(key);
                        let v = if declared
                            .and_then(|v| v.get("workspace"))
                            .and_then(toml::Value::as_bool)
                            == Some(true)
                        {
                            root.get("workspace")
                                .and_then(|w| w.get("package"))
                                .and_then(|p| p.get(key))
                        } else {
                            declared
                        };
                        json!(v)
                    };
                    packages.push(json!({"manifest":path,"name":package.get("name"),"edition":get("edition"),
                        "rustVersion":get("rust-version"),"build":package.get("build"),"lib":doc.get("lib")}));
                }
            }
            let mut configs = BTreeMap::new();
            for name in [".cargo/config", ".cargo/config.toml"] {
                if let Some(s) = text(tree, name)? {
                    let v: toml::Table = toml::from_str(s).map_err(|_| "invalid_cargo_config")?;
                    configs.insert(name, v);
                }
            }
            Ok(
                json!({"adapter":"cargo","declaredChannel":pin,"workspace":root.get("workspace"),
                "packages":packages,"cargoConfiguration":configs,"lockfile":tree.files.get("Cargo.lock"),
                "interpretation":"declarations; Cargo resolves effective settings under the selected toolchain"}),
            )
        }
        Adapter::CmakeCtest => {
            let cmake = text(tree, "CMakeLists.txt")?.ok_or("cmake_manifest_missing")?;
            let mut declarations = BTreeMap::new();
            for line in cmake.lines().map(str::trim) {
                if let Some(body) = line.strip_prefix("set(").and_then(|s| s.strip_suffix(')')) {
                    let mut p = body.splitn(2, char::is_whitespace);
                    let key = p.next().unwrap_or("");
                    if matches!(
                        key,
                        "CMAKE_CXX_STANDARD" | "CMAKE_CXX_COMPILER" | "CMAKE_BUILD_TYPE"
                    ) {
                        declarations.insert(key, p.next().unwrap_or("").trim().trim_matches('"'));
                    }
                }
            }
            let mut presets = BTreeMap::new();
            for name in ["CMakePresets.json", "CMakeUserPresets.json"] {
                if let Some(s) = text(tree, name)? {
                    crate::protocol::check_depth(s.as_bytes())
                        .map_err(|_| "project_manifest_limit")?;
                    presets.insert(
                        name,
                        serde_json::from_str::<Value>(s).map_err(|_| "invalid_cmake_presets")?,
                    );
                }
            }
            Ok(
                json!({"adapter":"cmake-ctest","literalDeclarations":declarations,"presets":presets,
                "interpretation":"literal observations only; CMake resolves functions, includes, inheritance and expressions"}),
            )
        }
    }
}
pub fn plan(lease: &Lease, options: &Options, toolchain: Toolchain) -> Result<Check> {
    if options.api_version != "brainiac-check-options/v1" {
        return Err("unsupported_check_options");
    }
    toolchain.validate()?;
    if !policy::local_name(&options.build_directory)
        || options.build_directory.contains('/')
        || !policy::local_name(&options.scratch_directory)
        || options.scratch_directory.contains('/')
    {
        return Err("invalid_check_directory");
    }
    let tree = candidate::read(lease)?;
    let observations = inspect_tree(&tree, options.adapter)?;
    let source = lease.root.join("source");
    let build = lease.root.join("build").join(&options.build_directory);
    let scratch = lease.root.join("scratch").join(&options.scratch_directory);
    let path = |p: &Path| {
        p.to_str()
            .map(str::to_owned)
            .ok_or("unsupported_path_encoding")
    };
    let mut env = toolchain.environment.clone();
    let (default_tool, mut argv) = match options.adapter {
        Adapter::Cargo => {
            let pin = observations["declaredChannel"]
                .as_str()
                .ok_or("invalid_toolchain_pin")?;
            if !pin.is_empty() && toolchain.rust_channel.as_deref() != Some(pin) {
                return Err("toolchain_pin_mismatch");
            }
            if !tree.files.contains_key("Cargo.lock") {
                return Err("lockfile_required");
            }
            if options.preset.is_some() {
                return Err("unsupported_cargo_preset");
            }
            env.insert("CARGO_HOME".into(), path(&scratch)?);
            env.insert("CARGO_TARGET_DIR".into(), path(&build)?);
            env.insert("CARGO_NET_OFFLINE".into(), "true".into());
            env.insert("RUSTC".into(), path(&toolchain.tool("rustc")?.path)?);
            env.insert("RUSTDOC".into(), path(&toolchain.tool("rustdoc")?.path)?);
            let phase = match options.phase {
                Phase::Build => "build",
                Phase::Test => "test",
                _ => return Err("unsupported_check_phase"),
            };
            (
                "cargo",
                vec![
                    phase.into(),
                    "--frozen".into(),
                    "--message-format=json".into(),
                ],
            )
        }
        Adapter::CmakeCtest => match options.phase {
            Phase::Configure => {
                let mut a = vec![];
                if let Some(p) = &options.preset {
                    a.extend(["--preset".into(), p.clone()]);
                }
                a.extend(["-S".into(), path(&source)?, "-B".into(), path(&build)?]);
                ("cmake", a)
            }
            Phase::Build => {
                if options.preset.is_some() {
                    return Err("build_preset_requires_explicit_command");
                }
                ("cmake", vec!["--build".into(), path(&build)?])
            }
            Phase::Test => {
                let mut a = vec![];
                if let Some(p) = &options.preset {
                    a.extend(["--preset".into(), p.clone()]);
                }
                a.extend([
                    "--test-dir".into(),
                    path(&build)?,
                    "--output-on-failure".into(),
                    "--no-tests=error".into(),
                ]);
                ("ctest", a)
            }
        },
    };
    let name = if let Some(tool) = &options.explicit_tool {
        argv = options.arguments.clone();
        tool.as_str()
    } else {
        argv.extend(options.arguments.clone());
        default_tool
    };
    let tool = toolchain.tool(name)?;
    tool.verify()?;
    let roots: BTreeSet<_> = tree
        .files
        .keys()
        .map(|s| s.split('/').next().unwrap().to_owned())
        .collect();
    let check = Check {
        api_version: "brainiac-check/v1".into(),
        adapter: options.adapter,
        phase: options.phase,
        dependencies: options.dependencies.clone(),
        candidate: Digest::try_from(tree.digest()).expect("SHA-256"),
        configuration: Digest::try_from(lease.record.configuration.clone())
            .map_err(|_| "invalid_configuration")?,
        run: RunId::try_from(format!("run:{}", lease.record.run)).map_err(|_| "invalid_run")?,
        build_input: if options.adapter == Adapter::CmakeCtest && options.phase != Phase::Configure
        {
            Some(
                Digest::try_from(build_tree(lease, &options.build_directory)?.digest())
                    .expect("SHA-256"),
            )
        } else {
            None
        },
        command: CommandSpec {
            api_version: "brainiac-command/v1".into(),
            executable: tool.path.clone(),
            executable_sha256: tool.sha256.clone(),
            argv,
            env,
            source_reads: roots.into_iter().collect(),
            build_directory: options.build_directory.clone(),
            scratch_directory: options.scratch_directory.clone(),
            cwd: "source".into(),
            timeout_ms: options.timeout_ms,
            output_limit: options.output_limit,
            isolation: "macos-reviewed-toolchain/v1".into(),
        },
        toolchain,
        observations,
    };
    check.validate()?;
    Ok(check)
}
pub struct Execution<'a> {
    pub check: &'a Check,
    pub action: &'a ResolvedAction,
}
pub fn run(
    j: &mut Journal,
    lease: &Lease,
    id: AttemptId,
    execution: Execution<'_>,
    admission: &Admission<'_>,
    control: &Control<'_>,
) -> Result<RunResult> {
    let c = execution.check;
    c.validate()?;
    if c.adapter == Adapter::Cargo {
        for (area, name) in [
            ("build", &c.command.build_directory),
            ("scratch", &c.command.scratch_directory),
        ] {
            match rustix::fs::statat(
                &lease.area(area)?,
                name.as_str(),
                rustix::fs::AtFlags::SYMLINK_NOFOLLOW,
            ) {
                Err(rustix::io::Errno::NOENT) => (),
                _ => return Err("fresh_cargo_directories_required"),
            }
        }
    }
    if c.observations != inspect(lease, c.adapter)? {
        return Err("stale_check_declarations");
    }
    if c.adapter == Adapter::CmakeCtest && c.phase != Phase::Configure {
        let required = if c.phase == Phase::Build {
            Phase::Configure
        } else {
            Phase::Build
        };
        let mut matched = false;
        for dependency in &c.dependencies {
            let (a, result) = j.verified_action(&c.run, dependency)?;
            if a.proposal.snapshot != c.candidate
                || a.configuration != c.configuration
                || a.tool != c.toolchain.digest()
            {
                continue;
            }
            let bytes = j.artifacts().get(a.artifact.as_str(), 65536)?;
            let prior = Check::read(&bytes)?;
            if prior.adapter == c.adapter
                && prior.phase == required
                && prior.command.build_directory == c.command.build_directory
                && result["check"]["buildDigest"].as_str()
                    == c.build_input.as_ref().map(Digest::as_str)
            {
                matched = true;
            }
        }
        if !matched {
            return Err("matching_check_dependency_required");
        }
    }
    if c.candidate != execution.action.proposal.snapshot
        || c.configuration != execution.action.configuration
        || c.run != execution.action.proposal.run
    {
        return Err("check_binding_mismatch");
    }
    if c.adapter == Adapter::CmakeCtest
        && c.phase != Phase::Configure
        && c.build_input.as_ref().map(Digest::as_str)
            != Some(
                build_tree(lease, &c.command.build_directory)?
                    .digest()
                    .as_str(),
            )
    {
        return Err("stale_build_artifacts");
    }
    executor::execute_inner(
        j,
        lease,
        id,
        &c.command,
        execution.action,
        admission,
        control,
        Some(executor::CheckExecution {
            spec: c,
            dependencies: &c.dependencies,
        }),
    )
}
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Passed,
    CompileFailed,
    TestsFailed,
    ConfigureFailed,
    DependencyUnavailable,
    ToolchainIncompatible,
    NoTests,
    UnsupportedOutput,
    Cancelled,
    TimedOut,
    OutputIncomplete,
}
#[derive(Serialize)]
pub struct Summary {
    pub adapter: Adapter,
    pub phase: Phase,
    pub status: Status,
    pub tests_run: usize,
    pub diagnostics: Vec<String>,
    pub declarations: Value,
    #[serde(rename = "buildDigest")]
    pub build_digest: Option<String>,
    pub build_metadata: Value,
}
pub(crate) fn classify(c: &Check, r: &RunResult) -> Summary {
    let stdout = String::from_utf8_lossy(&r.stdout.bytes);
    let stderr = String::from_utf8_lossy(&r.stderr.bytes);
    let mut tests = 0;
    let mut compile_failed = false;
    let mut diagnostics = Vec::new();
    for line in stdout.lines().chain(stderr.lines()) {
        if let Ok(v) = serde_json::from_str::<Value>(line) {
            compile_failed |= v["reason"] == "compiler-message" && v["message"]["level"] == "error";
            if v["reason"] == "compiler-message"
                && let Some(m) = v["message"]["rendered"].as_str()
            {
                diagnostics.push(m.chars().take(4096).collect());
            }
        } else {
            if line.contains("error") || line.contains("failed") || line.contains("FAILED") {
                diagnostics.push(line.chars().take(4096).collect());
            }
            if c.adapter == Adapter::Cargo && line.starts_with("test result: ") {
                for part in line.split(';') {
                    let words: Vec<_> = part.split_whitespace().collect();
                    for pair in words.windows(2) {
                        if matches!(pair[1], "passed" | "failed") {
                            tests += pair[0].parse::<usize>().unwrap_or(0).min(1_000_000);
                        }
                    }
                }
            }
            if c.adapter == Adapter::CmakeCtest
                && (line.contains("tests failed out of") || line.contains("tests passed out of"))
                && let Some(n) = line
                    .split("out of")
                    .nth(1)
                    .and_then(|s| s.split_whitespace().next())
                    .and_then(|s| s.parse::<usize>().ok())
            {
                tests = n.min(1_000_000);
            }
        }
        if diagnostics.len() > 64 {
            diagnostics.truncate(64);
        }
    }
    let status = if r.cancelled {
        Status::Cancelled
    } else if r.timed_out {
        Status::TimedOut
    } else if r.stdout.withheld || r.stderr.withheld || r.stdout.truncated || r.stderr.truncated {
        Status::OutputIncomplete
    } else if c.adapter == Adapter::Cargo
        && (stderr.contains("no matching package named")
            || stderr.contains("attempting to make an HTTP request")
            || stderr.contains("failed to download")
            || stderr.contains("Unable to update")
            || stderr.contains("--frozen was passed"))
    {
        Status::DependencyUnavailable
    } else if c.adapter == Adapter::Cargo
        && (stderr.contains("rustc ") && stderr.contains("is not supported")
            || stderr.contains("requires rustc"))
    {
        Status::ToolchainIncompatible
    } else if c.adapter == Adapter::CmakeCtest && stderr.contains("No tests were found") {
        Status::NoTests
    } else if compile_failed {
        Status::CompileFailed
    } else if r.exit_code != Some(0) {
        match c.phase {
            Phase::Configure => Status::ConfigureFailed,
            Phase::Build => Status::CompileFailed,
            Phase::Test => Status::TestsFailed,
        }
    } else if c.phase == Phase::Test && tests == 0 {
        Status::NoTests
    } else {
        Status::Passed
    };
    Summary {
        adapter: c.adapter,
        phase: c.phase,
        status,
        tests_run: tests,
        diagnostics,
        declarations: c.observations.clone(),
        build_digest: None,
        build_metadata: Value::Null,
    }
}

fn build_tree(lease: &Lease, name: &str) -> Result<candidate::Tree> {
    let root = crate::bounded_fs::open_relative(&lease.area("build")?, Path::new(name), true)
        .map_err(|_| "build_artifacts_unavailable")?;
    candidate::read_directory(&root)
}
pub(crate) fn capture_build(lease: &Lease, c: &Check, summary: &mut Summary) -> Result<()> {
    if c.adapter != Adapter::CmakeCtest {
        return Ok(());
    }
    let tree = build_tree(lease, &c.command.build_directory)?;
    summary.build_digest = Some(tree.digest());
    let mut cache = BTreeMap::new();
    if let Some(bytes) = tree.bytes.get("CMakeCache.txt") {
        let contents = std::str::from_utf8(bytes).map_err(|_| "invalid_cmake_cache")?;
        for line in contents.lines() {
            if let Some((key, value)) = line.split_once('=') {
                let name = key.split(':').next().unwrap_or("");
                if matches!(
                    name,
                    "CMAKE_CXX_COMPILER"
                        | "CMAKE_BUILD_TYPE"
                        | "CMAKE_GENERATOR"
                        | "CMAKE_MAKE_PROGRAM"
                        | "CMAKE_OSX_SYSROOT"
                ) || name.starts_with("CMAKE_CXX_FLAGS")
                {
                    cache.insert(key, value);
                }
            }
        }
    }
    summary.build_metadata =
        json!({"cache":cache, "compileCommands":tree.files.get("compile_commands.json")});
    Ok(())
}
