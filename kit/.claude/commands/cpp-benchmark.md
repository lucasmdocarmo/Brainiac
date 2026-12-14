---
description: "Writes or fixes a C++ benchmark so that it measures what it claims: the repo's own harness (Google Benchmark, Catch2 BENCHMARK or its own), inputs hidden from the optimiser and results kept, set-up outside the timed region, warm-up, a range of sizes, enough repetitions, statistics for comparing two versions, an open-loop load with full percentiles for latency, and a report of the build and the machine with every number. Use when adding a benchmark, when a result looks too good or too noisy, or before an optimization."
argument-hint: "<what to measure> [--latency] [--fix <benchmark file>]"
---

Arguments: $ARGUMENTS

Build a measurement that can be trusted, run it, and report it with its conditions. Git: none.
Machine settings (governor, turbo, SMT, isolation, `perf_event_paranoid`) are recorded and, where
they matter, proposed to the user; never changed here.

## 1. The question

Write one sentence: which operation, on which input, measured how (time per operation, throughput,
allocations, or latency percentiles under a given load), to decide what. Two different questions
need two different tools:

- **A microbenchmark** answers how long a piece of code takes in isolation, warm, on this machine.
  It does not answer how the program behaves under load or what its tail is
  (`.claude/skills/cpp-computer-architecture/references/microbenchmarking.md`, section 1).
- **A latency measurement under load** (`--latency`, or any question about p99 and beyond) needs a
  load generator and a recorder (step 4).

`--fix <file>`: read the benchmark, list what makes its numbers wrong (the table in
`.claude/skills/cpp-testing/references/benchmarks.md`, "What makes a benchmark invalid"), show the
list, then fix it.

## 2. The harness

- Use what the repo has: `find_package(benchmark`, the `benchmark::benchmark` target, Catch2's
  `BENCHMARK` macro, nanobench, or the repo's own harness.
- None: propose Google Benchmark through the repo's dependency manager, pinned
  (`.claude/skills/cpp-testing/references/benchmarks.md`). Adding a dependency is the user's decision
  (`.claude/brainiac/cpp.md`, foundation 5): ask first.
- A benchmark is its own executable target, built in the release configuration (Google Benchmark
  warns when the library itself is a debug build), and is not registered with CTest as a pass or
  fail test.
- Build it with the repo's own release preset or build command; without one, as
  `.claude/commands/cpp-optimize.md` step 2 describes (`cmake --build <dir> --target <name>` builds
  just the benchmark).

## 3. A microbenchmark that measures what it claims

Follow `.claude/skills/cpp-testing/references/benchmarks.md` and
`.claude/skills/cpp-computer-architecture/references/microbenchmarking.md`:

- Set-up outside the timed loop; no `PauseTiming` and `ResumeTiming` inside it.
- Hide the inputs and keep the results: `benchmark::DoNotOptimize` on a named local, on the input
  pointer as well as on the result; `benchmark::ClobberMemory()` after writes to memory whose address
  has escaped.
- A range of sizes that crosses the cache levels of the target, not one size.
- Inputs that vary, prepared outside the timed region, so the branch predictor and the caches do not
  learn one input; no input that the loop consumes or modifies between iterations.
- Test the benchmarked function's result elsewhere: a fast wrong answer is the most common result.
- A result that is too good (well under a nanosecond for real work): read the generated code
  (`.claude/skills/cpp-compilers-codegen/references/reading-compiler-output.md`).
- Explain the time with counters:
  `perf stat -e cycles,instructions,cache-misses,branch-misses -- ./bench --benchmark_filter=<name>`.

## 4. Latency under load

Follow `.claude/skills/cpp-profiling-observability/references/latency-measurement.md`:

- **Open loop.** Requests are sent at their scheduled times whatever the system does, and latency is
  counted from the scheduled time, not from the actual send (coordinated omission, section 2). A
  closed-loop harness under-reports exactly the stalls that matter; if one must be used, say so and
  correct for it (`latency_stats.py --correct-co --interval <n>`, an estimate).
- **Recorder:** the latency recorder of section 3 or HdrHistogram_c (section 4); storage allocated
  before the run, so recording does not allocate on the measured thread. Merge histograms; never
  average percentiles.
- **Clock:** `std::chrono::steady_clock` or `clock_gettime(CLOCK_MONOTONIC)`, after checking that
  it is served by the vDSO on the target; the TSC only when invariant, calibrated and ordered
  (section 5).
- **Warm-up** excluded from the histogram; **soak** runs for anything that grows over time
  (section 7).
- **Report** p50, p99, p99.9, p99.99, the maximum and the sample count; with too few samples beyond
  a percentile, do not report that percentile.
- Load generators: wrk2 and k6 for HTTP, or a generator of your own as section 6 describes.

## 5. Run and compare

- Google Benchmark: `--benchmark_repetitions=<n>` for the spread, `--benchmark_min_time=<t>s` when
  the default is too short, `--benchmark_format=json --benchmark_out=<file>` to keep the result.
- Record with every result: CPU model, kernel, governor, turbo and SMT state, compiler, flags, build
  type, input. The machine-hygiene checklist is
  `.claude/skills/cpp-profiling-observability/references/method-and-benchmarking.md`, section 6.
- Comparing two versions: the same machine, build settings and input, runs interleaved, several
  process invocations, and an interval on the difference (section 8 of the same file). Tools:
  Google Benchmark's `tools/compare.py` (its `docs/tools.md`; it needs SciPy, and installing that is
  the user's decision) where the repo has the library's sources, and
  `python3 .claude/skills/low-latency-hpc-engineering/scripts/latency_stats.py before.txt --compare after.txt --unit us`
  for latency samples. Three outcomes: better, worse, cannot tell.
- A difference of a few percent is not a result until it survives a change of code layout.

## 6. Check and report

Go through the review checklist in
`.claude/skills/cpp-computer-architecture/references/microbenchmarking.md` section 8 (and
`.claude/skills/low-latency-hpc-engineering/assets/perf-review-checklist.md`, gate A, for a latency
result) and fix what fails.

```markdown
## Benchmark: <name>
Question: <one sentence>
Measures: <what> · Does not measure: <what it cannot tell you>
Command: `<exact command>` · Build: <type and flags> · Machine: <CPU, kernel, governor, turbo, SMT> · Input: <what>

| Case | Median | Spread | Counters (IPC, misses) |
|---|---|---|---|

For latency: | Case | p50 | p99 | p99.9 | p99.99 | max | samples |
```

List the files added or changed and what to commit (run no git command), and append one line to
`.claude/progress.log`.
