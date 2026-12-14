# Debuggers, panics, crashes and hung processes

How to see inside a Rust process that misbehaves: the build settings a debugger needs,
`rust-gdb` and `rust-lldb`, panics and backtraces, what `panic = "abort"` changes, core
dumps, a process that hangs, record and replay with `rr`, async tasks, `dbg!`, and finding the
compiler release that introduced a regression.

Checked on 2026-11-30 against the Rust 1.100.0 sources (`src/etc/rust-gdb`,
`src/etc/rust-lldb`, `library/std/src/panic.rs`, `panicking.rs`, `rt.rs`,
`library/panic_abort`), the standard library documentation, the Cargo book, the rustc book,
the Reference, the GDB manual ("Rust"), the rr 5.10.0 sources and README, docs.rs for tokio
1.54.1 and console-subscriber 0.5.0, and the cargo-bisect-rustc guide. The Rust example was
built and run on the Rust Playground (stable 1.100.0, edition 2024) and is clean under Clippy.
**The debugger, `rr`, core-dump and shell commands were checked against their manuals and
were not executed**; the user runs them. Attaching to a process, changing `core_pattern` or a
resource limit, and installing a debugger are the machine owner's decisions.

## 1. Build so that a debugger can see

| Need | Setting | Why |
|---|---|---|
| Variables, types, stepping | `debug = "full"` (`2`, `true`); the `dev` default | Without type and variable information the debugger shows addresses and registers |
| File and line in backtraces and profiles, small binaries | `debug = "line-tables-only"` (Cargo 1.71 or later) | Line tables only: enough for a backtrace, not for `print` |
| Debug information outside the executable | `split-debuginfo = "packed"`: a `.dwp` next to the binary on Linux, `.dSYM` on macOS, `.pdb` on Windows MSVC (its default) | Ship a small binary and keep the debug file by build ID |
| Standard library frames with file and line | Any `debug` value other than `none` | Since Cargo 1.77 a profile that requests no debug information also gets `strip = "debuginfo"` by default (except on Windows, where 1.77.1 reverted it), which removes the line tables the prebuilt standard library carries |
| Standard library sources while stepping | The `rust-src` rustup component (the user installs it) | `rust-gdb` maps `/rustc/<commit hash>` to `<sysroot>/lib/rustlib/src/rust` |

A profile for debugging the optimised program, in the workspace root `Cargo.toml` (profiles
are read only there):

```toml
[profile.release-debug]
inherits = "release"        # same optimisation as what ships
debug = "full"              # types and variables, so `print` works
split-debuginfo = "packed"  # the executable stays the size of the release one
```

Build it with `cargo build --profile release-debug`; the output is in
`target/release-debug/`. `--release` and `--profile` are different selections of the same
thing: pass one of them.

**Build ID.** Debuggers and `debuginfod` match a core or a stripped binary to its debug file
by the GNU build ID note. Check that the binary has one (`readelf -n target/release/app`, look
for "Build ID"); whether the linker adds it by default depends on how the C toolchain that
links Rust was configured. `-C link-arg=-Wl,--build-id` in the repository's
`.cargo/config.toml` makes it explicit. Keep every shipped binary's debug file, indexed by
build ID, for as long as its cores can arrive.

**Symbol names.** Since Rust 1.97 symbols use the v0 mangling scheme (`_R...`), which also
encodes generic arguments. GDB and binutils demangle v0 through libiberty, which gained the
scheme in 2020 and 2021; `perf` gained a port of `rustc-demangle` in 2025 (present in Linux
6.16). A tool that prints raw `_R...` names is too old; `rustfilt` demangles text piped
through it. Details: `.claude/skills/rust-compiler-codegen-build/references/pipeline-and-reading-output.md`.

## 2. `rust-gdb` and `rust-lldb`

Both are shell scripts that rustup installs next to `rustc`. What they do in 1.100:

- **`rust-gdb`** starts `gdb` (or the program named by `RUST_GDB`) with the directory
  `<sysroot>/lib/rustlib/etc` on GDB's script path, adds that directory to
  `auto-load safe-path`, and sets `substitute-path /rustc/<commit hash>
  <sysroot>/lib/rustlib/src/rust`. The Python pretty-printers (`gdb_lookup.py`,
  `gdb_providers.py`) then show `Vec`, `String`, `HashMap`, `Option`, `Rc` and the other
  standard types by content instead of by raw fields.
