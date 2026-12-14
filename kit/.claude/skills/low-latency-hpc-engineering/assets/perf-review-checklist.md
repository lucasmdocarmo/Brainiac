# Performance review checklist

Two gates. **Gate A** reviews a *claim* (a benchmark, a report, a "this is 3x faster" PR
description). **Gate B** reviews the *code* that makes the claim true. Most bad performance work
passes B and fails A.

Mark each item pass / fail / not-applicable. A "not-applicable" needs a reason.

---

## Gate A — the claim

### A1. Is there a number, and does it have units?

- [ ] Absolute units, not ratios alone: ns/op, cycles/element, GB/s, allocations/op, µs at p99,
      node-hours per job. A ratio without a baseline is unfalsifiable.
- [ ] Baseline and candidate built from the same source tree, same compiler, same flags except the
      change under test.
- [ ] The workload is representative, and the reviewer is told how it differs from production.

### A2. Is it a distribution?

- [ ] p50 / p90 / p99 / p99.9 / p99.99 / max reported, not a mean, with the sample count (a p99.99
      needs far more than 10,000 samples to be more than the maximum).
- [ ] At least 5 separate **process invocations**, not 5 iterations inside one process. Run-to-run
      variance across processes is where layout luck, ASLR, and allocator state show up.
- [ ] Run-to-run spread reported alongside the point estimate.
- [ ] Confidence interval or non-parametric test on the difference
      (`scripts/latency_stats.py --compare`). If the CI of the difference includes zero, there is
      no result yet.

### A3. Was the environment controlled?

- [ ] Cores pinned; the pinning is stated.
- [ ] Frequency policy stated: fixed, or turbo documented.
- [ ] Machine quiesced (no other tenants, no background builds), or the contention is disclosed.
- [ ] Warmup performed and its length justified; caches, branch predictors, and page tables warm.
- [ ] Explicit list of what was **not** controlled. This item is what separates a measurement from
      a screenshot.

### A4. Latency benchmarks specifically

- [ ] Open-loop load generation, or coordinated omission explicitly corrected
      (`scripts/latency_stats.py --correct-co --interval ...`). A closed-loop harness that waits
      for a response before sending the next request cannot observe the stall it caused.
- [ ] Load level stated, and the measurement is not at a utilization the service never sees.
- [ ] Percentiles are not averaged across shards, windows, or hosts. The mean of p99s is not a p99.

### A5. Microbenchmarks specifically

- [ ] The result is not dead-code-eliminated: `benchmark::DoNotOptimize` / `std::hint::black_box`
      on inputs and outputs.
- [ ] Constants are not folded — inputs come from outside the timed region.
- [ ] The measured region is larger than the timer's resolution and overhead.
- [ ] The working set matches reality. A benchmark that fits in L1 while production spills to DRAM
      measures a different machine.

### A6. Is the result compared against the ceiling?

- [ ] Roofline position computed (`scripts/roofline.py`): arithmetic intensity, ridge point, bound
      classification, and percent of attainable.
- [ ] If memory-bound: measured GB/s vs STREAM on the same machine.
- [ ] If compute-bound: measured GFLOP/s vs peak for the actual instruction mix and clock.
- [ ] A speedup that is still at a low fraction of attainable is reported as such rather than as a
      victory.

### A7. Is the mechanism identified?

- [ ] A named bottleneck class: instruction throughput, memory bandwidth, memory latency,
      synchronization, I/O, or queueing.
- [ ] A counter or profile that moved in the direction the mechanism predicts. If IPC, MPKI, stall
      cycles, or the flame graph did not change, the improvement is unexplained and may not
      survive a compiler upgrade.
- [ ] TMA level ≥ 2 for core-bound work, not just wall-clock before/after.

### A8. Scaling claims

- [ ] A model is attached: Amdahl (strong), Gustafson (weak), USL (contention/coherency), Little's
      law and queueing (latency under load). `scripts/scaling_analysis.py`.
- [ ] If throughput is retrograde, κ is reported and N\* is stated. Extrapolating without USL is
      how "it will be fine at 512 nodes" gets written down.
