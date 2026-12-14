# Domain 8 — Debugging, Sanitizers, and Correctness

The kit's sanitizer build lines are in `.claude/brainiac/cpp.md` ("Commands"); wiring sanitizers,
coverage and fuzzing into CMake and CTest is in `.claude/skills/cpp-testing/SKILL.md`. The flags
below are for GCC and Clang; MSVC has `/fsanitize=address` only. Debuggers, core dumps, every
sanitizer's options and limits, and fuzzing in depth: `.claude/skills/cpp-debugging/SKILL.md`.

## Sanitizer suite — flags and use cases

| Sanitizer | Flags | Detects |
|---|---|---|
| ASan | `-fsanitize=address -fno-omit-frame-pointer` | heap/stack/global buffer overflow, use-after-free, use-after-scope |
| TSan | `-fsanitize=thread` | data races; an experimental detector also reports lock-order inversions on pthread locks |
| UBSan | `-fsanitize=undefined` | signed overflow, invalid shifts, null dereference, misaligned access, out-of-bounds indexing of arrays whose bound is known, unreachable code reached, missing `return` |
| MSan | `-fsanitize=memory` | uninitialized reads (requires a clean build of all dependencies) |
| LSan | `-fsanitize=leak` | memory leaks (part of ASan and on by default on Linux; on macOS set `ASAN_OPTIONS=detect_leaks=1`) |

- UBSan does not check strict aliasing. Clang has a separate, experimental
  TypeSanitizer for that (`-fsanitize=type`); GCC has none.
- The dynamic-type check for casts and calls on polymorphic objects is
  `-fsanitize=vptr`. GCC 16 lists it among the checks `-fsanitize=undefined`
  enables; Clang 23 excludes it from the `undefined` group, so add
  `-fsanitize=vptr` explicitly there (it needs RTTI and cannot be used with
  `-fsanitize-trap`).
- Without `-fno-sanitize-recover=all` (or `=undefined`), most UBSan findings
  print a report and the program carries on and exits with 0.

- TSan false negatives: it reports only races that happen on the paths a run
  executes, and it sees only code compiled with `-fsanitize=thread` — accesses
  in uninstrumented libraries or in inline assembly are invisible and can also
  cause false reports. Review those manually.
- ASan, TSan and MSan are mutually exclusive — run separate builds. UBSan can
  be added to the ASan build (`-fsanitize=address,undefined`).
- UBSan trap mode: `-fsanitize=undefined -fsanitize-trap=undefined` (GCC 16 and
  Clang 23; the older `-fsanitize-undefined-trap-on-error` is deprecated in GCC)
  executes a trap instruction (`ud2` on x86) instead of calling the runtime: no report, no runtime library needed. Use it where the runtime cannot
  be linked; in CI prefer `-fno-sanitize-recover=all`, which keeps the report
  and fails the run.
- Typical slowdowns from the Clang documentation: ASan about 2×, MSan about 3×,
  TSan about 5×–15× (and 5×–10× memory). Use them on representative but reduced
  workloads; never as a substitute for correctness analysis.

## `rr` — record and replay

- `rr record ./binary` captures all non-determinism (timing, syscalls, signals).
- `rr replay` replays deterministically under GDB; reverse execution
  (`reverse-continue`, `reverse-step`, `reverse-finish`) finds the write that
  caused a corrupted value by running backward.
- Indispensable for Heisenbugs (races, memory corruption) that disappear under
  ASan or under observation — record first, then debug without fear of
  non-reproducibility.
- Limits: rr emulates a single-core machine (threads never run in parallel), and
  it cannot record a process that shares memory with processes or devices
  outside the recording, which rules out kernel-bypass drivers such as DPDK and
  anything whose behaviour depends on real-time scheduling.

## GDB at scale

- Python scripting: `gdb.parse_and_eval()`, custom pretty-printers for
  `std::atomic`, `std::shared_ptr`, and lock-free containers showing internal
  state.
- Breakpoint conditions: `break foo.cpp:42 if i == 100000` — avoid breaking on
  every iteration of a hot loop.
- Watchpoints: `watch -l x` (location watchpoint) breaks on any write to the
  memory address; hardware watchpoints (x86 has four debug address registers) do
  not slow the program, unlike software watchpoints, which single-step it.
- Core-dump analysis: `ulimit -c unlimited`, `gdb ./binary core`; compile with
  `-g`. For a build meant to be debugged GCC documents `-Og` as "the
  optimization level of choice for the standard edit-compile-debug cycle"; the
  ASan and TSan manuals ask for `-O1` or higher "to get a reasonable
  performance", and `-fno-omit-frame-pointer` for readable stacks.
- `info threads`, `thread apply all bt` — snapshot all thread stacks in a crash.

## Valgrind

- Memcheck: detects invalid reads/writes, use of uninitialized values,
  double-free; the Valgrind manual gives about 20–30× slowdown; use for
  correctness, not performance testing.
- Helgrind: race detector (happens-before analysis) for pthreads programs. It
  works on the unmodified binary, so it also covers code that cannot be rebuilt
  with `-fsanitize=thread`.
- Massif: heap profiler; `--pages-as-heap=yes` includes mmap allocations;
  `ms_print massif.out.N` produces a timeline; identify peak allocation and
  callers.
- Callgrind: instruction-level profiler using CPU simulation; produces a call
  graph with instruction counts; visualize with KCachegrind; no branch-
  prediction noise.

## Perf regression in CI

- Baseline benchmark: run the Google Benchmark suite with repetitions and record
  the mean, median and standard deviation it reports per test (it reports no
  percentiles; a p99 needs your own histogram).
- Regression threshold: choose it from the measured run-to-run noise (for
  example, alert on a mean more than 5% worse when noise is under 2%); Google
  Benchmark's `tools/compare.py` runs a statistical test between two result
  files. See `benchmarking-and-statistics.md`.
- Use `--benchmark_format=json` for machine-parseable output; diff across
  commits.
- CPU noise: pin to an isolated core, disable turbo boost and SMT on the
  benchmark core, and fix the frequency governor. On a CI runner these are
  machine settings its administrator applies (root is needed); for example the
  governor is set with
  `for f in /sys/devices/system/cpu/cpu*/cpufreq/scaling_governor; do echo performance > $f; done`.
- `perf stat -e cycles,instructions true` to verify counter availability in the
  CI environment: an unavailable event prints `<not supported>` or
  `<not counted>`. (`perf stat --null` starts no counters, so it proves nothing.)
  Containers often restrict perf events; access is governed by
  `kernel.perf_event_paranoid` and the `CAP_PERFMON` capability, which the
  machine's administrator sets.