- **`rust-lldb`** prefers an `lldb` shipped in `<sysroot>/lib/rustlib/<host>/bin/`, else the
  one on `PATH`, and runs `command script import` on `lldb_lookup.py` before the user's
  commands.
- Without the wrappers the printers can be loaded the same way by hand. Printers for your own
  types ship inside the binary with `#![debugger_visualizer(gdb_script_file = "printers.py")]`
  (Natvis files on `-windows-msvc` targets). The Reference notes that GDB does not load an
  embedded script until its location is on the auto-load safe path.

**Init files are code.** GDB runs `.gdbinit` files and auto-load scripts from directories on
its safe path. Do not widen the safe path to `/`, and open a core or binary of unknown origin
with `gdb -nx -iex 'set auto-load off'`.

Commands that are the same in spirit in both debuggers (not executed here; names from the
GDB and LLDB manuals):

| Task | GDB (`rust-gdb`) | LLDB (`rust-lldb`) |
|---|---|---|
| Break on a function | `break my_crate::book::apply` | `breakpoint set --name apply` (`b apply`) |
| Break on a line | `break src/book.rs:120` | `b src/book.rs:120` |
| Break on any panic | `break rust_panic` (see section 4) | `b rust_panic` |
| Locals of the frame | `info locals` | `frame variable` |
| One value | `print level.orders` | `frame variable level.orders` |
| Watch memory for a write | `watch -l book.best_bid.qty` | `watchpoint set variable book.best_bid.qty` |
| All threads' stacks | `thread apply all bt` | `thread backtrace all` |

What GDB's Rust support cannot do, from the GDB manual: no `if` or `match` in expressions,
no closures, no tuple expressions, no type inference for generics (write `f::<u32>`), no
method calls through traits, no operator overloading, no `Self`, and names from `use`
declarations are not available. A linespec is never relative to the current crate:
`break b::f` means function `f` in crate `b`. Print fields and call inherent methods; for
anything more, add a `Debug` print to the program.

## 3. Debugging optimised code

The release build is the program that fails. What makes it hard to debug, and what helps:

- **`<optimized out>`**: the value lives in a register that has since been reused, or was
  never materialised. Look one frame up, or at the value just before it was consumed. To keep
  one value alive temporarily, pass it through `std::hint::black_box`; remove that afterwards.
- **Inlined frames**: with debug information the debugger shows inlined calls as frames
  (GDB marks them), but you cannot set a breakpoint inside a function that has no code of its
  own. `#[inline(never)]` on the function under suspicion, for the investigation only.
- **Line numbers that jump** come from the optimiser moving and interleaving instructions of
  different source lines. Step by instruction (`stepi`, `x/8i $pc` in GDB) when the line
  view is confusing.
- **A bug that disappears in the dev profile** is a timing or optimisation-dependent bug:
  a data race in `unsafe` code, an uninitialised read, undefined behaviour. Run the same test
  under Miri and the sanitizers (`ub-detection.md`) before debugging the optimiser.
- **Overflow**: `overflow-checks` is on in `dev` and off in `release` by default, so
  arithmetic that panics in a test can wrap in production. A release-like profile with
  `overflow-checks = true` reproduces production code with the check.

## 4. Panics and backtraces

### What the environment variables do (std 1.100)

| Variable | Read by | Values |
|---|---|---|
| `RUST_BACKTRACE` | The default panic hook | `0`: no backtrace; `full`: every frame; any other value: a short backtrace; unset: none, except on platforms where std defaults to full |
| `RUST_LIB_BACKTRACE` | `std::backtrace::Backtrace::capture` | `0` disables capture, any other value enables it; when unset, `RUST_BACKTRACE` is consulted with the same rule; when both are unset, `capture` returns a disabled backtrace |

