//! Scoped native commands for reviewed, cooperating executables. Arbitrary
//! project code and process-group escape containment are refused by this backend.
use crate::{
    artifact_store::Result,
    blueprint::semantic::sha,
    bounded_fs, candidate, evidence,
    journal::{Admission, Journal, Outcome},
    policy::{self, Area, ResolvedAction, Resource},
    protocol::records::*,
    workspace::Lease,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::File,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

#[derive(Deserialize, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CommandSpec {
    pub api_version: String,
    pub executable: PathBuf,
    #[schemars(with = "String")]
    pub executable_sha256: Digest,
    pub argv: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub source_reads: Vec<String>,
    pub build_directory: String,
    pub scratch_directory: String,
    pub cwd: String,
    pub timeout_ms: u64,
    pub output_limit: usize,
    pub isolation: String,
}
impl CommandSpec {
    pub fn digest(&self) -> Digest {
        Digest::try_from(policy::hash(self)).expect("SHA-256")
    }
    pub fn read(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > 65536 || crate::protocol::check_depth(bytes).is_err() {
            return Err("command_document_limit");
        }
        serde_json::from_slice(bytes).map_err(|_| "invalid_command")
    }
    pub fn resources(&self) -> Vec<Resource> {
        self.source_reads
            .iter()
            .map(|p| Resource {
                area: Area::SourceRead,
                name: p.clone(),
            })
            .chain([
                Resource {
                    area: Area::BuildWrite,
                    name: self.build_directory.clone(),
                },
                Resource {
                    area: Area::ScratchWrite,
                    name: self.scratch_directory.clone(),
                },
            ])
            .collect()
    }
    fn validate(&self) -> Result<()> {
        self.validate_mode(false)
    }
    pub(crate) fn validate_mode(&self, check: bool) -> Result<()> {
        if self.api_version != "brainiac-command/v1"
            || self.isolation
                != if check {
                    "macos-reviewed-toolchain/v1"
                } else {
                    "macos-reviewed-cooperative/v1"
                }
        {
            return Err("unsupported_command_isolation");
        }
        if !self.executable.is_absolute()
            || self.argv.len() > 128
            || self.timeout_ms == 0
            || self.timeout_ms > 3_600_000
            || self.output_limit > 65536
            || !(matches!(self.cwd.as_str(), "build" | "scratch")
                || (check && self.cwd == "source"))
        {
            return Err("invalid_command");
        }
        if self.source_reads.is_empty()
            || self.source_reads.len() > 64
            || self.source_reads.iter().any(|p| !policy::local_name(p))
            || !policy::local_name(&self.build_directory)
            || !policy::local_name(&self.scratch_directory)
        {
            return Err("invalid_command_scope");
        }
        // Writable leaves are one directory below their dedicated workspace area.
        if self.build_directory.contains('/') || self.scratch_directory.contains('/') {
            return Err("invalid_command_scope");
        }
        if self.argv.iter().any(|v| v.contains('\0'))
            || self.env.len() > 64
            || self.env.iter().any(|(k, v)| {
                k.is_empty()
                    || !k
                        .bytes()
                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
                    || matches!(k.as_str(), "HOME" | "TMPDIR" | "PATH" | "ENV" | "BASH_ENV")
                    || k.starts_with("DYLD_")
                    || k.starts_with("LD_")
                    || v.contains('\0')
            })
        {
            return Err("invalid_command_environment");
        }
        let bytes = serde_json::to_vec(self).map_err(|_| "invalid_command")?;
        if bytes.len() > 65536 || crate::snapshot::sensitive_bytes(&bytes) {
            return Err("sensitive_or_oversized_command");
        }
        Ok(())
    }
}
#[derive(Serialize)]
pub struct Stream {
    pub bytes: Vec<u8>,
    pub observed: u64,
    pub truncated: bool,
    pub withheld: bool,
}
#[derive(Serialize)]
pub struct RunResult {
    pub schema: &'static str,
    pub success: bool,
    pub exit_code: Option<i32>,
    pub signal: Option<i32>,
    pub timed_out: bool,
    pub cancelled: bool,
    pub elapsed_ms: u64,
    pub stdout: Stream,
    pub stderr: Stream,
    pub evidence: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check: Option<crate::checks::Summary>,
}
pub struct Control<'a> {
    pub cancel: &'a AtomicBool,
    /// Host attestation that these exact arguments and executable were reviewed
    /// as cooperating with process-group ownership. Never taken from the spec.
    pub reviewed_action: &'a Digest,
    /// Literal secrets owned by the host, never stored in the command spec.
    pub secrets: &'a [Vec<u8>],
}
pub fn execute(
    j: &mut Journal,
    lease: &Lease,
    id: AttemptId,
    spec: &CommandSpec,
    a: &ResolvedAction,
    admission: &Admission<'_>,
    control: &Control<'_>,
) -> Result<RunResult> {
    execute_inner(j, lease, id, spec, a, admission, control, None)
}
pub(crate) struct CheckExecution<'a> {
    pub spec: &'a crate::checks::Check,
    pub dependencies: &'a [ActionId],
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn execute_inner(
    j: &mut Journal,
    lease: &Lease,
    id: AttemptId,
    spec: &CommandSpec,
    a: &ResolvedAction,
    admission: &Admission<'_>,
    control: &Control<'_>,
    check: Option<CheckExecution<'_>>,
) -> Result<RunResult> {
    if check.is_some() {
        spec.validate_mode(true)?;
    } else {
        spec.validate()?;
    }
    if policy::hash(a) != control.reviewed_action.as_str() {
        return Err("command_review_required");
    }
    if control.secrets.iter().any(Vec::is_empty) {
        return Err("empty_redaction_pattern");
    }
    if control.cancel.load(std::sync::atomic::Ordering::Acquire) {
        return Err("command_cancelled_before_dispatch");
    }
    let artifact = check
        .as_ref()
        .map_or_else(|| spec.digest(), |c| c.spec.digest());
    let tool = check.as_ref().map_or_else(
        || spec.executable_sha256.clone(),
        |c| c.spec.toolchain.digest(),
    );
    let resources = check
        .as_ref()
        .map_or_else(|| spec.resources(), |c| c.spec.resources());
    let operation_matches = match &check {
        Some(c) => a.proposal.operation == c.spec.operation(),
        None => matches!(&a.proposal.operation,Operation::Command{spec:s} if *s==spec.digest()),
    };
    if a.proposal.run.as_str() != format!("run:{}", lease.record.run)
        || a.configuration.as_str() != lease.record.configuration
        || a.artifact != artifact
        || a.tool != tool
        || a.timeout_ms != spec.timeout_ms
        || a.resources != resources
        || !operation_matches
    {
        return Err("command_action_mismatch");
    }
    if candidate::read(lease)?.digest() != a.proposal.snapshot.as_str() {
        return Err("stale_candidate");
    }
    if let Some(check) = &check {
        check.spec.toolchain.verify(&[
            &lease.root,
            &lease.record.project,
            j.artifacts()
                .root()
                .parent()
                .ok_or("invalid_journal_root")?,
        ])?;
    }
    let executable = spec
        .executable
        .canonicalize()
        .map_err(|_| "executable_unavailable")?;
    let f = File::open(&executable).map_err(|_| "executable_unavailable")?;
    if !f
        .metadata()
        .map_err(|_| "executable_unavailable")?
        .is_file()
    {
        return Err("executable_unavailable");
    }
    if sha(&bounded_fs::bytes(&f, 128 * 1024 * 1024).map_err(|_| "executable_read_limit")?)
        != spec.executable_sha256.as_str()
    {
        return Err("executable_digest_mismatch");
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (j, id, admission, control, check);
        Err("unsupported_command_host")
    }
    #[cfg(target_os = "macos")]
    {
        // Refused before the attempt is journaled: a path that does not exist is a mistake in
        // the request, not an effect whose outcome could be unknown. The sandbox profile checks
        // the same paths again when it is built.
        let source = lease.area("source")?;
        for path in &spec.source_reads {
            bounded_fs::open_relative(&source, Path::new(path), true)
                .or_else(|_| bounded_fs::open_relative(&source, Path::new(path), false))
                .map_err(|_| "unsafe_command_source")?;
        }
        let dependencies = check.as_ref().map_or(&[][..], |c| c.dependencies);
        let ticket = j.prepare(id.clone(), a, dependencies, admission)?;
        if let Some(c) = &check {
            let mut value = serde_json::to_value(c.spec).map_err(|_| "invalid_check")?;
            value.sort_all_objects();
            j.artifacts().put(
                &serde_json::to_vec(&value).map_err(|_| "invalid_check")?,
                65536,
            )?;
        }
        // Admission persists running before directory setup and process creation.
        let dispatch = Admission {
            now_ms: crate::journal::now_ms()?,
            ..*admission
        };
        j.start(&ticket, &dispatch)?;
        let outcome = macos::run(
            j,
            &ticket,
            lease,
            spec,
            &executable,
            control.cancel,
            check.as_ref().map(|c| &c.spec.toolchain),
        );
        let mut result = match outcome {
            Ok(result) => result,
            Err(e) => {
                let _ = j.mark_unknown(&ticket, admission.now_ms);
                return Err(e);
            }
        };
        if candidate::read(lease)?.digest() != a.proposal.snapshot.as_str() {
            let _ = j.mark_unknown(&ticket, admission.now_ms);
            return Err("source_changed_during_command");
        }
        for stream in [&mut result.stdout, &mut result.stderr] {
            stream.withheld = stream.truncated
                || crate::snapshot::sensitive_bytes(&stream.bytes)
                || control
                    .secrets
                    .iter()
                    .any(|s| stream.bytes.windows(s.len()).any(|w| w == s));
            if stream.withheld {
                stream.bytes.clear();
            }
        }
        if let Some(c) = &check {
            let mut summary = crate::checks::classify(c.spec, &result);
            if let Err(code) = crate::checks::capture_build(lease, c.spec, &mut summary) {
                summary.status = crate::checks::Status::UnsupportedOutput;
                summary.diagnostics.push(code.into());
            }
            let bytes = serde_json::to_vec(&summary).map_err(|_| "invalid_check_summary")?;
            if crate::snapshot::sensitive_bytes(&bytes)
                || control
                    .secrets
                    .iter()
                    .any(|s| bytes.windows(s.len()).any(|w| w == s))
            {
                summary.status = crate::checks::Status::OutputIncomplete;
                summary.diagnostics = vec!["check_metadata_withheld".into()];
                summary.declarations = serde_json::Value::Null;
                summary.build_metadata = serde_json::Value::Null;
            }
            result.check = Some(summary);
            result.schema = "brainiac-check-result/v1";
        }
        let passed = result.exit_code == Some(0)
            && !result.timed_out
            && !result.cancelled
            && !result.stdout.truncated
            && !result.stderr.truncated
            && !result.stdout.withheld
            && !result.stderr.withheld
            && result
                .check
                .as_ref()
                .is_none_or(|c| c.status == crate::checks::Status::Passed);
        result.success = passed;
        let terminal = if result.cancelled {
            Outcome::Cancelled
        } else if passed {
            Outcome::Succeeded
        } else {
            Outcome::Failed
        };
        let metadata = evidence::Metadata {
            binding: evidence::Binding {
                candidate: a.proposal.snapshot.clone(),
                configuration: a.configuration.clone(),
                tool: a.tool.clone(),
            },
            attempt: id,
            producer: "native-command".into(),
            kind: evidence::Kind::Check,
            result: if passed {
                CheckResult::Passed
            } else {
                CheckResult::Failed
            },
        };
        let blob = evidence::record(
            j.artifacts(),
            metadata,
            serde_json::to_vec(&result)
                .map_err(|_| "invalid_command_result")?
                .as_slice(),
            &[],
        )?;
        let digest = Digest::try_from(blob.clone()).expect("SHA-256");
        if let Err(e) = j.finish(
            &ticket,
            terminal,
            &digest,
            dispatch.now_ms.saturating_add(result.elapsed_ms),
        ) {
            let _ = j.mark_unknown(&ticket, admission.now_ms);
            return Err(e);
        }
        result.evidence = Some(blob);
        Ok(result)
    }
}
#[cfg(target_os = "macos")]
mod macos {
    use super::*;
    use crate::journal::Ticket;
    use rustix::fs::{Mode, mkdirat};
    use std::{
        io::{self, Read},
        os::{
            fd::OwnedFd,
            unix::{
                net::UnixStream,
                process::{CommandExt, ExitStatusExt},
            },
        },
        process::{Child, Command, ExitStatus, Stdio},
        sync::atomic::Ordering,
        thread,
        time::{Duration, Instant},
    };
    struct Group {
        leader: Option<Child>,
        worker: Option<Child>,
    }
    impl Group {
        fn exited(&self) -> Result<bool> {
            let child = self.worker.as_ref().ok_or("missing_child")?;
            // SAFETY: zeroed siginfo_t is writable storage. WNOWAIT retains our
            // owned group leader, preventing PID reuse before group termination.
            let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
            let rc = unsafe {
                libc::waitid(
                    libc::P_PID,
                    child.id(),
                    &mut info,
                    libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
                )
            };
            if rc != 0 {
                return Err("process_wait_failed");
            }
            Ok(info.si_pid != 0)
        }
        fn stop(&mut self) -> Result<ExitStatus> {
            let leader = self.leader.as_mut().ok_or("missing_group_leader")?;
            let group_id = leader.id() as i32;
            // SAFETY: a trusted keeper remains alive in this owned group until
            // termination. We never reap the leader before sending the signal.
            // macOS killpg can return EPERM for a group containing only zombies.
            if unsafe { libc::killpg(leader.id() as i32, libc::SIGKILL) } != 0 {
                return Err("process_group_stop_failed");
            }
            let status = match self.worker.as_mut() {
                Some(child) => child.wait().map_err(|_| "process_wait_failed")?,
                None => leader.wait().map_err(|_| "process_wait_failed")?,
            };
            leader.wait().map_err(|_| "process_wait_failed")?;
            self.worker.take();
            self.leader.take();
            // The owned children are reaped. Never signal this numeric identity again.
            // Confirm descendant absence before claiming cancellation/completion.
            let drain = Instant::now() + Duration::from_secs(1);
            loop {
                // SAFETY: signal zero only observes group existence.
                if unsafe { libc::kill(-group_id, 0) } != 0
                    && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
                {
                    break;
                }
                if Instant::now() >= drain {
                    return Err("process_group_drain_unknown");
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Ok(status)
        }
    }
    impl Drop for Group {
        fn drop(&mut self) {
            if self.leader.is_some() {
                let _ = self.stop();
            }
        }
    }
    fn leaf(lease: &Lease, area: &str, name: &str) -> Result<PathBuf> {
        let root = lease.area(area)?;
        match mkdirat(&root, name, Mode::RWXU) {
            Ok(()) => (),
            Err(e) if e == rustix::io::Errno::EXIST => (),
            Err(_) => return Err("command_directory_failed"),
        }
        bounded_fs::open_relative(&root, Path::new(name), true)
            .map_err(|_| "unsafe_command_directory")?;
        Ok(lease.root.join(area).join(name))
    }
    fn quoted(path: &Path) -> Result<String> {
        let value = path.to_str().ok_or("unsupported_path_encoding")?;
        if value.chars().any(char::is_control) {
            return Err("unsafe_command_path");
        }
        Ok(format!(
            "\"{}\"",
            value.replace('\\', "\\\\").replace('"', "\\\"")
        ))
    }
    fn profile(
        lease: &Lease,
        spec: &CommandSpec,
        exe: &Path,
        build: &Path,
        scratch: &Path,
        toolchain: Option<&crate::toolchain::Toolchain>,
    ) -> Result<String> {
        let mut allowed = vec![exe.to_owned(), PathBuf::from("/dev/null")];
        allowed.extend(exe.ancestors().skip(1).map(Path::to_path_buf));
        for p in ["/", "/usr", "/private", "/private/var", "/private/var/db"] {
            allowed.push(p.into());
        }
        let mut extra_read = String::new();
        let mut extra_exec = String::new();
        if let Some(t) = toolchain {
            allowed.push(lease.root.join("source"));
            allowed.extend(lease.root.ancestors().map(Path::to_path_buf));
            for root in &t.read_roots {
                extra_read.push_str(&format!(
                    " ({} {})",
                    if root.is_dir() { "subpath" } else { "literal" },
                    quoted(root)?
                ));
                allowed.extend(root.ancestors().skip(1).map(Path::to_path_buf));
            }
            for tool in t.tools.values() {
                let path = tool
                    .path
                    .canonicalize()
                    .map_err(|_| "toolchain_unavailable")?;
                allowed.push(path.clone());
                allowed.extend(path.ancestors().skip(1).map(Path::to_path_buf));
                extra_exec.push_str(&format!(" (literal {})", quoted(&path)?));
            }
            extra_exec.push_str(&format!(
                " (subpath {}) (subpath {})",
                quoted(build)?,
                quoted(scratch)?
            ));
        }
        let literals = allowed
            .iter()
            .map(|p| quoted(p).map(|p| format!("(literal {p})")))
            .collect::<Result<Vec<_>>>()?
            .join(" ");
        let mut read = String::new();
        let root = lease.area("source")?;
        for path in &spec.source_reads {
            // Accept only existing, descriptor-checked files/directories.
            bounded_fs::open_relative(&root, Path::new(path), true)
                .or_else(|_| bounded_fs::open_relative(&root, Path::new(path), false))
                .map_err(|_| "unsafe_command_source")?;
            let p = lease.root.join("source").join(path);
            read.push_str(&format!(" (subpath {})", quoted(&p)?));
        }
        let build = quoted(build)?;
        let scratch = quoted(scratch)?;
        let exe = quoted(exe)?;
        Ok(format!(
            "(version 1)(allow default)(deny file-read-data)(deny file-write*)(deny network*)(deny process-exec)(allow process-exec (literal {exe}) {extra_exec})(allow file-read-data {literals} (subpath \"/System\") (subpath \"/usr/lib\") (subpath \"/private/var/db/dyld\") {read} {extra_read} (subpath {build}) (subpath {scratch}))(allow file-write* (subpath {build}) (subpath {scratch}))"
        ))
    }
    fn read_output(
        socket: &mut UnixStream,
        stream: &mut Stream,
        remaining: &mut usize,
    ) -> Result<()> {
        let mut bytes = [0u8; 8192];
        // Bound work per poll so a flood cannot starve deadline/cancellation.
        for _ in 0..8 {
            match socket.read(&mut bytes) {
                Ok(0) => break,
                Ok(n) => {
                    stream.observed = stream.observed.saturating_add(n as u64);
                    let keep = n.min(*remaining);
                    stream.bytes.extend_from_slice(&bytes[..keep]);
                    *remaining -= keep;
                    stream.truncated |= keep != n;
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => return Err("process_output_failed"),
            }
        }
        Ok(())
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn run(
        j: &mut Journal,
        ticket: &Ticket,
        lease: &Lease,
        spec: &CommandSpec,
        exe: &Path,
        cancel: &AtomicBool,
        toolchain: Option<&crate::toolchain::Toolchain>,
    ) -> Result<RunResult> {
        let build = leaf(lease, "build", &spec.build_directory)?;
        let scratch = leaf(lease, "scratch", &spec.scratch_directory)?;
        let policy = profile(lease, spec, exe, &build, &scratch, toolchain)?;
        let (mut stdout, out) = UnixStream::pair().map_err(|_| "process_pipe_failed")?;
        let (mut stderr, err) = UnixStream::pair().map_err(|_| "process_pipe_failed")?;
        stdout
            .set_nonblocking(true)
            .map_err(|_| "process_pipe_failed")?;
        stderr
            .set_nonblocking(true)
            .map_err(|_| "process_pipe_failed")?;
        let started = Instant::now();
        // A fixed trusted keeper pins the process group through worker exit.
        // No request-controlled arguments/environment reach this host process.
        let leader = Command::new("/bin/sleep")
            .arg("86400")
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .map_err(|_| "process_group_create_failed")?;
        let group_id = leader.id();
        let mut group = Group {
            leader: Some(leader),
            worker: None,
        };
        j.attach_external(ticket, &format!("process-group:{group_id}"))?;
        let source = lease.root.join("source");
        let child = Command::new("/usr/bin/sandbox-exec")
            .args(["-p", &policy])
            .arg(&spec.executable)
            .args(&spec.argv)
            .env_clear()
            .envs(&spec.env)
            .env("HOME", &scratch)
            .env("TMPDIR", &scratch)
            .env(
                "PATH",
                match toolchain {
                    Some(t) => t.path()?,
                    None => "/usr/bin:/bin".into(),
                },
            )
            .current_dir(if spec.cwd == "build" {
                &build
            } else if spec.cwd == "scratch" {
                &scratch
            } else {
                &source
            })
            .stdin(Stdio::null())
            .stdout(Stdio::from(OwnedFd::from(out)))
            .stderr(Stdio::from(OwnedFd::from(err)))
            .process_group(group_id as i32)
            .spawn()
            .map_err(|_| "process_spawn_failed")?;
        group.worker = Some(child);
        let mut result = RunResult {
            schema: "brainiac-command-result/v1",
            success: false,
            exit_code: None,
            signal: None,
            timed_out: false,
            cancelled: false,
            elapsed_ms: 0,
            stdout: Stream {
                bytes: vec![],
                observed: 0,
                truncated: false,
                withheld: false,
            },
            stderr: Stream {
                bytes: vec![],
                observed: 0,
                truncated: false,
                withheld: false,
            },
            evidence: None,
            check: None,
        };
        let mut remaining = spec.output_limit;
        loop {
            read_output(&mut stdout, &mut result.stdout, &mut remaining)?;
            read_output(&mut stderr, &mut result.stderr, &mut remaining)?;
            result.cancelled = cancel.load(Ordering::Acquire);
            result.timed_out = started.elapsed() >= Duration::from_millis(spec.timeout_ms);
            if result.cancelled || result.timed_out || group.exited()? {
                break;
            }
            thread::sleep(Duration::from_millis(2));
        }
        let status = group.stop()?;
        // Drain bytes already buffered after the reviewed process group stops.
        for _ in 0..64 {
            let before = result.stdout.observed + result.stderr.observed;
            read_output(&mut stdout, &mut result.stdout, &mut remaining)?;
            read_output(&mut stderr, &mut result.stderr, &mut remaining)?;
            if before == result.stdout.observed + result.stderr.observed {
                break;
            }
        }
        result.exit_code = status.code();
        result.signal = status.signal();
        result.elapsed_ms = started.elapsed().as_millis().min(u64::MAX as u128) as u64;
        Ok(result)
    }
}

pub(crate) static CLI_CANCEL: AtomicBool = AtomicBool::new(false);
#[cfg(target_os = "macos")]
pub(crate) struct Signals {
    interrupt: libc::sighandler_t,
    terminate: libc::sighandler_t,
}
#[cfg(target_os = "macos")]
extern "C" fn cancel_signal(_: libc::c_int) {
    CLI_CANCEL.store(true, std::sync::atomic::Ordering::Release);
}
#[cfg(target_os = "macos")]
impl Signals {
    pub(crate) fn install() -> Self {
        CLI_CANCEL.store(false, std::sync::atomic::Ordering::Release);
        // SAFETY: CLI-only, single signal-owner lifetime. Handler only sets a
        // lock-free atomic flag; no allocation, locks or process APIs.
        unsafe {
            Self {
                interrupt: libc::signal(
                    libc::SIGINT,
                    cancel_signal as *const () as libc::sighandler_t,
                ),
                terminate: libc::signal(
                    libc::SIGTERM,
                    cancel_signal as *const () as libc::sighandler_t,
                ),
            }
        }
    }
}
#[cfg(target_os = "macos")]
impl Drop for Signals {
    fn drop(&mut self) {
        // SAFETY: restores handlers owned by this single CLI invocation.
        unsafe {
            libc::signal(libc::SIGINT, self.interrupt);
            libc::signal(libc::SIGTERM, self.terminate);
        }
    }
}

/// Observe absence, never signal a potentially reused numeric group identity.
/// Valid only for the existing reviewed cooperative process-group contract.
pub(crate) fn reconcile_absent_group(j: &mut Journal, id: &AttemptId) -> Result<bool> {
    let a = j.attempt(id)?;
    let Some(group) = a
        .external_identity
        .as_deref()
        .and_then(|s| s.strip_prefix("process-group:"))
    else {
        return Ok(false);
    };
    let group: i32 = group.parse().map_err(|_| "invalid_process_identity")?;
    if group <= 1 {
        return Err("invalid_process_identity");
    }
    // SAFETY: signal zero only observes group existence; no process is signalled.
    let result = unsafe { libc::kill(-group, 0) };
    if result == 0 || std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH) {
        return Ok(false);
    }
    let action = j.action_for_attempt(id)?;
    let proof = evidence::record(
        j.artifacts(),
        evidence::Metadata {
            binding: evidence::Binding {
                candidate: action.proposal.snapshot,
                configuration: action.configuration,
                tool: action.tool,
            },
            attempt: id.clone(),
            producer: "native-process-reconciliation".into(),
            kind: evidence::Kind::Reconciliation,
            result: CheckResult::Failed,
        },
        br#"{"status":"cancelled","reason":"process_group_absent_result_unknown"}"#.as_slice(),
        &[],
    )?;
    j.reconcile(
        id,
        &crate::journal::Reconciliation {
            outcome: Outcome::Cancelled,
            evidence: &Digest::try_from(proof).expect("SHA-256"),
            external_identity: a.external_identity.as_deref(),
            quiescent: true,
        },
        crate::journal::now_ms()?,
    )?;
    Ok(true)
}
