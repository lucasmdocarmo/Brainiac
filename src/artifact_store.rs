//! Immutable, bounded blobs in an operator-owned directory. Publication never
//! replaces an existing identity. Callers publish manifests after their blobs.
use crate::{blueprint::semantic::sha, bounded_fs, protocol::records::Digest};
use std::{
    fs::File,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};
pub type Result<T> = std::result::Result<T, &'static str>;
pub struct Store {
    root: PathBuf,
    directory: File,
}
impl Store {
    pub fn open(root: &Path) -> Result<Self> {
        let root = root.canonicalize().map_err(|_| "invalid_store")?;
        let directory = bounded_fs::directory(&root).map_err(|_| "invalid_store")?;
        Ok(Self { root, directory })
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn put(&self, bytes: &[u8], limit: usize) -> Result<String> {
        if bytes.len() > limit {
            return Err("artifact_too_large");
        }
        let id = sha(bytes);
        let mut tmp =
            tempfile::NamedTempFile::new_in(&self.root).map_err(|_| "artifact_write_failed")?;
        tmp.write_all(bytes).map_err(|_| "artifact_write_failed")?;
        tmp.as_file()
            .set_permissions(std::fs::Permissions::from_mode(0o400))
            .and_then(|()| tmp.as_file().sync_all())
            .map_err(|_| "artifact_sync_failed")?;
        match tmp.persist_noclobber(self.root.join(&id)) {
            Ok(_) => (),
            Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => {
                self.get(&id, limit)?;
            }
            Err(_) => return Err("artifact_publish_failed"),
        }
        self.directory
            .sync_all()
            .map_err(|_| "artifact_sync_failed")?;
        Ok(id)
    }
    pub fn get(&self, id: &str, limit: usize) -> Result<Vec<u8>> {
        Digest::try_from(id.to_owned()).map_err(|_| "invalid_artifact_id")?;
        let f = bounded_fs::open_relative(&self.directory, Path::new(id), false)
            .map_err(|_| "artifact_unavailable")?;
        let bytes = bounded_fs::bytes(&f, limit).map_err(|_| "artifact_read_limit")?;
        if sha(&bytes) != id {
            return Err("artifact_digest_mismatch");
        }
        Ok(bytes)
    }
}
