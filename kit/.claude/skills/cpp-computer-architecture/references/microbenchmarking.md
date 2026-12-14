# Microbenchmarking hardware effects honestly

How to measure a small piece of code so that the number says something about the hardware effect
under study: Google Benchmark with `DoNotOptimize` and `ClobberMemory`, hardware counters with
`perf stat`, the `llvm-mca` model, and the specialised tools uarch-bench and nanoBench in outline.

Checked on 2026-11-26 against Google Benchmark's user guide (release v1.10.0, 2026-10-14), the perf
man pages, the llvm-mca manual and the two projects' READMEs. The program was compiled without
warnings with GCC 16.2 and Clang 23.1 against Google Benchmark's trunk on Compiler Explorer, and run.
Statistics for comparing two results, benchmark design and CI gating are in
`.claude/skills/low-latency-hpc-engineering/references/benchmarking-and-statistics.md`; this file is
about not fooling yourself at the level of cycles.

## 1. What a microbenchmark can and cannot tell you

It can tell you the cost of a kernel in a *steady, warm* state: caches loaded, branch predictor
trained on the benchmark's own data, frequency settled, no other work on the core. That is the right
question for a loop that runs millions of times in a row.

It cannot tell you the latency of a code path that runs once per event with idle time in between.
There the instruction cache, the data, the TLB and the predictor entries have been displaced by
whatever ran in the meantime, and the core may have dropped to a lower-power state. A handler that
looks cheap in a tight benchmark loop can take many times as long on its first execution after a
quiet period. Measure such paths in place: timestamps around the real handler under real traffic,
recorded into a histogram, reading the high percentiles and the maximum
(`.claude/skills/low-latency-hpc-engineering/references/latency-budgets-and-tails.md`).

Use the microbenchmark to compare two implementations and to explain a difference with counters;
use the in-place measurement to state what the system does.

## 2. Things that corrupt the number, and the control for each

| Effect | What happens | Control |
|---|---|---|
| The compiler removes the work | the result is unused, or the input is a constant, so the loop is folded or deleted | `DoNotOptimize` on inputs and results (section 3); read the assembly of the benchmark loop |
| The compiler specialises for the benchmark | the kernel is inlined into the loop and vectorised or hoisted in a way the real call site does not allow | keep the function boundary the product has (`[[gnu::noinline]]` on a wrapper, or a separate translation unit without LTO), or benchmark at the level where it is really inlined |
| Predictor training | the same input every iteration is learned perfectly: data-dependent branches look free | fresh or large inputs, more data than the predictor can memorise, and both a predictable and an unpredictable data set |
| Cache state | a small, hot input measures the first-level cache; production data may be far larger | sizes inside L1, inside L2 and beyond L3 (the program below), reported separately |
| Frequency | governor, turbo and thermal state change the clock during the run; AVX-512 code can lower it (`references/simd.md`, section 6) | a fixed performance governor and a warm-up; report cycles as well as time; check the achieved frequency |
| The sibling hardware thread | another thread on the same core takes half of it | an idle sibling (`references/thread-placement.md`) |
| Migration and core type | the scheduler moves the thread; on a hybrid CPU the two core types differ | pin the benchmark: `taskset -c <cpu>` |
| Memory layout | address-space randomisation and link order change alignment and set conflicts by a few percent between runs or builds | several runs; Google Benchmark warns when ASLR is on and documents `benchmark::MaybeReenterWithoutASLR(argc, argv)`; do not trust a difference of one or two percent between two binaries without more runs |
| First-touch page faults | the first pass over a new buffer pays for page faults | set up and touch the data before the timed loop |
| Timer cost and resolution | one clock read costs tens of nanoseconds; timing a 5 ns operation one call at a time measures the clock | time many iterations per sample (frameworks do), or use fenced TSC reads and subtract the empty interval (`references/reading-assembly.md`, section 6) |
| Averages | a mean hides a bimodal result | repetitions with the spread shown; for latency, percentiles |

Machine settings (the governor, turbo, SMT, isolating a core) are changes to the machine. Google
Benchmark's own guide shows `cpupower frequency-set --governor performance` and disabling ASLR
system-wide; both need administrator rights and affect every process: the user decides and runs
them, and puts them back.

## 3. Google Benchmark

