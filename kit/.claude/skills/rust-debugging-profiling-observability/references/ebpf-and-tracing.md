# Tracing Rust programs from the kernel: uprobes, USDT, bpftrace, bcc, aya, libbpf-rs

Sampling profilers say where time goes on average; tracing answers "what happened to this
one slow request" and "how is this function's latency distributed", on a running process,
without a rebuild. This file covers what eBPF tracing costs, how to find a Rust function to
probe, bpftrace and bcc against Rust binaries, static probes compiled into Rust code, and the
two ways to write your own tool in Rust (aya and libbpf-rs).

Checked on 2026-11-30 against the bpftrace 0.27.1 documentation (`docs/language.md`,
`docs/stdlib.md`, `man/adoc/bpftrace.adoc`), the Reference (ABI strings), docs.rs for aya
0.16.0 and aya-ebpf 0.3.0, the aya-template README, the READMEs of `usdt` 0.6.0, `probe`
0.5.2 and libbpf-rs 0.27.2, and capabilities(7). One Rust program was built on the Rust
Playground (stable 1.100.0) and its symbol names were read from the built binary. **No
tracing command was executed**: loading BPF programs and attaching probes need privileges,
change the traced process's timing, and are the machine owner's decision. aya and libbpf-rs
code was not compiled (the crates are not on the Playground); the names used were checked
against docs.rs.

## 1. What tracing costs

- **A uprobe is a breakpoint.** Every hit traps into the kernel, runs the BPF program and
  returns. Attached to a function called a million times a second it changes the program it
  measures. Probe rare events, or probe briefly, and run the workload's own latency check
  with and without the probe attached.
- **A uretprobe replaces the return address on the stack at entry** (bpftrace documentation).
  Runtimes that inspect their own stacks break; Rust has none, but a panic that unwinds
  through a function with an active uretprobe is a case to test before relying on it.
- **User stacks are walked with frame pointers** by `ustack` and by bcc's tools. Build with
  `-C force-frame-pointers=yes` (`profiling.md`, section 1). bpftrace's `dw_ustack` (added in
  0.26.0) unwinds with `.eh_frame` instead, reading the target's DWARF at start-up; its
  documentation marks it unstable and x86-64 only.
- **Privileges.** `CAP_BPF` and `CAP_PERFMON` (Linux 5.8; before that `CAP_SYS_ADMIN`) cover
  loading tracing programs; in practice bpftrace and bcc tools run as root. Containers block
  `bpf()` unless the host allows it: trace from the host, filtered by PID.

## 2. Finding a Rust function to probe

A probe attaches to a symbol in the ELF file. Three things decide whether a Rust function has
one, and under what name:

- **Mangling.** Since Rust 1.97 names are v0-mangled. The identifiers appear literally, each
  prefixed with its length: in a 1.100 release build of the program below,
  `feed_checksum` is `_RNvCs2fmImfwp0bJ_10playground13feed_checksum`. A wildcard on the
  identifier finds it.
- **Inlining.** A function that was inlined into all its callers has no code of its own, or
  only an unused copy. Mark a function you intend to probe `#[inline(never)]`, and check with
  `nm` or `bpftrace -l` that the symbol exists in the release binary.
- **Generics and closures.** Each instantiation of a generic function is a separate symbol;
  a wildcard attaches to all of them. Closures get their own symbols (`{closure#0}` in the
  demangled form).

For a probe point that must keep its name across builds, export it unmangled:

```rust
//! A function that a uprobe can find by a stable name, next to an ordinary one.
//! `#![forbid(unsafe_code)]` would reject `#[unsafe(no_mangle)]`: the attribute
//! is unsafe because two exported symbols with one name are undefined behaviour.

/// Stable symbol name for tracing tools; kept out of line so that there is a call to probe.
// SAFETY: no other item in the program or its libraries exports `feed_on_packet`.
#[unsafe(no_mangle)]
#[inline(never)]
#[must_use]
pub fn feed_on_packet(len: usize) -> u64 {
    u64::try_from(len).unwrap_or(u64::MAX).wrapping_mul(31)
}

/// Ordinary function: its symbol is v0-mangled (`_R...`) since Rust 1.97.
#[inline(never)]
#[must_use]
pub fn feed_checksum(bytes: &[u8]) -> u32 {
    bytes.iter().map(|&b| u32::from(b)).sum()
}

