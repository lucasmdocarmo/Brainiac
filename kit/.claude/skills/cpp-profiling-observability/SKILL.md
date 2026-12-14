---
name: cpp-profiling-observability
description: Finding out where time goes in a latency-critical C++ program and keeping it visible in production - the method first (USE and RED, on-CPU versus off-CPU, top-down microarchitecture analysis, sampling versus instrumentation, observer effect, benchmark hygiene and the statistics for comparing two versions), Linux perf in depth (stat, record, report, annotate, script, c2c, mem, lock, sched, trace, top, probe, permissions, frame-pointer, DWARF and LBR unwinding, precise events), flame graphs and their viewers (FlameGraph, differential and off-CPU graphs, Hotspot, Firefox Profiler, samply), eBPF tools for user-space engineers (bpftrace with current syntax, bcc runqlat, offcputime, funclatency, biolatency, tcpretrans), LTTng, DTrace, strace and ltrace, VTune, Valgrind Callgrind, Cachegrind and Massif, heaptrack, gperftools, Tracy, Perfetto, hardware counters through perf_event_open, tail-latency measurement (percentiles, coordinated omission, HdrHistogram, clock sources and RDTSC, wrk2 and k6, soak tests), and logging, metrics and tracing that a hot path can afford (Quill, spdlog, NanoLog, fmt, binary logging with deferred formatting, atomics exported off-thread, OpenTelemetry C++, prometheus-cpp, StatsD). Use when investigating a latency or throughput problem, choosing or reading a profiler, measuring tail latency, writing or reviewing a benchmark, adding logging, metrics or tracing to a hot path, or setting up performance regression checks in CI.
---

# Profiling, latency measurement and observability for low-latency C++

This skill is about evidence. Its position: a performance statement is a measurement with its method
attached, the method is chosen by the question, and whatever watches a hot path in production must
cost that path nothing it cannot afford.

Every statement was checked against primary sources on 2026-11-27 (the perf manual sources in the
Linux kernel tree, the kernel administration guide, the man pages, and each tool's own documentation,
headers and source at the version named); each reference file lists its sources. Fourteen example
programs are complete and were compiled without warnings on GCC 16.2 and Clang 23.1 and run on
Compiler Explorer; the portable ones were also compiled and run on MSVC 19.51, and those with shared state
were run under ThreadSanitizer and under ASan with UBSan. Four fragments could not be compiled there
and say so next to the code. Compiler Explorer has no `perf`, no eBPF and no PMU access: **no profiler
command in this skill was executed**; each was checked against the tool's manual. Tool options vary
with the version installed: confirm with `--help` on the target.

Linux is the platform throughout. Windows and macOS are mentioned only where something was verified.

## Safety

Many commands here observe the whole machine or change it: `perf` with `-a`, tracepoints and
probes, every eBPF tool, `sysctl` settings such as `perf_event_paranoid`, the frequency governor,
turbo and SMT switches, attaching to a running process. On anything but the user's own workstation
these are an administrator's decision. Describe the command and what it will show; the user runs it.
Never lower a kernel security setting, attach to a production process or install a tool as a side
effect of an investigation (`.claude/brainiac/BRAINIAC.md`).

## Reference files

