---
name: rust-debugging-profiling-observability
description: Debugging, profiling and observability for Rust services with latency budgets - rust-gdb and rust-lldb with their pretty-printers, debug information settings, debugging optimised code, panics and backtraces (RUST_BACKTRACE, panic hooks, what panic = "abort" changes), core dumps, hung processes, rr record and replay, tokio-console and task dumps, dbg!, cargo-bisect-rustc; Miri in depth (what it checks, its flags and limits), the nightly sanitizers including RealtimeSanitizer, cargo-careful and Valgrind with Rust's allocators; perf with frame pointers, DWARF and v0 symbol names, flame graphs with cargo-flamegraph, inferno, samply and hotspot, off-CPU time, heap profilers (heaptrack, dhat, jemalloc profiling, bytehound status), cargo-instruments; uprobes and static probes on Rust binaries with bpftrace, bcc, aya and libbpf-rs; criterion, divan and gungraun (formerly iai-callgrind), black_box, benchmark hygiene and a statistical comparison for CI gates; clocks (Instant, quanta, a checked TSC clock), the hdrhistogram crate, a non-allocating latency recorder, coordinated omission and an open-loop load generator; low-overhead telemetry with tracing and tracing-appender, log, ftlog, defmt, metrics and its Prometheus exporter, the prometheus crates, OpenTelemetry with tracing-opentelemetry, and StatsD through cadence. Use when a Rust program crashes, hangs, panics, misbehaves only in release, or is slower than its budget; when choosing or reviewing how a hot path is measured, benchmarked, logged, traced or exported; or when setting up profiling, sanitizer, Miri or benchmark jobs in CI.
---

# Rust debugging, profiling and observability

How to see what a Rust program does: in a debugger, after a crash, under a profiler, through
the kernel's tracing, in a benchmark, in a latency histogram, and in the logs, metrics and
traces it exports, without the seeing changing what is seen. Depth is in the files under
`references/`; this page is the map and the rules.

