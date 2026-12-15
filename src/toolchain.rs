//! Explicit host-reviewed toolchain read/execute capabilities, bound by digest.
use crate::{artifact_store::Result, policy, protocol::records::Digest};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use std::{
    collections::BTreeMap,
    fs::OpenOptions,
    io::Read,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

/// The largest tool file the engine pins: 1 GiB. The file is hashed as a stream, so this bounds
/// time, not memory. Apple's `clang` for two processor architectures is 277 MiB (ADR-029).
pub const MAX_TOOL_BYTES: u64 = 1024 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Tool {
    pub path: PathBuf,
    #[schemars(with = "String")]
    pub sha256: Digest,
}
impl Tool {
    /// Inspects an explicitly selected installed binary; never searches PATH or installs.
    pub fn inspect(path: &Path) -> Result<Self> {
        if !path.is_absolute() {
            return Err("absolute_tool_path_required");
        }
        Ok(Self {
            path: path.to_owned(),
            sha256: file_digest(path)?,
        })
    }
    pub fn verify(&self) -> Result<PathBuf> {
        if !self.path.is_absolute() {
            return Err("absolute_tool_path_required");
        }
        let path = self
            .path
            .canonicalize()
            .map_err(|_| "toolchain_unavailable")?;
        if file_digest(&path)? != self.sha256 {
            return Err("toolchain_digest_mismatch");
        }
        Ok(path)
    }
}
pub fn file_digest(path: &Path) -> Result<Digest> {
    let mut f = OpenOptions::new()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32)
        .open(path)
        .map_err(|_| "toolchain_unavailable")?;
    let m = f.metadata().map_err(|_| "toolchain_unavailable")?;
    if !m.is_file() || m.len() > MAX_TOOL_BYTES {
        return Err("unsupported_tool_file");
    }
    let mut sha = Sha256::new();
    let mut buffer = [0; 65536];
    let mut total = 0u64;
    loop {
        let n = f.read(&mut buffer).map_err(|_| "toolchain_unavailable")?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > MAX_TOOL_BYTES {
            return Err("unsupported_tool_file");
        }
        sha.update(&buffer[..n]);
    }
    Digest::try_from(format!("{:x}", sha.finalize())).map_err(|_| "invalid_tool_digest")
}
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Toolchain {
    pub api_version: String,
    /// Logical tool names resolve only to these pinned installed binaries.
    pub tools: BTreeMap<String, Tool>,
    /// Immutable operator-maintained SDK/library directories or runtime files.
    pub read_roots: Vec<PathBuf>,
    pub environment: BTreeMap<String, String>,
    /// Operator's installed-toolchain mapping, compared to the target pin.
    pub rust_channel: Option<String>,
}
impl Toolchain {
    pub fn digest(&self) -> Digest {
        Digest::try_from(policy::hash(self)).expect("SHA-256")
    }
    pub fn tool(&self, name: &str) -> Result<&Tool> {
        self.tools.get(name).ok_or("toolchain_unavailable")
    }
    pub fn validate(&self) -> Result<()> {
        if self.api_version != "brainiac-toolchain/v1"
            || self.tools.is_empty()
            || self.tools.len() > 32
            || self.read_roots.len() > 16
        {
            return Err("invalid_toolchain");
        }
        if self.tools.keys().any(|s| {
            s.is_empty()
                || s.len() > 64
                || !s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        }) || self.environment.len() > 32
            || self
                .rust_channel
                .as_ref()
                .is_some_and(|s| s.is_empty() || s.len() > 128)
            || serde_json::to_vec(self)
                .map_err(|_| "invalid_toolchain")?
                .len()
                > 65536
        {
            return Err("invalid_toolchain");
        }
        for tool in self.tools.values() {
            if !tool.path.is_absolute() {
                return Err("absolute_tool_path_required");
            }
        }
        for path in &self.read_roots {
            let canonical = path.canonicalize().map_err(|_| "toolchain_unavailable")?;
            if canonical != *path
                || !(path.is_dir() || path.is_file())
                || path.parent().is_none()
                || std::env::home_dir().is_some_and(|h| h == *path || h.starts_with(path))
            {
                return Err("unsafe_toolchain_root");
            }
        }
        Ok(())
    }
    pub fn resources(&self) -> Vec<policy::Resource> {
        self.read_roots
            .iter()
            .chain(self.tools.values().map(|t| &t.path))
            .map(|p| policy::Resource {
                area: policy::Area::ToolchainRead,
                name: p.to_string_lossy().into_owned(),
            })
            .collect()
    }
    pub(crate) fn verify(&self, boundaries: &[&Path]) -> Result<()> {
        self.validate()?;
        for path in self
            .read_roots
            .iter()
            .chain(self.tools.values().map(|t| &t.path))
        {
            let p = path.canonicalize().map_err(|_| "toolchain_unavailable")?;
            if boundaries
                .iter()
                .any(|b| p.starts_with(b) || b.starts_with(&p))
            {
                return Err("overlapping_toolchain_boundary");
            }
        }
        for tool in self.tools.values() {
            tool.verify()?;
        }
        Ok(())
    }
    pub(crate) fn path(&self) -> Result<String> {
        let mut dirs = Vec::new();
        for t in self.tools.values() {
            let d = t
                .path
                .parent()
                .ok_or("invalid_toolchain")?
                .to_str()
                .ok_or("unsupported_path_encoding")?;
            if d.contains(':') {
                return Err("unsafe_toolchain_path");
            }
            if !dirs.contains(&d) {
                dirs.push(d);
            }
        }
        dirs.extend(["/usr/bin", "/bin"]);
        Ok(dirs.join(":"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `/Library/Developer/CommandLineTools/usr/bin/clang` on GitHub's macOS runner, 2026-12-14:
    /// one file holding the compiler for two processor architectures.
    const UNIVERSAL_CLANG_BYTES: u64 = 290_664_032;

    /// A file of the given length that takes no disk space: only its length is recorded.
    fn sparse(dir: &Path, name: &str, bytes: u64) -> PathBuf {
        let path = dir.join(name);
        std::fs::File::create(&path)
            .unwrap()
            .set_len(bytes)
            .unwrap();
        path
    }

    #[test]
    fn a_tool_as_large_as_a_two_architecture_clang_is_pinned() {
        let dir = tempfile::tempdir().unwrap();
        let path = sparse(dir.path(), "clang", UNIVERSAL_CLANG_BYTES);
        let tool = Tool::inspect(&path).unwrap();
        assert_eq!(tool.path, path);
        assert_eq!(tool.sha256.as_str().len(), 64);
    }

    #[test]
    fn a_tool_over_the_limit_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = sparse(dir.path(), "too-large", MAX_TOOL_BYTES + 1);
        assert_eq!(Tool::inspect(&path).unwrap_err(), "unsupported_tool_file");
    }
}
