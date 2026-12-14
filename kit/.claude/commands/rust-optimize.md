---
description: "Changes a Rust hot path to meet a stated latency, throughput or allocation target and proves it: a baseline from a benchmark, an allocation count and hardware counters first, then one change at a time, each with before and after numbers from the same machine, build profile and input, the tests, Miri, loom or the sanitizers re-run as the change requires, and tail percentiles up to p99.99 with the maximum. Asks when there is no target or no way to measure. Never claims a speed-up without numbers, never adds unsafe or removes a check without a measurement and a proof, and never changes profiles, compiler flags, dependencies or host settings as a side effect. Use when Rust code must get faster against a requirement."
argument-hint: "<hot path or benchmark> [--target <metric and value>]"
---

Arguments: $ARGUMENTS

Make a hot path meet a target, and prove every step. Measure before changing anything. Git: none;
to undo a change, edit the files back.

Guardrails for the whole run (`.claude/rules/rust/performance.md`, `.claude/rules/rust/hot-path.md`):

- Same results, same errors, same ordering guarantees, same public API, unless the user agrees to
  a change first.
- No change to `[profile.*]` (`opt-level`, `lto`, `codegen-units`, `panic`, `overflow-checks`),
  `rustflags`, `target-cpu`, PGO or the global allocator as a side effect. A build-setting change
  is a proposal with its measurement; the repo decides
  (`.claude/skills/rust-compiler-codegen-build/SKILL.md`).
- No bounds check, overflow check, lock or error check removed, no `get_unchecked`,
  `unwrap_unchecked` or other `unsafe` added, nothing made lock-free, without a measurement of
  the cost and a proof that the result is correct: a `// SAFETY:` comment, a Miri run, and for
  concurrent code the checks of step 5 (foundation 1 of `.claude/brainiac/rust.md`).
- A new dependency (an allocator, a faster hasher, a queue crate) is the user's decision
  (foundation 5). The default `HashMap` hasher is never replaced for keys an attacker can choose.
- Kernel, CPU isolation, frequency, interrupt and huge-page settings are proposals for the user,
  never commands you run (`.claude/skills/rust-embedded-os-systems/SKILL.md`).
  `perf_event_paranoid` included.

## 1. Target and a way to measure

Unless the arguments or the conversation already say, ask in one round, skipping what is
answered:

1. **Metric:** latency (which percentile, between which two points, at what offered load),
   throughput, allocations per operation, or memory.
2. **Target:** for example "p99.9 below 15 µs at 300k messages per second", "zero allocations per
   message after warm-up".
3. **Where it is measured:** the machine and the input. A number from another machine is not
   evidence for the target machine.
4. **What exists:** a benchmark (criterion, divan, gungraun), a load harness, a profile,
   histograms, earlier numbers.

No target: offer `/rust-hot-path-audit`, which reports without changing code, and stop unless the
user gives one. No way to measure (no benchmark, no harness, the target machine is out of reach):
offer `/rust-benchmark` to build the measurement first, and stop.

## 2. Map the path and the builds

- Map the path as `.claude/commands/rust-hot-path-audit.md` step 2 does, and read the review
  skill's "Hot-path checklist" (`.claude/skills/rust-code-review/SKILL.md`) for candidate causes.
- **Measure what ships:** the release profile, or the custom profile the repo ships with
  (`--profile <name>`), with the target CPU and `rustflags` of production. `cargo bench` uses the
  `bench` profile, which inherits `release`; a custom shipping profile must be passed with
  `--profile` (`.claude/skills/rust-debugging-profiling-observability/references/benchmarking.md`,
  section 3).
- **Keep the baseline.** Before the first change, build the unchanged code into its own target
  directory (`cargo build --release --target-dir target/perf-base`, the same for the benchmark
  with `cargo bench --no-run --target-dir target/perf-base`) and never rebuild it during this run;
  build every candidate into `target/perf`. `--message-format=json` on the `--no-run` build gives
  each benchmark executable's path (the `executable` field); run it directly with `--bench`,
  the flag `cargo bench` passes to every harness. For criterion, also save a baseline from the
  unchanged code: `cargo bench --bench <name> -- --save-baseline before`. Without git, these are
  the only way to run before and after side by side.
- **For profiles**, a build with line tables and symbols that keeps the shipping code generation:
  the repo's `profiling` profile if it has one; otherwise propose the one section 1 of
  `.claude/skills/rust-debugging-profiling-observability/references/profiling.md` shows (adding
  it changes no other build). Say which build each number came from.

## 3. Baseline, before any change

Record with every number: CPU model, kernel, governor, turbo, SMT and isolation state as the user
reports or the machine shows them, the Rust version, the profile and flags, and the input. Then:

- **Benchmark:** the repo's harness on the shipping profile, inputs and outputs through
  `std::hint::black_box` (`.claude/skills/rust-debugging-profiling-observability/references/benchmarking.md`).
- **Latency under load:** an open-loop generator that measures from the scheduled send time,
  recorded in an HDR histogram; p50, p99, p99.9, p99.99, the maximum and the sample count, with
  enough samples beyond the highest percentile
  (`.claude/skills/rust-debugging-profiling-observability/references/latency-measurement.md`,
  sections 3 to 6).
- **Counters:** `perf stat -e cycles,instructions,cache-misses,branch-misses -- <bench>`, and
  `perf stat -d -- <bench>`.
