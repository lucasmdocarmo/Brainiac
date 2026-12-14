# Investigation playbook and review checklist

How to go from "it is slow" or "it crashed" to a mechanism and a fix, in an order that
avoids the usual wasted days, and what to check when reviewing code for debuggability and
observability. The tools are explained in the other files of this skill; this one says which
to pick and when. Every command here is run by the user, on a machine where they are allowed
to profile and trace.

## 1. Before measuring anything

1. **Write the question as a number.** "p99.9 of order acknowledgement above 80 µs at 50 000
   messages per second since release 4.2", not "it got slower".
2. **Reproduce it on a build you control**, with the production profile and target CPU, the
   production rate, and the same input shape. A problem that only exists in production needs
   production telemetry first (section 4).
3. **Find out whether the time is on the CPU.** `perf stat -e
   task-clock,context-switches,cpu-migrations,page-faults -p <pid> -- sleep 10`: "CPUs
   utilized" well below one for a thread that should be busy means it waits, and CPU
   profiles will not explain it.
4. **Change one thing at a time**, and keep the measurement identical before and after.

## 2. Symptom to first tool

| Symptom | First measurement | Then | File |
|---|---|---|---|
| Mean fine, p99 or max bad | HDR histogram per interval, open-loop load at the real rate | Find when the slow samples happen; trace one window (off-CPU stacks, scheduler latency, system calls) | `latency-measurement.md`, `ebpf-and-tracing.md` |
| Throughput low, CPU busy | `perf stat -d`, then `perf record -g` and a flame graph | Top-edge plateaus; then counters for the mechanism (cache misses, branch misses) | `profiling.md` |
| Throughput low, CPU idle | Off-CPU stacks (`perf record --off-cpu`, `offcputime`) | Lock contention, blocking I/O, a starved runtime | `profiling.md` section 5 |
| Latency grows with uptime | Soak run with per-interval histograms and RSS | Heap profile (heaptrack, jemalloc profiling) for growth; queue depths | `profiling.md` section 6, `latency-measurement.md` |
| Async service stalls | Tokio runtime metrics (poll times, busy duration), tokio-console in a diagnostic build | A task that blocks or never yields; a task dump | `.claude/skills/rust-async-io-networking/references/tokio-runtime.md`, `debuggers-and-crashes.md` |
| Many system calls per message | `strace -c -f -p <pid>` for counts, `perf trace -s` for times | Batch, buffer, or move work off the thread | `.claude/skills/rust-async-io-networking/references/measuring-and-review.md` |
| Two threads slower than one | `perf c2c record` | False sharing, a contended atomic or lock | `.claude/skills/rust-lock-free-concurrency/references/false-sharing.md` |
| Crash, `SIGSEGV`, corrupted data | Core dump with matching debug information; then Miri, ASan, TSan on the tests that reach the code | `unsafe` code, FFI, a data race | `debuggers-and-crashes.md`, `ub-detection.md` |
| Panic in production | The panic hook's line and backtrace; the core if `panic = "abort"` | The broken assumption named in the `expect` message | `debuggers-and-crashes.md` section 4 |
| Hang | Every thread's stack, twice, seconds apart | Deadlock, livelock, a blocked executor thread | `debuggers-and-crashes.md` section 6 |
| Fails only in release | Miri and sanitizers on the same test; overflow checks on in a release-like profile | Undefined behaviour or an optimisation-dependent race | `ub-detection.md` |
| Fails one time in a thousand | `rr record --chaos` in a loop; Miri with many seeds; loom for the protocol | Replay the failing recording backwards | `debuggers-and-crashes.md` section 7 |
| Slower after a toolchain upgrade | The same benchmark on both toolchains; `cargo-bisect-rustc` with a script | The pull request that changed code generation | `debuggers-and-crashes.md` section 10 |

## 3. From hypothesis to mechanism

A profile says where; a counter says why. Before changing code, name the mechanism and
confirm it with a measurement that would look different if the hypothesis were wrong:

