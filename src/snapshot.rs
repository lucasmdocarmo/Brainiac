//! Bounded capture of an explicitly selected Git working tree and configuration.
//! The store is an operator-owned directory outside both input roots.
use crate::{
    blueprint::semantic::{self, Diagnostic, sha},
    bounded_fs, discovery,
};
use git2::{Repository, Status, StatusOptions};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{File, Permissions},
    io::{self, Read, Write},
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Component, Path, PathBuf},
};

const MAX_PATHS: usize = 4096;
const MAX_FILE: usize = 8 * 1024 * 1024;
const MAX_TOTAL: usize = 32 * 1024 * 1024;
type Result<T> = std::result::Result<T, Diagnostic>;
fn error(code: &'static str) -> Diagnostic {
    Diagnostic::at(code, "snapshot")
}
pub struct Inputs<'a> {
    pub project: &'a Path,
    pub bundle: &'a Path,
    pub blueprint: &'a Path,
    pub plan: &'a Path,
    pub policy: &'a Path,
    pub store: &'a Path,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Policy {
    api_version: String,
    include: Vec<String>,
    exclude: Vec<String>,
}
fn normal(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && path
            .components()
            .all(|c| matches!(c,Component::Normal(p) if !p.eq_ignore_ascii_case(".git")))
}
fn sensitive_path(path: &Path) -> bool {
    path.iter().any(|p| {
        let s = p.to_string_lossy().to_ascii_lowercase();
        matches!(
            s.as_str(),
            ".ssh"
                | ".aws"
                | ".azure"
                | ".gnupg"
                | ".kube"
                | ".docker"
                | ".netrc"
                | "_netrc"
                | ".npmrc"
                | ".pypirc"
                | ".git-credentials"
                | "id_rsa"
                | "id_ed25519"
                | "id_ecdsa"
                | "secrets"
                | "credentials"
        ) || [".env", "credentials.", "secret.", "secrets."]
            .iter()
            .any(|v| s.starts_with(v))
            || [
                ".pem", ".key", ".p12", ".pfx", ".jks", ".kdbx", ".tfstate", ".tfvars",
            ]
            .iter()
            .any(|v| s.ends_with(v))
    })
}
pub(crate) fn sensitive_bytes(data: &[u8]) -> bool {
    // Deliberately finite signatures; the operator's allowlist is the primary boundary.
    let private_key = data.split(|&c| c == b'\n').any(|line| {
        line.windows(b"-----BEGIN ".len())
            .enumerate()
            .any(|(i, prefix)| {
                if prefix != b"-----BEGIN " {
                    return false;
                }
                let header = &line[i..line.len().min(i + 64)];
                [b"PRIVATE KEY-----".as_slice(), b"PRIVATE KEY BLOCK-----"]
                    .iter()
                    .any(|end| header.windows(end.len()).any(|s| s == *end))
            })
    });
    private_key
        || data
            .split(|c| !c.is_ascii_alphanumeric() && !matches!(c, b'-' | b'_'))
            .any(|word| {
                // An AWS access key id is the prefix plus 16 upper-case letters or digits.
                // Requiring that shape keeps identifiers such as ASIA_PACIFIC_HOURS as source.
                let aws = [b"AKIA".as_slice(), b"ASIA"].iter().any(|prefix| {
                    word.starts_with(prefix)
                        && word.len() >= 20
                        && word[4..20]
                            .iter()
                            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
                });
                aws || [b"ghp_".as_slice(), b"github_pat_", b"sk-ant-", b"sk-proj-"]
                    .iter()
                    .any(|prefix| word.starts_with(prefix) && word.len() >= prefix.len() + 16)
            })
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Entry {
    path: PathBuf,
    size: usize,
    sha256: String,
    executable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    index_oid: Option<String>,
}
#[derive(Serialize)]
pub struct Exclusion {
    pub path: PathBuf,
    pub reason: &'static str,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    schema: &'static str,
    pub id: String,
    source_sha256: String,
    configuration_sha256: String,
    source_files: usize,
    configuration_files: usize,
    pub exclusions: Vec<Exclusion>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Manifest<'a> {
    schema: &'static str,
    project: &'a Path,
    revision: Option<String>,
    working_tree: discovery::TreeState,
    blueprint: &'a Path,
    plan: &'a Path,
    policy: &'a Path,
    check: semantic::Report,
    source: &'a [Entry],
    configuration: &'a [Entry],
    exclusions: &'a [Exclusion],
}
struct Image {
    header: Vec<u8>,
    payload: Vec<u8>,
    receipt: Receipt,
}
impl Image {
    fn write(&self, mut out: impl Write) -> io::Result<()> {
        out.write_all(b"brainiac-snapshot/v1\n")?;
        out.write_all(&(self.header.len() as u64).to_be_bytes())?;
        out.write_all(&self.header)?;
        out.write_all(&self.payload)
    }
}

#[derive(Default)]
struct Candidate {
    index_oid: Option<String>,
    ignored: bool,
}
fn candidates(repo: &Repository) -> Result<BTreeMap<PathBuf, Candidate>> {
    let mut paths: BTreeMap<PathBuf, Candidate> = BTreeMap::new();
    let index = repo.index().map_err(|_| error("unreadable_index"))?;
    if index.len() > MAX_PATHS {
        return Err(error("path_limit"));
    }
    for e in index.iter() {
        if e.flags & 0x3000 != 0 {
            return Err(error("unmerged_index"));
        }
        let path = Path::new(
            std::str::from_utf8(&e.path).map_err(|_| error("unsupported_path_encoding"))?,
        );
        if !normal(path) {
            return Err(error("unsafe_git_path"));
        }
        paths.entry(path.to_owned()).or_default().index_oid = Some(e.id.to_string());
    }
    let mut options = StatusOptions::new();
    options
        .include_untracked(true)
        .recurse_untracked_dirs(true)
        .include_ignored(true)
        .recurse_ignored_dirs(false)
        .include_unreadable(true)
        .exclude_submodules(true)
        .no_refresh(true)
        .update_index(false);
    let status = repo
        .statuses(Some(&mut options))
        .map_err(|_| error("unreadable_status"))?;
    if status.len() > MAX_PATHS {
        return Err(error("path_limit"));
    }
    for entry in status.iter() {
        let path = Path::new(
            entry
                .path()
                .ok_or_else(|| error("unsupported_path_encoding"))?,
        );
        if !normal(path) {
            return Err(error("unsafe_git_path"));
        }
        paths.entry(path.to_owned()).or_default().ignored =
            entry.status().contains(Status::IGNORED);
    }
    if paths.len() > MAX_PATHS {
        return Err(error("path_limit"));
    }
    Ok(paths)
}

struct Files {
    source: Vec<Entry>,
    config: Vec<Entry>,
    payload: Vec<u8>,
    exclusions: Vec<Exclusion>,
}
impl Files {
    fn exclude(&mut self, path: PathBuf, reason: &'static str) {
        self.exclusions.push(Exclusion { path, reason })
    }
    fn add(
        &mut self,
        path: PathBuf,
        data: &[u8],
        executable: bool,
        index_oid: Option<String>,
        config: bool,
    ) -> Result<()> {
        if self.payload.len() + data.len() > MAX_TOTAL {
            return Err(error("snapshot_byte_limit"));
        }
        let entry = Entry {
            path,
            size: data.len(),
            sha256: sha(data),
            executable,
            index_oid,
        };
        if config {
            self.config.push(entry)
        } else {
            self.source.push(entry)
        }
        self.payload.extend_from_slice(data);
        Ok(())
    }
}
fn source_files(repo: &Repository, root: &File, policy: &Policy, files: &mut Files) -> Result<()> {
    for (path, candidate) in candidates(repo)? {
        let reason = if sensitive_path(&path) {
            Some("sensitive_path")
        } else if candidate.ignored
            || repo
                .status_should_ignore(&path)
                .map_err(|_| error("unreadable_ignore_rules"))?
        {
            Some("git_ignored")
        } else if policy.exclude.iter().any(|p| path.starts_with(p)) {
            Some("policy_excluded")
        } else if !policy.include.iter().any(|p| path.starts_with(p)) {
            Some("outside_selection")
        } else {
            None
        };
        if let Some(reason) = reason {
            files.exclude(path, reason);
            continue;
        }
        let file = match bounded_fs::open_relative(root, &path, false) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                files.exclude(path, "absent_from_worktree");
                continue;
            }
            Err(_) => {
                return Err(Diagnostic::at(
                    "unsupported_source_entry",
                    path.display().to_string(),
                ));
            }
        };
        let meta = file.metadata().map_err(|_| error("unreadable_entry"))?;
        if meta.nlink() != 1 {
            return Err(error("hardlinked_source"));
        }
        let data = bounded_fs::bytes(&file, MAX_FILE.min(MAX_TOTAL - files.payload.len()))
            .map_err(|_| error("source_read_or_byte_limit"))?;
        if sensitive_bytes(&data) {
            files.exclude(path, "credential_signature");
            continue;
        }
        files.add(
            path,
            &data,
            meta.mode() & 0o111 != 0,
            candidate.index_oid,
            false,
        )?;
    }
    Ok(())
}
fn collect(input: &Inputs) -> Result<Image> {
    let (project, repo) = discovery::project_repository(input.project).map_err(|e| error(e.0))?;
    let root = bounded_fs::directory(&project).map_err(|_| error("unreadable_project"))?;
    let bundle = bounded_fs::directory(input.bundle).map_err(|_| error("unreadable_bundle"))?;
    // The manifest records resolved paths: later commands look the Blueprint and the plan up
    // by the names the configuration files are stored under, so `./x` must be recorded as `x`.
    let blueprint = semantic::resolve(Path::new(""), input.blueprint)?;
    let plan = semantic::resolve(Path::new(""), input.plan)?;
    let policy_path = semantic::resolve(Path::new(""), input.policy)?;
    let cfg = semantic::load(&bundle, &blueprint, Some(&plan))?;
    let policy_bytes = semantic::read_config(&bundle, &policy_path)?;
    let policy: Policy = semantic::decode(&policy_bytes, "snapshotPolicy")?;
    if policy.api_version != "brainiac-snapshot-policy/v1"
        || policy.include.is_empty()
        || policy
            .include
            .iter()
            .chain(&policy.exclude)
            .any(|p| !normal(Path::new(p)))
    {
        return Err(error("invalid_snapshot_policy"));
    }
    let state = discovery::tree_state(&repo);
    if cfg.clean_only && state != discovery::TreeState::Clean {
        return Err(error("clean_tree_required"));
    }
    let mut files = Files {
        source: Vec::new(),
        config: Vec::new(),
        payload: Vec::new(),
        exclusions: Vec::new(),
    };
    source_files(&repo, &root, &policy, &mut files)?;
    let mut config = cfg.files;
    if config.insert(policy_path.clone(), policy_bytes).is_some() {
        return Err(error("duplicate_configuration_path"));
    }
    for (path, data) in config {
        if sensitive_path(&path) || sensitive_bytes(&data) {
            return Err(error("sensitive_configuration"));
        }
        files.add(path, &data, false, None, true)?;
    }
    let header = serde_json::to_vec(&Manifest {
        schema: "brainiac-snapshot-manifest/v1",
        project: &project,
        revision: discovery::revision(&repo).map_err(|e| error(e.0))?,
        working_tree: state,
        blueprint: &blueprint,
        plan: &plan,
        policy: &policy_path,
        check: cfg.report,
        source: &files.source,
        configuration: &files.config,
        exclusions: &files.exclusions,
    })
    .expect("validated UTF-8 paths");
    if header.len() > 16 * 1024 * 1024 {
        return Err(error("snapshot_manifest_limit"));
    }
    let receipt = Receipt {
        schema: "brainiac-snapshot-receipt/v1",
        id: String::new(),
        source_sha256: sha(&serde_json::to_vec(&files.source).unwrap()),
        configuration_sha256: sha(&serde_json::to_vec(&files.config).unwrap()),
        source_files: files.source.len(),
        configuration_files: files.config.len(),
        exclusions: files.exclusions,
    };
    let mut image = Image {
        header,
        payload: files.payload,
        receipt,
    };
    let mut hash = Sha256::new();
    image.write(&mut hash).expect("in-memory hash");
    image.receipt.id = format!("{:x}", hash.finalize());
    Ok(image)
}
fn ancestors(path: &Path) -> Result<Vec<(u64, u64)>> {
    path.ancestors()
        .map(|p| {
            let m = p.metadata().map_err(|_| error("unreadable_root"))?;
            Ok((m.dev(), m.ino()))
        })
        .collect()
}
fn store(input: &Inputs) -> Result<PathBuf> {
    let store = input
        .store
        .canonicalize()
        .map_err(|_| error("invalid_store"))?;
    let (_, repo) = discovery::project_repository(input.project).map_err(|e| error(e.0))?;
    // Compare physical identities on case-insensitive volumes too.
    let bundle = input
        .bundle
        .canonicalize()
        .map_err(|_| error("unreadable_bundle"))?;
    let store_ancestors = ancestors(&store)?;
    let bundle_ancestors = ancestors(&bundle)?;
    for path in [input.project, repo.path(), repo.commondir()] {
        let path = path.canonicalize().map_err(|_| error("unreadable_root"))?;
        let target_ancestors = ancestors(&path)?;
        if store_ancestors.contains(&target_ancestors[0]) {
            return Err(error("store_inside_inputs"));
        }
        if bundle_ancestors.contains(&target_ancestors[0])
            || target_ancestors.contains(&bundle_ancestors[0])
        {
            return Err(error("bundle_overlaps_project"));
        }
    }
    if store_ancestors.contains(&bundle_ancestors[0]) {
        return Err(error("store_inside_inputs"));
    }
    if !store.is_dir() {
        return Err(error("invalid_store"));
    }
    Ok(store)
}
fn verify_archive(store: &Path, id: &str) -> Result<()> {
    if id.len() != 64
        || !id
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    {
        return Err(error("invalid_snapshot_id"));
    }
    let dir = File::open(store).map_err(|_| error("invalid_store"))?;
    let file = bounded_fs::open_relative(&dir, Path::new(id), false)
        .map_err(|_| error("unreadable_archive"))?;
    let mut hash = Sha256::new();
    let meta = file.metadata().map_err(|_| error("unreadable_archive"))?;
    let limit = (MAX_TOTAL + 32 * 1024 * 1024) as u64;
    if meta.len() > limit {
        return Err(error("invalid_archive"));
    }
    io::copy(&mut file.take(limit + 1), &mut hash).map_err(|_| error("unreadable_archive"))?;
    if format!("{:x}", hash.finalize()) != id {
        return Err(error("archive_digest_mismatch"));
    }
    Ok(())
}
pub fn capture(input: &Inputs) -> Result<Receipt> {
    let store = store(input)?;
    let image = collect(input)?;
    if collect(input)?.receipt.id != image.receipt.id {
        return Err(error("inputs_changed_during_capture"));
    }
    let mut tmp =
        tempfile::NamedTempFile::new_in(&store).map_err(|_| error("store_write_failed"))?;
    image
        .write(&mut tmp)
        .map_err(|_| error("store_write_failed"))?;
    tmp.as_file()
        .set_permissions(Permissions::from_mode(0o400))
        .and_then(|()| tmp.as_file().sync_all())
        .map_err(|_| error("store_sync_failed"))?;
    match tmp.persist_noclobber(store.join(&image.receipt.id)) {
        Ok(_) => (),
        Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => {
            verify_archive(&store, &image.receipt.id)?
        }
        Err(_) => return Err(error("store_publish_failed")),
    }
    File::open(store)
        .and_then(|f| f.sync_all())
        .map_err(|_| error("store_sync_failed"))?;
    Ok(image.receipt)
}
pub fn verify(input: &Inputs, id: &str) -> Result<Receipt> {
    verify_archive(&store(input)?, id)?;
    let image = collect(input)?;
    if image.receipt.id != id {
        return Err(error("snapshot_stale"));
    }
    Ok(image.receipt)
}