| File | Read it for |
|---|---|
| `references/method-and-benchmarking.md` | USE and RED; on-CPU versus off-CPU; the top-down method and how to act on each category; sampling versus instrumentation; observer effect; machine and benchmark hygiene (governor, turbo, SMT, ASLR, layout bias); Google Benchmark and nanobench with compiled examples; statistics for comparisons and a compiled bootstrap comparison |
| `references/linux-perf.md` | building for profiling; permissions; events, modifiers, groups, multiplexing; `perf stat` and top-down; `perf record`; frame pointers versus DWARF versus LBR; PEBS, IBS, SPE; `report`, `annotate`, `script`, `diff`, `top`; uprobes and USDT; `perf mem` and `perf c2c`; `perf sched`, `perf lock`, `perf trace`; JIT and symbol problems |
| `references/flame-graphs.md` | reading a flame graph; the FlameGraph scripts; differential and off-CPU graphs; Hotspot, Firefox Profiler, samply, speedscope, KCachegrind |
| `references/ebpf-and-tracing.md` | cost and privileges of eBPF tracing; bcc tools with their options; bpftrace one-liners in current syntax; USDT probes; LTTng and DTrace in outline; `strace` and `ltrace` and what they cost |
| `references/profilers-and-instrumentation.md` | VTune; AMD uProf; Callgrind, Cachegrind, Massif, DHAT; heaptrack; gperftools; Tracy and Perfetto with examples; `perf_event_open` from code, libpfm4, PAPI |
| `references/latency-measurement.md` | what to report; coordinated omission with a simulation; a complete latency recorder; HdrHistogram_c; `clock_gettime`, the vDSO, `CLOCK_MONOTONIC` versus `_RAW`, RDTSC calibration; wrk2, k6, writing a load generator; soak tests |
| `references/logging-and-telemetry.md` | what telemetry costs a hot path; Quill, spdlog, NanoLog, {fmt}; a binary logger with deferred formatting; per-thread atomic metrics exported in Prometheus format; prometheus-cpp; StatsD over UDP; OpenTelemetry C++; back ends in outline |
| `references/investigation-playbook.md` | the investigation procedure from complaint to verified fix; regression gating in CI in four layers |

Related kit content: the first command per question and HPC profilers in
`.claude/skills/low-latency-hpc-engineering/references/profiling-methodology.md`; latency budgets in
`.claude/skills/low-latency-hpc-engineering/references/latency-budgets-and-tails.md`; the mechanisms
that counters measure in `.claude/skills/cpp-computer-architecture/SKILL.md`; build flags, PGO and
code layout in `.claude/skills/cpp-compilers-codegen/SKILL.md`; isolating the CPUs being measured
and the kernel side of noise and wake-up latency in `.claude/skills/cpp-os-kernel-tuning/SKILL.md`.
Debuggers, core dumps and sanitizers belong to `.claude/skills/cpp-debugging/SKILL.md`.

## 1. The order of work

1. **A question with a number**: metric, measurement points, percentile, target, workload.
2. **Reproduce** under controlled load and a controlled machine.
3. **Classify cheaply** before profiling: is the thread on a CPU or waiting, does it enter the
   kernel, does it fault, does it migrate (`perf stat`, `perf trace -s`).
4. **Pick the instrument by the class**:

   | The problem is | Instrument |
   |---|---|
   | too many instructions, a hot function | sampling profile, flame graph, annotate |
   | same instructions, more cycles | top-down, then a precise sample on the event that names the mechanism |
   | contended cache line | `perf c2c` |
   | waiting | off-CPU stacks |
   | scheduling delay | `runqlat`, `perf sched timehist` |
   | system calls, page faults | `perf trace`, a page-fault profile |
   | allocations | counting test, heaptrack |
   | a rare slow instance | instrumentation: stage timestamps, a flight recorder, a timeline tool |
   | a small change between two builds | deterministic counts first, then interleaved timed runs with an interval |

5. **Change one thing**, predict which counter moves, measure before and after in one session.
6. **Keep the proof and add a gate** so the property stays.

The full procedure is `references/investigation-playbook.md`.

## 2. Rules

### Measuring

- **Report a distribution**: percentiles to the level of the requirement, the maximum, and the
  sample count. Never a mean alone.
- **Merge histograms, never average percentiles.**
- **Use an open-loop load and count latency from the intended send time.** A closed-loop tester
  hides exactly the stalls you are looking for (coordinated omission).
- **Check the clock on the target.** `clock_gettime` is fast only while the kernel's clock source
  can be read through the vDSO; on one of two hosts measured for this skill it was a system call
  twenty times slower. The TSC is a clock only when invariant, calibrated and ordered with
  `LFENCE`/`RDTSCP`.