Both are read once and cached by std, so setting them at run time may have no effect.
`Backtrace::force_capture` ignores them. The std documentation calls capture "a quite
expensive runtime operation": never capture on a hot path; capture in error paths that are
already slow, and only when the environment asks for it. A short backtrace hides the frames
between std's markers `__rust_begin_short_backtrace` and `__rust_end_short_backtrace` (they
are visible in the symbol table of any 1.100 binary); `full` shows them.

File and line in a backtrace need line tables (section 1). Without them a backtrace has
function names only; with a stripped symbol table it has addresses only, which
`addr2line -e <unstripped binary or debug file>` turns back into lines.

### A panic hook that reports and still behaves normally

The hook runs on the panicking thread before unwinding or aborting, with both panic
strategies (`std::panic::set_hook`). It is the place to count panics, write one structured
line, and flush whatever must not be lost.

```rust
//! A panic hook that writes one structured line per panic and then runs the
//! previous hook, so the usual message and the backtrace (if requested) still appear.
#![forbid(unsafe_code)]

use std::backtrace::{Backtrace, BacktraceStatus};
use std::io::Write;
use std::panic::{self, PanicHookInfo};
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;

/// Panics seen by the hook; exported as a metric in a real service.
static PANICS: AtomicU64 = AtomicU64::new(0);

fn install_panic_report() {
    let previous = panic::take_hook();
    panic::set_hook(Box::new(move |info: &PanicHookInfo<'_>| {
        PANICS.fetch_add(1, Ordering::Relaxed);
        let thread = thread::current();
        let name = thread.name().unwrap_or("<unnamed>");
        let message = info.payload_as_str().unwrap_or("<non-string payload>");
        let location = info
            .location()
            .map_or_else(|| "<unknown>".to_owned(), ToString::to_string);
        // `capture` honours RUST_LIB_BACKTRACE and RUST_BACKTRACE; it is cheap when
        // both are unset, and expensive when it really walks the stack.
        let backtrace = Backtrace::capture();
        let frames = match backtrace.status() {
            BacktraceStatus::Captured => "captured",
            BacktraceStatus::Disabled => "disabled",
            _ => "unsupported",
        };
        // One write of one line: lines from two panicking threads do not interleave.
        let line = format!(
            "panic thread={name} location={location} backtrace={frames} message={message:?}\n"
        );
        // A failed write to stderr has nowhere to be reported from inside a panic hook.
        let _ignored = std::io::stderr().lock().write_all(line.as_bytes());
        previous(info);
    }));
}

fn parse_quantity(text: &str) -> u32 {
    text.parse().expect("quantity was validated by the gateway")
}

fn main() -> ExitCode {
    install_panic_report();

    let worker = thread::Builder::new()
        .name("order-worker".to_owned())
        .spawn(|| parse_quantity("12x"))
        .expect("the thread can be spawned");

    // With `panic = "unwind"` the panic ends only this thread; `join` reports it.
    let outcome = worker.join();
    assert!(outcome.is_err());
    assert_eq!(PANICS.load(Ordering::Relaxed), 1);
    println!("worker panicked; the process keeps running and decides what to do");
    ExitCode::SUCCESS
}
```

Output on the Playground (stderr, then stdout):

```text
panic thread=order-worker location=src/main.rs:44:18 backtrace=disabled message="quantity was validated by the gateway: ParseIntError { kind: InvalidDigit }"

thread 'order-worker' (41) panicked at src/main.rs:44:18:
quantity was validated by the gateway: ParseIntError { kind: InvalidDigit }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
worker panicked; the process keeps running and decides what to do
```

Notes on the example: `PanicHookInfo::payload_as_str` is stable since 1.91; the `format!`
allocates, which is acceptable in a hook (a panic is already the slow path); `set_hook`
panics if called from a panicking thread, so install the hook at start-up; the error message
of the `expect` names the broken assumption, as `.claude/rules/rust/error-handling.md` asks.

### `panic = "unwind"` against `panic = "abort"`

