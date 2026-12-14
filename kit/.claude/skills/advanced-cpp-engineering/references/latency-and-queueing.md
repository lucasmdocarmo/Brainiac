# Latency Architecture, Tail Reduction, and Queueing Theory

Performance is an architectural property when it appears in the requirements as a number (SLO,
budget, deadline). Without the number, "fast" is not designable. First move on every performance
task: **establish the budget and the current measurement**; refuse to optimize a rumor.

This file owns the *design* of latency: budgets, the mathematics of queues, the taxonomy of jitter,
and how tails are measured. `performance-engineering.md` owns the *tooling* (profilers, counters,
benchmark harnesses, PGO/LTO/BOLT mechanics) - read both when the task is "make it faster."

Hardware costs quoted here name their source; the full table, with hardware, year and the
measuring command per row, is in `cpp-hot-path-semantics.md`. The queueing formulas are exact
for the stated model. The budget tables in section 1 are invented examples of the format, not
measurements. Kernel settings
(`isolcpus`, IRQ affinity, THP, `mlockall` limits) are machine configuration an administrator applies.

## Table of contents

1. Latency budgets (the design artifact)
2. Tail latency: causes in investigation order
3. Sources of jitter and their mitigations
4. Queueing theory
5. Latency-distribution mathematics
6. Hot-path discipline
7. Mechanical sympathy quick table
8. Throughput architecture
9. Hedged requests and fan-out
10. Clock discipline
11. Measurement architecture
12. Cache-aware, cache-oblivious and scheduling algorithms
13. Review checklist

---

## 1. Latency budgets (the design artifact)

Write the end-to-end budget as a table and make each hop own a slice:

```
tick-to-order example, budget 10 µs:        service example, p99 budget 200 ms:
  NIC → user space        1.5 µs              edge/TLS/route        5 ms
  parse (in place)        0.5 µs              app logic            20 ms
  book update             1.0 µs              cache hit path        2 ms
  strategy decision       3.0 µs              DB query (p99!)     120 ms
  order encode + send     2.0 µs              serialize + send      8 ms
  slack                   2.0 µs              slack                45 ms
```

Every component owns its line; every design change is priced against it. A hop with no slack is
the next incident; a hop no one owns is the next regression. Top-down allocation: define the
end-to-end SLO (e.g. 500 µs p99.9), decompose into per-hop budgets, design each component to its
budget, then measure against the budget in production with distributed tracing (OpenTelemetry
spans, or manual span construction with a monotonic clock).

## 2. Tail latency (p99 is the product; the mean is a vanity metric)

Causes, in the order to investigate:

1. **Queueing**: latency explodes as utilization approaches 1 (M/M/1: mean response time
   T = S/(1−ρ)); at ρ=0.8 the mean response time is 5× the service time and at ρ=0.9 it is 10×
   (9× of it waiting). The architecture answer to bad p99 at high load is *capacity or
   shedding*, not micro-optimization. Choose the utilization ceiling from that curve and the SLO,
   and design to stay under it at peak.
2. **Stalls**: page faults, allocator slow paths, THP compaction, lock convoys, `shared_ptr`
   destruction storms, log flushes on the request thread. Each is a design decision to move work
   off the latency path (pre-fault, pre-allocate, async logging via SPSC to a writer thread).
3. **Coordinated omission** in the measurement itself: load generators that wait for responses
   under-report tails. Measure with HdrHistogram-style capture and constant-rate load.
4. **Fan-out amplification**: p99 of a request touching 100 shards is driven by the *worst* shard
   (P(all fast) = p^100 for independent shards; 0.99^100 ≈ 0.37); answers are hedged requests, tied requests, or smaller fan-out. This is
   why "add more shards" can worsen tails - teach the arithmetic.

## 3. Sources of jitter - classify before fixing

| Source | Mechanism | Mitigation |
|---|---|---|
| OS scheduler | Thread descheduled at any point | `SCHED_FIFO`, CPU isolation (`isolcpus` at boot or cpusets), dedicated core |
| Page faults | Minor: the page is in memory but not yet mapped in the page table (first touch, copy-on-write), no I/O; Major: the page must be read from disk or swap | `mlockall`, pre-fault, disable THP |
| Memory allocation | `malloc` contends on a lock or triggers `mmap`/`sbrk` | Pre-allocate, arena allocator, pool |
| GC in neighbours | Stop-the-world pauses in co-located JVM/CLR processes | CPU isolation, NUMA separation |
| Interrupt handling | NIC/timer interrupts land on the real-time core | IRQ affinity, `isolcpus` |
| `syslog` / logging | Synchronous disk write or kernel log buffer full | Async logging ring, lock-free log buffer |
| Dynamic linking | `dlopen` / lazy binding stalls | `RTLD_NOW`, `BIND_NOW` linker flag, `LD_BIND_NOW=1` |
| `clock_gettime` | The call is not served by the vDSO and becomes a real system call | Confirm with `strace -c` that no `clock_gettime` system calls appear, or use RDTSC directly |

