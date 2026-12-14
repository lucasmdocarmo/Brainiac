# Profiling Rust: perf, flame graphs, samply, hotspot, heap profilers

Where the time and the allocations of a Rust program go, measured on the optimised build:
how to build for it, `perf` with Rust's frame pointers, DWARF and symbols, flame graphs and
the tools that draw them, off-CPU time, macOS and Windows, and heap profiling. Kernel-side
tracing (bpftrace, bcc, aya) is in `ebpf-and-tracing.md`; counting system calls and context
switches is in `.claude/skills/rust-async-io-networking/references/measuring-and-review.md`.

Checked on 2026-11-30 against the perf manual (`tools/perf/Documentation/perf-record.txt`
and `builtin-record.c`, Linux master), the READMEs of flamegraph 0.6.15, samply 0.13.1,
heaptrack 1.5.0, cargo-instruments 0.4.18 and inferno 0.12.8, the FlameGraph repository,
`heaptrack_print.cpp`, the Cargo book, the rustc book, and the Rust 1.79.0 and 1.97.0
announcements. **No profiler was run for this file**: the commands were checked against the
manuals and the user runs them. Profiling a process you own is usually allowed; system-wide
profiling, kernel samples and changing `perf_event_paranoid` are the machine owner's.

## 1. Build the binary you will profile

Profile the code generation that ships, with symbols and line tables added. In the
workspace root `Cargo.toml`:

```toml
[profile.profiling]
inherits = "release"          # same opt-level, lto, codegen-units, panic as production
debug = "line-tables-only"    # file and line per sample; use true for variables in annotate
strip = "none"                # keep the symbol table: no symbols, no function names
```

```toml
# .cargo/config.toml in the repository: frame pointers for cheap, complete stacks
[target.x86_64-unknown-linux-gnu]
rustflags = ["-C", "force-frame-pointers=yes"]
```

Then `cargo build --profile profiling --target x86_64-unknown-linux-gnu`. The `[target]`
entry applies to every build for that target, the shipped one included: that is the point
when production is profiled in place, and a decision to measure. To give frame pointers to
the profiling build only, pass them in `RUSTFLAGS` for that build, remembering that
`RUSTFLAGS` replaces the configuration file's `rustflags` instead of adding to them. Why each
line:

- **Same code generation.** A profile of a build with other LTO, codegen-unit or target-CPU
  settings describes another program. Keep `profiling` a thin layer over the shipping
  profile (`.claude/skills/rust-compiler-codegen-build/references/profiles-and-flags.md`).
- **Line tables.** Without them a profile has function names but no lines, and the standard
  library's frames lose theirs too: since Cargo 1.77 a profile without debug information is
  given `strip = "debuginfo"` by default (not on Windows, where 1.77.1 reverted it).
- **Frame pointers.** `perf record -g` walks frame pointers by default (`--call-graph fp`),
  and the BPF-based tools walk them too: `perf record --off-cpu` (frame pointers only, per
  its manual), bcc's stack tools and bpftrace's `ustack` (bpftrace 0.26.0 added `dw_ustack`,
  which unwinds with `.eh_frame`, marked unstable and available on x86-64 only). The standard library shipped by the Rust project is built
  with frame pointers since Rust 1.79; your crates get them from `-C force-frame-pointers=yes`.
  C libraries linked into the program are built however their distribution builds them, so
  stacks can still break inside them. The cost is one register in every function: measure it
  with the latency benchmark instead of assuming a figure.
- **`--target`** keeps the flags away from build scripts and procedural macros (they are
  compiled for the host and do not need them).
- **lld.** Rust 1.90 made lld the default linker on `x86_64-unknown-linux-gnu`. The
  flamegraph README states that with lld (or mold) perf cannot produce accurate stacks unless
  the program is linked with `--no-rosegment`: add `"-C", "link-arg=-Wl,--no-rosegment"` to
  the profiling build's `rustflags`.
- **Names.** Since Rust 1.97 symbols are v0-mangled. A `perf` that prints `_R...` names
  predates the v0 demangler (merged in 2025; present in the Linux 6.16 sources); pipe its
  text output through `rustfilt`, or use a newer `perf`.

## 2. `perf` with a Rust binary

Count first (not executed here; options from the perf manual):