- **Know what the measurement costs** and that it is inside what it measures.
- **Record the machine state with every number**: governor, turbo, SMT, isolation, kernel,
  compiler, flags, commit.

### Profiling

- **Count before sampling.** `perf stat` is nearly free and decides which profile to take.
- **Decide on-CPU or off-CPU first.** A CPU profile of a waiting thread shows nothing.
- **Profile the release build with symbols**, and make the unwinding method match the build:
  frame pointers for regular profiling and for every BPF tool, DWARF for a binary you cannot
  rebuild, LBR on supported Intel hardware.
- **A broken stack is not evidence.** Fix `[unknown]` frames before reading the profile.
- **Self time and inclusive time are different columns.** `perf report` sorts by inclusive time
  when call graphs are present; `--no-children` shows self time.
- **A sampled instruction address skids** unless the event is precise (`:pp`, PEBS, IBS).
- **Few events at a time**, grouped when a ratio matters; a multiplexed count is an estimate.
- **Sampling finds what is common; tails need instrumentation.**
- **`perf lock` reports kernel locks.** A contended `std::mutex` is found through futex tracing
  and off-CPU stacks.
- **Valgrind's tools give exact counts, not timings**, and run one thread at a time.
- **Heap profilers see only what goes through the hooked `malloc`.**
- **Every probe and tracer costs per event.** Do not leave a uprobe on a hot function; do not
  measure latency under `strace`.

### Benchmarking

- **Fix the machine state, interleave the two versions, repeat, and compare with an interval.**
- **Three outcomes**: pass, regression, cannot tell. The third means more runs.
- **Distrust a difference of a few percent** until it survives a change of code layout.
- **Check that the compiler did not delete the benchmark.**
- **A warm microbenchmark does not describe a cold path or a tail.**

### Telemetry on a hot path

- **The critical thread does not format, allocate, lock or enter the kernel to log.** It copies
  fixed-size data into a preallocated single-producer queue; another thread does the rest.
- **A full queue drops and counts.** Blocking the hot thread on its logger is a latency bug;
  silent loss is an observability bug.
- **Metric updates are increments of memory the thread owns.** Labels are resolved at start-up;
  text, HTTP and UDP belong to a management thread.
- **Know what a library call does before putting it on the path**: spdlog's async mode formats on
  the caller and takes a mutex; prometheus-cpp's `Histogram::Observe` takes a mutex and
  `Family::Add` allocates; an OpenTelemetry span is a heap object.
- **Trace at the edges, sample, batch**, and alarm on dropped spans.
- **Nothing secret or personal** in a log line, a metric label or a span attribute.

## 3. Common mistakes

| Mistake | What goes wrong | Do instead |
|---|---|---|
| reporting average latency | the tail, which is the requirement, is invisible | percentiles, maximum and count |
| a "send, wait, send" load test | stalls are recorded as one sample | open loop; count from the due time |
| averaging p99 across threads or intervals | the result is not a percentile of anything | merge histograms |
| p99.99 from 20 000 samples | two samples decide the value | enough samples beyond the percentile; print the count |
| `perf record -g` without frame pointers | plausible but wrong call chains | build with frame pointers, or `--call-graph dwarf` / `lbr` |
| reading `Children` as self time | the event loop looks hot | `--no-children` |
| a CPU flame graph for a thread that blocks | the wait is not in the picture | off-CPU graph |
| `perf lock` for a `std::mutex` | it lists kernel locks | futex tracing, off-CPU stacks |
| `args->field` in a bpftrace script | rejected or deprecated syntax in current versions | `args.field` |
| timing a program under Valgrind or `strace` | measures the tool | counts from Valgrind; `perf trace` for system calls |
| comparing a benchmark with last week's stored number | compares two machine states | re-run the baseline in the same job, interleaved |
| "3 % faster" from one run each | inside the noise and the layout bias | repetitions, an interval, a second layout |
| `std::chrono::high_resolution_clock` for intervals | may be the wall clock, which can jump | `steady_clock`, verified on the target |
| RDTSC without checking invariance or ordering | wrong durations, out-of-order reads | CPUID check, calibration, `LFENCE`/`RDTSCP` |
| assuming `clock_gettime` never enters the kernel | on some hosts every call is a system call | check `current_clocksource`; measure |
| a synchronous logger on the critical thread | a `write` and a lock per message | binary record into a per-thread ring |
| an unbounded log queue | reallocation on the hot thread at the worst moment | bounded, preallocated, drop and count |
| labelled metric lookup per event | a mutex and possibly an allocation per update | resolve the series at start-up |
| one shared atomic counter updated by many cores | the cache line moves on every update | per-thread shards, summed by the reader |
| a span per message inside the core | an allocation and a queue operation each | trace at the edge; stage timestamps inside |
| a probe left attached after the investigation | a permanent tax on the path | remove probes; keep USDT points instead |