- **Allocations per operation:** a counting `#[global_allocator]` test around the path, in
  release (`.claude/skills/rust-memory-allocators/references/hidden-allocations.md`).
- **System calls and faults on the hot thread:** `perf trace -s -p <pid>`;
  `perf stat -e page-faults,context-switches,cpu-migrations -p <pid>`.
- **Where the time goes:** `perf record -F 999 -g` on the profiling build, then
  `perf report --no-children` for self time, or a flame graph
  (`.claude/skills/rust-debugging-profiling-observability/references/profiling.md`, sections 2
  and 3). An async service: Tokio's runtime metrics and poll-time histogram as well
  (`.claude/skills/rust-async-io-networking/references/tokio-runtime.md`, section 9).
- **Noise:** several process invocations, not one; report the spread.

If `perf` is not installed or not permitted, say so and give the user the commands; do not change
a system setting to make it work.

## 4. Mechanism, then the change list

Name what limits the path (instruction throughput, memory bandwidth, memory latency,
synchronisation, I/O, or queueing) and the counter that shows it, with the playbook in section 3
of `.claude/skills/rust-debugging-profiling-observability/references/playbook-and-review.md`. A
path whose tail is set by queueing at high utilisation needs capacity or admission control, not a
faster loop (`.claude/skills/advanced-rust-engineering/references/low-latency-and-tail.md`,
"Queueing").

Show the proposed changes before touching code:

| # | Change | Mechanism | Counter expected to move | Risk and trade-off | Skill |
|---|---|---|---|---|---|

Depth per kind of change: allocation and layout `.claude/skills/rust-memory-allocators/SKILL.md`;
shared state, atomics and locks `.claude/skills/rust-lock-free-concurrency/SKILL.md`; inlining,
bounds checks, dispatch and SIMD `.claude/skills/rust-compiler-codegen-build/SKILL.md`; tasks,
sockets and event loops `.claude/skills/rust-async-io-networking/SKILL.md`; clients and
serialisation `.claude/skills/rust-data-messaging/SKILL.md`; a check that seems to cost
`.claude/skills/rust-unsafe-ffi-security/references/hot-path-and-review.md`. Ask which changes to
apply (their numbers, or none).

## 5. One change at a time

For each chosen change, in order:

1. Make the change, and only that change.
2. Build `target/perf` with warnings denied (`.claude/commands/rust-validate.md` step 2).
3. Run the tests (`cargo test --workspace`, or the repo's runner plus `cargo test --doc`), with an
   empty run counted as a failure.
4. Re-check correctness for what the change touched: Miri under Stacked and Tree Borrows for any
   new or changed `unsafe`; for atomics, orderings or a lock-free structure, the evidence of
   `.claude/skills/rust-lock-free-concurrency/references/verification.md`: a written argument for
   each ordering, a loom model that was run (with its bound), Miri with many seeds, a stress test
   with more threads than cores, ThreadSanitizer where it applies (it does not understand
   `fence`), and a benchmark against the version with a lock. The commands are in
   `.claude/commands/rust-validate.md` steps 6 and 7.
5. Measure the same benchmark, input and counters on `target/perf-base` and `target/perf`,
   interleaved (A, B, A, B), on the same machine; for criterion,
   `cargo bench --bench <name> -- --baseline before` as well. Compare with an interval, not two
   numbers: the bootstrap of
   section 4 of `.claude/skills/rust-debugging-profiling-observability/references/benchmarking.md`
   on one timing per run, against a threshold fixed before looking. Three outcomes: better,
   worse, cannot tell; "cannot tell" means more runs.
6. Keep the change only if the target metric moved beyond the noise and the predicted counter
   moved with it. Otherwise edit it back and record it as rejected with its numbers. A small
   difference can be an accident of code layout: confirm it with a second, unrelated layout
   change or with the counters that explain it (same file, section 3).

For a long loop of changes, hand steps 1 to 6 to the `rust-low-latency-optimizer` agent. It cannot
ask the user anything, so give it everything decided: the target, the path, the baseline commands
and numbers, the chosen changes in order, the guardrails above, the two target directories, and
"no git". Re-run the final comparison yourself before reporting its result.

## 6. Stop

Stop when the target is met, when the chosen changes are done, or when nothing left moves the
metric. Say what limits the path now (the counter or the queueing argument), and list the host,
profile or dependency changes that could help as proposals for the user, each with the
measurement that would justify it.

## 7. Report

```markdown
## Optimize: <path> (<metric>, target <value>: met | missed | not measurable here)

**Summary:** <what limited it, what changed, the headline numbers>

| Metric | p50 | p99 | p99.9 | p99.99 | max | samples |
|---|---|---|---|---|---|---|
| before | | | | | | |
| after | | | | | | |

| # | Change | Kept or rejected | Before | After | Interval | Counter that moved | Trade-off |
|---|---|---|---|---|---|---|---|

Machine and build: <CPU, kernel, governor and turbo state, Rust version, profile, flags, input>
Allocations per operation: <before and after, from the counting test>
Correctness: <tests, Miri (both models), loom, stress and sanitizer runs, with results>
Not measured: <production load, other hardware, cold start, anything only estimated>
Proposals for the user: <host, profile or dependency changes, each with its measurement>
```

List the files changed and what to commit (run no git command), and append one line to
`.claude/progress.log`. The `target/perf-base` and `target/perf` directories can be deleted
afterwards (they are inside the repo's `target/`).