```bash
perf stat -d ./target/x86_64-unknown-linux-gnu/profiling/engine --replay day.pcap
perf stat -e task-clock,context-switches,cpu-migrations,page-faults -p <pid> -- sleep 10
```

`perf stat -d` adds L1 and last-level cache events to the defaults; `-d -d` adds TLB events.
Read "CPUs utilized" first: below one for a single busy thread means it waited, and a CPU
profile will not show why (section 5).

Then sample:

```bash
perf record -F 999 -g ./target/x86_64-unknown-linux-gnu/profiling/engine --replay day.pcap
perf record -F 999 --call-graph dwarf,16384 -p <pid> -- sleep 30   # no frame pointers
perf record -F 999 --call-graph lbr -p <pid> -- sleep 30            # Intel, user space only
perf report --no-children --percent-limit 1
perf annotate --stdio -s <symbol as perf prints it>
```

| Stack method | Needs | Fails when |
|---|---|---|
| `fp` (the default for user space) | Frame pointers in every frame | A frame without one: the stack is cut or wrong there |
| `dwarf[,size]` | Unwind tables (`.eh_frame`) and a perf built with libunwind or libdw | The stack is deeper than the copied chunk (8192 bytes by default); large data files, slow reports |
| `lbr` | Intel Last Branch Record (the manual names Haswell and later) | Depth limited by the LBR size; user space only |

- Rust binaries have unwind tables when they unwind. With `panic = "abort"` check that
  `.eh_frame` is still there (`readelf -S`), or keep it with `-C force-unwind-tables=yes`,
  before relying on `--call-graph dwarf`.
- `-F` is samples per second; perf's own default is 4000 Hz. An odd rate such as 999 avoids
  sampling in step with periodic work.
- **Self time is `--no-children`.** The default report sorts by inclusive time, where `main`
  and the runtime's poll loop are always near 100 %.
- **Inlined functions** have no frame; perf reconstructs them from debug information, which
  can make `perf script` slow (the flamegraph README offers `--no-inline` for that). Without
  line tables their time is reported under the caller: the most common reason a profile
  "blames the wrong function". Monomorphised copies of one generic function appear as
  separate symbols; v0 names say which instantiation each one is.
- **Async code.** A Tokio service's on-CPU profile shows `poll` frames of the task that was
  running; time spent waiting is not on the CPU and needs section 5.

Memory-access and contention profiling from `perf` (`perf mem`, `perf c2c` for false sharing)
is in `.claude/skills/rust-lock-free-concurrency/references/false-sharing.md`.

## 3. Flame graphs

A flame graph merges the sampled stacks into one tree of boxes: a box is a function, the box
under it is its caller, and **width is the share of samples**. The x-axis is not time
(siblings are sorted by name so that equal frames merge), and colours carry no meaning by
default. A box with nothing above it is where the CPU was: read the top edge first, then
down to see who called it. A frame that appears under many callers is spread across many
towers; a reversed graph (merging by leaf) adds it up.

Search the graph (Ctrl-F in the SVG) for what must not be on a hot path: `malloc`, `free`,
`realloc`, `__rust_alloc`, `memcpy`, `memmove`, `drop_in_place` of large values,
`fmt::write` and `format`, `clone`, `lock_contended` and `futex`, `clock_gettime`, `_Unwind`
and `catch_unwind`, `RawVec` growth (`grow_one`, `reserve`).

Ways to draw one (none executed here):

