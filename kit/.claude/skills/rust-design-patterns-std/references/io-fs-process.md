# `std::io`, `std::fs` and `std::process`: contracts, buffering and pitfalls

What the standard library's I/O traits promise, where buffering helps and where it loses data,
how to write a file so that a crash leaves it whole, and how child processes are started and
reaped. Rust 1.100. Sources: the pages of `Read`, `Write`, `BufReader`, `BufWriter`,
`LineWriter`, `Stdout`, `io::copy`, `std::fs` (including its TOCTOU section), `File`,
`fs::rename`, `fs::copy`, `fs::remove_dir_all`, `fs::read_dir`, `fs::canonicalize`, `Command`,
`Child` and `process::exit`; the 1.100.1 source of `std/src/io/stdio.rs` and
`alloc/src/io/buffered/bufwriter.rs`; the Linux man pages `rename(2)` and `fsync(2)`.

## The `Read` and `Write` contracts

- **`read` may return fewer bytes than asked**, and 0 means end of stream (or an empty
  buffer). `read_exact` loops until the buffer is full or fails with `UnexpectedEof`.
- **`write` may write fewer bytes than given.** `write_all` loops; calling `write` once and
  ignoring the count loses data. Clippy's `unused_io_amount` (group `correctness`, deny by
  default) rejects the most common form.
- **`ErrorKind::Interrupted` means "try again"**; `read_exact`, `write_all`, `read_to_end` and
  `io::copy` retry it for you, a hand-written loop must too.
- **Vectored I/O** (`read_vectored`, `write_vectored`, stable since 1.36) passes several buffers
  in one call. The default implementation uses only the first non-empty buffer, so it gains
  nothing unless the type overrides it; `is_read_vectored`, `is_write_vectored` and
  `write_all_vectored` are still nightly-only in 1.100. Use it to send a header and a payload
  without copying them together, on a type that implements it (`File` on Unix calls `readv`
  and `writev` in the 1.100.1 source).
- **Bound what you read from outside**: `read_to_end` and `read_to_string` grow without limit;
  `reader.take(n)` caps them (`.claude/rules/rust/security.md`).

## Buffering

| Type | What it does | Watch out for |
|---|---|---|
| `BufReader<R>` | Reads in chunks into an internal buffer, "currently 8 KiB" | Dropping it discards what it read ahead; two `BufReader`s on one stream lose data; `seek` always empties the buffer, `seek_relative` (1.53) keeps it when it can |
| `BufWriter<W>` | Collects small writes into one larger write, "currently 8 KiB" | Dropping it flushes but **ignores errors** (its documentation; the source comment says "dtors should not panic, so we ignore a failed flush"). Call `flush`, or `into_inner` and handle the `IntoInnerError` |
| `LineWriter<W>` | Flushes at each newline | A write per line is a system call per line |
| `Stdout` | A handle to one global buffer behind a lock (its documentation) | Documented as line-buffered when connected to a terminal. The 1.100.1 source uses a `LineWriter` in every case (a FIXME there says it should depend on whether stdout is a terminal), so piped output is not block-buffered either |

Consequences:

- **For bulk output to stdout**, take the lock once (`io::stdout().lock()`) and wrap it in a
  `BufWriter`; flush at the end and check the result.
- **`print!` and `println!` panic if the write fails** (the `print_to` function in the 1.100.1
  source: "failed printing to stdout"). A program whose output may go to a pipe or a file that
  can fail writes through a handle with `writeln!` and handles the `Err`.
- **`BufReader` gives no benefit over an in-memory source** (`&[u8]`, `Vec<u8>`) and little for
  one large read: it helps many small reads.
- **`io::copy` on Linux may use `copy_file_range(2)`, `sendfile(2)` or `splice(2)`** to move
  data between file descriptors without passing it through user space (its documentation,
  which adds that this may change). `fs::copy` on Linux tries `copy_file_range` too.

## Files: durability and races

- **Dropping a `File` closes it and ignores close errors** (the `File` documentation); data
  may still be in the page cache. `sync_all` flushes data and metadata, `sync_data` the data
  and only the metadata needed to read it back; both block until the device reports
  completion (`fsync(2)`), so their time is the storage device's: never on a hot path.
- **`fsync` on a file does not make its directory entry durable.** `fsync(2)` says an explicit
  `fsync` on the directory is also needed. On Unix, `File::open(dir)?.sync_all()` does it.
- **`fs::rename` replaces an existing target** (its documentation). On Linux, `rename(2)`
  replaces it atomically, so a reader sees the old file or the new one. The `std::fs::rename`
  page itself does not promise atomicity and describes platform differences.
