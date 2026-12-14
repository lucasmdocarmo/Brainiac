# Microbenchmarks with Google Benchmark

Holds for Google Benchmark 1.10.0 (October 2026) and its `docs/user_guide.md` as of 2026-11-26. The
library can be used from C++11 code; building the library itself needs C++17. The example was
compiled with `-std=c++17 -Wall -Wextra -Wpedantic -Werror` and run on GCC 16.2 and Clang 23.1
against the library's development head.

A microbenchmark answers one narrow question: how long does this piece of code take, on this
machine, with this input, in this build. It does not tell you whether the program got faster. For
how to design a measurement, compare two results and report them, see
`.claude/skills/advanced-cpp-engineering/references/benchmarking-and-statistics.md`. This file
covers only how to write a benchmark that measures what it claims to.

## The shape of a benchmark

```cpp
#include <benchmark/benchmark.h>

#include <cstddef>
#include <cstdint>
#include <numeric>
#include <vector>

static void BM_Accumulate(benchmark::State& state) {
    // Set-up: before the loop, so it is not timed.
    const std::vector<std::uint32_t> data(static_cast<std::size_t>(state.range(0)), 1u);

    for (auto _ : state) {                         // the timed loop; the library picks the count
        const std::uint32_t* input = data.data();
        benchmark::DoNotOptimize(input);           // the compiler may not assume what the data is

        std::uint64_t sum = std::accumulate(data.begin(), data.end(), std::uint64_t{0});

        benchmark::DoNotOptimize(sum);             // the result counts as used
    }

    state.SetBytesProcessed(static_cast<std::int64_t>(state.iterations()) * state.range(0) *
                            static_cast<std::int64_t>(sizeof(std::uint32_t)));
}
BENCHMARK(BM_Accumulate)->RangeMultiplier(8)->Range(64, 64 << 12);   // 64, 512, 4096, 32768, 262144

static void BM_PushBack(benchmark::State& state) {
    for (auto _ : state) {
        std::vector<int> values;
        values.reserve(1);
        int* storage = values.data();
        benchmark::DoNotOptimize(storage);         // the buffer's address has escaped...
        values.push_back(42);
        benchmark::ClobberMemory();                // ...so this write must really happen
    }
}
BENCHMARK(BM_PushBack);

BENCHMARK_MAIN();
```

- **`for (auto _ : state)`** is the measured region. The library runs the function several times to
  choose an iteration count large enough for a stable time; the function must therefore be
  repeatable.
- **`BENCHMARK_MAIN()`** defines `main`. Alternatively link `benchmark::benchmark_main` and omit it.
  The CMake targets are `benchmark::benchmark` and `benchmark::benchmark_main`.
- **Arguments:** `->Arg(n)` adds one value, read back with `state.range(0)`. `->Range(lo, hi)` adds
  values from `lo` to `hi` in multiples of 8 by default; `->RangeMultiplier(k)` changes the factor.
  `->DenseRange(lo, hi, step)` adds evenly spaced values. `->Args({a, b})` passes several arguments,
  read with `state.range(0)`, `state.range(1)`.
- **`state.PauseTiming()` / `ResumeTiming()`** exclude work inside the loop. The user guide advises
  against it because the calls themselves have a high overhead. Restructure so that set-up is
  outside the loop.

## Keeping the optimiser honest

An optimising compiler removes work whose result is unused and precomputes work whose input is
known. A benchmark gives it both opportunities.

- **`benchmark::DoNotOptimize(x)`** forces the value `x` to be stored in memory or a register; on
  GNU-style compilers it also acts as a read/write barrier for global memory. It does **not** stop the compiler from optimising the
  expression that produced `x`: a call with constant arguments can still be folded to a constant
  and only the constant "kept". So hide the *inputs* too, as the example does with the data pointer.
- **Pass a named local variable (an lvalue).** The user guide marks passing an expression result
  directly as problematic, with a compile-time diagnostic for the deprecated const-reference
  overload. Store the result first, then call `DoNotOptimize(result)`.
- **`benchmark::ClobberMemory()`** makes the compiler perform all pending writes to memory that could
  be observed. It affects memory whose address has escaped, which is why the example first passes
  the buffer pointer to `DoNotOptimize`. It is available on GNU-style and MSVC compilers.
- **Look at the generated code** when a result looks too good. A loop that reports under a
  nanosecond for real work has usually been removed.

