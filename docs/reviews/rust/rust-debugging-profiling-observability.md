# Log: `rust-debugging-profiling-observability` skill (new)

Date: 2026-11-30. Scope: `kit/.claude/skills/rust-debugging-profiling-observability/`
(`SKILL.md`, `NOTICE.md` and eight files under `references/`). The skill is new; nothing was
imported. It serves items 9, 17 and 19, Parts III and VI, and "Latency Metrics" of Part IV of
the maintainer's master guideline, Rust column (task R5 of round 3).

## How the content was verified

- **Toolchain:** the Rust Playground, stable channel, rustc 1.100.0 (Rust 1.100.1 was
  released on 2026-11-27; the Playground and Compiler Explorer serve 1.100.0), edition 2024;
  rustfmt and Clippy of that toolchain with default lints; Miri on the Playground's nightly
  with default settings (it accepts no flags). The machine reported x86-64 Linux and four
  CPUs (`available_parallelism`).
- **Crates as resolved by the Playground:** hdrhistogram 7.6.0, tracing 0.1.44,
  tracing-subscriber 0.3.23, rustc-demangle 0.1.28 (used only for verification).
- **Assembly:** Compiler Explorer, compiler id `r11000` (rustc 1.100.0),
  `--edition=2024 -C opt-level=3 --crate-type=lib`, for `x86_64-unknown-linux-gnu` and
  `--target=aarch64-unknown-linux-gnu`.
- **Published text is what was compiled.** Each example was written as a file, formatted with
  the Playground's rustfmt and checked; then a script extracted every `rust` block from the
  published reference files and sent each to `/format` (must come back unchanged) and, for
  every block not marked "not compiled", to `/execute` (release) and `/clippy`. Final pass:
  15 blocks, all `fmt-ok`; the 11 compiled blocks `run-ok` and `clippy-clean`.
- **Web sources** were fetched on 2026-11-30 (curl and a fetch tool): primary pages and
  repository files named per file below. Crate versions, dates, licences and minimum Rust
  versions came from the crates.io API; release dates of tools from the GitHub API.
- **Facts the coordinator gave for this round were re-confirmed** where the skill relies on
  them: Rust 1.100.1 release date (not relied on beyond the header), gungraun superseding
  iai-callgrind (Gungraun guide, migration chapter: renamed at 0.17.0), libtest
  `--no-capture` (rustc book, "Tests": `--nocapture` is a deprecated alias), heaptrack_print
  options (`-n` peak limit, `-F` flame-graph output, no `--min-cost`: from
  `heaptrack_print.cpp`), Bytehound status (GitHub API: release 0.11.0 of 2022-11-23, last
  push 2023-07-28; crates.io: not found), dhat 0.3.3 "experimental" (docs.rs), bpftrace field
  syntax `args.field` (bpftrace `docs/language.md`), heaptrack and Valgrind seeing only hooked
  `malloc` (Valgrind manual `--soname-synonyms`; heaptrack README), `perf lock` reporting
  kernel locks (not used in this skill beyond the pointer to off-CPU analysis). The Tokio
  budget and the nextest behaviour were not needed.
- **Books** were searched by keyword for their debugging, profiling, benchmarking and logging
  passages, which were then read in the book text; findings are below.
- **The C++ kit's `cpp-debugging` and `cpp-profiling-observability`** were read as a
  cross-check. Every fact taken from the same area was checked again against the primary
  source; two disagreements are reported under "Findings".

## Results: 15 Rust blocks