- **`fs::copy` overwrites the destination** and copies permission bits (its documentation).
- **Check-then-act is a race** (the `std::fs` page's TOCTOU section). Use `File::create_new`
  (1.77) or `OpenOptions::create_new` instead of "if it does not exist, create it"; keep a
  file open while working on it; `remove_dir_all` protects against symbolic-link races "on
  most platforms", and its page lists the exceptions.
- **`read_dir` order is unspecified** and can change between calls: sort if order matters.
- **`File::lock`, `lock_shared`, `try_lock` and `unlock`** (1.89) take advisory whole-file locks.

The atomic-replace sequence, with every error reported, in the program below: write a
temporary file in the same directory, `sync_all`, `rename` over the target, `sync_all` on the
directory.

## Processes

- **`Command` runs no shell.** Each `.arg()` reaches the program as one argument; quotes,
  globs and variables mean nothing (its documentation). Never build `sh -c` with input.
- **On Windows, `cmd.exe` and `.bat` files parse arguments their own way**; `Command`'s page
  calls them "vulnerable to malicious input", and for batch files std escapes for `cmd.exe` and
  refuses arguments it cannot escape safely.
- **`PATH` lookup differs by platform**: on Unix the child's `PATH` is searched; on Windows std
  resolves the program before spawning and searches several locations. Use an absolute path
  for anything security-relevant.
- **`output()` collects all of stdout and stderr in memory** before returning; for large or
  endless output, spawn with `Stdio::piped()` and read as it comes. Read both pipes (or send
  one to `Stdio::null()`): a child writing to a full pipe blocks until someone reads
  (`pipe(7)`), so a parent that waits on one pipe while the child fills the other deadlocks.
- **A `Child` is not waited for when dropped** (the `Child` documentation): it keeps running,
  and on Unix an exited child that nobody waits for stays a zombie and holds a process id.
  Clippy's `zombie_processes` (group `suspicious`, on by default) flags some spawned children
  that are never waited for; its own description says it is conservative when the child is
  stored in a variable. `wait` closes the child's stdin first, which prevents a common deadlock.
- **`process::exit` runs no destructors** on any thread (its documentation): `BufWriter`s are
  not flushed and temporary files are not removed. Return `ExitCode` or `Result` from `main`.

## The example

Built and run on the Rust Playground (stable 1.100.1, debug and release), clean under Clippy
and rustfmt. Miri stops at the directory `fsync`, which it reports as an unsupported
operation; the program has no `unsafe`.

```rust
#![forbid(unsafe_code)]

use std::error::Error;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::path::Path;
use std::process::{Command, ExitCode};

const CHILD_FLAG: &str = "R9_EXAMPLE_CHILD";

/// Replaces `dir/name` with `contents`. On Linux, `rename(2)` replaces the name atomically,
/// so a reader sees the old file or the new one, never a partial one, and after the two
/// syncs the new one survives a crash.
fn replace_file(dir: &Path, name: &str, contents: &[u8]) -> io::Result<()> {
    let target = dir.join(name);
    let temporary = dir.join(format!("{name}.tmp"));
    let mut file = File::create(&temporary)?;
    file.write_all(contents)?;
    file.sync_all()?; // the data is on disk before the name points at it
    fs::rename(&temporary, &target)?;
    #[cfg(unix)]
    File::open(dir)?.sync_all()?; // fsync(2): the directory entry needs its own sync
    Ok(())
}

/// Writes `count` lines through a buffer and reports any error, including the last flush.
fn write_lines(path: &Path, count: u32) -> io::Result<()> {
    let mut out = BufWriter::new(File::create(path)?);
    for n in 0..count {
        writeln!(out, "tick {n}")?;
    }
    // Dropping a `BufWriter` flushes but ignores errors: take the file back explicitly.
    let file = out.into_inner().map_err(io::IntoInnerError::into_error)?;
    file.sync_data()
}

/// Counts lines with one reused buffer instead of a `String` per line.
fn count_ticks(path: &Path) -> io::Result<usize> {
    let mut reader = BufReader::new(File::open(path)?);
    let mut line = String::new();
    let mut ticks = 0;
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            return Ok(ticks);
        }
        if line.starts_with("tick ") {
            ticks += 1;
        }
    }
}

/// The child's side: one locked handle for all writes, errors reported, a chosen status.
fn child() -> ExitCode {
    let mut out = io::stdout().lock();
    if writeln!(out, "child ready")
        .and_then(|()| out.flush())
        .is_err()
    {
        return ExitCode::from(1);
    }
    ExitCode::from(3)
}

fn parent() -> Result<(), Box<dyn Error>> {
    let dir = std::env::temp_dir().join(format!("r9-example-{}", std::process::id()));
    fs::create_dir_all(&dir)?;

    replace_file(&dir, "limits.cfg", b"max_qty=500\n")?;
    replace_file(&dir, "limits.cfg", b"max_qty=900\n")?;
    let limits = fs::read_to_string(dir.join("limits.cfg"))?;
    assert_eq!(limits, "max_qty=900\n");

    let ticks = dir.join("ticks.log");
    write_lines(&ticks, 1_000)?;
    let ticks_read = count_ticks(&ticks)?;
    assert_eq!(ticks_read, 1_000);

    // No shell is involved: the program and each argument are passed as they are.
    let output = Command::new(std::env::current_exe()?)
        .env(CHILD_FLAG, "1")
        .output()?;
    assert_eq!(output.status.code(), Some(3));
    assert_eq!(String::from_utf8(output.stdout)?, "child ready\n");

    fs::remove_dir_all(&dir)?;
    Ok(())
}

fn main() -> Result<ExitCode, Box<dyn Error>> {
    if std::env::var_os(CHILD_FLAG).is_some() {
        return Ok(child());
    }
    parent()?;
    Ok(ExitCode::SUCCESS)
}
```

The program runs itself as the child, selected by an environment variable it sets only for the
child, so the example needs no other program on the machine.

## On a hot path

- **No file, socket or stdout write on a latency-critical thread.** Each is a system call that
  can block (the kernel's page cache, a full pipe, a slow terminal, a lock shared with every
  other `Stdout` user). Copy the record into a preallocated queue and let another thread write
  (`references/low-latency-architecture.md`;
  `.claude/skills/rust-data-messaging/references/off-the-hot-thread.md`).
- **Never `sync_all` on the hot thread**; durability is a design decision per write path, made
  off the critical path and written down.
- **Count system calls rather than guess**: `strace -c -f` or `perf trace -s` on Linux, run by
  the user (`.claude/skills/rust-debugging-profiling-observability/SKILL.md`).
- **Reuse buffers**: one `String` for `read_line`, one `Vec<u8>` for `read_to_end` with `clear`
  between uses, as the example does.