| | `unwind` (default on the usual targets) | `abort` |
|---|---|---|
| Panic in the main thread | Unwinds, runs destructors, process exits with status 101 (`rt.rs`) | Hook runs, then `std::process::abort`, which is `libc::abort()` on Unix: `SIGABRT` |
| Panic in another thread | Only that thread ends; `JoinHandle::join` returns `Err`; a `std::sync::Mutex` it held is poisoned | The whole process ends |
| Tokio task that panics | The `JoinHandle` resolves to a `JoinError` | The whole process ends |
| `catch_unwind` | Catches it | Catches nothing |
| Destructors, `BufWriter` flushes, `tracing-appender` guards | Run during unwinding | Do not run: buffered logs are lost unless the hook flushes them |
| Core dump | None from an ordinary panic | Yes, from `SIGABRT`, if core dumps are enabled (section 5) |
| Tests and benchmarks | | Cargo ignores `panic` for tests, benchmarks, build scripts and procedural macros: the test harness needs unwinding |

Independent of the strategy: a **stack overflow** in a thread whose guard page is hit prints
"thread '…' has overflowed its stack" and aborts the process (`stack_overflow.rs`), and a
panic inside the panic hook aborts with "thread panicked while processing panic"
(`panicking.rs`): keep the hook simple. A panic in a destructor that runs during unwinding
is covered by `.claude/rules/rust/error-handling.md`.

**Stopping in the debugger on a panic.** std keeps a function named `rust_panic`, marked
`#[inline(never)]`, whose comment says it exists for breakpoints; in a 1.100 binary its
symbol demangles to `__rustc::rust_panic` (the `rustc_std_internal_symbol` attribute gives
it a fixed suffix). `break rust_panic` relies on GDB matching the name in any namespace; if
your GDB does not find it, `rbreak rust_panic$` matches by regular expression. The panic
handler itself is `std::panicking::panic_handler` in 1.100 (older material names
`begin_panic_handler`). With `panic = "abort"` no breakpoint is needed: the debugger stops on
`SIGABRT`.

## 5. Core dumps

A core is written when the process dies on a signal whose default action dumps core
(`SIGABRT`, `SIGSEGV`, `SIGBUS`, `SIGILL`, ...), the soft `RLIMIT_CORE` is not zero, and
`/proc/sys/kernel/core_pattern` names a file or a program that accepts it (core(5)). When
`core_pattern` starts with `|`, the kernel pipes the core to that program and the limit is
not applied to it. Both settings are the machine owner's. What matters for Rust:

- **A panic produces a core when it aborts**: always with `panic = "abort"`, and under
  `unwind` when the panic cannot unwind (it would leave an `extern "C"` function, or it
  happens inside the panic hook), or when a hook calls `std::process::abort()` after
  reporting. A panic that unwinds out of the main thread exits with status 101 and leaves
  nothing to open.
- **systemd-coredump.** On distributions that pipe `core_pattern` to it, the user lists and
  opens cores with `coredumpctl list`, `coredumpctl info <pid>` and
  `coredumpctl debug <pid>`; `--debugger=rust-gdb` (or `SYSTEMD_DEBUGGER`) picks the wrapper
  with the pretty-printers (coredumpctl(1)).
- **Opening a core by hand:** `rust-gdb target/release/app core.12345`, then
  `thread apply all bt` first: the thread that crashed is often the victim of another.
- **The binary must be the one that crashed**, with its debug file. A rebuilt binary has
  different addresses; match by build ID (section 1).
- **A container** writes cores according to the host's `core_pattern`; with
  systemd-coredump they land on the host.

## 6. A process that hangs, spins or stalls

Take every thread's stack, twice, a few seconds apart (not executed here):

```bash
rust-gdb -q -batch -ex 'thread apply all bt' -p <pid> > stacks.1.txt
eu-stack -p <pid> > stacks.2.txt      # elfutils, without GDB
```

Attaching stops the process for as long as it takes. Reading Rust stacks:

| What the stack shows | Likely meaning |
|---|---|
| Tokio workers in `epoll_wait` (through mio) or parked on a futex | Idle workers: normal |
| One worker inside your code in a blocking call (`std::fs`, `std::net`, `std::thread::sleep`, a synchronous client) | A blocked executor thread: tasks on it are not polled (`.claude/skills/rust-async-io-networking/references/tokio-runtime.md`) |
| Several threads in std's futex mutex (`lock_contended`) waiting, one thread holding the same lock in your code | Contention or a lock held across slow work; identical on both snapshots means a deadlock |
| A thread inside the same loop on both snapshots, no system call | A livelock or a spin without progress |
| Threads in `pthread_join` or `Condvar::wait` | Waiting on something that will not come: check the other side |