## What makes a benchmark invalid

| Problem | Why the number is wrong |
|---|---|
| Unoptimised build, or a library built in debug mode | You measure code nobody ships. Google Benchmark builds as a debug library by default and prints a warning when it is one; configure it with `CMAKE_BUILD_TYPE=Release` |
| Assertions or sanitizers enabled | Instrumentation dominates the time |
| Result unused, or input known at compile time | The work was removed or precomputed (previous section) |
| Set-up inside the timed loop | Allocation and initialisation are measured with the operation |
| One input size | Behaviour changes when the data stops fitting a cache level; use a range |
| The same input every iteration | Branch predictor and caches learn it; real inputs are less kind. Vary the data, outside the timed region |
| Input that the loop consumes or changes | Later iterations measure a different problem, such as sorting sorted data |
| A single run | No information about variance. Use `--benchmark_repetitions=N` and look at the spread |
| A noisy machine | Frequency scaling, other processes, and address-space randomisation add variance. The library warns about CPU scaling; its `docs/reducing_variance.md` lists what to control |
| Comparing numbers from different machines, compilers or days | Only a same-machine, same-build, interleaved comparison supports a claim |
| Measuring a function in isolation and concluding about the program | In the program it runs with cold caches, different inlining and contention. Confirm with a profile of the real workload |

**Latency is a distribution; a microbenchmark reports a mean.** The time Google Benchmark prints is
the run's total time divided by its iterations, and repetitions add aggregates of those means
(mean, median, standard deviation, or a function of your own through `->ComputeStatistics(name, fn)`).
None of them shows the slow iterations: one 50 µs stall in a million 100 ns iterations moves the mean
by 0.05 ns. For code with a latency budget:

- Time each operation (or a fixed small batch) inside the harness with the clock the service uses,
  record the durations in a histogram (HdrHistogram), and report p50, p99, p99.9, p99.99 and the
  maximum with the sample count. How to do that without coordinated omission is in
  `.claude/skills/cpp-profiling-observability/references/latency-measurement.md`.
- Ask for the mechanism with the time: a library built with `BENCHMARK_ENABLE_LIBPFM` (libpfm, on a
  machine with a performance monitoring unit) accepts `--benchmark_perf_counters=CYCLES,INSTRUCTIONS`
  and reports the counters per iteration (`docs/perf_counters.md`). Without it, run the binary under
  `perf stat -e cycles,instructions,cache-misses,branch-misses` with a filter for one benchmark.
- Keep the steady state honest: what the hot path does once warmed up (no allocation, no system call)
  is better proven by a test that fails when it happens, such as a counting `operator new`
  (`.claude/skills/cpp-memory-allocators/references/allocation-cost-and-detection.md`), than by a
  timing that may hide it in the average.

Other points:

- Benchmarks are not tests. Do not register them with CTest as pass/fail checks, and do not gate a
  build on a timing threshold measured on shared CI machines.
- Keep correctness assertions out of the timed loop, but do test the benchmarked function elsewhere:
  a fast wrong answer is the most common benchmark result.
- Report the command, the build flags, the machine and the spread together with the number.

## Running

| Flag | Effect |
|---|---|
| `--benchmark_filter=<regex>` | run only matching benchmarks |
| `--benchmark_list_tests` | list them and run none |
| `--benchmark_min_time=<t>s` or `<n>x` | minimum time per benchmark, or an exact iteration count |
| `--benchmark_repetitions=<n>` | repeat each benchmark and report mean, median and standard deviation |
| `--benchmark_report_aggregates_only` | print only those aggregates |
| `--benchmark_format=<console\|json\|csv>`, `--benchmark_out=<file>` | machine-readable results |

The repository's `tools/compare.py` compares two result files; see its `docs/tools.md`.

Catch2's `BENCHMARK` macro is an alternative when the repo already uses Catch2 and wants no second
library; see `.claude/skills/cpp-testing/references/catch2.md`. The same validity rules apply.

## Sources

github.com/google/benchmark at `main`, read 2026-11-26 and 2026-11-30: releases page (v1.10.0,
2026-10-14); `README.md` (requirements, CMake targets, debug versus release); `docs/user_guide.md`
(runtime and reporting, passing arguments, controlling timers, preventing optimisation, command-line
options including `--benchmark_perf_counters`, custom statistics, result comparison);
`docs/perf_counters.md`; `docs/reducing_variance.md`.
