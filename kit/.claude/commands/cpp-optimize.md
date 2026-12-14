---
description: "Changes a C++ hot path to meet a stated latency, throughput or allocation target and proves it: a baseline from a benchmark and hardware counters first, then one change at a time, each with before and after numbers from the same machine, build and input, the tests and sanitizers re-run, ThreadSanitizer and the kit's concurrency checks for shared state, and tail percentiles up to p99.99 with the maximum. Asks when there is no target or no way to measure. Never claims a speed-up without numbers and never changes compiler flags or host settings as a side effect. Use when code must get faster against a requirement."
argument-hint: "<hot path or benchmark> [--target <metric and value>]"
---

Arguments: $ARGUMENTS

Make a hot path meet a target, and prove every step. Measure before changing anything. Git: none;
to undo a change, edit the files back.

Guardrails for the whole run (`.claude/rules/cpp/performance.md`, `.claude/rules/cpp/hot-path.md`):

- Same results, same errors, same ordering guarantees, same public API and ABI, unless the user agrees
  to a change first.
- No `-ffast-math`, `-Ofast`, `-march=native`, new optimisation level, LTO or PGO as a side effect.
  A build-setting change is a proposal with its measurement; the repo decides.
- No bounds check, lock or error check removed, and nothing made lock-free, without a measurement
  of the cost and a proof that the result is correct.
- Kernel, CPU isolation, frequency, interrupt and huge-page settings are proposals for the user,
  never commands you run (`.claude/skills/cpp-os-kernel-tuning/SKILL.md`). `perf_event_paranoid`
  included.

## 1. Target and a way to measure

Unless the arguments or the conversation already say, ask in one round, skipping what is answered:

1. **Metric:** latency (which percentile, between which two points, at what offered load),
   throughput, allocations per operation, or memory.
2. **Target:** for example "p99.9 below 15 µs at 300k messages per second", "zero allocations per
   message after warm-up".
3. **Where it is measured:** the machine and the input. A number from another machine is not
   evidence for the target machine.
4. **What exists:** a benchmark, a load harness, a profile, histograms, earlier numbers.

No target: offer `/cpp-hot-path-audit`, which reports without changing code, and stop unless the
user gives one. No way to measure (no benchmark, no harness, the target machine is out of reach):
offer `/cpp-benchmark` to build the measurement first, and stop.

## 2. Map the path and the builds

- Map the path as `.claude/commands/cpp-hot-path-audit.md` step 2 does, and read its checklist
  (`.claude/skills/code-reviewer-cpp/references/hot-path-review.md`) for candidate causes.
- **Measure what ships:** the repo's release preset or configuration. Without one:
  `cmake -S . -B build-perf-base -G Ninja -DCMAKE_BUILD_TYPE=Release`, then
  `cmake --build build-perf-base --parallel`. Note that CMake's `Release` is `-O3` on GCC and Clang
  and `RelWithDebInfo` is `-O2 -g`: they are different code
  (`.claude/skills/cpp-build-tooling/references/cmake-targets.md`).
- **Keep the baseline binary.** Build the unchanged code once into its own directory
  (`build-perf-base`) and never rebuild it during this run; build every candidate into another
  (`build-perf`). Without git, that directory is the only way to run before and after side by side.
- For profiles, a build with symbols and frame pointers in a separate directory, or
  `--call-graph dwarf`; say which build each number came from
  (`.claude/skills/cpp-profiling-observability/references/linux-perf.md`, section 6).

## 3. Baseline, before any change

Record with every number: CPU model, kernel, governor, turbo, SMT and isolation state as the user
reports or the machine shows them, compiler and flags, and the input. Then:

- **Benchmark:** the repo's harness. Google Benchmark: `--benchmark_repetitions=<n>`,
  `--benchmark_format=json --benchmark_out=<file>`
  (`.claude/skills/cpp-testing/references/benchmarks.md`).
- **Latency under load:** an open-loop run with latency counted from the intended send time;
  p50, p99, p99.9, p99.99, the maximum and the sample count, with enough samples beyond the highest
  percentile (`.claude/skills/cpp-profiling-observability/references/latency-measurement.md`).
- **Counters:** `perf stat -e cycles,instructions,cache-misses,branch-misses -- <bench>`, and
  `perf stat -d -- <bench>`.
- **Allocations per operation:** a counting `operator new` test around the path
  (`.claude/skills/cpp-memory-allocators/references/allocation-cost-and-detection.md`, section 3).
- **System calls and faults on the hot thread:** `perf trace -s -p <pid> -- sleep 10`;
  `perf stat -e page-faults,context-switches,cpu-migrations -p <pid> -- sleep 10`.
- **Where the time goes:** `perf record -g` on the profiling build, `perf report --no-children` for
  self time.