Deadlock analysis with lock orders, `parking_lot`'s deadlock detector and the race tools
belongs to `.claude/skills/rust-lock-free-concurrency/references/verification.md`.

## 7. Record and replay with `rr`

`rr` 5.10.0 (2026-10-15, MIT licence) records a tree of Linux processes and replays the
recording deterministically under GDB, with efficient reverse execution. It works on Rust
binaries as on any other; what the README requires:

- Linux 4.7 or later; an Intel CPU from Nehalem on, certain AMD Zen processors (the project's
  wiki lists them), or certain AArch64 cores (Neoverse N1, Apple M-series);
- hardware performance counters, so a virtual machine works only if it virtualises the PMU
  ("some configurations" of VMware, KVM, AWS and GCP; none of Xen);
- access to those counters through `perf_event_paranoid` or the capabilities that override
  it; the value rr needs depends on the rr and kernel versions, and the rr wiki states it.
  Before promising a recording, the user checks that the counter rr uses can be opened on the
  machine (the wiki gives the `perf stat` test per CPU vendor).

Rust-specific use (not executed here):

```bash
rr record ./target/debug/feed_replay --input gap_case.pcap
rr replay -d rust-gdb            # -d/--debugger: use rust-gdb, so the printers load
```

```gdb
continue                          # run to the panic or the wrong output
watch -l book.best_bid.qty        # the value that is wrong (field access; see the limits in section 2)
reverse-continue                  # back to the instruction that last wrote it
```

- **Tests**: `cargo test --no-run` builds the test binary without running it; its path is
  in the `executable` field of `cargo test --no-run --message-format=json` (Cargo book,
  "External tools"). Record that binary with the test's name as filter:
  `rr record <path> <test_name> --exact`.
- **Intermittent failures**: `rr record --chaos` randomises scheduling decisions; loop until
  a recording fails, then replay that one as often as needed.
- **Limits**: rr runs all threads on one core, so a parallel program is serialised and a race
  that needs two cores at the same instant may not occur; weak-memory effects never occur.
  Lock-free bugs need the tools in the concurrency skill.

## 8. Async tasks

A native stack trace of an async program shows the executor and the `poll` call chain of
the task being polled at that instant; it says nothing about tasks that are waiting. Two
tools see the tasks themselves:

- **tokio-console** (CLI 0.1.14, `console-subscriber` 0.5.0): live tasks with poll times
  and wake counts, and lint warnings its README lists (`self-wakes`, `lost-waker`,
  `never-yielded`, `auto-boxed-future`, `large-future`). It needs Tokio's `tracing`
  feature, the `tokio_unstable` cfg (`rustflags = ["--cfg", "tokio_unstable"]` in
  `.cargo/config.toml`), and `console_subscriber::init()` or `ConsoleLayer::builder()` in
  the program. `Builder::with_default_env` reads `TOKIO_CONSOLE_BIND` (default
  `127.0.0.1:6669`), `TOKIO_CONSOLE_RETENTION` (default one hour of completed tasks),
  `TOKIO_CONSOLE_PUBLISH_INTERVAL` (default one second) and `TOKIO_CONSOLE_RECORD_PATH`. It
  records trace events for every task: a diagnostic build, not the production build of a
  latency-critical service.
- **Task dumps** (`Handle::dump`, Tokio 1.54.1): a snapshot of every task's await chain,
  printed as a tree of async functions with file and line. Requirements from its
  documentation: the `tokio_unstable` cfg and Tokio's `taskdump` feature; Linux on `aarch64`,
  `x86`, `x86_64` or `s390x`; no split debug information (`split-debuginfo = "off"`). The
  feature costs almost nothing until used; calling `dump` is expensive (workers pause and
  every task is polled again in a tracing mode), it may never finish if a worker is blocked
  for more than 250 ms, so wrap it in a time-out, and tasks inside local executors such as
  `FuturesUnordered` or `LocalSet` may be missing. Trigger it from an admin endpoint or a
  signal handler task, not on a schedule.

