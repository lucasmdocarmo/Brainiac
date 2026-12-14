# Performance investigation playbook and regression gating

Two procedures: how to take a performance complaint to a verified fix, and how to stop a regression
from merging. Both are built from the tools in the other reference files of this skill; the commands
here were checked against the same sources and were not executed. The gating recipe uses the
bootstrap comparison program of `references/method-and-benchmarking.md` (section 8), which was
compiled and run.

## Part A. Investigation playbook

### Step 0. Write the problem down

| Field | Example |
|---|---|
| metric and points | p99.9 of order-to-ack latency, from last byte read to last byte written |
| observed and target | 180 µs observed, 50 µs target |
| since when | after release 4.12; or "always, never measured" |
| workload | replay of a recorded session at 1x, 40 k messages per second peak |
| environment | host model, kernel, isolation settings, build flags, the commit |
| what is not affected | p50 unchanged at 6 µs |

"p50 unchanged, tail worse" already says a lot: the common path is the same; something rare takes
long. That is a tracing problem, not a sampling problem. "Everything 15 % slower" is a sampling and
counting problem.

Reproduce it before anything else, with the measurement method of
`references/latency-measurement.md`: open-loop load, percentiles with sample counts, the clock
checked. If it does not reproduce on a test host, compare the environments (step 1) before
suspecting the code.

### Step 1. Check the machine before the program

A wrong environment explains more "regressions" than code does. Each line has its owner file in this
kit; all are read-only checks.

- frequency governor, turbo, SMT sibling activity (`references/method-and-benchmarking.md`,
  section 6);
- the hot thread's affinity and whether anything else runs on its core
  (`perf sched timehist`, `runqlat -p`);
- the clock source (`current_clocksource`), because a clock that became a system call slows every
  timestamp (`references/latency-measurement.md`, section 5);
- NUMA placement of the process's memory and its threads (`numastat -p`);
- transparent huge page mode, swap, memory pressure;
- the build: optimisation level, `-march`, LTO and PGO state, assertions, the allocator actually
  linked (`.claude/skills/cpp-compilers-codegen/SKILL.md`);
- for a regression: what changed besides the code (kernel, libc, compiler, firmware, a neighbour on
  the host).

### Step 2. Classify with counters, in one minute

```bash
perf stat -d -p <pid> -- sleep 10
perf stat -e task-clock,context-switches,cpu-migrations,page-faults --per-thread -p <pid> -- sleep 10
perf trace -s -p <pid> -- sleep 10
```

| Finding | Class | Go to |
|---|---|---|
| hot thread below one CPU, voluntary switches | waiting: locks, I/O, sleeps | step 3b |
| involuntary switches, migrations | scheduling: shares the core | step 3c |
| page faults in steady state | memory not pre-faulted, or the allocator returning and regaining memory | step 3d |
| system calls on the hot thread | kernel entries on the path | step 3d |
| one full CPU, instructions up against the baseline | more work per message | step 3a |
| one full CPU, instructions equal, cycles up | same work, slower: misses, mispredictions, frequency | step 3a with top-down |
| nothing differs, only the tail | rare events | step 4 |

### Step 3a. On-CPU: where, then why

1. `perf record -F 999 -g -p <pid> -- sleep 30`, then a flame graph and
   `perf report --no-children`. With a baseline build available, a differential flame graph
   (`references/flame-graphs.md`).
2. If one function dominates: `perf annotate` on it; read the hot instructions
   (`.claude/skills/cpp-computer-architecture/references/reading-assembly.md`).
3. Ask why with top-down: `perf stat --topdown` or `toplev -l2` on the pinned thread.
   - **bad speculation**: `perf record -e branch-misses:pp`, find the branch.
   - **back-end, memory**: `perf record -e cache-misses:pp -g`, `perf mem report`; for several
     threads `perf c2c report` for false sharing.
   - **front-end**: code size and layout; look at iTLB and instruction-cache events, consider
     profile-guided layout.
   - **retiring high**: the code executes too many instructions: look for copies, repeated work,
     missed inlining or vectorisation (`.claude/skills/cpp-compilers-codegen/SKILL.md`).
4. Search the profile for what must not be there: allocation functions, `memcpy` of large objects,
   `clock_gettime`, exception machinery, hash-table internals, virtual-call thunks in the inner
   loop.

### Step 3b. Waiting

1. Off-CPU stacks: `offcputime -df -p <pid> 30` or `perf record --off-cpu`, rendered as an off-CPU
   flame graph, idle waits filtered out.
