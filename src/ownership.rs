//! Release advisory authority at the owner's scope boundary, not at the last
//! inherited descriptor's close. CLOEXEC alone leaves a fork-to-exec window.
use rustix::fs::{FlockOperation, flock};
use std::fs::File;
pub(crate) struct Lock {
    file: File,
    owner_pid: u32,
}
impl Lock {
    pub(crate) fn exclusive(file: File) -> Result<Self, rustix::io::Errno> {
        flock(&file, FlockOperation::NonBlockingLockExclusive)?;
        Ok(Self {
            file,
            owner_pid: std::process::id(),
        })
    }
}
impl Drop for Lock {
    fn drop(&mut self) {
        // A forked copy is not the owner and must not unlock the parent's lease.
        if std::process::id() == self.owner_pid {
            let _ = flock(&self.file, FlockOperation::Unlock);
        }
        // File still closes normally. A failed unlock retains conservative locking.
    }
}