## 4. Queueing theory

- M/M/1: Poisson arrivals (rate λ), exponential service (rate µ); utilization ρ = λ/µ; mean number
  in the system E[N] = ρ/(1 − ρ); mean wait in the queue E[Wq] = ρ/(µ(1 − ρ)); mean response time
  E[T] = 1/(µ(1 − ρ)).
- **Little's Law**: E[N] = λ × E[T]. Applies to any stable system regardless of distribution. It
  sizes everything: concurrency = throughput × latency, so 10k rps at 50 ms needs ~500 in flight -
  that number sizes pools, queues, and connection counts.
- M/D/1: deterministic service time halves the mean wait in the queue (and the mean number
  waiting) vs M/M/1 at the same ρ (Pollaczek-Khinchine: E[Wq] = ρ(1 + C²)/(2µ(1 − ρ)), with C the
  coefficient of variation of the service time) - the mathematical argument for predictable,
  fixed-cost operations on the critical path.
- Utilization wall: E[N] = ρ/(1 − ρ) is 2.3 at ρ = 0.7, 4 at 0.8, 9 at 0.9 and 19 at 0.95. There
  is no safe constant: pick the peak utilization whose queue the latency budget can absorb.

## 5. Latency-distribution mathematics

- Latency distributions are right-skewed and often multi-modal (a fast path plus stalls); record
  the histogram instead of assuming a shape.
- The central limit theorem describes means of many samples, not tails - do not assume Gaussian.
- Percentile arithmetic: p99(A + B) ≠ p99(A) + p99(B); measure end-to-end, never by summing
  component percentiles.
- Variance matters: a low mean with high variance produces a bad p99; reducing variance is as
  valuable as reducing the mean.

## 6. Hot-path discipline (designable rules, enforceable in CI)

On the declared hot path: no allocation (counting allocator asserts), no locks (or one bounded
try-lock), no syscalls, no exceptions thrown, no logging except lock-free ring to a drain thread,
no `shared_ptr` copies, data resident (pre-touched, pinned if needed), threads pinned with
isolated cores for the hardest real-time cases. The list is short because the mechanism is one
sentence: *anything with an unbounded or amortized cost is banned where the budget is per-call.*

## 7. Mechanical sympathy quick table

Published figures, each for the hardware its source names; the sources in full and the measuring
commands are in `cpp-hot-path-semantics.md`.

| Mechanism | Published figure (hardware, year; source) | Measure on the target | Design consequence |
|---|---|---|---|
| Cache levels | L1 4 cycles, L2 14, L3 34-85 (Skylake family) or 47 (Zen 4); line size 64 B (Agner Fog, microarchitecture manual, 2026-05) | `lat_mem_rd` (lmbench); `perf stat -d` | Layout for locality; hot/cold split; false-sharing alignment |
| Memory reference | 100 ns (machine not named, 2009; J. Dean, LADIS keynote) | `lat_mem_rd` | Flat data, no pointer chasing on the path |
| Branch mispredict | 15-20 cycles (Haswell to Skylake family), 15-18 (Zen 4) (Agner Fog, same manual) | `perf stat -e branches,branch-misses` | Sort/partition data; branchless selects on hot loops |
| TLB miss | a page walk of variable length, hundreds of cycles when the page tables are out of cache (Intel optimization manual, 2026-10) | `perf stat -d -d` | Huge pages for multi-GB working sets |
| Context switch | 3.8 µs direct, up to more than 1,000 µs with cache refill (dual 2.0 GHz Xeon, Linux 2.6.17, 2007; Li, Ding and Shen, ExpCS 2007) | `perf bench sched pipe`; `lat_ctx` (lmbench) | Pin threads; don't oversubscribe; busy-poll only with a burned-core budget |
| malloc fast path | 18-20 cycles with cache hits (Haswell, TCMalloc, 2017; Kanev et al., ASPLOS 2017); the slow path has no bound | a benchmark of the allocation pattern; `perf record -g` | Arenas/pools on hot paths |
| Syscall | 150 cycles for a minimal call, up to 14,000 cycles of reduced user-mode IPC afterwards (2.3 GHz Core i7, 2010; Soares and Stumm, OSDI 2010) | `perf bench syscall basic`; `perf trace -s` | Batch I/O; userspace queues; io_uring at the edge |
| Cross-NUMA access | no general figure: it depends on the machine | `mlc --latency_matrix` (Intel Memory Latency Checker) | Partition by node; hand-off queues at node boundary |