| Hypothesis | Confirming measurement |
|---|---|
| Allocation on the path | A counting allocator shows allocations per operation above zero; `malloc` and `free` in the flame graph |
| Cache misses | `perf stat -e cycles,instructions,cache-misses,LLC-load-misses` before and after, on the same work; IPC falls as misses rise |
| Branch misprediction | `branch-misses` per thousand instructions in the hot loop; a branchless version changes it |
| Lock contention | Off-CPU stacks under `futex_wait` from your lock; `perf trace -s -e futex` |
| Scheduling delay | `runqlat` or `perf sched timehist` for the thread |
| Page faults | `perf stat -e page-faults` rising in steady state |
| False sharing | `perf c2c` HITM lines at different offsets written by different threads |
| Timer or system-call overhead | `perf trace -s`; the system call in the flame graph |

Then change one thing, re-run the same measurement, and keep the before and after numbers
with the change. A gain without a mechanism is a coincidence until a second measurement
explains it.

## 4. Production telemetry worth having before the incident

- A latency histogram per hot path and per interval, exported from a reporter thread
  (`latency-measurement.md`, section 4), with p50 to p99.99 and the maximum.
- Counters for everything dropped on purpose: log records, metrics, messages refused by a
  full queue, spans dropped by the exporter (`tracing-appender`'s error counter, the batch
  processor's drops).
- Queue depths at every hand-off, and the Tokio runtime metrics if the service is async.
- A panic counter and a one-line structured panic report (`debuggers-and-crashes.md`).
- Line tables in what ships, or a debug file kept by build ID, so that a profile or a core
  from production can be read.
- Frame pointers in the production build if anyone will profile it in place; the decision
  and its measured cost written down.

## 5. Review checklist

For a change to code with a latency budget, or to how the service is observed.

**Hot path**

- [ ] No `println!`, `eprintln!`, `dbg!` or blocking log call on the path (Clippy's
      `print_stdout`, `print_stderr` and `dbg_macro`, group `restriction`, can enforce it).
- [ ] Log records on the path are plain data sent with a non-blocking `try_send`; drops are
      counted and exported.
- [ ] No `format!`, `to_string` or `#[instrument]` without `skip_all` on the path; expensive
      message preparation guarded by `tracing::enabled!`.
- [ ] Counters written by one thread are per thread, on their own cache lines; no shared
      counter incremented by every thread per message.
- [ ] No span per message; spans per request or batch, head-sampled.
- [ ] Timestamps taken once and reused; their cost known on the target (`Instant` or a
      checked TSC clock).
- [ ] No `Backtrace::capture` or `force_capture` on a path that is not already an error path.

**Measurement**

- [ ] Latency claims come with p50 to p99.99, the maximum, the sample count, the rate, the
      machine and the build.
- [ ] Load is open-loop, or the closed-loop numbers are labelled as such and corrected.
- [ ] Benchmarks use `black_box` on inputs and outputs, run on the shipping profile, and
      compare repeated runs with a stated threshold.
- [ ] A hot-path allocation test exists and asserts zero in steady state.
- [ ] An instruction-count gate or a dedicated-machine benchmark covers the hot functions.

**Debuggability**

- [ ] `panic` strategy chosen on purpose; with `abort`, buffered logs and telemetry are
      flushed in the panic hook or accepted as lost.
- [ ] `expect` messages state the broken assumption.
- [ ] Debug information (at least line tables) available for every shipped build, matched
      by build ID.
- [ ] Every `unsafe` block has a test that reaches it and runs under Miri, or a stated
      reason why it cannot (FFI, system call) and the sanitizer job that covers it instead.
- [ ] Probe points intended for tracing are `#[inline(never)]`, and `#[unsafe(no_mangle)]`
      with a `// SAFETY:` comment when their name must be stable.

**Exporters and libraries**

- [ ] Every telemetry queue is bounded, including exporter queues that default to unbounded
      (`cadence`'s `QueuingMetricSink`, `ftlog`'s `unbounded()`).
- [ ] Exporters run on their own threads; their listen addresses are chosen, not defaulted.
- [ ] Shutdown flushes logs and spans within a deadline, and the guards (`WorkerGuard`,
      ftlog's guard, the tracer provider) live until then.
- [ ] Histograms exported in a form that can be aggregated across instances when the service
      runs more than one.
- [ ] Crate versions pinned for the 0.x telemetry crates, with the changelog read on upgrade.
