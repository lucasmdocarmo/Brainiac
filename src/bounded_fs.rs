//! Reads below an operator-selected directory without following in-bundle links.
use rustix::fs::{Mode, OFlags, openat};
use std::{
    fs::File,
    io::{self, Read},
    path::{Component, Path, PathBuf},
};

pub(crate) fn directory(path: &Path) -> io::Result<File> {
    Ok(File::from(rustix::fs::open(
        path,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )?))
}

pub(crate) fn relative(base: &Path, reference: &Path) -> Option<PathBuf> {
    let mut result = base.to_owned();
    for part in reference.components() {
        match part {
            Component::Normal(name) => result.push(name),
            Component::CurDir => (),
            Component::ParentDir if result.pop() => (),
            _ => return None,
        }
    }
    (!result.as_os_str().is_empty()).then_some(result)
}

pub(crate) fn open_relative(root: &File, path: &Path, directory: bool) -> io::Result<File> {
    let mut current = root.try_clone()?;
    let mut parts = path.components().peekable();
    if parts.peek().is_none() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    while let Some(part) = parts.next() {
        let Component::Normal(name) = part else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        let mut flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK;
        if directory || parts.peek().is_some() {
            flags |= OFlags::DIRECTORY;
        }
        current = File::from(openat(&current, name, flags, Mode::empty())?);
    }
    if !directory && !current.metadata()?.is_file() {
        return Err(io::Error::from_raw_os_error(
            rustix::io::Errno::NOTDIR.raw_os_error(),
        ));
    }
    Ok(current)
}
pub(crate) fn bytes(file: &File, max: usize) -> io::Result<Vec<u8>> {
    let mut data = Vec::new();
    file.take(max as u64 + 1).read_to_end(&mut data)?;
    if data.len() > max {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    Ok(data)
}
