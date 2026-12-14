//! Read-only inventory of an explicitly selected working tree.
use git2::{ErrorCode, Repository, RepositoryOpenFlags, StatusOptions};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TreeState {
    Clean,
    Dirty,
    Unknown,
}

#[derive(Debug, Serialize)]
pub struct Inventory {
    pub schema: &'static str,
    pub root: PathBuf,
    pub revision: Option<String>,
    pub working_tree: TreeState,
    pub dirty_tree_policy: &'static str,
    pub observations: Vec<Observation>,
}

#[derive(Debug, Copy, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Availability {
    Present,
    Absent,
    Unsupported,
    Unreadable,
}

#[derive(Debug, Serialize)]
pub struct Observation {
    pub category: &'static str,
    pub path: String,
    pub state: Availability,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub facts: BTreeMap<&'static str, serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<&'static str>,
}
#[derive(Debug)]
pub struct Problem(pub &'static str);

pub(crate) fn project_repository(path: &Path) -> Result<(PathBuf, Repository), Problem> {
    if path.as_os_str().is_empty() {
        return Err(Problem("explicit_root_required"));
    }
    let root = path
        .canonicalize()
        .map_err(|_| Problem("root_unreadable"))?;
    if root.to_str().is_none() {
        return Err(Problem("unsupported_path_encoding"));
    }
    if root.parent().is_none()
        || std::env::home_dir()
            .and_then(|p| p.canonicalize().ok())
            .as_ref()
            == Some(&root)
    {
        return Err(Problem("unsafe_project_root"));
    }
    let repo = Repository::open_ext(
        &root,
        RepositoryOpenFlags::NO_SEARCH,
        std::iter::empty::<&Path>(),
    )
    .map_err(|_| Problem("expected_git_worktree_root"))?;
    if repo.workdir().and_then(|p| p.canonicalize().ok()).as_ref() != Some(&root) {
        return Err(Problem("expected_git_worktree_root"));
    }
    Ok((root, repo))
}

pub(crate) fn revision(repo: &Repository) -> Result<Option<String>, Problem> {
    Ok(match repo.head() {
        Ok(head) => Some(
            head.peel_to_commit()
                .map_err(|_| Problem("invalid_head"))?
                .id()
                .to_string(),
        ),
        Err(e) if e.code() == ErrorCode::UnbornBranch => None,
        Err(_) => return Err(Problem("invalid_head")),
    })
}

pub fn inspect(path: &Path, require_clean: bool) -> Result<Inventory, Problem> {
    let (root, repo) = project_repository(path)?;
    let revision = revision(&repo)?;
    let state = tree_state(&repo);
    if require_clean && state != TreeState::Clean {
        return Err(Problem("clean_tree_required"));
    }
    #[cfg(unix)]
    let observations = unix::inventory(&root)?;
    #[cfg(not(unix))]
    let observations = {
        return Err(Problem("unsupported_host"));
    };
    Ok(Inventory {
        schema: "brainiac-inventory/v1",
        root,
        revision,
        working_tree: state,
        dirty_tree_policy: if require_clean {
            "clean-only"
        } else {
            "observe-only"
        },
        observations,
    })
}

/// Inspect only the captured candidate through a pinned lease descriptor. Missing
/// markers mean missing from this capture, not proven absent from the original.
#[cfg(unix)]
pub fn inspect_candidate(lease: &crate::workspace::Lease) -> Result<Vec<Observation>, Problem> {
    unix::inventory_root(&lease.area("source").map_err(Problem)?)
}

// Status includes staged, unstaged and nonignored untracked changes. Partial index
// coverage cannot certify a worktree clean. Never ask libgit2 to write its index.
pub(crate) fn tree_state(repo: &Repository) -> TreeState {
    let mut options = StatusOptions::new();
    options
        .include_untracked(true)
        .include_ignored(false)
        .exclude_submodules(true)
        .include_unreadable(true)
        .no_refresh(true)
        .update_index(false);
    let Ok(status) = repo.statuses(Some(&mut options)) else {
        return TreeState::Unknown;
    };
    if status.iter().any(|entry| {
        !entry
            .status()
            .difference(git2::Status::WT_UNREADABLE)
            .is_empty()
    }) {
        return TreeState::Dirty;
    }
    if !status.is_empty() {
        return TreeState::Unknown;
    }
    let Ok(index) = repo.index() else {
        return TreeState::Unknown;
    };
    // Git index flags CE_VALID and extended CE_SKIP_WORKTREE.
    if index
        .iter()
        .any(|e| e.mode == 0o160000 || e.flags & 0x8000 != 0 || e.flags_extended & 0x4000 != 0)
    {
        TreeState::Unknown
    } else {
        TreeState::Clean
    }
}

#[cfg(unix)]
mod unix {
    use super::*;
    use rustix::fs::Dir;
    use std::{
        fs::File,
        io::{self, Read},
    };

    const READ_LIMIT: usize = 65536;
    const ENTRY_LIMIT: usize = 1024;
    #[derive(Clone, Copy)]
    enum Probe {
        File,
        Directory,
        Cargo,
        Toolchain,
        LegacyToolchain,
        Cmake,
        Presets,
        OtherBuild,
        Workflows,
        Terraform,
    }
    const MARKERS: &[(&str, &str, Probe)] = &[
        ("build", "Cargo.toml", Probe::Cargo),
        ("build", "Cargo.lock", Probe::File),
        ("toolchain", "rust-toolchain.toml", Probe::Toolchain),
        ("toolchain", "rust-toolchain", Probe::LegacyToolchain),
        ("build", "CMakeLists.txt", Probe::Cmake),
        ("build", "CMakePresets.json", Probe::Presets),
        ("toolchain", "CMakeUserPresets.json", Probe::Presets),
        ("toolchain", "cmake/toolchains", Probe::Directory),
        ("tests", "tests", Probe::Directory),
        ("tests", "CTestConfig.cmake", Probe::File),
        ("build", "Makefile", Probe::OtherBuild),
        ("build", "meson.build", Probe::OtherBuild),
        ("build", "BUILD.bazel", Probe::OtherBuild),
        ("ci", ".github/workflows", Probe::Workflows),
        ("ci", ".gitlab-ci.yml", Probe::File),
        ("ci", "azure-pipelines.yml", Probe::File),
        ("infrastructure", "Dockerfile", Probe::File),
        ("infrastructure", "compose.yaml", Probe::File),
        ("infrastructure", "docker-compose.yml", Probe::File),
        ("infrastructure", "infra", Probe::Directory),
        ("infrastructure", "k8s", Probe::Directory),
        ("infrastructure", "terraform", Probe::Directory),
        ("infrastructure", "*.tf", Probe::Terraform),
    ];

    fn issue(e: io::Error) -> (Availability, &'static str) {
        use Availability::*;
        match e.raw_os_error() {
            Some(c)
                if c == rustix::io::Errno::LOOP.raw_os_error()
                    || c == rustix::io::Errno::NOTDIR.raw_os_error() =>
            {
                (Unsupported, "unsupported path component")
            }
            _ if e.kind() == io::ErrorKind::NotFound => (Absent, "marker missing"),
            _ => (Unreadable, "could not read marker"),
        }
    }
    type ProbeError = (Availability, &'static str);

    // All relative paths originate from MARKERS or a single readdir entry. Open
    // each component relative to the pinned parent and refuse symlinks and FIFOs.
    fn opened(parent: &File, relative: &str, dir: bool) -> Result<File, ProbeError> {
        crate::bounded_fs::open_relative(parent, Path::new(relative), dir).map_err(issue)
    }

    fn contents(file: File) -> Result<String, ProbeError> {
        let mut bytes = Vec::new();
        file.take((READ_LIMIT + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(issue)?;
        if bytes.len() > READ_LIMIT {
            return Err((Availability::Unsupported, "manifest exceeds read limit"));
        }
        String::from_utf8(bytes).map_err(|_| (Availability::Unsupported, "expected UTF-8"))
    }
    fn enumerate(dir: &File, suffixes: &[&str]) -> Result<Vec<String>, ProbeError> {
        let mut matches = Vec::new();
        for (i, entry) in Dir::read_from(dir)
            .map_err(|e| issue(e.into()))?
            .enumerate()
        {
            if i >= ENTRY_LIMIT {
                return Err((Availability::Unsupported, "directory exceeds scan limit"));
            }
            let entry = entry.map_err(|e| issue(e.into()))?;
            let entry_name = entry.file_name();
            if suffixes
                .iter()
                .any(|s| entry_name.to_bytes().ends_with(s.as_bytes()))
            {
                let name = entry_name
                    .to_str()
                    .map_err(|_| (Availability::Unsupported, "unsupported filename encoding"))?;
                opened(dir, name, false)?;
                matches.push(name.to_owned());
            }
        }
        matches.sort();
        Ok(matches)
    }
    // Read only direct, literal declarations. Inheritance, includes, environment
    // and cache variables can change effective settings during CMake configure.
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct PresetFile {
        version: u32,
        #[serde(default)]
        configure_presets: Vec<ConfigurePreset>,
        #[serde(default)]
        test_presets: Vec<NamedPreset>,
    }
    #[derive(serde::Deserialize)]
    struct NamedPreset {
        name: String,
    }
    #[derive(serde::Deserialize, serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    struct ConfigurePreset {
        name: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        generator: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        toolchain_file: Option<String>,
    }

    fn observe(
        root: &File,
        path: &str,
        probe: Probe,
        facts: &mut BTreeMap<&'static str, serde_json::Value>,
    ) -> Result<(), ProbeError> {
        use Probe::*;
        if matches!(probe, Workflows | Terraform) {
            let (folder, suffixes) = if matches!(probe, Terraform) {
                (root.try_clone().map_err(issue)?, &[".tf"][..])
            } else {
                (opened(root, path, true)?, &[".yml", ".yaml"][..])
            };
            let names = enumerate(&folder, suffixes)?;
            if names.is_empty() {
                return Err((Availability::Absent, "no matching configuration"));
            }
            facts.insert("files", names.into());
            return Ok(());
        }
        let file = opened(root, path, matches!(probe, Directory))?;
        match probe {
            Cargo | Toolchain => {
                let doc: toml::Table = toml::from_str(&contents(file)?)
                    .map_err(|_| (Availability::Unsupported, "unparseable TOML"))?;
                if matches!(probe, Cargo) {
                    if !doc.get("package").is_some_and(|p| p.is_table())
                        && !doc.get("workspace").is_some_and(|w| w.is_table())
                    {
                        return Err((Availability::Unsupported, "unrecognized Cargo manifest"));
                    }
                    facts.insert("candidate_build", "cargo build".into());
                    facts.insert("candidate_tests", "cargo test".into());
                    for key in ["edition", "rust-version"] {
                        if let Some(v) = doc.get("package").and_then(|p| p.get(key)) {
                            if let Some(s) = v.as_str() {
                                facts.insert(key, s.into());
                            } else if v.get("workspace").and_then(|w| w.as_bool()) == Some(true) {
                                facts.insert(key, "inherited from workspace".into());
                            }
                        }
                    }
                } else {
                    let channel = doc
                        .get("toolchain")
                        .and_then(|v| v.get("channel"))
                        .and_then(|v| v.as_str());
                    match channel {
                        Some(v) => {
                            facts.insert("channel", v.into());
                        }
                        None => {
                            return Err((
                                Availability::Unsupported,
                                "no declared toolchain channel",
                            ));
                        }
                    }
                }
            }
            Presets => {
                let presets: PresetFile = serde_json::from_str(&contents(file)?)
                    .map_err(|_| (Availability::Unsupported, "unparseable CMake presets"))?;
                facts.insert("declared_version", presets.version.into());
                facts.insert(
                    "configure_presets",
                    serde_json::json!(presets.configure_presets),
                );
                facts.insert(
                    "test_presets",
                    presets
                        .test_presets
                        .into_iter()
                        .map(|p| p.name)
                        .collect::<Vec<_>>()
                        .into(),
                );
            }
            LegacyToolchain => {
                let s = contents(file)?;
                if s.trim().lines().count() != 1 {
                    return Err((Availability::Unsupported, "expected one toolchain name"));
                }
                facts.insert("channel", s.trim().into());
            }
            Cmake => {
                facts.insert(
                    "candidate_build",
                    "cmake --build <configured-build-dir>".into(),
                );
                facts.insert(
                    "candidate_tests",
                    "ctest --test-dir <configured-build-dir>".into(),
                );
            }
            OtherBuild => {
                return Err((
                    Availability::Unsupported,
                    "recognized build file without a discovery adapter",
                ));
            }
            _ => (),
        }
        Ok(())
    }
    pub(super) fn inventory(path: &Path) -> Result<Vec<Observation>, Problem> {
        let root = File::open(path).map_err(|_| Problem("root_unreadable"))?;
        inventory_root(&root)
    }
    pub(super) fn inventory_root(root: &File) -> Result<Vec<Observation>, Problem> {
        Ok(MARKERS
            .iter()
            .map(|&(category, path, probe)| {
                let mut facts = BTreeMap::new();
                let (state, detail) = match observe(root, path, probe, &mut facts) {
                    Ok(()) => (Availability::Present, None),
                    Err((state, detail)) => (state, Some(detail)),
                };
                Observation {
                    category,
                    path: path.into(),
                    state,
                    facts,
                    detail,
                }
            })
            .collect())
    }
}