Runtime metrics, poll-time histograms and watchdogs for blocked workers are in
`.claude/skills/rust-async-io-networking/references/tokio-runtime.md` (section 9).

## 9. `dbg!`, test output and macro expansion

- `dbg!(expr)` prints file, line, column, the expression text and its `Debug` value to
  stderr, and returns the value (it moves it; pass `&x` to keep ownership). It works the same
  in release builds, and its output format is documented as unstable. Clippy's `dbg_macro`
  (group `restriction`, off by default) finds the ones left behind; a repository can deny it
  in `[lints]`.
- Each `dbg!` takes the stderr lock and writes: on a hot path it is a system call per use and
  a lock shared with every other thread that writes to stderr.
- libtest captures test output: `cargo test -- --no-capture` (the spelling since Rust 1.88;
  `--nocapture` is a deprecated alias) shows it while tests run, `--show-output` after they
  finish.
- What a macro or a derive generated: `cargo expand`
  (`.claude/skills/rust-compiler-codegen-build/references/pipeline-and-reading-output.md`).

## 10. Which compiler release broke it: `cargo-bisect-rustc`

`cargo-bisect-rustc` (0.6.12) downloads nightly toolchains, then the CI builds of individual
merged pull requests, and bisects between a good and a bad point. From its guide:

- `cargo bisect-rustc --start=2026-08-01 --end=2026-11-20` bisects by nightly date; start and
  end should both be given, because finding them automatically is slow.
- `--regress` selects what "bad" means: `error` (default: the start succeeds and the end
  fails), `success` (find a fix), `ice`, `non-ice`, `non-error`.
- By default it runs `cargo build`; arguments after `--` replace the command
  (`-- test --test mytest`). `--script ./check.sh` runs a script that exits 0 for good and
  non-zero for bad.
- The Rust project keeps the builds of every merged pull request for the last 167 days; a
  regression inside a rollup is bisected further on `x86_64-unknown-linux-gnu` only.

A performance regression across compiler versions can be bisected with a script that builds,
runs the benchmark several times and exits non-zero above a threshold. Choose the threshold
from the measured noise (`benchmarking.md`): a noisy script sends the bisection the wrong way
at the first misclassified step. An instruction-count benchmark makes the best script. For a
regression in the repository's own history the same script works with `git bisect run`; git
commands are the user's to run.

## Sources

- Rust 1.100.0 sources: `src/etc/rust-gdb`, `src/etc/rust-lldb`, `src/etc/` printer
  modules, `library/std/src/panic.rs` (`get_backtrace_style`), `library/std/src/panicking.rs`
  (`rust_panic`, `panic_handler`, the default hook), `library/std/src/rt.rs`,
  `library/panic_abort/src/lib.rs`, `library/std/src/sys/pal/unix/mod.rs`,
  `library/std/src/sys/pal/unix/stack_overflow.rs`, `library/std/src/sys/sync/mutex/futex.rs`.
- doc.rust-lang.org: `std::backtrace`, `std::panic::set_hook`, `PanicHookInfo`,
  `std::macro.dbg`; Cargo book "Profiles"; rustc book "Codegen options" and "Tests"
  (`--no-capture`); the Reference, "Debugger attributes"; Rust blog posts for 1.77.0
  (default `strip = "debuginfo"`), 1.79.0 (standard library with frame pointers) and
  "Switching to Rust's own mangling scheme on nightly" (2025-11-20).
- GDB manual, "Rust" (onlinedocs, current); libiberty `rust-demangle.c` history on the
  gdb-patches list (January 2021); the Linux perf `demangle-rust-v0` patches (2025).
- rr: README and `src/ReplayCommand.cc` (master), release 5.10.0.
- docs.rs: tokio 1.54.1 `runtime::Handle::dump`; console-subscriber 0.5.0 crate page and
  `Builder`.
- cargo-bisect-rustc guide, "Usage"; crates.io for versions.
- Clippy source: `clippy_lints/src/dbg_macro.rs`.
- man7.org: core(5); systemd: coredumpctl(1).
