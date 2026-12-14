---
description: "Writes or fixes a Rust benchmark so that it measures what it claims: the repo's own harness (criterion, divan, gungraun or its own), std::hint::black_box on inputs and outputs, set-up outside the timed region, a range of sizes, allocation counts where they matter, enough repetitions and a statistical comparison of two versions, instruction counts for a CI gate, an open-loop load with HDR histograms and full percentiles for latency, and a report of the build profile and the machine with every number. Use when adding a benchmark, when a result looks too good or too noisy, or before an optimization."
argument-hint: "<what to measure> [--latency] [--fix <benchmark file>]"
---

Arguments: $ARGUMENTS

Build a measurement that can be trusted, run it, and report it with its conditions. Git: none.
Machine settings (governor, turbo, SMT, isolation, `perf_event_paranoid`) are recorded and, where
they matter, proposed to the user; never changed here.

## 1. The question

Write one sentence: which operation, on which input, measured how (time per operation,
throughput, allocations, instructions, or latency percentiles under a given load), to decide
what. Different questions need different tools
(`.claude/skills/rust-debugging-profiling-observability/references/benchmarking.md`):

- **A microbenchmark** answers how long a piece of code takes in isolation, warm, on this
  machine. It does not answer how the program behaves under load or what its tail is.
- **An instruction count** (gungraun) answers whether the work grew, independently of machine
  load; it does not see real caches, frequency, contention or system-call time.
- **A latency measurement under load** (`--latency`, or any question about p99 and beyond)
  needs a load generator and a recorder (step 4).

`--fix <file>`: read the benchmark, list what makes its numbers wrong against sections 1 and 3 of
`benchmarking.md` (no `black_box`, set-up inside the timed loop, one input size, a debug build,
a constant input, a result never checked), show the list, then fix it.

## 2. The harness

| Harness | Use it for | Note |
|---|---|---|
| `criterion` (0.8) | Comparing implementations on a quiet machine; saved baselines | `criterion::black_box` is deprecated in 0.8: use `std::hint::black_box` |
| `divan` (0.1) | Comparisons, argument sweeps, allocation counts per iteration (`AllocProfiler`), several threads at once (`threads`) | Allocations on threads divan does not control are not counted |
| `gungraun` (0.20, formerly iai-callgrind) | A CI gate on instruction counts | Needs Valgrind and the `gungraun-runner` binary of the same version, which the user installs |
| libtest `#[bench]` | Nothing new | Nightly only (`#![feature(test)]`) |

Versions and details: section 2 of `benchmarking.md`.

- Use what the repo has (`[dev-dependencies]` and `[[bench]]` entries in `Cargo.toml`, files in
  `benches/`). None: propose one, criterion or divan for time and gungraun for a CI gate. Adding
  a dev-dependency is the user's decision (`.claude/brainiac/rust.md`, foundation 5): ask first.
- Each harness replaces libtest's, so its `[[bench]]` target has `harness = false`.
- `cargo bench` builds with the `bench` profile, which inherits `release`; a custom shipping
  profile is passed with `--profile <name>`. `cargo bench --bench <name> -- <filter>` runs one
  target and filters its benchmarks.

## 3. A microbenchmark that measures what it claims

Follow sections 1 and 3 of `benchmarking.md`:

- **`std::hint::black_box` on the inputs and on the result**, as values: `black_box(5 * 10)` may
  still fold, `black_box(5) * black_box(10)` cannot. It is best-effort; check that the numbers are
  plausible.
- **Set-up outside the timed section**: criterion's `iter_batched` or `iter_batched_ref` with a
  `BatchSize`, divan's `with_inputs`.