- [ ] Efficiency, not just speedup: speedup / N.

### A9. Reproducibility

- [ ] Machine named: microarchitecture, core count, memory configuration, NUMA topology.
- [ ] Kernel version, relevant tuning (hugepages, isolcpus, governor, cgroup limits).
- [ ] Compiler and version, full optimization flags, LTO/PGO/BOLT state.
- [ ] Command line and data set available to whoever must reproduce it.
- [ ] For a distributed run: node count, interconnect, placement policy, MPI/NCCL version.

---

## Gate B — the code

### B1. Data layout

- [ ] Hot fields separated from cold; struct size and padding checked
      (`scripts/struct_layout.py`, then `pahole` or `-Zprint-type-sizes` on the real binary).
- [ ] Concurrently written fields on separate cache lines; padding is the cache-line size of the
      deployment targets (64 B on x86-64; larger where the platform requires it).
- [ ] AoS/SoA choice justified by which fields the hot loop actually touches.
- [ ] Allocation on the hot path is zero, or bounded and justified.
- [ ] No `std::unordered_map` / `HashMap` with the default hasher on a latency-critical path
      without a measured reason.

### B2. Loops and codegen

- [ ] Vectorization confirmed from compiler remarks or disassembly, not assumed
      (`-Rpass-analysis=loop-vectorize`, `-fopt-info-vec-missed`).
- [ ] Dependency chains broken with multiple accumulators where latency, not throughput, binds.
- [ ] Bounds checks and aliasing addressed deliberately: `__restrict` / iterator or chunk-based
      Rust code, rather than `unsafe` sprinkled to silence the checker.
- [ ] `-march` / `target-cpu` matches the deployment fleet's floor. `-march=native` inside a
      container image is a SIGILL incident waiting for a scheduler decision.
- [ ] Runtime dispatch present if the fleet is heterogeneous, with the dispatch cost hoisted out of
      the hot loop.

### B3. Concurrency and the memory model

- [ ] Every atomic carries a stated ordering **and a one-sentence justification**. Unannotated
      `Relaxed` is a defect.
- [ ] The simplest thing that works was tried first: no sharing → single-writer → mutex →
      lock-free. Lock-free code without a measured contention problem is a maintenance liability.
- [ ] Reclamation scheme named (hazard pointers, EBR, RCU, refcount, never-free) and ABA addressed.
- [ ] Progress guarantee stated: obstruction-free / lock-free / wait-free, and whether a preempted
      thread can stall others.
- [ ] Verified with the right tool: TSan, `loom` (Rust), Miri, or a model checker for anything
      subtle. Testing alone does not find memory-model bugs.
- [ ] No spin-waiting without a backoff and a bound on the spin, set in time rather than in
      iterations (one `PAUSE` takes from 9 to 165 cycles depending on the core:
      `references/cpp-hot-path-semantics.md`).

### B4. Systems interaction

- [ ] Syscalls on the hot path counted and justified.
- [ ] Memory pre-faulted / locked where a page fault would breach the budget.
- [ ] Thread-to-core placement explicit; NUMA first-touch respected for large buffers.
- [ ] Timekeeping method appropriate (vDSO clock vs rdtsc with its caveats).
- [ ] Container limits checked against the thread count the process actually creates.

### B5. Regression protection

- [ ] A deterministic proxy metric is gated in CI (instructions retired, allocations/op,
      bytes moved) rather than wall-clock, which is too noisy on shared runners.
- [ ] The benchmark is version-controlled with the code and runs on demand.
- [ ] The optimization is documented at the call site with the number that justified it, so the
      next reader knows what to re-measure before removing it.

---

## Reviewer's closing questions

Ask these out loud. They catch what the boxes miss.

1. What is the bottleneck class, in one word?
2. What number would falsify this result?
3. What did you *not* control, and why is it acceptable?
4. What is the percent of attainable, and what stops it from being higher?
5. If this ships and the tail regresses next quarter, what will you look at first?
