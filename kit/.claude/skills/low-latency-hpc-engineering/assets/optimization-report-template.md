# Optimization report

The format that lets someone else reproduce the result, defend it in review, and know what to
re-measure when the hardware changes. Fill it in as the work happens; a report written from memory
loses the thing that mattered — the mechanism.

---

## Summary

| Field | Value |
|---|---|
| What changed | one sentence |
| Bottleneck class | instruction throughput / memory bandwidth / memory latency / synchronization / I/O / queueing |
| Headline result | e.g. p99 2.9 ms → 0.41 ms at 40k req/s (−86%) |
| Percent of attainable, before → after | e.g. 4.1% → 61% of STREAM |
| Risk introduced | `unsafe` blocks, relaxed orderings, ISA requirements, portability limits |
| Reproduce with | exact command |

---

## 1. Baseline

**Machine**

| Field | Value |
|---|---|
| CPU / microarchitecture | model, cores, sockets, base and turbo clock |
| Memory | capacity, channels, speed, measured STREAM Triad GB/s |
| NUMA topology | nodes, and where the process and its memory sat |
| Accelerator (if any) | model, memory, measured achievable bandwidth |
| Interconnect (if distributed) | fabric, measured bus bandwidth from nccl-tests / OSU |
| Kernel | version, and tuning: hugepages, isolcpus, nohz_full, governor, C-states |
| Container limits | CPU quota, memory limit, and whether `nr_throttled` was nonzero |
| Toolchain | compiler + version, flags, LTO / PGO / BOLT state, crate or library versions |

**Workload**

| Field | Value |
|---|---|
| Description | |
| Data set size and working-set size | working set relative to L2 / L3 / DRAM matters more than the file size |
| Load pattern | closed-loop / open-loop, arrival distribution, offered rate |
| How it differs from production | be specific; this is where results go to die |

**Numbers**

| Metric | p50 | p90 | p99 | p99.9 | p99.99 | max |
|---|---|---|---|---|---|---|
| Latency | | | | | | |

| Metric | Value |
|---|---|
| Throughput | |
| Run-to-run variance (≥5 process invocations) | |
| ns/op or cycles/element | |
| GB/s achieved | |
| GFLOP/s achieved | |
| Allocations per operation | |

---

## 2. Diagnosis

**Evidence.** Paste the actual output, not a paraphrase.

- `perf stat` / `scripts/perf_triage.sh` derived metrics: IPC, MPKI (L1D / LLC / dTLB), branch miss
  rate, frontend and backend stall percentage.
- TMA level 2 breakdown (`toplev -l2`, `perf stat -M TopdownL2` on Intel, `-M PipelineL2` on
  AMD Zen, VTune, uProf).
- Flame graph (on-CPU) and off-CPU profile where wall-clock exceeds CPU time.
- Roofline position (`scripts/roofline.py`): arithmetic intensity, ridge point, bound
  classification, attainable vs achieved.
- For concurrency: `perf c2c` for false sharing, contention profile, lock-wait time.
- For distributed: communication vs computation split, load imbalance across ranks, collective
  cost, I/O profile.

**Mechanism, stated as a falsifiable claim.**

> The kernel is DRAM-latency-bound: LLC MPKI is 15.2 with IPC 0.58, the access pattern is a
> dependent pointer chase so there are ~1.2 misses in flight against a machine that supports 10+,
> and prefetch cannot help because the next address depends on the current load.

**Prediction.** State, before making the change, what counter must move and by how much.

> If the mechanism is correct, converting to an index-based SoA traversal should raise misses in
> flight, drop LLC MPKI below 6, and raise IPC above 1.5. If IPC moves but MPKI does not, the
> diagnosis was wrong.

---

## 3. The change

**What was done, and why it addresses the named mechanism.**

Include the diff or a precise description. For each non-obvious decision, one sentence of
justification.

**Alternatives considered and rejected**, with the reason:

| Alternative | Why rejected |
|---|---|
| | |

**Language-specific notes.**

- C++: aliasing assumptions, `__restrict`, alignment requirements, ABI or ODR implications,
  allocator or PMR changes, exception-safety on the modified path.
- Rust: `unsafe` blocks with their SAFETY contracts, bounds-check elimination strategy, any
  nightly features, `#[target_feature]` and its dispatch, `Send`/`Sync` implications.
- Both: memory orderings introduced or changed, each with its justification.

---

## 4. Result

| Metric | Before | After | Δ |
|---|---|---|---|
| p50 | | | |
| p99 | | | |
| p99.9 | | | |
| p99.99 (state the sample count) | | | |
| max | | | |
| Throughput | | | |
| ns/op | | | |
| GB/s (% of STREAM) | | | |
| IPC | | | |
| LLC MPKI | | | |
| dTLB MPKI | | | |
| Allocations/op | | | |
| Run-to-run variance | | | |

**Statistical confidence.** `scripts/latency_stats.py baseline.txt --compare candidate.txt`
— report the bootstrap CI of the median difference and the Mann-Whitney result. If the CI includes
zero, say so and do not claim the improvement.

**Did the predicted mechanism move?**

> Predicted LLC MPKI < 6; measured 4.8. Predicted IPC > 1.5; measured 1.71. Mechanism confirmed.

If it did not move, say that explicitly and explain what the improvement actually came from. A
result whose mechanism is unexplained is one compiler upgrade away from vanishing.

**New roofline position.** Percent of attainable, and what the next binding constraint is.

---

## 5. Cost and risk

| Field | Value |
|---|---|
| Lines changed / complexity added | |
| `unsafe` blocks added (Rust) or UB-adjacent constructs (C++) | |
| Verification performed | ASan / UBSan / TSan / MSan / Miri / loom / fuzzing / model checking |
| ISA or hardware requirements introduced | e.g. AVX-512 — does the whole fleet have it? |
| Portability limits | other architectures, other kernels, other allocators |
| What this makes harder to change later | |
| Rollback plan | |

---

## 6. What is next

| Field | Value |
|---|---|
| New bottleneck class | |
| Remaining gap to attainable | |
| Estimated effort and payoff for the next step | |
| Point of diminishing returns — where to stop | |

Stating where to stop is part of the report. Optimization without a declared stopping condition
consumes engineering time at a declining rate of return and calls it progress.

---

## 7. Regression protection

| Field | Value |
|---|---|
| CI gate metric (deterministic proxy: instructions retired, allocations/op, bytes moved) | |
| Threshold and rationale | |
| Benchmark location | |
| Comment left at the call site with the number that justified the complexity | yes / no |

The call-site comment is the highest-leverage line in this document. Without it, the next engineer
deletes the optimization as gratuitous complexity, and the regression is found in production.
