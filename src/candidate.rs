//! Bounded, descriptor-relative identities for an exclusively leased source tree.
use crate::{
    artifact_store::Result, blueprint::semantic::sha, bounded_fs, policy, workspace::Lease,
};
use rustix::fs::{Dir, FileType};
use serde::Serialize;
use std::{collections::BTreeMap, fs::File, os::unix::fs::MetadataExt, path::Path};

#[derive(Serialize, Clone)]
pub struct FileIdentity {
    pub sha256: String,
    pub executable: bool,
}
pub struct Tree {
    pub files: BTreeMap<String, FileIdentity>,
    pub bytes: BTreeMap<String, Vec<u8>>,
}
impl Tree {
    pub fn digest(&self) -> String {
        policy::hash(&self.files)
    }
}
pub fn read(lease: &Lease) -> Result<Tree> {
    let root = lease.area("source")?;
    read_directory(&root)
}
pub(crate) fn read_directory(root: &File) -> Result<Tree> {
    let mut tree = Tree {
        files: BTreeMap::new(),
        bytes: BTreeMap::new(),
    };
    scan(root, "", &mut tree, &mut 0, &mut 0, 0)?;
    Ok(tree)
}
fn scan(
    dir: &File,
    base: &str,
    tree: &mut Tree,
    total: &mut usize,
    entries: &mut usize,
    depth: usize,
) -> Result<()> {
    if depth > 32 {
        return Err("candidate_depth_limit");
    }
    for e in Dir::read_from(dir).map_err(|_| "candidate_unreadable")? {
        let e = e.map_err(|_| "candidate_unreadable")?;
        let raw = e.file_name().to_bytes();
        if matches!(raw, b"." | b"..") {
            continue;
        }
        *entries += 1;
        if *entries > 4096 {
            return Err("candidate_limit");
        }
        let name = std::str::from_utf8(raw).map_err(|_| "unsupported_path_encoding")?;
        let path = if base.is_empty() {
            name.to_owned()
        } else {
            format!("{base}/{name}")
        };
        if !policy::local_name(&path) {
            return Err("unsafe_candidate_path");
        }
        if e.file_type() == FileType::Directory {
            let child = bounded_fs::open_relative(dir, Path::new(name), true)
                .map_err(|_| "unsafe_candidate_entry")?;
            scan(&child, &path, tree, total, entries, depth + 1)?;
        } else {
            let f = bounded_fs::open_relative(dir, Path::new(name), false)
                .map_err(|_| "unsafe_candidate_entry")?;
            let m = f.metadata().map_err(|_| "candidate_unreadable")?;
            if m.nlink() != 1 {
                return Err("hardlinked_candidate");
            }
            let bytes =
                bounded_fs::bytes(&f, 8 * 1024 * 1024).map_err(|_| "candidate_file_limit")?;
            *total += bytes.len();
            if *total > 32 * 1024 * 1024 || tree.files.len() >= 4096 {
                return Err("candidate_limit");
            }
            tree.files.insert(
                path.clone(),
                FileIdentity {
                    sha256: sha(&bytes),
                    executable: m.mode() & 0o111 != 0,
                },
            );
            tree.bytes.insert(path, bytes);
        }
    }
    Ok(())
}