- **Noise:** several process invocations, not one; report the spread.

If `perf` is not installed or not permitted, say so and give the user the commands; do not change a
system setting to make it work.

## 4. Mechanism, then the change list

Name the bottleneck class (instruction throughput, memory bandwidth, memory latency,
synchronisation, I/O or queueing: `.claude/skills/low-latency-hpc-engineering/SKILL.md`) and the
counter that shows it. A path whose p99 is set by queueing at high utilisation needs capacity or
admission control, not a faster loop
(`.claude/skills/low-latency-hpc-engineering/references/latency-budgets-and-tails.md`).

Show the proposed changes before touching code:

| # | Change | Mechanism | Counter expected to move | Risk and trade-off | Skill |
|---|---|---|---|---|---|

Depth per kind of change: allocation `.claude/skills/cpp-memory-allocators/SKILL.md`; shared state
and orderings `.claude/skills/cpp-lock-free-concurrency/SKILL.md`; layout, branches, SIMD and
placement `.claude/skills/cpp-computer-architecture/SKILL.md`; inlining and codegen
`.claude/skills/cpp-compilers-codegen/SKILL.md`; dispatch and type erasure
`.claude/skills/cpp-templates-generic-programming/SKILL.md`; sockets and event loops
`.claude/skills/cpp-low-latency-networking/SKILL.md`. Ask which changes to apply (their numbers, or
none).

## 5. One change at a time

For each chosen change, in order:

1. Make the change, and only that change.
2. Build `build-perf` with warnings as errors.
3. Run the tests: `ctest --test-dir build-perf --output-on-failure --no-tests=error`, or the repo's
   preset.
4. Re-check correctness with the sanitizer configurations of `.claude/commands/cpp-validate.md`
   step 5: AddressSanitizer with UndefinedBehaviorSanitizer when the change touches memory,
   lifetimes, casts or size arithmetic; ThreadSanitizer when it touches shared state. For atomics,
   orderings or a lock-free structure, also the checks of
   `.claude/skills/cpp-lock-free-concurrency/SKILL.md` section 5: a written argument for each
   ordering, a stress test with more threads than cores, a model checker when orderings are weaker
   than `seq_cst`, and a benchmark against the mutex version. ThreadSanitizer does not judge
   orderings between atomics.
5. Measure the same benchmark, input and counters on `build-perf-base` and `build-perf`, interleaved
   (A, B, A, B), on the same machine. Compare with an interval, not two numbers: Google Benchmark's
   `tools/compare.py` on the two JSON files where the repo has the library's sources and SciPy is
   installed (installing it is the user's decision), or
   `python3 .claude/skills/low-latency-hpc-engineering/scripts/latency_stats.py before.txt --compare after.txt --unit us`
   for latency samples. Three outcomes: better, worse, cannot tell; "cannot tell" means more runs.
6. Keep the change only if the target metric moved beyond the noise and the predicted counter moved
   with it. Otherwise edit it back and record it as rejected with its numbers. A gain of a few
   percent that does not survive a change of code layout is not a gain
   (`.claude/skills/cpp-profiling-observability/SKILL.md`, "Benchmarking").

For a long loop of changes, hand steps 1 to 6 to the `cpp-low-latency-optimizer` agent. It cannot
ask the user anything, so give it everything decided: the target, the path, the baseline commands
and numbers, the chosen changes in order, the guardrails above, the two build directories, and "no
git". Re-run the final comparison yourself before reporting its result.

## 6. Stop

Stop when the target is met, when the chosen changes are done, or when nothing left moves the
metric. Say what limits the path now (the counter or the queueing argument), and list the host or
build settings that could help as proposals for the user, each with the measurement that would
justify it.

## 7. Report

Use the structure of `.claude/skills/low-latency-hpc-engineering/assets/optimization-report-template.md`:

```markdown
## Optimize: <path> (<metric>, target <value>: met | missed | not measurable here)

**Summary:** <what limited it, what changed, the headline numbers>

| Metric | p50 | p99 | p99.9 | p99.99 | max | samples |
|---|---|---|---|---|---|---|
| before | | | | | | |
| after | | | | | | |

| # | Change | Kept or rejected | Before | After | Interval | Counter that moved | Trade-off |
|---|---|---|---|---|---|---|---|

Machine and build: <CPU, kernel, governor and turbo state, compiler, flags, input>
Correctness: <tests, sanitizer configurations, stress and model-checker runs, with results>
Not measured: <production load, other hardware, cold start, anything only estimated>
Proposals for the user: <host or build settings, each with its measurement>
```

List the files changed and what to commit (run no git command), and append one line to
`.claude/progress.log`. The `build-perf-base` and `build-perf` directories can be deleted afterwards.