```cpp
// C++17, needs Google Benchmark
#include <benchmark/benchmark.h>

#include <cstddef>
#include <cstdint>
#include <numeric>
#include <vector>

namespace {

[[nodiscard]] std::uint64_t sum(const std::vector<std::uint32_t>& values) noexcept {
    return std::accumulate(values.begin(), values.end(), std::uint64_t{0});
}

void BM_Sum(benchmark::State& state) {
    std::vector<std::uint32_t> values(static_cast<std::size_t>(state.range(0)));
    std::iota(values.begin(), values.end(), 0U);            // set-up: outside the timed loop
    for (auto _ : state) {
        benchmark::DoNotOptimize(values.data());            // the input may have changed: no constant folding
        std::uint64_t total = sum(values);
        benchmark::DoNotOptimize(total);                    // the result is used: the call is not removed
    }
    state.SetItemsProcessed(state.iterations() * state.range(0));
    state.SetBytesProcessed(state.iterations() * state.range(0) *
                            static_cast<std::int64_t>(sizeof(std::uint32_t)));
}
// One size inside the first-level cache, one inside the second level, one far outside the caches.
BENCHMARK(BM_Sum)->Arg(1 << 10)->Arg(1 << 16)->Arg(1 << 24);

void BM_Fill(benchmark::State& state) {
    std::vector<std::uint32_t> values(static_cast<std::size_t>(state.range(0)));
    for (auto _ : state) {
        for (std::uint32_t& value : values) {
            value = 7;
        }
        benchmark::DoNotOptimize(values.data());
        benchmark::ClobberMemory();                         // the stores above are treated as observed
    }
}
BENCHMARK(BM_Fill)->Arg(1 << 10);

}   // namespace

BENCHMARK_MAIN();
```

The two barriers, as the user guide defines them:

- **`benchmark::DoNotOptimize(x)`** forces the *result* held in `x` to be stored in memory or a
  register; on GNU-compatible compilers it also makes the compiler flush pending writes and
  reload values afterwards. It "does not prevent optimizations on `<expr>` in any way": if the
  compiler can compute the expression at compile time, it still will. Hence two uses in the
  example: on the input (`values.data()`), so that the data is not treated as known, and on a
  named local holding the result, so that the computation is not dropped. The guide asks for the
  intermediate local variable: passing a temporary is diagnosed.
- **`benchmark::ClobberMemory()`** forces all pending writes to global memory to be performed.
  Memory owned by a local object must first be "escaped" with `DoNotOptimize(pointer)`; then
  `ClobberMemory()` after the writes keeps them from being discarded as dead stores. Use it when
  the work under test is the stores themselves.

Neither function adds a call into the timed loop on GCC and Clang: they are an empty inline
assembly statement with the value as operand. Confirm that the loop still contains your kernel by
reading its assembly; a barrier in the wrong place measures an empty loop very precisely.

Running it (flags from the user guide; not executed here beyond the default run):

```bash
taskset -c 3 ./bench --benchmark_repetitions=10 --benchmark_report_aggregates_only=true
./bench --benchmark_min_time=1s --benchmark_min_warmup_time=0.5
./bench --benchmark_enable_random_interleaving=true --benchmark_repetitions=10
./bench --benchmark_perf_counters=CYCLES,INSTRUCTIONS      # needs a build with libpfm (BENCHMARK_ENABLE_LIBPFM)
```

- With repetitions the report adds mean, median, standard deviation and coefficient of variation.
  A coefficient of variation of several percent means the environment is not controlled yet.
- Random interleaving runs the repetitions of different benchmarks in mixed order, so that drift
  (temperature, frequency) does not land on one of them.
- `--benchmark_perf_counters` reports hardware counters per iteration next to the time. The
  counter names are libpfm's and are platform-specific.
- `tools/compare.py benchmarks <baseline> <contender>` compares two binaries or two result files
  and applies a Mann-Whitney U test when there are repetitions.
- `SetItemsProcessed` and `SetBytesProcessed` make the report show a rate, which is what to
  compare across sizes.

On a Compiler Explorer host the three sizes of `BM_Sum` ran at the same items-per-second rate with
GCC and at about half the cached rate for the 64 MiB size with Clang; the library there was a debug
build and the host is shared, so those figures only show that the program runs. Take real ones on
the target, pinned.

## 4. Counters explain the time: `perf stat`

A time difference is a symptom. The counters say which resource changed.

```bash
# not executed here; options from perf-stat(1)
perf stat -r 10 -e cycles,instructions,branches,branch-misses ./bench --benchmark_filter=BM_Sum/1024
perf stat -d -d ./bench            # adds L1, last-level cache, dTLB and iTLB counters
perf stat --topdown ./bench        # front-end bound, bad speculation, back-end bound, retiring
perf stat -C 3 -e cycles,instructions sleep 10     # everything that runs on CPU 3 for 10 s
```