fn main() {
    let sum = feed_on_packet(std::hint::black_box(64)) + u64::from(feed_checksum(b"abc"));
    println!("{sum}");
}
```

Built in release mode on the Playground, the binary's symbol table holds `feed_on_packet`
and `_RNvCs2fmImfwp0bJ_10playground13feed_checksum`. A crate with `#![forbid(unsafe_code)]`
cannot use `#[unsafe(no_mangle)]` (rustc 1.100 reports "usage of the unsafe `no_mangle`
attribute"); put probe points in a module or crate that allows it, with its `// SAFETY:`
comment.

**Reading arguments.** `arg0`, `arg1`, ... in bpftrace are the registers of the platform's C
calling convention. The Reference says the Rust ABI, the default for every `fn`, "offers no
stability guarantees", so for a Rust-ABI function those registers are not guaranteed to hold
the parameters in order. A probe point that must expose arguments is declared
`pub extern "C" fn` with plain integer or pointer parameters, or the probe reads them through
DWARF (`bpftrace -lv` lists the arguments it knows from debug information), or the program
uses a static probe (section 4).

## 3. bpftrace and bcc against a Rust binary

bpftrace 0.27.1 syntax (not executed here):

```bash
# Which probe points exist for this name in the release binary?
bpftrace -l 'uprobe:./target/release/feed:*feed_checksum*'

# Latency distribution of one function, in nanoseconds, for one process.
bpftrace -p <pid> -e '
uprobe:./target/release/feed:*feed_checksum* { @start[tid] = nsecs; }
uretprobe:./target/release/feed:*feed_checksum* /has_key(@start, tid)/ {
    @ns = hist(nsecs - @start[tid]);
    delete(@start, tid);
}'

# Calls per second of the unmangled probe point, and the first argument (C ABI only).
bpftrace -p <pid> -e '
uprobe:./target/release/feed:feed_on_packet { @calls = count(); @len = hist(arg0); }
interval:s:1 { print(@calls); clear(@calls); }'
```

- Fields of tracepoint arguments use a dot (`args.filename`); `delete` takes the map and the
  key (`delete(@start, tid)`; the single-argument form is deprecated); a `delete` whose
  result is discarded produces a warning when the key does not exist, which the `has_key`
  filter above avoids.
- `hist` is a power-of-two histogram: good for seeing modes and a tail, too coarse for a p99
  to report. Keep the precise numbers for the in-process HDR histogram
  (`latency-measurement.md`).
- bpftrace documents demangling for C++ only (the `cpp:` qualifier and the `cpp_demangle`
  setting). Expect v0 names in `ustack` output and pipe it through `rustfilt`.
- `bpftrace -p <pid>` restricts uprobes to that process; without it a uprobe fires in every
  process that runs the binary.

bcc tools (0.37.0) that answer latency questions without writing a program; each runs as
root and costs per event:

| Tool | Question | Rust-specific note |
|---|---|---|
| `runqlat -p <pid>` | How long were threads runnable but not running? | A hot thread on an isolated core should stay in the lowest buckets |
| `offcputime -df -p <pid> 30` | Which stacks blocked, for how long in total? | Folded output for an off-CPU flame graph; needs frame pointers in the Rust code |
| `funclatency -u -p <pid> <pattern>` | Latency distribution of one function | Trace only functions called at a modest rate |
| `profile -F 99 -f -p <pid> 30` | CPU stacks, folded, counted in the kernel | An alternative to `perf record` with no data file |

Off-CPU analysis is explained in `profiling.md`, section 5.

## 4. Static probes compiled into Rust code

A static probe is a marker the program contains permanently, visible to tracing tools by
name, with arguments chosen by the author. Two crates provide them:

| Crate | Version | What it emits | Consumers |
|---|---|---|---|
| `probe` | 0.5.2 (2025-11-08), MIT or Apache-2.0, minimum Rust 1.66 | `probe!(provider, name, args...)` compiled to SystemTap SDT on Linux; arguments are cast `as isize`; `probe_lazy!` tries to skip evaluating the arguments when no tool is attached | `perf probe sdt_<provider>:<name>`, bpftrace `usdt:`, SystemTap |
| `usdt` | 0.6.0 (2025-09-05), Apache-2.0, minimum Rust 1.85 | DTrace-style providers from a `.d` file (`dtrace_provider!`) or attributes; arguments of integer and `&str` types, or any `serde::Serialize` type as JSON | `dtrace`; bpftrace on Linux |

```rust
// not compiled here (`probe` is not on the Rust Playground); names from its README.
use probe::probe;

fn on_gap(expected: u64, received: u64) {
    // Cheap when no tool is attached: the crate describes probes as designed for
    // negligible overhead in normal operation. Measure it on the hot path anyway.
    // The macro itself casts each argument `as isize` for the consumer.
    probe!(feed, gap, expected, received);
}
```

The probe's cost when nobody listens is the instruction it compiles to plus computing its
arguments; when a tool attaches, every hit traps like a uprobe. Use static probes for events
that matter and are rare (a gap, a reconnect, a slow path), not for every message.

## 5. Writing the tool in Rust

### aya

aya is a pure-Rust eBPF library: the BPF program and the loader are both Rust, built with
`bpf-linker`. Versions on 2026-11-30: `aya` 0.16.0, `aya-ebpf` 0.3.0, `aya-log` 0.4.0,
`aya-log-ebpf` 0.3.0, `aya-build` 0.2.1; all need Rust 1.98 or later. Older material
predates two renames: the kernel-side crate is `aya-ebpf` (no `aya-bpf` crate is on
crates.io), and the loader type is `Ebpf` (`Bpf` remains as an alias, deprecated since aya
0.13.0; `BpfLoader` and aya-log's `BpfLogger` are aliases too).

Project layout from `aya-template` (generated with `cargo generate`; the user installs the
prerequisites: a stable and a nightly toolchain, the nightly `rust-src` component and
`bpf-linker`):

```text
my-probe/            user-space loader: a normal binary; its build script builds the BPF crate
my-probe-common/     types shared by both sides (#![no_std], #[repr(C)])
my-probe-ebpf/       the BPF program: #![no_std], #![no_main], built for a bpf target
```

`cargo run --release` builds both sides; running the loader needs the privileges of section
1. The two halves of a uprobe tool, with names checked on docs.rs:

- **BPF side** (`aya-ebpf` 0.3.0): a function marked `#[uprobe]` (the attribute macro from
  `aya-ebpf-macros`) taking a `ProbeContext`; `ctx.arg::<T>(n)` returns the n-th argument as
  `Option<T>`; maps such as `aya_ebpf::maps::HashMap` and `PerCpuArray` declared with
  `#[map]`; helpers `bpf_ktime_get_ns` and `bpf_get_current_pid_tgid`.
- **User side** (`aya` 0.16.0): load the object, take the program as a `UProbe`, call
  `load()`, then `attach(points, target, scope)`. `points` is a list such as
  `["feed_on_packet"]` or offsets, `target` is the path of the binary or a library name, and
  `scope` is `UProbeScope::AllProcesses`, `CallingProcess` or `OneProcess(pid)`. Symbol names
  are looked up in the target's ELF symbol table at each call; the attach cookie needs Linux
  5.15. The signature changed in this release line: older examples pass a function name, an
  offset, a path and an `Option<pid>` instead.

Kernel-side programming in Rust in general (program types, maps, CO-RE, verifier limits) is
outside this skill.

### libbpf-rs

`libbpf-rs` (0.27.2, LGPL-2.1 or BSD-2-Clause) wraps the C library libbpf; `libbpf-cargo`
compiles BPF programs written in C and generates a Rust skeleton for them
(`SkeletonBuilder` in a build script). Choose it when the BPF side already exists in C, or
when CO-RE through libbpf is the requirement; choose aya when the team wants one language.

## 6. Other tracers, in one line each

- **`perf probe`** adds uprobes from the command line (`perf probe -x ./target/release/feed
  feed_on_packet`, then `perf record -e probe_feed:feed_on_packet`) and reads SDT notes from
  static probes; the same per-hit cost applies.
- **`perf trace -s`** summarises system calls per thread through tracepoints and is far less
  intrusive than `strace`, which stops the process at every call
  (`.claude/skills/rust-async-io-networking/references/measuring-and-review.md`).
- **LTTng and DTrace** are not covered for Rust here; the `usdt` crate's probes are
  DTrace-compatible where DTrace is available.

## Sources

- bpftrace v0.27.1: `docs/language.md` (uprobe and uretprobe variants, the `cpp` qualifier,
  the uretprobe warning, wildcards, `has_key` example), `docs/stdlib.md` (`delete`),
  `man/adoc/bpftrace.adoc` (`-p`, listing); github.com/bpftrace/bpftrace.
- The Reference, "External blocks", ABI strings (`extern "Rust"`, `extern "C"`).
- docs.rs: aya 0.16.0 (`UProbe::attach`, `UProbeScope`), aya-ebpf 0.3.0 (`ProbeContext`,
  maps, helpers), aya-ebpf-macros 0.4.0 (attribute list), libbpf-cargo 0.27.2.
- READMEs: aya-rs/aya-template, oxidecomputer/usdt, cuviper/probe-rs, libbpf/libbpf-rs.
- capabilities(7) (`CAP_BPF`, `CAP_PERFMON`); bcc 0.37.0 tool manual pages; crates.io for
  versions, dates, licences and minimum Rust versions.
- Rust Playground: release build of the example, symbol table read from the binary.