2. `futex` under a mutex: find the holder. Lock hold time is the question, not the wait: instrument
   the critical section, or use a lock-aware tool (Tracy's `TracyLockable`, VTune Threading).
   `perf lock` is for kernel locks only.
3. I/O under the stack: is it a log write, a synchronous flush, a DNS lookup, a blocking socket?
   Move it off the thread (`references/logging-and-telemetry.md`).
4. A condition-variable wait that is the normal idle state is not a finding. A wake-up latency
   after it is: `runqlat` and the idle-state configuration of the core.

### Step 3c. Scheduling

`perf sched timehist --pid=<pid>` on a `perf sched record` capture (privileged) shows each delay and what ran instead. The causes are
configuration: no isolation, an interrupt routed to the core, a kernel thread, the SMT sibling,
frequency transitions. The operating-system side is described in
`.claude/skills/cpp-os-kernel-tuning/SKILL.md` (isolation, interrupts, idle states, and the
`rtla osnoise` and `timerlat` measurements), with an overview in
`.claude/skills/low-latency-hpc-engineering/references/os-and-kernel-tuning.md`; changes there are the
administrator's.

### Step 3d. Kernel entries and faults on the hot thread

- `perf trace -s` names the system calls; `perf trace --call-graph dwarf -e <call>` or
  `strace -k` on a test instance names the caller.
- `perf record -e page-faults -g` names the code that touches fresh pages. The cure is memory
  obtained and touched at start-up (`.claude/skills/cpp-memory-allocators/references/os-memory.md`).
- An allocator call on the path: count allocations in a test and find them with heaptrack
  (`.claude/skills/cpp-memory-allocators/references/allocation-cost-and-detection.md`).

### Step 4. The tail: rare events

Sampling shows the average message. For the slow ones:

1. **Instrument stage boundaries** with timestamps on every message, recorded with the binary
   logger of `references/logging-and-telemetry.md`: receive, decode, decide, encode, send.
2. **Keep a flight recorder**: the last N records in a ring, dumped when a message exceeds a
   threshold. The dump shows which stage was slow and what happened just before.
3. **Correlate the slow instances with system events** by time: scheduler switches and interrupts
   on that core (`perf sched`, LTTng, Perfetto's system backend), page faults, allocator slow
   paths, log rotation, another thread's periodic work, another thread writing to a cache line the
   hot thread reads (`perf c2c`).
4. **Check periodicity.** Slow messages every 1 s, 100 ms, or at a round rate point at a timer:
   a housekeeping thread, a statistics flush, the kernel's tick, a frequency or thermal event.
5. **Check first-use effects.** The first message after idle, after connect, on a code path not
   exercised in warm-up: cold caches, lazy binding, lazy initialisation, page faults. Warm these
   paths at start-up.
6. Only then attach heavier tools to the window where it happens.

### Step 5. Change one thing and prove it

- One change per measurement. State the hypothesis and the counter or stage that must move before
  measuring.
- Measure before and after in the same session, interleaved, with enough repetitions for an
  interval (`references/method-and-benchmarking.md`, section 8).
- The mechanism's counter must move *and* the metric from step 0 must move. One without the other
  is not a fix.
- Re-check the percentiles above the one you targeted, the maximum, resident memory and
  throughput: an optimisation that moves p99 and worsens p99.99 is a different trade.
- Keep the evidence: commands, raw outputs, the commit of each build, the machine state. The
  report template in
  `.claude/skills/low-latency-hpc-engineering/assets/optimization-report-template.md` fits.

### Reading someone else's numbers

Ask, in this order: what was the load and was it open-loop; how many samples; which percentile and
which clock; what build and which machine state; was the baseline measured in the same session; what
did the tool cost; could the difference be layout. An answer missing two of these is a hypothesis.

## Part B. Regression gating in CI

A gate has to be cheap enough to run on every change, stable enough not to cry wolf, and sensitive
enough to matter. No single measurement has all three properties, so use layers.

### Layer 1: deterministic counts, on every change, on any runner

These do not depend on the machine's timing, so they work on shared, virtualised CI runners.

| Check | How | Fails when |
|---|---|---|
| allocations on the hot path | a unit test with a counting `operator new` or a counting memory resource around the hot function | the count is not the expected constant (usually zero) |
| system calls on the hot path | a test that runs the steady state under `strace -f -c` or a seccomp filter in a test build | any call outside the allowed list |
| instructions executed | `valgrind --tool=cachegrind` on a fixed-input benchmark binary, compare the totals with `cg_annotate` (it can diff two output files); or `perf stat -x, -e instructions:u` where the runner exposes a PMU | the count grows by more than a small tolerance, for example 1 % |
| binary and hot-function size | size of the section or symbol | grows beyond a tolerance |
| record and struct layout | `static_assert` on `sizeof` and `offsetof` | a hot structure changed size or a field moved across a cache line |

Instruction counts under Cachegrind are, in the Valgrind manual's words, highly reproducible, and
for some programs perfectly so. They are not time: a change that adds a cache miss and removes ten
instructions passes this layer and is slower. That is what layer 2 is for.

### Layer 2: timed microbenchmarks, on a dedicated runner

Requirements for the runner: bare metal or a pinned, unshared VM; the machine state of
`references/method-and-benchmarking.md` section 6 fixed and recorded; nothing else scheduled on it
during a run.

Procedure:

1. Build the baseline (the merge target) and the candidate in the same job with the same toolchain
   and flags.
2. Run both, **interleaved**, each several times:

   ```bash
   # not executed here; the flags are from the Google Benchmark user guide
   for i in 1 2 3 4 5 6; do
     taskset -c 3 ./bench_base --benchmark_filter='^hot_' --benchmark_repetitions=5 \
         --benchmark_report_aggregates_only=true --benchmark_out=base_$i.json --benchmark_out_format=json
     taskset -c 3 ./bench_cand --benchmark_filter='^hot_' --benchmark_repetitions=5 \
         --benchmark_report_aggregates_only=true --benchmark_out=cand_$i.json --benchmark_out_format=json
   done
   ```

3. Compare with an interval, not two numbers: either Google Benchmark's `tools/compare.py`
   (Mann-Whitney U test on the repetitions) or the bootstrap comparison in
   `references/method-and-benchmarking.md`, fed with the per-run medians.
4. Three outcomes:
   - **pass**: the whole confidence interval of the slowdown is below the tolerance;
   - **regression**: the whole interval is above it. The job fails and prints both distributions;
   - **inconclusive**: the interval straddles the tolerance. Run more repetitions once; if still
     inconclusive, report it as such and let a person decide. Do not turn it into a pass.
5. Choose the tolerance from the noise you measured on that runner: run the baseline against
   itself twenty times and look at the spread of the reported change. A tolerance inside that
   spread fails at random.

Pitfalls:

- A stored baseline number from last week compares two machine states. Always re-run the baseline
  in the same job.
- Many benchmarks multiply false alarms. Gate on a short list of hot-path benchmarks; track the
  rest as trends.
- A benchmark that the optimiser has hollowed out reports an improvement. Review surprising gains
  as carefully as losses.
- Layout noise: when a small regression appears on an unrelated change, re-run with a different
  link order or with ASLR on and several process launches before blaming the change.

### Layer 3: latency under load, nightly or before release

1. Start the service with its production configuration on the dedicated host.
2. Drive it with an open-loop generator at the planned peak rate and at a multiple of it, long
   enough for the highest percentile in the requirement
   (`references/latency-measurement.md`, sections 1 and 6).
3. Record full histograms per interval and merge them; keep the files as build artefacts.
4. Gate on percentiles with headroom against the requirement, for example p99 and p99.9, and on
   zero for the counters that must be zero: dropped requests in the generator, dropped log records,
   allocations and page faults in steady state. Report the maximum; investigate it by hand.
5. Compare with the previous release's histograms from the same host, percentile by percentile.

### Layer 4: soak, weekly or per release

Hours of realistic load; pass criteria on plateaus of memory, descriptors and latency per interval
(`references/latency-measurement.md`, section 7).

### What to store

For every run of layers 2 to 4: the commit, compiler and flags, kernel version, CPU model,
governor, turbo, SMT, isolation and clock-source state, the raw result files, and the comparison
output. A trend chart of the medians over time catches the slow drift that no single gate does:
twenty changes of 0.4 % each.

### What a gate cannot do

It protects the workloads it runs. A gate with only warm microbenchmarks says nothing about cold
paths, start-up, contention or the tail. Keep the workload list under review with the incident
history: every production latency incident should leave a benchmark or a soak criterion behind.

## Checklists

Before starting an investigation:

- [ ] Metric, points, percentile, target and workload are written down.
- [ ] The problem reproduces under an open-loop load on a controlled host.
- [ ] The machine state was checked and recorded.

Before claiming a fix:

- [ ] Before and after measured in one session, interleaved, with an interval.
- [ ] The mechanism's counter moved and the target metric moved.
- [ ] Higher percentiles, maximum, memory and throughput did not get worse.
- [ ] Layer 1 checks exist for the property that was fixed, so that it stays fixed.

## Sources

The commands and facts in this file are sourced in the reference files it points to:
`references/linux-perf.md`, `references/method-and-benchmarking.md`, `references/flame-graphs.md`,
`references/ebpf-and-tracing.md`, `references/profilers-and-instrumentation.md`,
`references/latency-measurement.md`, `references/logging-and-telemetry.md`. Additional: Valgrind
manual, Cachegrind chapter (`cg_annotate` diff mode, reproducibility of instruction counts):
https://valgrind.org/docs/manual/cg-manual.html ; Google Benchmark `docs/tools.md` and
`docs/user_guide.md`: https://github.com/google/benchmark