| Tool | How | Notes |
|---|---|---|
| `cargo flamegraph` (crate `flamegraph` 0.6.15, last release 2026-11-02) | `cargo flamegraph --profile profiling --bin engine -- --replay day.pcap` | Builds, records with perf on Linux, `xctrace` on macOS, and blondie or DTrace on Windows; draws with inferno. Default profile `release` (`--dev` to change), default rate 997 Hz (`-F`), output `flamegraph.svg` (`-o`). `-c` passes a custom perf command, for example `-c "record -e branch-misses -c 100 --call-graph lbr -g"`. `--flamechart` keeps time order; `--reverse` merges by leaf; `--deterministic` keeps colours stable between runs. `--root` runs perf through `sudo`: the user decides |
| inferno 0.12.8 | `perf script \| inferno-collapse-perf > stacks.folded`, then `inferno-flamegraph < stacks.folded > cpu.svg` | The Rust port of the FlameGraph scripts; also `inferno-diff-folded` |
| FlameGraph scripts (Brendan Gregg) | `perf script \| ./stackcollapse-perf.pl \| ./flamegraph.pl > cpu.svg` | From a clone of the repository; `difffolded.pl -n before.folded after.folded \| ./flamegraph.pl > diff.svg` colours what grew and what shrank |
| samply 0.13.1 | `samply record ./target/.../profiling/engine` | Records and opens the Firefox Profiler UI locally, with a timeline per thread. 1000 Hz by default. On Linux it collects on-CPU samples only; it needs `perf_event_paranoid` at 1 or lower, or `CAP_PERFMON`. Last release 2025-02-01; the repository is active |
| hotspot 1.6.0 (KDAB, GPL) | `hotspot perf.data` | GUI over `perf.data`: flame graph, caller and callee trees, a timeline that filters every view, off-CPU view when the recording includes scheduler switch events |

Comparisons need the same workload, duration, rate and build flags on both sides; a
differential flame graph of two different set-ups shows the set-up. For a regression, put the
two folded files side by side as well: code that disappeared is not drawn in a graph shaped
like the second profile.

**Profile a phase, not the whole run.** A flame graph of a ten-second run that spends six
seconds loading reference data shows the loading. Record only the window of interest
(`perf record -p <pid> -- sleep 10` started after warm-up), or select it in a time-ordered
view (samply's Firefox Profiler UI, hotspot's timeline).

## 4. macOS and Windows

- **macOS**: `cargo flamegraph` uses `xctrace`. `cargo-instruments` (0.4.18; needs the full
  Xcode, not only the command line tools) runs a binary of the crate under an Instruments
  template and opens the trace: `cargo instruments -t time` (Time Profiler) or
  `-t Allocations`, with `--release` or `--profile <name>` passed to Cargo, `--time-limit` in
  milliseconds, `--list-templates` for the rest. samply also records on macOS, including
  off-CPU samples.
- **Windows**: samply records there (off-CPU samples included); `cargo flamegraph` uses
  blondie, or DTrace when it is installed. Debug information is in the PDB file that
  `split-debuginfo = "packed"` (the MSVC default) produces: keep it next to the binary.

These platforms are outlined only; Linux is where the rest of this skill's commands apply.

## 5. Time off the CPU

Latency is often waiting: on a lock, on the network, on the scheduler. On-CPU sampling does
not see it.

- `perf record --off-cpu -g -p <pid> -- sleep 30` adds BPF-collected off-CPU stacks as an
  event named `offcpu-time` (perf built with BPF support, privileges to load BPF programs;
  frame-pointer stacks only, per the manual).
- bcc's `offcputime -df -p <pid> 30 > out.stacks` gives folded off-CPU stacks for a flame
  graph whose width is time blocked (`ebpf-and-tracing.md`).
- hotspot can show off-CPU time from a recording that adds the scheduler switch tracepoint.
- Scheduling delay (runnable but not running): `perf sched timehist` and bcc's `runqlat`
  (`ebpf-and-tracing.md`).

Read an off-CPU graph from the bottom of the kernel part upwards into your code: the user
frames under `futex_wait`, `do_epoll_wait` or `io_schedule` say who waited. A pool of idle
workers is the widest tower and not a problem; filter it out.

## 6. Heap profiling

Allocation on the hot path is covered in depth, with a counting allocator test and the tool
details, by `.claude/skills/rust-memory-allocators/references/hidden-allocations.md`. Which
tool to reach for:

