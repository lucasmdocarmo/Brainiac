use std::env;
use std::fs;
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::fd::OwnedFd;
use std::os::unix::{fs::symlink, net::UnixStream, process::CommandExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

fn require(ok: bool, why: &str) -> io::Result<()> {
    if ok {
        Ok(())
    } else {
        Err(io::Error::other(why))
    }
}

struct Scratch(PathBuf);
impl Scratch {
    fn create() -> io::Result<Self> {
        let root = env::temp_dir()
            .canonicalize()?
            .join(format!("brainiac-host-probe-{}", std::process::id()));
        fs::create_dir(&root)?;
        Ok(Self(root))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixture(mode: &str) -> io::Result<Command> {
    let mut cmd = Command::new(env::current_exe()?);
    cmd.arg(mode).env_clear().stdin(Stdio::null());
    Ok(cmd)
}

// Own the group leader until killpg, so its PID cannot be recycled first.
struct Group(Option<Child>);
impl Group {
    fn stop(&mut self) -> io::Result<()> {
        let Some(child) = self.0.as_mut() else {
            return Ok(());
        };
        // SAFETY: process_group(0) made this owned, unreaped child its group leader.
        if unsafe { libc::killpg(child.id() as i32, libc::SIGKILL) } != 0 {
            return Err(io::Error::last_os_error());
        }
        child.wait()?;
        self.0.take();
        Ok(())
    }
}
impl Drop for Group {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

fn group_experiment(dir: &Path, cancel: bool) -> io::Result<()> {
    let ready = dir.join(if cancel { "cancel.pid" } else { "deadline.pid" });
    let (mut rx, tx) = UnixStream::pair()?;
    rx.set_nonblocking(true)?;
    let child = fixture("worker")?
        .arg(&ready)
        .stdout(Stdio::from(OwnedFd::from(tx.try_clone()?)))
        .stderr(Stdio::from(OwnedFd::from(tx)))
        .process_group(0)
        .spawn()?;
    let mut group = Group(Some(child));
    let start = Instant::now();
    let mut captured = Vec::new();
    let mut total = 0usize;
    let mut buffer = [0u8; 8192];
    const LIMIT: usize = 4096;
    loop {
        match rx.read(&mut buffer) {
            Ok(0) => return Err(io::Error::other("fixture exited early")),
            Ok(n) => {
                total += n;
                captured.extend_from_slice(&buffer[..n.min(LIMIT - captured.len())]);
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(1))
            }
            Err(e) => return Err(e),
        }
        if cancel && total >= 65536 && ready.exists() {
            break;
        }
        if start.elapsed() >= Duration::from_millis(if cancel { 3000 } else { 500 }) {
            break;
        }
    }
    group.stop()?;
    require(
        total >= 65536 && captured.len() == LIMIT,
        "insufficient flood output",
    )?;
    let pid: i32 = fs::read_to_string(ready)?
        .parse()
        .map_err(io::Error::other)?;
    require(pid > 1, "invalid fixture pid")?;
    let until = Instant::now() + Duration::from_secs(2);
    loop {
        // SAFETY: signal zero only queries the recorded fixture PID.
        if unsafe { libc::kill(pid, 0) } == -1
            && io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
        {
            break;
        }
        require(
            Instant::now() < until,
            "grandchild still present after termination",
        )?;
        thread::sleep(Duration::from_millis(5));
    }
    println!(
        "{}: child reaped, grandchild gone, retained {LIMIT} of {total} bytes, elapsed {} ms",
        if cancel {
            "cancel after output threshold"
        } else {
            "deadline"
        },
        start.elapsed().as_millis()
    );
    Ok(())
}

const PROFILE: &str = r#"(version 1)
(allow default)
(deny file-write*)
(allow file-write* (subpath (param "SCRATCH")))
(deny file-read* (subpath (param "PRIVATE")))
(deny network*)"#;

// A control mask the prototype can supply. Callers requiring containment of
// descendants that change process groups are refused before any child starts.
fn restricted_command(
    scratch: &Path,
    private: &Path,
    require_escape_containment: bool,
) -> io::Result<Command> {
    if require_escape_containment {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "blocked: session-escaping descendants",
        ));
    }
    let mut cmd = Command::new("/usr/bin/sandbox-exec");
    cmd.env_clear()
        .stdin(Stdio::null())
        .arg("-D")
        .arg(format!("SCRATCH={}", scratch.display()))
        .arg("-D")
        .arg(format!("PRIVATE={}", private.display()))
        .arg("-p")
        .arg(PROFILE)
        .arg(env::current_exe()?)
        .arg("operation");
    Ok(cmd)
}

fn operation(kind: &str, target: &str) -> io::Result<()> {
    let result = match kind {
        "read" => fs::read(target).map(drop),
        "write" => fs::write(target, b"probe"),
        "connect" => TcpStream::connect_timeout(
            &target.parse().map_err(io::Error::other)?,
            Duration::from_secs(1),
        )
        .map(drop),
        _ => return Err(io::Error::other("unknown fixture operation")),
    };
    // Emitted by the target process only. A launcher failure cannot fake a successful denial.
    match result {
        Ok(()) => println!("allowed"),
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => println!("denied"),
        Err(e) => return Err(e),
    }
    Ok(())
}

fn observe(mut command: Command, kind: &str, target: &str, expected: &str) -> io::Result<()> {
    let output = command.args([kind, target]).output()?;
    require(
        output.status.success(),
        &format!(
            "blocked or failed to launch {kind}: {}",
            String::from_utf8_lossy(&output.stderr)
        ),
    )?;
    let observed = String::from_utf8(output.stdout).map_err(io::Error::other)?;
    require(
        observed.trim() == expected,
        &format!("{kind}: expected {expected}, observed {observed}"),
    )
}

fn isolation(dir: &Path) -> io::Result<()> {
    let scratch = dir.join("scratch");
    let private = dir.join("private");
    fs::create_dir(&scratch)?;
    fs::create_dir(&private)?;
    let protected = private.join("data");
    fs::write(&protected, b"fixture")?;
    let alias = scratch.join("escape");
    symlink(&protected, &alias)?;
    require(
        restricted_command(&scratch, &private, true).is_err(),
        "unsupported control admitted",
    )?;
    println!("session escape containment required: blocked before spawn");
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let address = listener.local_addr()?.to_string();
    for (kind, target, expected) in [
        ("write", scratch.join("ok").display().to_string(), "allowed"),
        ("read", protected.display().to_string(), "denied"),
        ("write", protected.display().to_string(), "denied"),
        ("write", alias.display().to_string(), "denied"),
        ("connect", address, "denied"),
    ] {
        observe(fixture("operation")?, kind, &target, "allowed")?;
        observe(
            restricted_command(&scratch, &private, false)?,
            kind,
            &target,
            expected,
        )?;
        println!(
            "{kind} {}: control allowed, restricted {expected}",
            if kind == "connect" {
                "loopback".into()
            } else {
                Path::new(&target)
                    .strip_prefix(dir)
                    .unwrap()
                    .display()
                    .to_string()
            }
        );
    }
    Ok(())
}

pub fn run() -> io::Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    match args.as_slice() {
        [mode] if mode == "process" => {
            let dir = Scratch::create()?;
            group_experiment(&dir.0, true)?;
            group_experiment(&dir.0, false)
        }
        [mode] if mode == "isolation" => isolation(&Scratch::create()?.0),
        [mode, path] if mode == "worker" => {
            let status = fixture("flood")?.arg(path).status()?;
            require(status.success(), "unexpected flood exit")
        }
        [mode, path] if mode == "flood" => {
            fs::write(path, std::process::id().to_string())?;
            let block = [b'x'; 8192];
            let (mut out, mut err) = (io::stdout().lock(), io::stderr().lock());
            loop {
                out.write_all(&block)?;
                err.write_all(&block)?;
            }
        }
        [mode, kind, target] if mode == "operation" => operation(kind, target),
        _ => Err(io::Error::other("usage: host_probe process | isolation")),
    }
}
