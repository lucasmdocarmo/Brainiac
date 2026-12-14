//! Per-run source/build/scratch directories and descriptor-held ownership locks.
//! A trusted manager directory remains outside target and evidence trees.
use crate::{
    artifact_store::{Result, Store},
    bounded_fs, snapshot,
};
use rustix::fs::{AtFlags, Dir, Mode, OFlags, mkdirat, openat, unlinkat};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::Write,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    schema: String,
    pub run: String,
    pub snapshot: String,
    pub project: PathBuf,
    pub configuration: String,
    pub state: String,
    device: u64,
    inode: u64,
}
pub struct Manager {
    root: PathBuf,
    directory: File,
}
pub struct Lease {
    pub record: Record,
    pub root: PathBuf,
    _lock: crate::ownership::Lock,
    directory: File,
}
fn valid_run(run: &str) -> bool {
    !run.is_empty()
        && run.len() <= 64
        && run
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}
fn writable(parent: &File, name: &Path, create: bool) -> Result<File> {
    let mut flags = OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK;
    if create {
        flags |= OFlags::CREATE | OFlags::EXCL;
    }
    let file = File::from(
        openat(parent, name, flags, Mode::RUSR | Mode::WUSR)
            .map_err(|_| "workspace_file_unavailable")?,
    );
    let meta = file.metadata().map_err(|_| "workspace_file_unavailable")?;
    if !meta.is_file() || meta.nlink() != 1 {
        return Err("unsafe_workspace_file");
    }
    Ok(file)
}
fn locked(file: File) -> Result<crate::ownership::Lock> {
    crate::ownership::Lock::exclusive(file).map_err(|_| "workspace_busy")
}
fn disjoint(a: &Path, b: &Path) -> Result<()> {
    let a = a.canonicalize().map_err(|_| "unreadable_boundary")?;
    let b = b.canonicalize().map_err(|_| "unreadable_boundary")?;
    for (child, parent) in [(&a, &b), (&b, &a)] {
        let m = parent.metadata().map_err(|_| "unreadable_boundary")?;
        for ancestor in child.ancestors() {
            let n = ancestor.metadata().map_err(|_| "unreadable_boundary")?;
            if (m.dev(), m.ino()) == (n.dev(), n.ino()) {
                return Err("overlapping_workspace_boundary");
            }
        }
    }
    Ok(())
}
impl Manager {
    /// The host owns this directory and its parents. A global manager lock
    /// serializes create/cleanup; each active lease has its own lifetime lock.
    pub fn open(root: &Path) -> Result<Self> {
        let root = root.canonicalize().map_err(|_| "invalid_workspace_root")?;
        let directory = bounded_fs::directory(&root).map_err(|_| "invalid_workspace_root")?;
        Ok(Self { root, directory })
    }
    fn manager_lock(&self, create: bool) -> Result<crate::ownership::Lock> {
        if !create {
            return locked(writable(
                &self.directory,
                Path::new(".manager-lock"),
                false,
            )?);
        }
        let lock = match writable(&self.directory, Path::new(".manager-lock"), true) {
            Ok(f) => f,
            Err(_) => writable(&self.directory, Path::new(".manager-lock"), false)?,
        };
        locked(lock)
    }