## 4. Proof to keep

| Claim | Evidence |
|---|---|
| The path meets its latency requirement | percentiles with counts from an open-loop run at peak rate on the reference host, histograms kept |
| The change made it faster | interleaved before/after runs, an interval on the difference, and the counter of the mechanism |
| The hot thread does not enter the kernel | `perf trace -s` for that thread over the steady state |
| It does not wait | `task-clock` at one CPU; an off-CPU profile with only the designed waits |
| It is not delayed by the scheduler | `runqlat` for the thread in the lowest buckets; no involuntary switches |
| No false sharing | `perf c2c report` without HITM on the hot structures |
| Telemetry does not disturb it | the latency distribution with telemetry on and off; dropped-record counters at zero under peak load |
| It will stay that way | the CI layers of `references/investigation-playbook.md` |

## 5. Trade-offs to state

- **Frame pointers** reserve a register everywhere for cheap, reliable stacks. Measure the cost on
  your workload; the alternative costs more at profiling time.
- **Instrumentation left in the binary** (USDT, Tracy or Perfetto events, stage timestamps) buys
  the ability to explain a tail and costs instructions on every pass. Put it at stage boundaries.
- **Dropping log and metric records** protects latency and loses information; blocking does the
  reverse. Choose per thread, export the drop count.
- **A stable benchmark machine** (turbo off, ASLR off, isolated cores) gives repeatable numbers
  that differ from production. Use it to compare versions, not to quote absolute figures.
- **Privileged observability** (eBPF, system-wide perf, kernel tracing) is the most informative
  and the most invasive. It is requested, time-boxed and removed.
- **Each tool here is tied to a platform or vendor**: perf, eBPF and LTTng to Linux; PEBS and LBR
  to Intel, IBS to AMD, SPE to Arm; VTune to x86. Say which when you report a result.

## Related skills

- `.claude/skills/cpp-computer-architecture/SKILL.md`: caches, TLBs, branch prediction, the
  pipeline, microbenchmark pitfalls.
- `.claude/skills/cpp-compilers-codegen/SKILL.md`: optimisation flags, frame pointers, LTO, PGO,
  BOLT, reading compiler output.
- `.claude/skills/cpp-memory-allocators/SKILL.md`: finding and removing allocations, pre-faulting,
  NUMA placement.
- `.claude/skills/cpp-lock-free-concurrency/SKILL.md`: queues, false sharing, memory ordering for the
  telemetry structures.
- `.claude/skills/cpp-low-latency-networking/SKILL.md`: socket and NIC-level latency, timestamping
  on the wire.
- `.claude/skills/cpp-os-kernel-tuning/SKILL.md`: CPU isolation, `rtla osnoise` and `timerlat`,
  real-time scheduling, kernel-side BPF programs.
- `.claude/skills/low-latency-hpc-engineering/SKILL.md`: latency budgets, operating-system tuning,
  HPC profilers.
- `.claude/skills/cpp-debugging/SKILL.md`: debuggers, core dumps, sanitizers.
- `.claude/skills/cpp-testing/SKILL.md`: sanitizer builds and test structure for the deterministic
  gates.
