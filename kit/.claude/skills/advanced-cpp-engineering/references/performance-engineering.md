# Domain 5 — Performance Engineering

Experimental design and statistics for benchmarks are in `benchmarking-and-statistics.md`; Google
Benchmark with CMake is in `.claude/skills/cpp-testing/SKILL.md`. The `perf` commands are Linux.
Commands that change machine state (governor, isolation, `perf_event_paranoid`) need root and are
for the user or an administrator to run. Figures name their source next to them; the full table with hardware, year and
measuring commands is in `cpp-hot-path-semantics.md`.

## Profiling methodology — always in this order

1. **Form a hypothesis** about the bottleneck before touching any tool.
2. **Sampling profiler** for CPU-bound: `perf record -g -F 997 ./binary`,
   `perf report --stdio`, generate a flame graph with FlameGraph scripts. `-g`
   walks frame pointers by default, so build with `-fno-omit-frame-pointer`, or
   use `--call-graph dwarf` (or `lbr` on Intel).
3. **Hardware counters** to classify:
   `perf stat -e cache-misses,cache-references,branch-misses,instructions,cycles,stalled-cycles-frontend,stalled-cycles-backend`.
   Not every CPU exposes the two stalled-cycles events; `perf stat` prints
   `<not supported>` for an event the machine lacks.
4. **Memory access analysis**: VTune Profiler's Memory Access analysis or
   `perf mem record`.
5. **Lock contention**: VTune Profiler's Threading analysis; on Linux, `perf trace -s -e futex`
   and an off-CPU profile (`perf record --off-cpu`) for user-space mutexes. `perf lock` reports
   the kernel's own locks, not a `std::mutex`.
6. **Allocation profiling**: Heaptrack, jemalloc heap profiling.
7. **Fix one thing**, re-measure, then re-profile — never fix multiple things at
   once.

## Benchmarking

Google Benchmark baseline:

```cpp
// C++17. Google Benchmark baseline; link with -lbenchmark -pthread.
#include <benchmark/benchmark.h>
#include <cstdint>
#include <numeric>
#include <vector>

static void BM_Sum(benchmark::State& state) {
    std::vector<std::uint64_t> data(static_cast<std::size_t>(state.range(0)), 1);  // input built outside the timed loop
    benchmark::DoNotOptimize(data.data());   // the compiler must assume the input is unknown
    for (auto _ : state) {
        std::uint64_t result = std::accumulate(data.begin(), data.end(), std::uint64_t{0});
        benchmark::DoNotOptimize(result);    // the result must be materialized, so the loop is not dead code
    }
    state.SetBytesProcessed(state.iterations() * state.range(0) *
                            static_cast<std::int64_t>(sizeof(std::uint64_t)));
}
BENCHMARK(BM_Sum)->Arg(1 << 12)->Arg(1 << 20);
BENCHMARK_MAIN();
```

- `DoNotOptimize(x)`: forces the result `x` to be stored in memory or a register,
  so the computation that produces it cannot be removed as dead. It does not
  stop the compiler from folding an expression whose result it can compute at
  compile time; hide constant inputs behind it as well.
- `ClobberMemory()`: forces the compiler to perform all pending writes to global
  memory; use it after writing into a buffer whose address was passed to
  `DoNotOptimize`, when the stores themselves are what you measure.
- The block compiles as C++17 with GCC 16.2 and Clang 23.1 against Google
  Benchmark (Compiler Explorer library `benchmark`, trunk and 1.6.2).
- CPU frequency scaling: select the `performance` governor before the run
  (`cpupower frequency-set -g performance`, which needs root: a machine setting
  the user or an administrator applies).
- Core pinning: `taskset -c 3 ./bench` pins the process to CPU 3; whether that
  CPU is isolated from other work is a separate machine setting.
- Statistical reporting:
  `--benchmark_repetitions=10 --benchmark_report_aggregates_only=true`.

## Latency measurement

- `clock_gettime(CLOCK_MONOTONIC, &ts)`: served by the vDSO on Linux without a
  system call (vdso(7)); it costs at least the `RDTSC` it is built on, so measure
  it on the target before timing anything short with it. `CLOCK_MONOTONIC_RAW`
  is not subject to NTP frequency adjustment.
- `RDTSC` / `RDTSCP`: raw TSC read. uops.info measures one `RDTSC` per 25
  cycles on Skylake, 26 on an Alder Lake P-core and 35 on Zen 4; `RDTSCP` 32, 33
  and 65.
  Neither is a serializing instruction. `RDTSCP` waits until all previous
  instructions have executed; put `LFENCE` after it to keep later instructions
  from starting early, and `LFENCE` before a plain `RDTSC`. Requires an
  invariant TSC (`constant_tsc` and `nonstop_tsc` in `/proc/cpuinfo`). TSC
  frequency: CPUID leaf 15H where the CPU fills it in, or the value the kernel
  calibrated at boot (`dmesg | grep -i tsc`); mainline Linux has no sysfs file
  for it.
- HDR Histogram: records values up to a configurable max with configurable
  precision; reports any percentile (p50/p99/p99.9/p99.99); `hdr_record_value` /
  `hdr_value_at_percentile` in `HdrHistogram_c`, the C port of the Java
  original.
- Coordinated omission: a load generator that waits for each response before
  sending the next request stops sending while the system is stalled, so the
  stall is recorded once instead of once per request that should have been sent.
  Issue requests on a fixed schedule regardless of whether the previous one has
  returned, and measure each from its scheduled send time.

## Profile-guided and link-time optimization

- PGO: `-fprofile-generate`, run a representative workload, `-fprofile-use`
  (GCC; Clang accepts the same spelling and also has `-fprofile-instr-generate`
  / `-fprofile-instr-use`, with `llvm-profdata merge` in between); the profile
  guides inlining, branch layout and basic-block ordering by measured
  execution frequency.
- LTO: `-flto`; enables cross-TU inlining, dead-code elimination, constant
  propagation. Clang's ThinLTO is `-flto=thin`; GCC has no `thin` value and
  parallelizes its link step with `-flto=auto` or `-flto=<jobs>`.
- BOLT (LLVM): post-link binary optimizer; reorders functions and basic blocks
  from a `perf` sample profile; aimed at large binaries limited by instruction
  fetch. Measure the gain; it depends on the binary.
- AutoFDO: PGO from `perf` samples of an ordinary optimized build, with no
  instrumented binary (`-fauto-profile` in GCC, `-fprofile-sample-use` in Clang).