    fn record(&self, run: &str) -> Result<(File, Record)> {
        if !valid_run(run) {
            return Err("invalid_run");
        }
        let dir = bounded_fs::open_relative(&self.directory, Path::new(run), true)
            .map_err(|_| "unowned_workspace")?;
        let file = bounded_fs::open_relative(&dir, Path::new("owner.json"), false)
            .map_err(|_| "unowned_workspace")?;
        let bytes = bounded_fs::bytes(&file, 65536).map_err(|_| "unowned_workspace")?;
        let record: Record = serde_json::from_slice(&bytes).map_err(|_| "unowned_workspace")?;
        let meta = dir.metadata().map_err(|_| "unowned_workspace")?;
        if record.schema != "brainiac-workspace/v1"
            || record.run != run
            || record.device != meta.dev()
            || record.inode != meta.ino()
            || !matches!(record.state.as_str(), "creating" | "ready" | "cleaned")
        {
            return Err("unowned_workspace");
        }
        disjoint(&self.root, &record.project)?;
        Ok((dir, record))
    }
    fn save(&self, dir: &File, record: &Record) -> Result<()> {
        let name = Path::new("owner.pending");
        // A previous interrupted replacement has no authority. Remove only that
        // fixed name below the already verified owned directory.
        match unlinkat(dir, name, AtFlags::empty()) {
            Ok(()) => (),
            Err(e) if e == rustix::io::Errno::NOENT => (),
            Err(_) => return Err("workspace_record_failed"),
        }
        let mut f = writable(dir, name, true)?;
        f.write_all(&serde_json::to_vec(record).map_err(|_| "workspace_record_failed")?)
            .and_then(|()| f.sync_all())
            .map_err(|_| "workspace_record_failed")?;
        rustix::fs::renameat(dir, name, dir, "owner.json")
            .map_err(|_| "workspace_record_failed")?;
        dir.sync_all().map_err(|_| "workspace_sync_failed")
    }
    pub fn create(&self, run: &str, store: &Store, snapshot_id: &str) -> Result<Record> {
        if !valid_run(run) {
            return Err("invalid_run");
        }
        let frozen = snapshot::load_archive(store, snapshot_id)?;
        disjoint(&self.root, &frozen.project)?;
        disjoint(&self.root, store.root())?;
        let _manager = self.manager_lock(true)?;
        mkdirat(&self.directory, run, Mode::RWXU).map_err(|_| "workspace_exists_or_unwritable")?;
        let dir = bounded_fs::open_relative(&self.directory, Path::new(run), true)
            .map_err(|_| "workspace_create_failed")?;
        let lock = locked(writable(&dir, Path::new("lease"), true)?)?;
        let meta = dir.metadata().map_err(|_| "workspace_create_failed")?;
        let mut record = Record {
            schema: "brainiac-workspace/v1".into(),
            run: run.into(),
            snapshot: snapshot_id.into(),
            project: frozen.project,
            configuration: frozen.configuration.as_str().into(),
            state: "creating".into(),
            device: meta.dev(),
            inode: meta.ino(),
        };
        self.save(&dir, &record)?;
        self.directory
            .sync_all()
            .map_err(|_| "workspace_sync_failed")?;
        for area in ["source", "build", "scratch"] {
            mkdirat(&dir, area, Mode::RWXU).map_err(|_| "workspace_create_failed")?;
        }
        let source = bounded_fs::open_relative(&dir, Path::new("source"), true)
            .map_err(|_| "workspace_create_failed")?;
        for entry in frozen.files {
            let mut parent = source.try_clone().map_err(|_| "workspace_create_failed")?;
            let parts: Vec<_> = entry.path.components().collect();
            for part in &parts[..parts.len() - 1] {
                match mkdirat(&parent, part.as_os_str(), Mode::RWXU) {
                    Ok(()) => (),
                    Err(e) if e == rustix::io::Errno::EXIST => (),
                    Err(_) => return Err("workspace_create_failed"),
                }
                let next = bounded_fs::open_relative(&parent, Path::new(part.as_os_str()), true)
                    .map_err(|_| "unsafe_workspace_path")?;
                parent.sync_all().map_err(|_| "workspace_sync_failed")?;
                parent = next;
            }
            let mut file = writable(&parent, Path::new(parts.last().unwrap().as_os_str()), true)?;
            file.write_all(&entry.bytes)
                .map_err(|_| "workspace_write_failed")?;
            rustix::fs::fchmod(
                &file,
                if entry.executable {
                    Mode::RWXU
                } else {
                    Mode::RUSR | Mode::WUSR
                },
            )
            .map_err(|_| "workspace_write_failed")?;
            file.sync_all()
                .and_then(|()| parent.sync_all())
                .map_err(|_| "workspace_sync_failed")?;
        }
        source.sync_all().map_err(|_| "workspace_sync_failed")?;
        record.state = "ready".into();
        self.save(&dir, &record)?;
        drop(lock);
        Ok(record)
    }
    pub fn claim(&self, run: &str) -> Result<Lease> {
        let _manager = self.manager_lock(false)?;
        let (dir, record) = self.record(run)?;
        let lock = locked(writable(&dir, Path::new("lease"), false)?)?;
        if record.state != "ready" {
            return Err("workspace_not_ready");
        }
        Ok(Lease {
            record,
            root: self.root.join(run),
            _lock: lock,
            directory: dir,
        })
    }
    pub fn cleanup(&self, run: &str) -> Result<Record> {
        let _manager = self.manager_lock(false)?;
        let (dir, mut record) = self.record(run)?;
        let _lock = locked(writable(&dir, Path::new("lease"), false)?)?;
        // Evidence and ownership records live outside these removable roots.
        for area in ["source", "build", "scratch"] {
            let mut count = 0;
            match bounded_fs::open_relative(&dir, Path::new(area), true) {
                Ok(child) => {
                    remove_contents(&child, 0, &mut count)?;
                    unlinkat(&dir, area, AtFlags::REMOVEDIR)
                        .map_err(|_| "workspace_cleanup_failed")?;
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                Err(_) => return Err("unsafe_workspace_path"),
            }
        }
        record.state = "cleaned".into();
        self.save(&dir, &record)?;
        Ok(record)
    }
}
fn remove_contents(dir: &File, depth: usize, count: &mut usize) -> Result<()> {
    if depth > 32 {
        return Err("workspace_cleanup_limit");
    }
    for entry in Dir::read_from(dir).map_err(|_| "workspace_cleanup_failed")? {
        let entry = entry.map_err(|_| "workspace_cleanup_failed")?;
        let name = entry.file_name();
        if matches!(name.to_bytes(), b"." | b"..") {
            continue;
        }
        *count += 1;
        if *count > 100_000 {
            return Err("workspace_cleanup_limit");
        }
        match bounded_fs::open_relative(
            dir,
            Path::new(std::ffi::OsStr::from_bytes(name.to_bytes())),
            true,
        ) {
            Ok(child) => {
                remove_contents(&child, depth + 1, count)?;
                unlinkat(dir, name, AtFlags::REMOVEDIR).map_err(|_| "workspace_cleanup_failed")?;
            }
            Err(_) => {
                // unlinkat removes the directory entry itself, including a link,
                // and cannot traverse its target.
                unlinkat(dir, name, AtFlags::empty()).map_err(|_| "workspace_cleanup_failed")?;
            }
        }
    }
    dir.sync_all().map_err(|_| "workspace_sync_failed")
}
use std::os::unix::ffi::OsStrExt;

impl Lease {
    pub(crate) fn area(&self, name: &str) -> Result<File> {
        if !matches!(name, "source" | "build" | "scratch") {
            return Err("invalid_workspace_area");
        }
        let root = self.control()?;
        bounded_fs::open_relative(&root, Path::new(name), true).map_err(|_| "unsafe_workspace_path")
    }
    pub(crate) fn control(&self) -> Result<File> {
        let current = bounded_fs::directory(&self.root).map_err(|_| "unowned_workspace")?;
        let meta = current.metadata().map_err(|_| "unowned_workspace")?;
        let pinned = self.directory.metadata().map_err(|_| "unowned_workspace")?;
        if (meta.dev(), meta.ino()) != (pinned.dev(), pinned.ino())
            || self.record.device != meta.dev()
            || self.record.inode != meta.ino()
        {
            return Err("unowned_workspace");
        }
        self.directory.try_clone().map_err(|_| "unowned_workspace")
    }
}

impl Lease {
    /// Pin a run to one host journal. An alternate state directory cannot reset it.
    pub(crate) fn bind_supervisor(&self, journal: &Path) -> Result<()> {
        let bytes = journal.as_os_str().as_encoded_bytes();
        if bytes.len() > 4096 {
            return Err("supervisor_binding_limit");
        }
        let name = Path::new("supervisor-journal");
        match bounded_fs::open_relative(&self.directory, name, false) {
            Ok(f) => {
                if !f.metadata().is_ok_and(|m| m.nlink() == 1) {
                    return Err("unsafe_supervisor_binding");
                }
                if bounded_fs::bytes(&f, 4096).map_err(|_| "supervisor_binding_failed")? != bytes {
                    return Err("supervisor_journal_mismatch");
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // The exclusive workspace lease excludes cooperating metadata writers.
                // A leftover unpublished temporary file has no binding authority.
                let pending = Path::new("supervisor-journal.pending");
                match unlinkat(&self.directory, pending, AtFlags::empty()) {
                    Ok(()) => (),
                    Err(e) if e == rustix::io::Errno::NOENT => (),
                    Err(_) => return Err("supervisor_binding_failed"),
                }
                let mut f = writable(&self.directory, pending, true)?;
                f.write_all(bytes)
                    .and_then(|()| f.sync_all())
                    .map_err(|_| "supervisor_binding_failed")?;
                rustix::fs::renameat(&self.directory, pending, &self.directory, name)
                    .map_err(|_| "supervisor_binding_failed")?;
                self.directory
                    .sync_all()
                    .map_err(|_| "supervisor_binding_failed")?;
            }
            Err(_) => return Err("unsafe_supervisor_binding"),
        }
        Ok(())
    }
}