| File | Block | Run | Clippy | Miri |
|---|---|---|---|---|
| `debuggers-and-crashes.md` | 1 panic hook with structured report | ok; output quoted | clean | no `unsafe` |
| `ub-detection.md` | 1 aliasing bug (`pair_mut`) | ok, debug and release: prints `[10, 22, 30]` | clean | **reports UB** (intended; output quoted) |
| | 2 fix with `get_disjoint_mut` | ok | clean | clean |
| | 3 RealtimeSanitizer attribute | **not compiled** (nightly feature and `-Zsanitizer`); syntax from the Unstable Book; rustfmt unchanged | | |
| `ebpf-and-tracing.md` | 1 probe target (`#[unsafe(no_mangle)]`) | ok; symbol names read from the release binary | clean | clean |
| | 2 `probe!` static probe | **not compiled** (`probe` not on the Playground); names from its README; rustfmt unchanged | | |
| `benchmarking.md` | 1 divan benchmark | **not compiled** (divan not on the Playground); items checked against docs.rs 0.1.21; rustfmt unchanged | | |
| | 2 gungraun benchmark | **not compiled**; macros from the Gungraun guide quickstart for 0.20.1; rustfmt unchanged | | |
| | 3 bootstrap verdict | ok; deterministic output quoted | clean | no `unsafe` |
| `latency-measurement.md` | 1 TSC clock | ok; output quoted | clean | **stops**: "inline assembly is not supported" inside `__cpuid` |
| | 2 latency recorder with counting allocator | ok, release; asserts zero steady-state allocations on the hot thread | clean | whole program **timed out** on the Playground's Miri (HDR histograms are large); the counting allocator alone ran clean under Miri |
| | 3 open loop against closed loop | ok, release; output quoted | clean | no `unsafe` |
| `logging-and-telemetry.md` | 1 log hand-off | ok, release | clean | no `unsafe` |
| | 2 tracing level filter and field evaluation | ok, release | clean | no `unsafe` |
| | 3 per-thread metrics and Prometheus text | ok, release | clean | no `unsafe` |

Separate verification runs (not published as blocks):

- A copy of the log hand-off with a per-thread counting allocator: 0 allocations on the
  producing thread over 100 000 `try_send` calls (std 1.100). That copy first deadlocked: the
  logger thread held `stdout().lock()` while `main` called `println!`. The lesson is written
  into `logging-and-telemetry.md`.
- A program that scanned its own executable for panic-related symbols (1.100, debug build):
  `rust_panic` is `_RNvCs6dWlJzLIJ2Z_7___rustc10rust_panic` (`__rustc::rust_panic`), the
  panic handler is `std::panicking::panic_handler`, and `__rust_begin_short_backtrace` and
  `__rust_end_short_backtrace` are present; std's own symbols are v0-mangled.
- The probe target scanned in a release build: `feed_on_packet` unmangled,
  `_RNvCs2fmImfwp0bJ_10playground13feed_checksum` for the ordinary function.
- `#![forbid(unsafe_code)]` with `#[unsafe(no_mangle)]`: rejected with "usage of the unsafe
  `no_mangle` attribute" (rustc 1.100.0).
- The skill pack's two Miri "violation" examples, run verbatim under Miri: no report (see
  below).
- `__cpuid` without `unsafe`: accepted, with `unused_unsafe` warnings when wrapped, so it is a
  safe function in 1.100; `_rdtsc` and `_mm_lfence` still need `unsafe`.
- Compiler Explorer: `fetch_add(1, Relaxed)` is `lock inc qword ptr [rdi]` on x86-64 and a
  call to `__aarch64_ldadd8_relax` on the default AArch64 target; the single-writer
  load-and-store is `inc qword ptr [rdi]` and `ldr`/`add`/`str`.

### Not compiled or not executed, and why

- Every debugger (`rust-gdb`, `rust-lldb`, GDB commands), `rr`, `coredumpctl`, `perf`,
  `bpftrace`, bcc, `heaptrack`, Valgrind, `samply`, `cargo flamegraph`, `cargo instruments`,
  `cargo miri`, sanitizer, `cargo careful`, `cargo bisect-rustc`, `cargo bench` and `cargo
  test` command: checked against the tool's manual, README or source, not executed (no such
  tools on this machine, and most need privileges on a Linux host).
- The four example blocks marked "not compiled" above: the crates are not on the Playground
  or the feature is nightly-only.
- The aya and libbpf-rs material is prose with names checked against docs.rs (aya 0.16.0
  `UProbe::attach`, `UProbeScope`; aya-ebpf 0.3.0 `ProbeContext::arg`, maps, helpers;
  aya-ebpf-macros 0.4.0 attribute list; libbpf-cargo 0.27.2 `SkeletonBuilder`).

## Sources per file