| Question | Tool | Notes for Rust |
|---|---|---|
| Does this path allocate at all? | A counting `#[global_allocator]` in a test; `divan`'s `AllocProfiler` in a benchmark (`benchmarking.md`) | Deterministic; the only one that belongs in CI |
| Where do allocations come from, how many are short-lived? | heaptrack 1.5.0 (`heaptrack ./target/.../profiling/app`, or `--pid <pid>` to attach through GDB) | Run the binary, not `cargo run`, or you profile Cargo. Rust demangling needs the external `rustc_demangle` C library. `heaptrack_print <file> -F stacks.txt` writes folded stacks for a flame graph, with `--flamegraph-cost-type` `allocations`, `temporary`, `leaked` or `peak`; `-n` limits the number of peaks printed, `-l` prints leaks |
| Same, without installing anything system-wide | `dhat` 0.3.3 as global allocator (`dhat::Profiler::new_heap()`) | Its documentation calls it experimental and its maintenance a low priority; slower than the normal allocator; writes `dhat-heap.json` for DHAT's viewer when the profiler drops (not on `process::exit`) |
| Heap size over time | Valgrind Massif (`valgrind --tool=massif`), heaptrack's GUI | Valgrind serialises threads and is far slower than real time |
| Heap profile in production | jemalloc's sampling profiler through `tikv-jemallocator` (feature `profiling`, `prof:true` in `_RJEM_MALLOC_CONF` or the exported `malloc_conf`) and `jemalloc_pprof` 0.9.0 to serve pprof files | Sampling: one sample per 512 KiB of allocation on average by default (`opt.lg_prof_sample` 19); the jemalloc manual says a longer interval lowers both fidelity and overhead. Measure the cost on your workload before leaving it on. `jemalloc_pprof` supports Linux only |
| Bytehound | | Last release 0.11.0 (2022-11-23), last commit July 2023, not on crates.io: prefer heaptrack |

Every heap tool that hooks `malloc` (heaptrack, Valgrind's tools) is blind to a Rust global
allocator with its own symbol names, such as prefixed jemalloc or mimalloc. Keep a Cargo
feature that falls back to the system allocator for these runs, and remember that the
fallback changes the timing and the fragmentation you are investigating.

**Edition 2024 spelling.** The `jemalloc_pprof` README exports its configuration with
`#[export_name = "malloc_conf"]`; in edition 2024 that attribute must be written
`#[unsafe(export_name = "malloc_conf")]` (or `_rjem_malloc_conf` for the prefixed build), and
it needs a `// SAFETY:` comment saying that no other symbol has that name.

## 7. Reading a profile without fooling yourself

- **One profile is one run.** Repeat it; a function at 2 % in one profile and 0.5 % in the
  next is noise. With 999 Hz for 30 seconds a box 0.5 % wide is about 150 samples.
- **Broken stacks look plausible.** Tall towers rooted at `[unknown]`, or many frames
  attached directly to the root, mean the unwinder failed: fix frame pointers or switch to
  `dwarf` before reading anything else.
- **A flat profile is a result.** If nothing is above a few percent, the next step is
  counting (`perf stat`) or a structural change, not micro-optimising the top line.
- **The profile is of the machine you ran it on.** CPU model, frequency scaling, the core the
  thread ran on, and what else ran there are part of the result; write them down next to it.
- **Tail latency is invisible in an average profile.** A 1 ms stall once per second is 0.1 %
  of the samples. Find stalls with a latency histogram and a trace of the slow instances
  (`latency-measurement.md`, `ebpf-and-tracing.md`), then profile the window around one.

## Sources

- perf manual: `perf-record.txt` (`--call-graph`, `--off-cpu`, `-F`), `builtin-record.c`
  (default frequency 4000), github.com/torvalds/linux, tools/perf.
- READMEs: flamegraph-rs/flamegraph, mstange/samply, KDE/heaptrack, cmyr/cargo-instruments,
  jonhoo/inferno (and its `src/bin/diff-folded.rs`), polarsignals/rust-jemalloc-pprof,
  tikv/jemallocator (`jemalloc-sys`); brendangregg/FlameGraph (`difffolded.pl` usage text);
  `heaptrack_print.cpp` option table.
- docs.rs: dhat 0.3.3.
- Rust blog: 1.77.0 (default `strip`), 1.79.0 (standard library with frame pointers), 1.97.0
  and "Switching to Rust's own mangling scheme on nightly"; Linux kernel mailing list,
  "perf symbol: Add rust v0 demangling support" and "Use rustc-demangle for Rust demangling"
  (2025).
- Cargo book, "Profiles"; rustc book, "Codegen options" (`force-frame-pointers`,
  `force-unwind-tables`).
- GitHub API for release dates: KDAB/hotspot (v1.6.0, 2026-02-27), mstange/samply,
  koute/bytehound, KDE/heaptrack tags; crates.io for crate versions.