- **A range of sizes** that crosses the cache levels of the target, not one size (criterion's
  benchmark groups, divan's `args`).
- **Inputs that vary**, prepared outside the timed region, so the branch predictor and the caches
  do not learn one input; nothing the loop consumes or modifies between iterations.
- **Test the benchmarked function's result elsewhere**: a fast wrong answer is the most common
  result.
- **A result that is too good** (well under a nanosecond for real work): read the generated code
  of the benchmark loop (`cargo asm`;
  `.claude/skills/rust-compiler-codegen-build/references/pipeline-and-reading-output.md`).
- **Allocations**: divan's `AllocProfiler`, or the counting `#[global_allocator]` test of
  `.claude/skills/rust-memory-allocators/references/hidden-allocations.md` when the claim is
  "no allocation".
- **Explain the time with counters**: build with `cargo bench --no-run`, then
  `perf stat -e cycles,instructions,cache-misses,branch-misses -- <bench executable> --bench <filter>`.

## 4. Latency under load

Follow `.claude/skills/rust-debugging-profiling-observability/references/latency-measurement.md`:

- **Open loop.** Requests are sent at their scheduled times whatever the system does, and latency
  is counted from the scheduled time, not from the actual send (coordinated omission, section 5).
  A closed-loop harness under-reports exactly the stalls that matter; if one must be used, say so
  and correct it (`record_correct` or `clone_correct` of the `hdrhistogram` crate, one method per
  data set).
- **Recorder:** `hdrhistogram` with fixed bounds (`new_with_bounds`), `saturating_record`, one
  histogram per thread, merged off the hot thread with `add` (section 3); on a hot thread, the
  non-allocating recorder of section 4. Never average percentiles.
- **Clock:** `Instant`, `quanta` or a checked TSC clock, with its cost on the target known
  (section 2); where the clock is read decides what is measured (section 1).
- **Warm-up** excluded from the histogram; a **soak** run of hours for anything that grows with
  uptime.
- **Report** p50, p99, p99.9, p99.99, the maximum and the sample count; with too few samples
  beyond a percentile, do not report that percentile (section 6).
- Generators: the open-loop generator of section 5, or an off-the-shelf one run in its open model
  (k6's arrival-rate executors, `wrk2` with a fixed rate, `oha` with a rate and
  `--latency-correction`), as that section lists.

## 5. Run and compare

- criterion: `cargo bench --bench <name> -- --save-baseline main` on the reference, then
  `-- --baseline main` on the change; the comparison prints, but criterion's documented options
  do not make the process fail on a regression.
- Record with every result: CPU model, kernel, governor, turbo and SMT state, Rust version,
  profile and flags, target CPU, input. Pin the benchmark (`taskset -c <n>`) with its
  hyper-thread sibling idle, as section 3 of `benchmarking.md` describes; on a laptop or a shared
  CI runner, wall-clock numbers drift by more than most changes.
- Comparing two versions: the same machine, profile and input, runs interleaved, several process
  invocations, and the bootstrap interval of section 4 of `benchmarking.md` against a threshold
  fixed before looking. Three outcomes: better, worse, cannot tell.
- A difference of a few percent is not a result until it survives a change of code layout or is
  explained by counters.
- A CI gate: allocation counts and gungraun instruction counts on every change
  (`cargo bench --bench <name> -- --callgrind-limits='ir=5%'`; a regression exits with code 3);
  wall-clock and latency comparisons on a dedicated machine (section 5).

## 6. Check and report

Go through section 5 of
`.claude/skills/rust-debugging-profiling-observability/references/playbook-and-review.md`
("Measurement") and fix what fails.

```markdown
## Benchmark: <name>
Question: <one sentence>
Measures: <what> · Does not measure: <what it cannot tell you>
Command: `<exact command>` · Profile: <name and settings> · Rust: <version> · Machine: <CPU, kernel, governor, turbo, SMT> · Input: <what>

| Case | Median | Spread | Allocations | Counters (IPC, misses) |
|---|---|---|---|---|

For latency: | Case | p50 | p99 | p99.9 | p99.99 | max | samples |
```

List the files added or changed and what to commit (run no git command), and append one line to
`.claude/progress.log`.