- `debuggers-and-crashes.md`: Rust 1.100.0 sources (`src/etc/rust-gdb`, `src/etc/rust-lldb`,
  `src/etc/` listing, `library/std/src/panic.rs`, `panicking.rs`, `rt.rs`,
  `library/panic_abort/src/lib.rs`, `sys/pal/unix/mod.rs`, `sys/pal/unix/stack_overflow.rs`,
  `sys/sync/mutex/futex.rs`); doc.rust-lang.org `std::backtrace`, `std::panic::set_hook`,
  `PanicHookInfo` (`payload_as_str` since 1.91.0), `macro.dbg`; Cargo book "Profiles" and
  "External tools" (`executable` field); rustc book "Codegen options" and "Tests"; the
  Reference "Debugger attributes"; Rust blog 1.77.0, 1.79.0, 1.97.0 and the 2025-11-20 v0
  post; GDB manual "Rust"; libiberty v0 patch thread (gdb-patches, January 2021); Linux perf
  v0 demangling patches (2025, Debian linux 6.16.3 sources carry the test); rr README,
  `src/ReplayCommand.cc`, release 5.10.0; core(5); docs.rs tokio 1.54.1 `Handle::dump`,
  console-subscriber 0.5.0 crate page and `Builder`; tokio-console README (lint names);
  cargo-bisect-rustc guide "Usage"; Clippy source `dbg_macro.rs`.
- `ub-detection.md`: Miri README (master); the Unstable Book "sanitizer" (beta channel);
  cargo-careful README; Valgrind 3.28.0 manuals (core, Helgrind, Cachegrind) and FAQ 4.5;
  tikv-jemallocator `jemalloc-sys` README; `slice::get_disjoint_mut` (since 1.86.0).
- `profiling.md`: perf `perf-record.txt` and `builtin-record.c` (Linux master); READMEs of
  flamegraph-rs/flamegraph, mstange/samply, KDE/heaptrack, cmyr/cargo-instruments,
  jonhoo/inferno (and `src/bin/diff-folded.rs`), polarsignals/rust-jemalloc-pprof,
  brendangregg/FlameGraph (`difffolded.pl` usage); `heaptrack_print.cpp`; docs.rs dhat 0.3.3;
  jemalloc manual (`opt.lg_prof_sample`); GitHub API for hotspot, samply, bytehound,
  heaptrack tags; `alloc/src/raw_vec/mod.rs` at 1.100.0 (`grow_one`).
- `ebpf-and-tracing.md`: bpftrace v0.27.1 `docs/language.md`, `docs/stdlib.md`,
  `man/adoc/bpftrace.adoc`; the Reference "External blocks" (ABI strings); docs.rs aya 0.16.0,
  aya-ebpf 0.3.0, aya-ebpf-macros 0.4.0, aya-log 0.4.0, libbpf-cargo 0.27.2; aya book
  "Development environment"; READMEs of aya-template, oxidecomputer/usdt, cuviper/probe-rs,
  libbpf-rs.
- `benchmarking.md`: docs.rs criterion 0.8.2, divan 0.1.21 (`attr.bench`, `Bencher`,
  `AllocProfiler`), gungraun 0.20.1; Gungraun guide (prerequisites, quickstart, regressions,
  migration, command-line arguments); Criterion.rs FAQ; `std::hint::black_box`; Mytkowicz et
  al., ASPLOS 2009.
- `latency-measurement.md`: `std::time::Instant`; vdso(7); docs.rs and source of
  hdrhistogram 7.6.0; docs.rs quanta 0.13.0; felixcloutier.com mirror of the Intel SDM for
  `RDTSC`, `RDTSCP`, `CPUID`; Intel community answers on invariant TSC; k6 "Open and closed
  models".
- `logging-and-telemetry.md`: docs.rs tracing 0.1.44 (`level_filters`, `attr.instrument`),
  tracing-core 0.1.36 (`callsite`), tracing-appender 0.2.5 (and `src/non_blocking.rs`),
  log 0.4.35, ftlog 0.2.18, metrics 0.24.6, metrics-exporter-prometheus 0.18.3
  (`PrometheusBuilder`), prometheus 0.14.0 (`local`), opentelemetry_sdk 0.33.1
  (`BatchSpanProcessor`, `BatchConfigBuilder`, `Sampler`), cadence 1.8.0; ftlog README;
  defmt book; prometheus/client_rust README; prometheus.io exposition formats and
  "Histograms and summaries"; opentelemetry.io "Sampling"; grafana.com product pages for Loki
  and Tempo.