## 8. Throughput architecture

- **Batching is the universal throughput lever**: amortize per-item overhead (syscalls, cache
  misses, lock acquisitions, WAL fsyncs) across a batch; the trade is latency - bound batch size
  by the latency budget (`min(batch_full, deadline)`) and say so.
- **Amortize, precompute, cache**: move work from per-request to per-batch to per-startup.
- Roofline thinking: is the loop compute-bound or memory-bandwidth-bound? Bytes/op × ops/s
  against the machine's measured memory bandwidth (STREAM, bound to one node with `numactl`)
  decides whether SIMD or layout is the lever.

## 9. Hedged requests and fan-out

- Issue a duplicate request to a second replica; take the first response; cancel the other -
  removes stragglers from p99.
- Cost: up to ~2× backend load. Bound it: send the second request only after the first has been
  outstanding longer than the 95th-percentile expected latency, which limits the extra load to
  about 5% (Dean and Barroso, "The Tail at Scale", CACM 2013).
- Tied requests (both replicas informed, loser cancels early) reduce the waste further.

## 10. Clock discipline

- `CLOCK_MONOTONIC`: never steps backward; still rate-adjusted by NTP.
- `CLOCK_MONOTONIC_RAW` (Linux-specific): raw hardware-based time, not subject to NTP frequency
  adjustment.
- `CLOCK_REALTIME`: wall clock; can jump forward or backward when the time is set - never for
  latency measurement. In C++, `std::chrono::steady_clock` is the monotonic clock.
- `RDTSC`: verify `constant_tsc` and `nonstop_tsc` in `/proc/cpuinfo` before trusting cross-core
  comparisons; neither `rdtsc` nor `rdtscp` is serializing - add `lfence` when instruction ordering
  matters (see `performance-engineering.md`).

## 11. Measurement architecture (build it in, not on)

- Histograms (HDR) per hop, exported; never averages. RED/USE metrics as the dashboard skeleton.
- A benchmark suite that runs in CI with regression gates (Google Benchmark; fixed CPU governor;
  `DoNotOptimize`); perf counters (IPC, cache-miss, branch-miss) attached to the top three hot
  loops so diagnoses come from counters, not vibes.
- Profile in production or production-like load (perf, eBPF, flamegraphs); the hot path in tests
  is routinely not the hot path in prod.
- The optimization loop is fixed: measure → hypothesize mechanism → change one thing → measure →
  keep or revert. Skipping step one is the root cause of most "optimizations" that ship complexity
  without speed.
- PGO/LTO as deployment architecture: whole-program inlining and profile-guided layout need no
  code change and are worth measuring early, but impose a maintained profiling workload, build pipeline
  stages, and a static-linking preference. BOLT-style post-link optimization for the largest
  binaries. Decide this in the build design, not as an afterthought.

## 12. Cache-aware, cache-oblivious and scheduling algorithms

- Blocked matrix multiply (cache-aware): tile side t ≈ sqrt(M/3) with M = cache size in elements,
  so three t×t tiles fit. With line size B, the standard triple loop costs O(N² + N³/B) cache
  misses once the matrices exceed the cache, and that bound assumes the best storage order (A
  row-major, B column-major; with B row-major too, a column scan touches a different line for
  every element); blocking, or the cache-oblivious recursive version,
  brings that to O(N²/B + N³/(B·sqrt(M))) (Demaine, "Cache-Oblivious Algorithms and Data
  Structures", 2002, section 3.2.3).
- Van Emde Boas tree layout: split the tree at half height and lay out the top and each bottom
  subtree contiguously, recursively; a search costs O(log_B N) cache misses for any line size B,
  without knowing B, vs about log2(N/B) for binary search on a sorted array (same survey,
  section 4.1, and theorem 3 in section 3.2.2).
- Token bucket: capacity B, refill rate r; admit a k-token request if k tokens are available. A C++
  implementation uses `steady_clock` timestamp arithmetic plus an atomic token count - no timer
  thread.
- EDF (earliest deadline first): with preemption, on one processor, it schedules any set of
  independent periodic tasks (deadline = period) whose total utilization is at most 1.0 (Liu and
  Layland, 1973); above 1.0 no scheduler can.
- WFQ (weighted fair queueing): proportional shares via virtual-time tracking; prevents starvation
  in multi-tenant paths.

## 13. Review checklist (performance)

- Is there a budget with numbers, and a measurement showing where the time goes now?
- Hot path declared, and the discipline list enforced (allocation counter, lock audit)?
- Utilization headroom designed (what's the knee, who sheds load)?
- Tails measured correctly (histograms, no coordinated omission)? Fan-out amplification computed?
- Batching opportunities taken, with the latency trade stated?
- Would LTO/PGO change the answer before any code gets uglier?