/// Verified bytes for constructing a workspace. Configuration stays in the
/// supervisor's archive rather than being copied into process-writable roots.
pub struct FrozenSnapshot {
    pub project: PathBuf,
    pub configuration: crate::protocol::records::Digest,
    pub files: Vec<FrozenFile>,
    pub configuration_files: std::collections::BTreeMap<PathBuf, Vec<u8>>,
    pub blueprint: PathBuf,
    pub plan: PathBuf,
}
pub struct FrozenFile {
    pub path: PathBuf,
    pub bytes: Vec<u8>,
    pub executable: bool,
}
pub fn load_archive(
    store: &crate::artifact_store::Store,
    id: &str,
) -> std::result::Result<FrozenSnapshot, &'static str> {
    let bytes = store.get(id, MAX_TOTAL + 32 * 1024 * 1024)?;
    let prefix = b"brainiac-snapshot/v1\n";
    if !bytes.starts_with(prefix) {
        return Err("invalid_snapshot");
    }
    let length_end = prefix.len() + 8;
    let size = u64::from_be_bytes(
        bytes
            .get(prefix.len()..length_end)
            .ok_or("invalid_snapshot")?
            .try_into()
            .map_err(|_| "invalid_snapshot")?,
    );
    let size = usize::try_from(size).map_err(|_| "invalid_snapshot")?;
    if size > 16 * 1024 * 1024 {
        return Err("snapshot_manifest_limit");
    }
    let header = bytes
        .get(length_end..length_end + size)
        .ok_or("invalid_snapshot")?;
    crate::protocol::check_depth(header).map_err(|_| "invalid_snapshot")?;
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields, rename_all = "camelCase")]
    struct Header {
        schema: String,
        project: PathBuf,
        revision: Option<String>,
        working_tree: serde_json::Value,
        blueprint: PathBuf,
        plan: PathBuf,
        policy: PathBuf,
        check: serde_json::Value,
        source: Vec<Entry>,
        configuration: Vec<Entry>,
        exclusions: Vec<serde_json::Value>,
    }
    let h: Header = serde_json::from_slice(header).map_err(|_| "invalid_snapshot")?;
    if h.schema != "brainiac-snapshot-manifest/v1"
        || !h.project.is_absolute()
        || h.source.len() > MAX_PATHS
        || h.configuration.len() > MAX_PATHS
    {
        return Err("invalid_snapshot");
    }
    // The outer archive digest binds all remaining header fields.
    let _metadata = (
        &h.revision,
        &h.working_tree,
        &h.blueprint,
        &h.plan,
        &h.policy,
        &h.check,
        &h.exclusions,
    );
    let configuration = crate::protocol::records::Digest::try_from(sha(&serde_json::to_vec(
        &h.configuration,
    )
    .map_err(|_| "invalid_snapshot")?))
    .expect("SHA-256");
    let mut position = length_end + size;
    if bytes.len() - position > MAX_TOTAL {
        return Err("snapshot_byte_limit");
    }
    let mut files = Vec::new();
    let mut configuration_files = std::collections::BTreeMap::new();
    for (entries, source) in [(&h.source, true), (&h.configuration, false)] {
        let mut names = std::collections::BTreeSet::new();
        for e in entries {
            if e.path.components().count() > 32
                || !e.path.to_str().is_some_and(crate::policy::local_name)
                || !names.insert(e.path.to_string_lossy().to_lowercase())
                || e.size > MAX_FILE
            {
                return Err("unsafe_snapshot_entry");
            }
            let end = position.checked_add(e.size).ok_or("invalid_snapshot")?;
            let data = bytes.get(position..end).ok_or("invalid_snapshot")?;
            if sha(data) != e.sha256 {
                return Err("snapshot_entry_digest_mismatch");
            }
            if source {
                files.push(FrozenFile {
                    path: e.path.clone(),
                    bytes: data.to_vec(),
                    executable: e.executable,
                })
            } else {
                configuration_files.insert(e.path.clone(), data.to_vec());
            }
            position = end;
        }
    }
    if position != bytes.len() {
        return Err("invalid_snapshot");
    }
    Ok(FrozenSnapshot {
        project: h.project,
        configuration,
        files,
        configuration_files,
        blueprint: h.blueprint,
        plan: h.plan,
    })
}