- `playbook-and-review.md` and `SKILL.md`: summaries of the files above.

## Errors found in the inputs

### Master guideline

- **Item 19 names `iai-callgrind`.** The project is renamed `gungraun` from 0.17.0; the
  current release is 0.20.1 (2026-11-28). The skill uses the new name and notes the old one.
- **Part III lists Bytehound** among native heap profilers. Its last release is 0.11.0
  (2022-11-23), its repository was last pushed in July 2023, and it is not on crates.io. The
  skill states this and points to heaptrack and jemalloc profiling.
- **Item 19 and Part III say `dhat-rs`.** The crate is `dhat` (repository `dhat-rs`); version
  0.3.3 (2024-02-04) calls itself experimental with low-priority maintenance.
- **Item 9 pairs Miri with "stacked borrows".** Stacked Borrows is Miri's default model, but
  Tree Borrows is available (`-Zmiri-tree-borrows`) and neither is the language definition
  (Miri README).
- **Item 17 "tracing (non-blocking appenders)" for hot paths that "never block on I/O"**: true
  for the write, but `tracing-appender` 0.2.5 still formats on the calling thread, copies each
  line into a new `Vec`, and drops lines silently unless the error counter is exported
  (source). The skill says so.
- **Part VI calls DogStatsD over UDP "ideal for low-overhead hot-path reporting".** A UDP
  send is a system call per packet on the calling thread; `cadence`'s queuing sink, which
  moves it to a thread, is unbounded by default. The skill recommends in-process aggregation
  with a bounded queue and states no performance claim.
- **Part III lists LTTng, DTrace, Tracy and Perfetto** without a Rust column. LTTng-UST and
  Tracy or Perfetto integrations for Rust were not verified for this skill and are left out;
  the `usdt` crate's DTrace-compatible probes are covered.
- **Part III's .NET memory profiler entry** is not applicable to Rust and was not used.

### Skill pack

`rust/rust-debugging`:

- `cargo build --release --profile release-with-debug` passes two profile selections at once;
  use `--profile release-with-debug` alone.
- `break std::panicking::begin_panic` as the panic breakpoint: in 1.100 the panic handler is
  `std::panicking::panic_handler`, `begin_panic` is a generic used for non-formatted
  payloads, and the breakpoint target std documents is `rust_panic` (symbol
  `__rustc::rust_panic`).
- `console-subscriber = "0.3"` without the required `tokio_unstable` cfg: current is 0.5.0, and
  its documentation requires the cfg and Tokio's `tracing` feature.
- "Use `panic = "abort"` in release to get a crash dump": a core is written only if core
  dumps are enabled, and the switch also removes unwinding, destructors and flushes; the
  skill lays out the trade.
- The comment "Short backtrace (default on panic)" next to `RUST_BACKTRACE=1`: the default is
  no backtrace (`get_backtrace_style` in `panic.rs`).
- Sample GDB output (`vec![1, 2, 3, 4, 5]`, `HashMap{...}`) could not be confirmed and is not
  used.
- `probe-run` for embedded targets: its last release is from January 2024; outside this
  skill's scope.

`rust/rust-profiling` and `profilers/linux-perf`:

- `criterion = "0.5"` with `criterion::black_box`: current is 0.8.2 and `black_box` is
  deprecated there.
- "Filter to specific threads: `cargo flamegraph --bin myapp -- args 2>/dev/null`" only
  discards stderr.
- "macOS: uses DTrace (requires sudo)": the current flamegraph README says macOS relies on
  `xctrace`.
- `debug = 1` described as line tables only: `1` is `"limited"`; `"line-tables-only"` is a
  separate value (Cargo 1.71 or later).
- "`perf record` default: sample at 1000 Hz": perf's default is 4000 Hz
  (`builtin-record.c`).
- IPC and miss-rate thresholds ("IPC < 1.0: memory-bound", "> 5 %") have no source and are not
  used.

`rust/rust-sanitizers-miri`:

- `-Z sanitizer=undefined` does not exist: the Unstable Book lists no UBSan option for Rust.
- `cargo install cargo-sanitize` / `cargo sanitize address`: the crate `cargo-sanitize`
  (0.2.0) sanitises `Cargo.toml` files of non-default registries; it runs no sanitizer.
