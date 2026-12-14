#![cfg(target_os = "macos")]
#[path = "support/workflow.rs"]
mod support;
use brainiac_core::supervisor::Supervisor;
use std::{
    io::{Read, Write},
    os::{
        fd::AsRawFd,
        unix::{net::UnixStream, process::CommandExt},
    },
    process::Command,
};
#[test]
fn released_owner_is_not_retained_by_unrelated_pre_exec_descriptors() {
    let (f, j, id) = support::setup("rust");
    let mut owner = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
    owner.activate(&id).unwrap();
    let (mut ready, child_ready) = UnixStream::pair().unwrap();
    let (mut release, child_release) = UnixStream::pair().unwrap();
    std::thread::scope(|scope| {
        let child = scope.spawn(move || {
            let ready_fd = child_ready.as_raw_fd();
            let release_fd = child_release.as_raw_fd();
            let mut command = Command::new("/usr/bin/true");
            // SAFETY: the child executes only async-signal-safe read/write before exec.
            // These descriptors remain owned in this thread until spawn returns.
            unsafe {
                command.pre_exec(move || {
                    let byte = 1u8;
                    if libc::write(ready_fd, (&byte as *const u8).cast(), 1) != 1 {
                        return Err(std::io::Error::last_os_error());
                    }
                    let mut byte = 0u8;
                    if libc::read(release_fd, (&mut byte as *mut u8).cast(), 1) != 1 {
                        return Err(std::io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
            let mut child = command.spawn().unwrap();
            child.wait().unwrap()
        });
        ready.read_exact(&mut [0]).unwrap();
        let excluded = Supervisor::open(&f.work, "test", &j, &f.store).is_err();
        drop(owner);
        let replacement = Supervisor::open(&f.work, "test", &j, &f.store);
        // Always release/reap the fixture before assertions, including regression failure.
        release.write_all(&[1]).unwrap();
        assert!(child.join().unwrap().success());
        assert!(excluded, "active owner must retain exclusive authority");
        assert!(
            replacement.is_ok(),
            "released owner retained by pre-exec child: {:?}",
            replacement.err()
        );
    });
}