- `-r 10` repeats the command and prints mean and standard deviation.
- **Cycles, not only seconds.** Cycles per element is comparable across frequency changes; time is
  what the user sees. Report both.
- **Instructions per cycle** below about 1 on a core that can retire 6 or 8 per cycle means the
  loop waits: read `--topdown` to see whether it waits for memory, for a dependency chain or after
  mispredictions.
- **Check the hypothesis with the matching counter**: a branchless rewrite should show
  `branch-misses` falling; a layout change should show cache or TLB misses falling. If the time
  improved and the counter did not move, the explanation is wrong, and the gain may not survive
  the next build.
- `perf stat` counts the whole process, set-up included. For a region, use the framework's
  counter support (section 3), or make the set-up negligible by running the kernel long enough.
- Counter access may be restricted (`kernel.perf_event_paranoid`); inside containers and virtual
  machines hardware events are often not available at all, and `perf` then prints `<not
  supported>`.

Details of `perf record`, sampling and top-down analysis:
`.claude/skills/low-latency-hpc-engineering/references/profiling-methodology.md`.

## 5. A model instead of a machine: `llvm-mca`

`llvm-mca` takes assembly and simulates it as a loop on a named CPU model: cycles, µops per port,
a timeline per instruction. It is the fastest way to answer "is this loop limited by a dependency
chain or by a port", and it works for CPUs you do not have. A worked example with real output is in
`references/pipeline-and-branches.md`, section 3. Its limits, from its manual: it assumes every load
hits the first-level cache and every branch is predicted, and it knows only what LLVM's scheduling
model for that CPU says. Use it to form the hypothesis; use counters on the hardware to test it.

## 6. Specialised tools, in outline

| Tool | State on 2026-11-26 | What its README says it is |
|---|---|---|
| nanoBench (Andreas Abel) | last commit 2026-03-29 | a Linux tool for running small microbenchmarks on recent Intel and AMD x86 CPUs, evaluated with hardware performance counters. Two variants: a user-space program and a kernel module (the module can measure privileged instructions and use uncore counters). It is the tool behind the latency, throughput and port-usage data on uops.info |
| uarch-bench (Travis Downs) | last commit 2022-02-08; the README calls it a work in progress | a collection of fine-grained benchmarks that probe micro-architectural behaviour, and a framework for writing them; x86 only, mostly assembly; reads counters through libpfc |

Both need direct counter access, and nanoBench's kernel variant loads a kernel module: that is a
decision for the owner of the machine. For most engineering questions the instruction is already
measured: look it up on uops.info before measuring it again.

## 7. Reporting a result

A result that another engineer can check states:

- the CPU model, the kernel, the compiler and its flags, the commit;
- how the machine was prepared (governor, SMT, pinning), or that it was not;
- the input sizes and how the data was generated (seed);
- the metric as a distribution: median and spread over repetitions for throughput; p50, p99,
  p99.9, p99.99 and maximum for latency;
- the counters that explain it (cycles and instructions per element, misses per element);
- what was not measured (cold start, other CPU families).

## 8. Review checklist

- Does the timed loop still contain the kernel? (assembly checked)
- Are inputs opaque to the optimiser and results consumed?
- Is the function boundary the same as in the product?
- Were predictable and unpredictable inputs, and cached and uncached sizes, both measured?
- Was the benchmark pinned, the sibling idle, the frequency settled?
- Are there repetitions with a spread, and a statistical comparison instead of two single numbers?
- Do the counters support the explanation given?
- Is the claim limited to the steady state, with an in-place latency measurement for per-event
  code?

## Sources

- Google Benchmark: `docs/user_guide.md`, `docs/perf_counters.md`, `docs/reducing_variance.md`,
  `docs/tools.md`; release v1.10.0 (https://github.com/google/benchmark).
- `perf-stat(1)`, `perf-list(1)`, `taskset(1)` (man7.org); Linux kernel documentation, "Perf events
  and tool security".
- LLVM, `llvm-mca` manual (https://llvm.org/docs/CommandGuide/llvm-mca.html).
- nanoBench README (https://github.com/andreas-abel/nanoBench); uarch-bench README
  (https://github.com/travisdowns/uarch-bench); repository metadata from the GitHub API.