- "Miri for compile-time UB detection": Miri interprets the program at run time and reports
  UB on executed paths.
- "Run with Stacked Borrows model (strict aliasing)" next to `-Zmiri-strict-provenance`:
  Stacked Borrows is the default model; strict provenance is a different check.
- `-Zmiri-check-number-validity` and `-Zmiri-tag-raw-pointers` are not in the current README.
- "Miri simulates sequential execution and detects races via Stacked Borrows": Miri has a
  separate data-race detector and randomised preemption.
- The "Stacked borrows violation" example (`let _ref = &x; unsafe { *ptr = 10; }`) and the
  "reborrow violation" example (`let r = unsafe { &mut *raw }; let _ = unsafe { *raw };`)
  produce **no Miri report** when run as written: the reference is never used again, and
  `let _ = *raw` does not read. Tested on the Playground's Miri.
- Overhead figures (ASan 2x, TSan 5-15x, MSan 3x, UBSan < 2x, Miri ~100x) are given without
  a Rust source; not used.

`observability/ebpf-rust`:

- `aya_bpf`, `aya-bpf` and `aya-tool` are not on crates.io; the kernel-side crate is
  `aya-ebpf` (0.3.0). `Bpf` is a deprecated alias of `Ebpf` since aya 0.13.0.
- `cargo xtask build-ebpf` / `cargo xtask run`: the current template builds the BPF crate
  from a build script; `cargo run --release` (aya-template README).
- `bpf_core_read!` is not among aya-ebpf 0.3.0's items; not used.
- The `UProbe::attach` call shape changed in aya 0.16.0 to `attach(points, target, scope)`.

### Books

- **Programming Rust** (Blandy and Orendorff, 2018): "`cargo build` → `[profile.debug]`".
  The development profile is `[profile.dev]` (Cargo book). Its advice to set `debug = true` in
  `[profile.release]` for profiling still works; `"line-tables-only"` (Cargo 1.71) is the
  lighter choice, and since Cargo 1.77 a release profile without debug information strips the
  standard library's line tables by default.
- **Hands-On Concurrency with Rust** (Troutwine, 2018): its Criterion code
  (`#[macro_use] extern crate criterion`, `criterion::Fun`) is from a Criterion release long
  superseded; it presents Cachegrind as reporting cache statistics by default, while the
  current Valgrind manual has `--cache-sim=no` as the default (the book passes
  `--branch-sim=yes` explicitly for branches).
- **Effective Rust** (Drysdale, 2024): its benchmark item correctly says `#[bench]` needs
  nightly, which is still true in 1.100; no error found in the passages used.
- **Practical System Programming for Rust Developers** (Eshwarla, 2020): its time
  measurement section uses `Instant` correctly; no error found in the passages used.

## Findings worth the maintainer's attention

- **C++ kit, `cpp-profiling-observability/references/flame-graphs.md`**: hotspot v1.6.0 is
  dated 2026-05-12 there; the GitHub API gives `published_at` 2026-02-27 for that release.
- **C++ kit, `cpp-profiling-observability/references/ebpf-and-tracing.md`**: it says the
  result of bpftrace's `delete` "must be used or discarded with `_ = delete(...)`, otherwise
  there is a compile-time warning". bpftrace 0.27.1's `docs/stdlib.md` says a warning is given
  when the result is discarded **and** the deletion fails (the key does not exist), with
  `delete(@a, 1)` on an existing key as a "no warning" example.
- **Rust kit, `rust-compiler-codegen-build/references/profiles-and-flags.md`**: its defaults
  table gives `strip = "none"` for `release`, which matches the Cargo book's table, but since
  Cargo 1.77 a profile that requests no debug information gets `strip = "debuginfo"` by
  default (Rust 1.77.0 announcement). A note there would prevent the wrong inference.
- **Frame pointers in production builds** are recommended here only with a measurement; the
  maintainer may want a kit-wide position.
- `.claude/rules/hot-path.md` already names this skill; no change needed there. The
  coordinator updates `README.md`, `CHANGELOG.md`, `docs/roadmap.md` and the plugin metadata.