Facts were checked on 2026-11-30 against primary documentation for Rust 1.100.0 (Rust
1.100.1 was released on 2026-11-27) and the tool and crate versions named in each file, and
re-checked on 2026-12-07 with the Playground's stable 1.100.1. Eleven Rust programs were built and run on
the Rust Playground with stable 1.100.0 and are clean under Clippy; the ones with `unsafe`
were run under Miri, and the two that it cannot run whole (an inline-assembly intrinsic, a
program too long for the Playground's Miri) say so next to them. Crates the Playground
lacks (criterion, divan, gungraun, aya, `probe`) appear in examples or prose checked name by
name against docs.rs, marked as not compiled. **Debugger, profiler, tracing and shell commands were checked against their
manuals and not executed.**

Before acting: the repo's own profiles, harnesses, telemetry crates and `rust-version` win
(`.claude/brainiac/BRAINIAC.md`). Changing a profile or adding frame pointers to the shipped
build is a performance change with its own measurement (`.claude/rules/rust/performance.md`).
Installing a debugger, a profiler, nightly or a Rust component, changing `perf_event_paranoid`,
`core_pattern` or a resource limit, attaching to a process and loading BPF programs are the
user's or the machine owner's actions: describe them, the user runs them. Before a
`cargo +nightly` command (Miri, sanitizers), check `rustup toolchain list` and run it with
`RUSTUP_AUTO_INSTALL=0`: since rustup 1.28.1 it otherwise installs a missing toolchain by itself.

## Which file to read

| Question | File |
|---|---|
| Which debug settings, `rust-gdb`/`rust-lldb`, debugging the release build, `RUST_BACKTRACE`, panic hooks, `unwind` against `abort`, core dumps, a hung process, `rr`, async tasks, `dbg!`, which compiler release broke it | `references/debuggers-and-crashes.md` |
| Is this `unsafe` code sound on the paths tested? Miri, ASan, TSan, MSan, RealtimeSanitizer, cargo-careful, Valgrind | `references/ub-detection.md` |
| Where does the CPU time go? perf with Rust, frame pointers, flame graphs, samply, hotspot, off-CPU, macOS and Windows, heap profilers | `references/profiling.md` |
| What happened to one slow request? uprobes on Rust symbols, bpftrace, bcc, static probes, aya, libbpf-rs | `references/ebpf-and-tracing.md` |
| Is the change faster? criterion, divan, gungraun, `black_box`, hygiene, a bootstrap comparison, CI gates | `references/benchmarking.md` |
| How long does it really take? Clocks and their cost, HDR histograms, a recorder for a hot thread, coordinated omission, an open-loop generator | `references/latency-measurement.md` |
| How to log, count and trace without slowing the hot path; what each telemetry crate does underneath | `references/logging-and-telemetry.md` |
| Where to start for a given symptom; the review checklist | `references/playbook-and-review.md` |

Related subjects elsewhere in the kit:

| Subject | Where |
|---|---|
| The short method, the cost tables and the jitter checklist | `.claude/skills/advanced-rust-engineering/references/performance-tuning.md`, `low-latency-and-tail.md`, `testing-and-verification.md` |
| Profiles, flags, reading assembly, PGO | `.claude/skills/rust-compiler-codegen-build/SKILL.md` |
| Allocation on the hot path, the counting allocator test | `.claude/skills/rust-memory-allocators/references/hidden-allocations.md` |
| loom, shuttle, false sharing and `perf c2c` | `.claude/skills/rust-lock-free-concurrency/references/verification.md`, `false-sharing.md` |
| Tokio runtime metrics, system calls per message | `.claude/skills/rust-async-io-networking/references/tokio-runtime.md`, `measuring-and-review.md` |

## What observing costs on a hot path

- **A system call.** A log line written from the hot thread, a `dbg!`, a UDP metric packet, a
  blocking send into a full queue. Each is a kernel entry, and a blocking one adds the
  scheduler's delay.
- **A shared lock or cache line.** Every `Stdout` handle shares one buffer behind a mutex; a
  counter incremented by every thread moves its cache line between cores on every increment.
- **Allocation and formatting.** `format!`, `Debug` dumps, `#[instrument]` recording every
  argument, a `Vec` per line in a non-blocking writer.
- **A trap.** A uprobe on a function called per message; a uretprobe on every return.
- **The clock itself.** Two timestamps per sample; 24 ns each for `Instant::now()` on the
  Playground machine, and about the same for a fenced TSC read there.
- **The measurement's own blind spot.** A closed-loop client hides stalls; a mean hides the
  tail; a profile of an unrepresentative build describes another program.

## Rules

**Build so that it can be seen**

- **Ship line tables or keep the debug file by build ID.** `debug = "line-tables-only"`, or
  `split-debuginfo = "packed"` with the file archived; never `strip = "symbols"` on a binary
  anyone will profile or debug.
- **Profile the shipping code generation**: a `profiling` profile that inherits the release
  profile and only adds debug information.
- **Frame pointers where stacks matter** (`-C force-frame-pointers=yes`; std has them since
  1.79), with the cost measured. With lld, link with `--no-rosegment` for perf.
- **Use tools that understand v0 symbol names** (the default since Rust 1.97), or pipe their
  text through `rustfilt`.

**Debugging**

- **`rust-gdb` and `rust-lldb`**, not bare debuggers; `rr replay -d rust-gdb` for recordings.
- **Decide `panic = "unwind"` or `"abort"` on purpose**: unwinding keeps the process and loses
  the core; aborting keeps the core and loses every destructor and buffered log.
- **Install a panic hook at start-up** that counts the panic and writes one structured line,
  then calls the previous hook.
- **Take all threads' stacks twice** for a hang before forming a theory.
- **A bug that only shows in release is presumed undefined behaviour** until Miri and the
  sanitizers say otherwise.

**Undefined behaviour**

- **Every `unsafe` block has a test that reaches it and runs under Miri**, or a written reason
  it cannot, with ASan or TSan covering it instead.
- **Run Miri with several seeds for concurrent code**, and loom for each lock-free protocol.
- **Sanitizer runs pass `--target` and rebuild std** (`-Zbuild-std`); ThreadSanitizer does not
  understand `fence`.
- **Valgrind and heaptrack see only `malloc`**: switch to the system allocator for those runs.

**Measuring**

- **The tail, not the mean**: p50, p99, p99.9, p99.99 and the maximum, with the sample count.
- **Open-loop load, measured from the scheduled time**; a full queue is a counted failure, not
  a reason for the generator to wait.
- **HDR histograms with fixed bounds, one per thread, merged off the hot path**; never average
  percentiles.
- **`black_box` on inputs and outputs**; compare repeated runs against a threshold fixed in
  advance; "no conclusion" is an answer.
- **CI gates on what is deterministic**: allocation counts and instruction counts. Wall-clock
  and latency comparisons run on a dedicated machine.

**Telemetry**

- **The hot thread writes plain data into memory it owns or a bounded queue it never waits
  on**; formatting, aggregation and export happen on other threads.
- **Every drop is counted and exported**: log lines, metrics, spans, refused messages.
- **Counters per writer thread, on their own cache lines**; a reader sums them.
- **Spans per request or batch, head-sampled**; no span per message on the hot path.
- **Every telemetry queue bounded**, including the ones that default to unbounded.

## How to see it

The user runs these; each is explained in the file named.

| Question | Tool | File |
|---|---|---|
| Why did it crash? | `rust-gdb` on the core; `coredumpctl debug --debugger=rust-gdb` | `references/debuggers-and-crashes.md` |
| Where is it stuck? | `rust-gdb -batch -ex 'thread apply all bt' -p <pid>`, twice | `references/debuggers-and-crashes.md` |
| Who wrote this wrong value? | `rr record`, then `watch -l` and `reverse-continue` | `references/debuggers-and-crashes.md` |
| Is the `unsafe` code sound on these tests? | `cargo +nightly miri test`; ASan, TSan runs | `references/ub-detection.md` |
| Where does CPU time go? | `perf record -g` and a flame graph; `samply record` | `references/profiling.md` |
| What does the thread wait for? | `perf record --off-cpu`; `offcputime` | `references/profiling.md` |
| Where do allocations come from? | heaptrack; `dhat`; a counting allocator test | `references/profiling.md` |
| How is this function's latency distributed in production? | bpftrace uprobe and uretprobe with `hist` | `references/ebpf-and-tracing.md` |
| Is it faster, really? | divan or criterion on a quiet machine; gungraun in CI; the bootstrap verdict | `references/benchmarking.md` |
| What is the tail at the real rate? | An open-loop generator and per-interval HDR histograms | `references/latency-measurement.md` |
| What is a disabled log call costing? | Static level features; the field-evaluation check; the latency test with and without | `references/logging-and-telemetry.md` |

## What this costs

- **Frame pointers and line tables** cost a register and file size; skipping them costs every
  future investigation. Decide with a measurement.
- **Diagnostic builds are not production builds**: tokio-console, sanitizers, cargo-careful and
  dhat all change timing.
- **Nightly toolchains** for Miri and the sanitizers: pinned by date in CI, kept out of the
  shipped build.
- **Tracing in production** is a trap per probe hit and needs privileges the operator grants.
- **Lossy telemetry** loses data under overload by design; the drop counters are what make it
  acceptable.
- **Evidence is partial.** One profile is one run; one benchmark is one machine; Miri checks
  the executions the tests make. Say which.