- The skill pack (MIT) was used as a checklist only; whether it needs an entry in
  `THIRD-PARTY-NOTICES.md` is the coordinator's decision (no text or code was copied).

## Left unconfirmed

Nothing is stated as fact without a source. Deliberately left out because they could not be
confirmed today: the exact first GDB release with v0 demangling, rr's support for io_uring,
Tracy, Perfetto and LTTng-UST integrations for Rust, the list of functions RealtimeSanitizer
intercepts (the Unstable Book defers to Clang's documentation), and any overhead figure for
the sanitizers or Miri.

## Final revision (2026-12-07)

An independent second read of every file of the skill (`SKILL.md`, `NOTICE.md` and the eight
references), against primary sources fetched on 2026-12-07 and the kit's `FACTS-RUST.md`.

### Changes, each with its source

| File | Was | Now | Source |
|---|---|---|---|
| `references/profiling.md` (section 1), `references/ebpf-and-tracing.md` (section 1) | "bpftrace 0.27 adds `dw_ustack`" / "bpftrace 0.27's `dw_ustack`" | Added in bpftrace **0.26.0**; the rest (DWARF `.eh_frame` unwinding, unstable, x86-64 only) confirmed | bpftrace `CHANGELOG.md`, section 0.26.0 (2026-05-26): "Add DWARF-based user-space stack unwinding via `dw_ustack()` for x86_64 (requires LLVM >= 21)"; `docs/stdlib.md` and `docs/language.md` (`unstable_dw_ustack`) |
| `references/profiling.md` (section 1), `references/debuggers-and-crashes.md` (section 1 table) | "since Cargo 1.77 a profile without debug information is given `strip = "debuginfo"`" | Adds "not on Windows, where 1.77.1 reverted it", as `FACTS-RUST.md` and `rust-compiler-codegen-build` state it | `RELEASES.md` 1.77.0 (cargo#13257) and 1.77.1 (cargo#13654) |
| `references/ub-detection.md` (section 2) | The list of flags the Miri README calls unsound omitted one | Adds `-Zmiri-disable-stacked-borrows` (it turns off Tree Borrows as well) | Miri README (master, 2026-12-07): "Using this flag is **unsound**" under that flag |
| `references/ub-detection.md` (section 2), `SKILL.md` ("Before acting") | `cargo +nightly miri test` with no toolchain note | Check `rustup toolchain list` and run with `RUSTUP_AUTO_INSTALL=0`, as `kit/.claude/braniac/BRANIAC.md` says; since rustup 1.28.1 `cargo +nightly` otherwise installs a missing toolchain | rustup `CHANGELOG.md`, 1.28.1 |
| `references/benchmarking.md` (gungraun) | "named `iai-callgrind` up to 0.16" only | Adds that iai-callgrind 0.16.2 (2026-12-04) only fixes documentation links and marks the crate end-of-life; the project continues as gungraun from 0.17.0 | iai-callgrind 0.16.2 README on crates.io |
| `references/logging-and-telemetry.md` | metrics 0.24.6, metrics-exporter-prometheus 0.18.3 | metrics 0.25.1 (2026-12-01), metrics-exporter-prometheus 0.19.0 (2026-11-30); every statement re-checked on the new versions' docs: no-op recorder "an atomic load and comparison", handles from the macros, `f64` histograms, clone-on-write keys; summaries by default with quantiles 0, 0.5, 0.9, 0.95, 0.99, 0.999, 1, three 20-second buckets, `set_buckets`/`set_buckets_for_metric`, upkeep with `install` against `install_recorder`, listener `0.0.0.0:9000`, a thread with a single-threaded Tokio runtime outside a runtime | docs.rs metrics 0.25.1 and metrics-exporter-prometheus 0.19.0 (`PrometheusBuilder`); crates.io API |
| Examples in `ebpf-and-tracing.md` and `latency-measurement.md` | Public functions whose result is the only reason to call them had no `#[must_use]` | Added to `feed_on_packet`, `feed_checksum`, `TscClock::new`, `ticks`, `ticks_per_second`, `nanos` | `kit/.claude/rules/coding-style.md`; BRIEF2's decision that examples follow the kit's rules |
| `references/debuggers-and-crashes.md` (panic hook), `references/latency-measurement.md` (`LatencyRecorder::finish`) | `let _ignored = ...write_all(...)` and `let _ignored = self.full.send(...)` without a reason | A comment on each: a failed write to stderr has nowhere to be reported from inside a panic hook; `send` fails only when the reporter is gone, and the last interval is then dropped with it. The hook's printed output moved one line (43 to 44) and the text shows the new run | `kit/.claude/rules/error-handling.md` ("`let _ = ...` on one needs a comment that says why") |
| `SKILL.md` | "the Playground and Compiler Explorer serve 1.100.0" | Re-checked on 2026-12-07 with the Playground's stable 1.100.1 (its `/meta/versions` reports 1.100.1) | Playground |

### Re-verified and found correct (in bulk)

- **Rust**: `PanicHookInfo::payload_as_str` stable in 1.91; libtest `--nocapture` deprecated for
  `--no-capture` in 1.88; v0 mangling default in 1.97; std frame pointers in 1.79; lld default
  in 1.90; `RUST_BACKTRACE`/`RUST_LIB_BACKTRACE` rules; std `Mutex` futex-based; `__cpuid` safe in
  1.100 and Miri stopping at its inline assembly (re-run today).
- **perf**: `perf-record.txt` on `master` (`--off-cpu` frame pointers only, `offcpu-time`,
  LBR "new Intel platforms, such as Haswell", DWARF stack dump 8192 bytes); default frequency
  4000 Hz; Rust v0 demangling in perf in the Linux 6.16 tree (`tools/perf/tests/demangle-rust-v0-test.c`
  in Debian's 6.16.3 sources; the perf-tools-for-v6.16 merge).
- **Miri README**: default seed 0, preemption rate 0.01, one CPU, `-Zmiri-many-seeds` default
  `0..64`, `compare-exchange-weak` failure rate 0.8, the unsound flags, target features through
  `RUSTFLAGS`, `s390x` as the big-endian target, nextest without doctests.
- **Unstable Book, sanitizer**: the target lists, no `undefined` sanitizer, `-Zbuild-std` strictly
  necessary for MemorySanitizer, ThreadSanitizer's false positives without full instrumentation
  and its lack of `fence` support, RealtimeSanitizer's `#[sanitize(realtime = ...)]` values and
  default, no target list for it.
- **cargo-careful** README (nightly from the last three months, `-Zcareful-sanitizer`,
  `detect_leaks=0`); **Valgrind** 3.28.0 is the current release; **tikv-jemalloc-sys** 0.8.0 README
  (`_rjem_` prefix unless `unprefixed_malloc_on_supported_platforms`).
- **rr** 5.10.0 (2026-10-15) and its README requirements; **cargo-bisect-rustc** guide (167 days,
  rollups, `--regress`); **tokio** 1.54.1 `Handle::dump` requirements and the 250 ms caveat.
- **bpftrace** 0.27.1 is the current release; bcc 0.37.0; aya 0.16.0, aya-ebpf 0.3.0, aya-log
  0.4.0, aya-log-ebpf 0.3.0, aya-build 0.2.1, aya-ebpf-macros 0.4.0 (all MSRV 1.98.0); probe 0.5.2
  (MSRV 1.66), usdt 0.6.0 (MSRV 1.85.0), libbpf-rs 0.27.2 (LGPL-2.1-only OR BSD-2-Clause).
- **Benchmarks**: criterion 0.8.2 (MSRV 1.86), divan 0.1.21 (MSRV 1.80.0), gungraun 0.20.1 (MSRV
  1.88.0); the Gungraun guide's regression page (`--callgrind-limits='ir=5%'`,
  `GUNGRAUN_CALLGRIND_LIMITS`, off by default, exit code 3).
- **Clocks and histograms**: quanta 0.13.0 docs (200 ms calibration limit, `recent` 4-10x,
  caveats, TSC/system counter and fallback); hdrhistogram 7.6.0 (MSRV 1.88).
- **Telemetry**: tracing 0.1.44, tracing-subscriber 0.3.23, tracing-appender 0.2.5 (source:
  `DEFAULT_BUFFERED_LINES_LIMIT = 128_000`, lossy default, `to_vec` per write, guard timeouts
  100 ms and 1000 ms), log 0.4.35, ftlog 0.2.18 (`bounded(100_000, false)`, discard or block,
  `limit`, guard flush), defmt 1.2.0, prometheus 0.14.0, prometheus-client 0.26.0, OpenTelemetry
  0.33.1, tracing-opentelemetry 0.34.0, cadence 1.8.0 (`QueuingMetricSink` unbounded by default,
  `with_capacity` bounded, writes fail when full).
- **Other versions** unchanged since the first log: console-subscriber 0.5.0, tokio-console
  0.1.14, cargo-bisect-rustc 0.6.12, flamegraph 0.6.15, inferno 0.12.8, samply 0.13.1,
  cargo-instruments 0.4.18, dhat 0.3.3, jemalloc_pprof 0.9.0. Bytehound is still absent from
  crates.io.
- **Clippy** groups of `print_stdout`, `print_stderr`, `dbg_macro` (restriction).
- Kit rules in the examples: no side effect inside `assert!`/`debug_assert!`; every `let _` on a
  `Result` has a comment (`let _ignored` in the recorder and the hook; `let _ = writeln!` into a
  `String` with the reason above `render`); every `unsafe` block has a `// SAFETY:` proof.

### What was run (Rust Playground, stable 1.100.1, edition 2024)

| Block | Result |
|---|---|
| `benchmarking.md` 3 (bootstrap) | rustfmt unchanged, ran, Clippy clean; output identical to the text (`[+3.5 %, +5.9 %]`, `[-1.8 %, +0.6 %]`) |
| `benchmarking.md` 1, 2 (divan, gungraun) | Not compiled: the crates are not on the Playground, as the text says |
| `debuggers-and-crashes.md` 1 (panic hook) | After the added comment: rustfmt unchanged, ran in debug and release, Clippy clean; the printed location moved from line 43 to 44 and the output in the text was updated. Clean under both Miri models |
| `ebpf-and-tracing.md` 1 (`no_mangle` probe point) | With `#[must_use]`: rustfmt unchanged, ran in debug and release, Clippy clean, clean under both Miri models |
| `ebpf-and-tracing.md` 2 (`probe`) | Not compiled (crate not on the Playground), as stated |
| `latency-measurement.md` 1 (TSC clock) | With `#[must_use]`: ran in debug and release, Clippy clean; release printed `Instant::now 24ns, fenced RDTSC 23ns`, as in the text. Miri stops at `__cpuid`'s inline assembly under both models, as the text says |
| `latency-measurement.md` 2 (recorder) | After the added comment: release run, 400,000 samples, 0 steady-state allocations, Clippy clean. Too long for the Playground's Miri; its counting allocator, run on its own with a thread that reserves, clears and refills a `Vec`, is clean under both models |
| `latency-measurement.md` 3 (open and closed loop) | Ran in debug and release, Clippy clean; the closed-loop p99 stays below 5 ms and the open-loop p99 above 10 ms, as asserted |
| `logging-and-telemetry.md` 1, 2, 3 | rustfmt unchanged, ran, Clippy clean; block 2 (tracing) clean under both Miri models; blocks 1 and 3 (no `unsafe`, `#![forbid(unsafe_code)]`) exceed the Playground's Miri time limit |
| `ub-detection.md` 1 (UB that runs fine) | Ran natively; Miri reports the Stacked Borrows retag error quoted in the text (tag numbers differ per run) and, under Tree Borrows, a forbidden read access |
| `ub-detection.md` 2 (`get_disjoint_mut`) | Ran, Clippy clean, clean under both Miri models |
| `ub-detection.md` 3 (RealtimeSanitizer) | Not compiled: needs nightly and `-Zsanitizer=realtime`, as stated |

`bash eng/check-kit.sh`: passes.

### Not settled, and outside this skill

- Nothing left unconfirmed in this skill's text.

## Addendum (2026-12-07, coordinator)

`references/debuggers-and-crashes.md`, section 5: "a panic produces a core only with `panic = "abort"`"
was too strong. Under `unwind` a panic that cannot unwind also aborts: one leaving an `extern "C"`
function (an abort since Rust 1.81, per the Reference's FFI unwinding rules) or one raised inside the
panic hook. Found by the infrastructure review (`docs/reviews/kit-infrastructure.md`).
