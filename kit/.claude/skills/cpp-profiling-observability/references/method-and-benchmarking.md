# Method, benchmark hygiene and statistics

The tools change; the order of questions does not. This file gives the methods that decide which tool
to pick (USE, RED, top-down, on-CPU versus off-CPU), what every measurement costs the thing measured,
how to prepare a machine and a benchmark so that numbers are comparable, and how to compare two sets
of numbers. Checked on 2026-11-27 against the sources at the end. The three programs are complete and
were compiled and run; shell commands were not executed here.

It goes deeper than, and is consistent with,
`.claude/skills/low-latency-hpc-engineering/references/profiling-methodology.md` and
`.claude/skills/low-latency-hpc-engineering/references/benchmarking-and-statistics.md`.

## 1. Start from a question with a number in it

"It is slow" cannot be diagnosed. Before any tool:

- **the metric**: latency at a named percentile between two named points, or throughput at a named
  latency bound, or CPU per unit of work;
- **the target** and the current value;
- **the workload**: input, rate, duration, and why it is representative;
- **the scope**: which process, thread and code path.

Then pick the method by the kind of question.

## 2. Two checklists for "where do I look": USE and RED

**USE** (Brendan Gregg) is for *resources*. For every resource check:

- **utilization**: "the average time that the resource was busy servicing work";
- **saturation**: "the degree to which the resource has extra work which it can't service, often
  queued";
- **errors**: "the count of error events".

Resources of a C++ service on Linux and where each number comes from:

| Resource | Utilization | Saturation | Errors |
|---|---|---|---|
| CPU (per core, not the average) | `mpstat -P ALL 1`, `pidstat -t -p <pid> 1` | run-queue delay: `perf sched latency`, `runqlat`, `/proc/<pid>/schedstat` | machine-check events in the kernel log |
| Memory | `free -m`, `/proc/meminfo`, RSS of the process | swapping and reclaim: `vmstat 1` (`si`, `so`), major faults, PSI in `/proc/pressure/memory` | allocation failures, OOM kills in the kernel log |
| Storage device | `iostat -x 1` (`%util`) | `aqu-sz` in `iostat -x`, `biolatency` | device errors in the kernel log |
| Network interface | throughput against link speed: `sar -n DEV 1` | drops and overruns: `ip -s link`, `ethtool -S`, `nstat` | interface error counters |
| Locks and queues inside the process | time held, queue occupancy (your own metrics) | time waiting: off-CPU stacks, futex tracing; queue depth and drops | timeouts, rejected work |
| File descriptors, threads, pool slots | used against the limit | work waiting for one | failures to acquire |

The value of USE is completeness: it makes you look at the resource you did not suspect. The tools in
the table are the usual Linux ones (sysstat, procps, iproute2); they were not run for this skill and
their columns vary with the version.

**RED** (Tom Wilkie) is for *services*, per endpoint or message type:

- **rate**: requests per second;
- **errors**: the number of those requests that fail;
- **duration**: the time those requests take, as a distribution.

RED tells you *that* a service is unhealthy and *which* operation; USE and the profilers tell you
why. A hot path should export RED metrics without paying for them on the critical thread
(`references/logging-and-telemetry.md`).

## 3. On-CPU or off-CPU: decide before profiling

A thread's wall-clock time is either on a CPU or off it. The two need different tools, and a CPU
profiler shows nothing of the second.

```bash
perf stat -p <pid> -- sleep 10       # task-clock against elapsed: how many CPUs were in use
pidstat -t -u -w -p <pid> 1          # per thread: %usr, %system, voluntary and involuntary switches
```

| Observation | Meaning | Next |
|---|---|---|
| the thread uses close to 100 % of a core and is slow | on-CPU: executing too much or too slowly | sampling profile, then counters and top-down (section 4) |
| the thread uses much less than a core and is slow | off-CPU: waiting | off-CPU stacks: what it blocks on (below) |
| high involuntary context switches | preempted: something else wants the core | `perf sched timehist`, CPU isolation and affinity |
| high voluntary switches | blocking calls: locks, I/O, sleeps, condition variables | `perf trace -s`, off-CPU stacks |
| system time high | the kernel works on its behalf | `perf trace -s`, kernel stacks in the profile |

Off-CPU analysis records, at every switch-out, the stack and the time until the thread runs again,
and sums the time per stack. Sources: `perf record --off-cpu` (`references/linux-perf.md`),
`offcputime` from bcc and bpftrace on `sched_switch` (`references/ebpf-and-tracing.md`), or Hotspot's
off-CPU recording (`references/flame-graphs.md`). All of them need frame pointers for the user
stacks. Two cautions from the method's author: scheduler events are frequent, so the tracing cost
grows with the context-switch rate; and a thread pool idling in `epoll_wait` or on a condition
variable dominates the picture until you filter those stacks out.

The split by cause, once off-CPU time is found:

- **lock**: stacks ending in `futex` wait from `pthread_mutex_lock` or a condition variable;
- **I/O**: `read`, `write`, `fsync`, `epoll_wait` that should have had data;
- **page fault**: stacks ending in the fault handler from ordinary code: memory not pre-faulted
  (`.claude/skills/cpp-memory-allocators/references/os-memory.md`);
- **preemption**: no blocking call on the stack at all: the scheduler took the core.

## 4. Top-down microarchitecture analysis

When the thread is on-CPU, a sampling profile says *where* the cycles go. Top-down analysis says
*why* they are not doing useful work. The method is from Ahmad Yasin, "A Top-Down Method for
Performance Analysis and Counters Architecture", ISPASS 2014. It accounts for every pipeline slot (a
slot is one micro-operation that the core could issue in a cycle) in exactly one of four categories:

| Category | The slot was | Typical causes in C++ code | Confirm with | Typical remedies |
|---|---|---|---|---|
| retiring | used by an operation that completed | this is useful work; if it dominates, the code simply executes many instructions | `instructions`, the profile | fewer instructions: a better algorithm, less copying, vectorisation, inlining of small calls |
| bad speculation | used by an operation that was thrown away, or lost to recovery | branch mispredictions on data-dependent branches, indirect calls with varying targets, machine clears | `branch-misses`, sample on `branch-misses:pp` | make the branch predictable or remove it (sort, partition, branch-free arithmetic, table), devirtualise |
| front-end bound | empty because the front end did not supply operations | instruction-cache and iTLB misses from large, scattered code; decode limits | `iTLB-load-misses`, L1 instruction-cache events | profile-guided layout, hot/cold splitting, less code on the path, huge pages for text |
| back-end bound | empty because the back end could not accept more | **memory bound**: cache and TLB misses, store forwarding problems; **core bound**: long dependency chains, divides, port contention | `cache-misses`, `dTLB-load-misses`, `perf mem`, `perf c2c` | data layout and locality, prefetching patterns, fewer pointer chases; for core bound, shorter dependency chains |

Level 2 splits each category (the perf documentation lists core bound, memory bound, heavy and light
operations, branch mispredicts, machine clears, fetch latency and fetch bandwidth); deeper levels
name the cache level or the kind of clear.

How to use it:

1. Confirm the workload is CPU-bound (section 3). The perf manual says it directly: the reported
   bottleneck is real only "if the workload is actually bound by the CPU".
2. Measure the steady state of the hot thread only, pinned, in intervals: phases differ.
3. Read level 1, descend only into the largest non-retiring category, and stop at the first level
   that names a mechanism you can act on.
4. Locate the mechanism with a *sampling* profile on the matching precise event, not on cycles.
5. Fix, then re-measure: the category must shrink and the metric from section 1 must improve.
   A category that shrinks while the metric does not means the bottleneck moved.

Commands: `perf stat --topdown` and `toplev` in `references/linux-perf.md`; VTune's
Microarchitecture Exploration in `references/profilers-and-instrumentation.md`. The mechanisms
themselves: `.claude/skills/cpp-computer-architecture/SKILL.md`.

Limits: the percentages are of slots while the thread ran, so they say nothing about waiting; the
formulas are per CPU model and need a tool that knows the model; with SMT on, some older cores can
only measure per physical core; and "retiring 90 %" is not "optimal", it means the remaining gain is
in executing fewer instructions.

## 5. Sampling, instrumentation, and what each costs

| | Sampling | Instrumentation (tracing) |
|---|---|---|
| How | interrupt at a rate or every N events; record where the program is | code at chosen points records each event |
| Sees | where time goes, statistically | every occurrence, order, duration of each instance |
| Misses | rare events, individual outliers, anything shorter than the sampling interval as an instance | whatever was not instrumented |
| Cost | proportional to the sampling rate; independent of the program's event rate | proportional to the event rate: a probe in a function called 10^7 times per second runs 10^7 times |
| Answers | "what is hot", "which line misses" | "why was *this* request slow", "what happened in what order", tail latency |
| Tools | `perf record`, VTune hotspots, gperftools, samply, bcc `profile` | Tracy, Perfetto, LTTng-UST, USDT, uprobes, Callgrind, your own timestamps |

A latency tail is by definition rare. A sampling profile of a path whose p99.99 is bad shows the
common case, in which the problem does not occur. Tails need instrumentation: timestamps at stage
boundaries on every message, recorded cheaply, and a way to dump the full record of the slow ones
(`references/latency-measurement.md`, `references/logging-and-telemetry.md`).

### Observer effect

Every measurement changes the program. Know the mechanism for each tool:

- **A timestamp pair** costs what the clock costs (tens of nanoseconds through the vDSO, far more
  when the clock is a system call) and is itself inside the interval measured.
- **A sampling interrupt** evicts cache and branch-predictor state and adds latency to the
  interrupted thread; DWARF stack capture copies kilobytes of stack per sample.
- **Instrumentation** adds instructions and data traffic to the hot path, changes inlining (a
  function with a probe in it is a different inlining candidate) and can change code layout.
- **`ptrace`-based tools** (`strace`, `ltrace`, a debugger) stop the thread at each event.
- **Dynamic binary instrumentation** (Valgrind) runs the program on a synthetic CPU, one thread at
  a time: timings from inside it are not timings of the program.
- **Sanitizer builds** are instrumented builds: never measure performance on them.

Rules: measure the overhead (run the workload's own metric with the tool off and on); prefer the
tool with the lowest cost that answers the question; when two tools disagree about where time goes,
suspect the more intrusive one; and remove probes when the investigation ends.

## 6. Benchmark hygiene: the machine

A benchmark result is a property of the code *and* the machine state. Fix the state, record it with
the result, and never compare numbers taken in different states.

| Source of variation | Check | Stabilise (the last column is the administrator's decision on a shared machine) |
|---|---|---|
| frequency scaling governor | `cat /sys/devices/system/cpu/cpufreq/policy*/scaling_governor` | `cpupower frequency-set --governor performance` |
| turbo / boost (frequency depends on temperature and on how many cores are active) | `cat /sys/devices/system/cpu/intel_pstate/no_turbo` (1 means turbo is off), or `cat /sys/devices/system/cpu/cpufreq/boost` (0 means off) | write `1` to `no_turbo` with the intel_pstate driver, or `0` to `boost` elsewhere |
| SMT sibling sharing the core | `cat /sys/devices/system/cpu/smt/active`, `lscpu -e` | run on one thread of a core whose sibling is idle, or `smt/control` = `off` |
| migration between cores | `perf stat -e cpu-migrations` | `taskset -c <cpu> ./bench`, or `sched_setaffinity` in the benchmark |
| other work on the core | `perf stat -e context-switches`, `perf sched timehist` | an isolated core; a quiet machine |
| NUMA placement | `numastat -p <pid>` | `numactl --cpunodebind=N --membind=N ./bench` |
| address-space layout randomisation | `cat /proc/sys/kernel/randomize_va_space` | `setarch "$(uname -m)" -R ./bench` for one run |
| transparent huge pages | `cat /sys/kernel/mm/transparent_hugepage/enabled` | fix the mode for both sides of a comparison |
| thermal state, power source | frequency during the run: `perf stat` reports GHz | warm up; desktop or server on mains power, not a laptop on battery |
| virtualisation, shared hosts | `systemd-detect-virt`, steal time in `vmstat` | bare metal for absolute numbers; on shared hosts only use relative comparisons with interleaved runs |

Notes:

- The kernel documentation defines the files: with intel_pstate, `no_turbo` set to 1 forbids
  turbo P-states and the generic `boost` attribute is not provided; elsewhere `boost` set to 0
  disables the frequency boost mechanism.
- Google Benchmark prints "CPU scaling is enabled" and "ASLR is enabled" warnings when it detects
  those states, and its documentation lists the same remedies (governor, boost, `taskset`,
  SMT). `benchmark::MaybeReenterWithoutASLR(argc, argv)` at the start of `main` re-executes the
  binary with ASLR disabled where the `personality` system call is permitted (it is often
  forbidden by seccomp in containers); the documentation says linking `benchmark_main` already
  does this.
- Disabling ASLR and turbo makes results *repeatable*, not *representative*: production runs with
  both. Use the stable configuration to compare two versions and the production configuration to
  state absolute numbers.

### Layout bias

Changing something unrelated (the order of object files on the link line, the length of an
environment variable, an added function elsewhere) moves code and stack by a few bytes, which changes
alignment, branch-predictor aliasing and cache-set conflicts. The measured difference can be as
large as the effect of the change under test. The Valgrind manual states the same observation: small
changes in a program can change its memory layout and have larger effects on run time than the
change itself. The reference paper on the subject is Mytkowicz, Diwan, Hauswirth and Sweeney,
"Producing wrong data without doing anything obviously wrong!", ASPLOS 2009 (its text was not
retrievable on the check date, so no detail is quoted from it).

Consequences:

- A difference of a few percent between two builds is not a result until it survives a change of
  layout: a different link order, ASLR on with several runs, a different allocator seed.
- Prefer evidence that is layout-independent for small effects: instruction counts
  (`perf stat -e instructions:u`, Cachegrind), allocation counts, system-call counts.
- For hot loops, alignment flags and profile-guided layout are in
  `.claude/skills/cpp-compilers-codegen/references/lto-pgo-bolt.md`.

## 7. Benchmark hygiene: the benchmark

- **The compiler must not delete the work.** Consume every result; make inputs opaque. Check the
  assembly once (`.claude/skills/cpp-computer-architecture/references/microbenchmarking.md`).
- **Set-up outside the timed region**, and data created once, with a fixed seed.
- **Realistic data.** A branch predictor learns a repeating pattern; a cache holds a small working
  set. A microbenchmark on 1 KiB of sorted input tells you about 1 KiB of sorted input.
- **Warm state and cold state are different questions.** A benchmark loop measures the warm case:
  caches, TLB, branch predictor and frequency all primed. A handler that runs once per millisecond
  between other work runs cold. To measure the cold case, interleave the operation with work that
  evicts state, or measure in the real process.
- **A microbenchmark gives a distribution too.** Report the median and a spread from repetitions,
  not the single best time.
- **Throughput per core is not latency.** A batch loop hides queueing; measure latency under an
  open-loop load (`references/latency-measurement.md`).

### Google Benchmark

Version 1.10.0 (2026-10-14), Apache-2.0. The parts that matter for trustworthy numbers:

```cpp
// C++20, Google Benchmark
#include <benchmark/benchmark.h>

#include <algorithm>
#include <cstddef>
#include <cstdint>
#include <random>
#include <vector>

namespace
{
[[nodiscard]] std::vector<std::uint32_t> make_input(std::size_t size, bool sorted)
{
    std::mt19937 rng{12345}; // fixed seed: every run measures the same data
    std::uniform_int_distribution<std::uint32_t> values{0, 255};
    std::vector<std::uint32_t> data(size);
    for (std::uint32_t& x : data)
    {
        x = values(rng);
    }
    if (sorted)
    {
        std::sort(data.begin(), data.end());
    }
    return data;
}

// Counts the elements of at least 128: a data-dependent comparison per element.
void count_large(benchmark::State& state)
{
    const auto size = static_cast<std::size_t>(state.range(0));
    const bool sorted = state.range(1) != 0;
    const std::vector<std::uint32_t> data = make_input(size, sorted); // set-up: outside the timed loop

    for (auto _ : state)
    {
        std::uint64_t count = 0;
        for (const std::uint32_t x : data)
        {
            if (x >= 128)
            {
                ++count;
            }
        }
        benchmark::DoNotOptimize(count); // the result is used: the loop cannot be removed
    }
    state.SetItemsProcessed(state.iterations() * static_cast<std::int64_t>(size));
    state.SetLabel(sorted ? "sorted" : "shuffled");
}
BENCHMARK(count_large)->ArgsProduct({{1 << 10, 1 << 16}, {0, 1}});

// A benchmark whose body writes memory: ClobberMemory forces the stores to be treated as observed.
void fill_buffer(benchmark::State& state)
{
    std::vector<std::uint8_t> buffer(static_cast<std::size_t>(state.range(0)));
    for (auto _ : state)
    {
        std::fill(buffer.begin(), buffer.end(), std::uint8_t{0x5A});
        benchmark::DoNotOptimize(buffer.data());
        benchmark::ClobberMemory();
    }
    state.SetBytesProcessed(state.iterations() * state.range(0));
}
BENCHMARK(fill_buffer)->Range(1 << 12, 1 << 20);
} // namespace

BENCHMARK_MAIN();
```

Compiled without warnings and run on GCC 16.2 and Clang 23.1 against Compiler Explorer's Google
Benchmark build (its "trunk" entry; the library printed that it was built as DEBUG, so the figures
from that run are not quoted as measurements). One observation from the run is worth keeping as a
warning: Clang's build processed shuffled input at about 0.2 G items/s and sorted input at 1.7 G
items/s for the 65 536-element case, while GCC's build showed no such gap. Same source, same data:
whether a branch exists in the generated code is the compiler's decision, so a conclusion about
"branch misprediction in this function" holds for one compiler and one set of flags.

| Flag or call | Effect (from the user guide) |
|---|---|
| `--benchmark_filter=<regex>` | run a subset |
| `--benchmark_min_time=<float>s` or `=<integer>x` | minimum running time, or an exact iteration count, per repetition |
| `--benchmark_min_warmup_time=<seconds>` | warm-up before measuring |
| `--benchmark_repetitions=N` | repeat each benchmark; reports mean, median, stddev and cv aggregates |
| `--benchmark_report_aggregates_only=true`, `--benchmark_display_aggregates_only=true` | only the aggregates in the file output and in the console output |
| `--benchmark_enable_random_interleaving=true` | interleave repetitions of different benchmarks to reduce run-to-run variance |
| `--benchmark_out=<file> --benchmark_out_format=json` | machine-readable results |
| `--benchmark_perf_counters=CYCLES,INSTRUCTIONS` | hardware counters per benchmark, when the library was built with libpfm (`BENCHMARK_ENABLE_LIBPFM`) |
| `benchmark::DoNotOptimize(x)`, `benchmark::ClobberMemory()` | keep a value, or all memory, observable to the optimiser |
| `state.PauseTiming()` / `ResumeTiming()`, `benchmark::ScopedPauseTiming` | exclude a region; each pause has its own overhead, so not inside nanosecond-scale loops |
| `->UseRealTime()`, `->MeasureProcessCPUTime()`, `->Threads(n)` | wall-clock time, process CPU time, multithreaded runs (CPU time of the main thread is the default) |

`tools/compare.py` (needs SciPy) runs or loads two result sets and prints the relative difference
per benchmark; with repetitions it adds the p-value of a Mann-Whitney U test. Modes: `benchmarks`,
`filters`, `benchmarksfiltered`.

### nanobench

Version 4.6.0 (2026-08-14), MIT, one header. It chooses the iteration count itself, runs several
epochs, reports the median and a robust error estimate, and on Linux reads instructions, cycles and
branch misses through `perf_event_open` when permitted.

```cpp
// C++20, nanobench 4.6 (single header)
#define ANKERL_NANOBENCH_IMPLEMENT
#include <nanobench.h>

#include <cstdint>
#include <cstdio>
#include <numeric>
#include <vector>

int main()
{
    std::vector<std::uint64_t> values(4096);
    std::iota(values.begin(), values.end(), 1U);

    ankerl::nanobench::Bench bench;
    bench.title("sum of 4096 integers").unit("element").batch(values.size()).relative(true).warmup(100);
    bench.minEpochIterations(1000);

    bench.run("std::accumulate", [&] {
        const std::uint64_t sum = std::accumulate(values.begin(), values.end(), std::uint64_t{0});
        ankerl::nanobench::doNotOptimizeAway(sum);
    });

    bench.run("index loop", [&] {
        std::uint64_t sum = 0;
        for (std::size_t i = 0; i < values.size(); ++i)
        {
            sum += values[i];
        }
        ankerl::nanobench::doNotOptimizeAway(sum);
    });

    // Each Result keeps the per-epoch measurements. The table divides by batch(); this is the
    // median time of one call.
    for (const ankerl::nanobench::Result& result : bench.results())
    {
        const double ns = result.median(ankerl::nanobench::Result::Measure::elapsed) * 1e9;
        std::printf("%s: %.1f ns per call\n", result.config().mBenchmarkName.c_str(), ns);
    }
    return bench.results().size() == 2 ? 0 : 1;
}
```

Compiled without warnings and run on Clang 23.1 (`-O2`) and GCC 16.2 against nanobench 4.6.0 on
Compiler Explorer. On GCC the build with `-O2` exceeded the service's time limit and `-O1` was used.
In that sandbox `perf_event_open` is refused, and nanobench says so and omits the counter columns
instead of failing.

Both libraries measure the warm steady state of a small function. Neither is a tool for tail
latency.

## 8. Statistics for comparing two versions

- **Interleave** the runs of A and B (ABAB..., or random order) on the same machine in the same
  session. Running all of A and then all of B measures the machine's drift as well.
- **Use a robust centre and spread**: the median and the interquartile range or median absolute
  deviation. Benchmark timings are skewed to the right (interference only makes a run slower), so
  the mean and standard deviation mislead. The minimum is a legitimate estimator of the undisturbed
  time for a deterministic computation, and a poor one for anything with real variation in work.
- **A decision needs an interval, not two point values.** "412 ns against 409 ns" says nothing
  without the spread.
- **Do not assume normality.** Use a rank test (Mann-Whitney U, as `compare.py` does) to ask
  whether the two sets differ, and a bootstrap confidence interval to ask by how much.
- **Decide the tolerated change beforehand**, and treat "cannot tell" as a third outcome that
  means "collect more runs", not as a pass.
- **Statistical significance is not relevance.** With enough runs a 0.1 % difference is
  significant. Gate on the size of the effect.
- **Many benchmarks, many false alarms.** With 100 benchmarks tested at the 5 % level, about five
  fail by chance. Re-run the failures before reporting them.
- **For latency distributions** compare percentile by percentile with intervals from repeated
  runs; a single run's p99.9 has no error bar.

The program below is the comparison used by the CI recipe in
`references/investigation-playbook.md`: a bootstrap interval for the relative change of the median,
and a three-way verdict.

```cpp
// C++20
#include <algorithm>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <random>
#include <span>
#include <vector>

// Compare two sets of benchmark results (one number per run, same unit) without assuming a
// normal distribution: a bootstrap confidence interval for the relative change of the median.
// The gate fails only when the whole interval is beyond the tolerated slowdown.

[[nodiscard]] double median(std::vector<double> values)
{
    const auto middle = values.begin() + static_cast<std::ptrdiff_t>(values.size() / 2);
    std::nth_element(values.begin(), middle, values.end());
    if (values.size() % 2 == 1)
    {
        return *middle;
    }
    const double below = *std::max_element(values.begin(), middle);
    return (below + *middle) / 2.0;
}

struct Interval
{
    double point;
    double low;
    double high;
};

// Relative change of the median, candidate against baseline: +0.05 means 5 % slower.
[[nodiscard]] Interval bootstrap_relative_change(std::span<const double> baseline, std::span<const double> candidate,
                                                 int resamples, double confidence, std::uint64_t seed)
{
    std::mt19937_64 rng{seed};
    const auto resample = [&rng](std::span<const double> from) {
        std::uniform_int_distribution<std::size_t> pick{0, from.size() - 1};
        std::vector<double> drawn(from.size());
        for (double& x : drawn)
        {
            x = from[pick(rng)];
        }
        return drawn;
    };

    std::vector<double> changes;
    changes.reserve(static_cast<std::size_t>(resamples));
    for (int i = 0; i < resamples; ++i)
    {
        const double base = median(resample(baseline));
        const double cand = median(resample(candidate));
        changes.push_back(cand / base - 1.0);
    }
    std::sort(changes.begin(), changes.end());
    const double tail = (1.0 - confidence) / 2.0;
    const auto at = [&changes](double quantile) {
        const auto index = static_cast<std::size_t>(quantile * static_cast<double>(changes.size() - 1));
        return changes[index];
    };
    const double point = median({candidate.begin(), candidate.end()}) / median({baseline.begin(), baseline.end()}) - 1.0;
    return {point, at(tail), at(1.0 - tail)};
}

enum class Verdict
{
    pass,
    regression,
    inconclusive,
};

[[nodiscard]] Verdict judge(const Interval& change, double tolerated_slowdown) noexcept
{
    if (change.low > tolerated_slowdown)
    {
        return Verdict::regression; // even the optimistic end is too slow
    }
    if (change.high <= tolerated_slowdown)
    {
        return Verdict::pass;
    }
    return Verdict::inconclusive; // the interval straddles the limit: collect more runs
}

int main()
{
    // Nanoseconds per operation from 12 runs each. The second set of candidates is about 8 % slower.
    const std::vector<double> baseline{412.1, 409.8, 415.0, 411.2, 410.4, 431.9, 410.9, 412.6, 409.5, 411.8, 413.3, 410.1};
    const std::vector<double> same{411.0, 410.2, 414.1, 412.9, 409.9, 411.5, 428.3, 410.8, 412.2, 411.1, 410.6, 413.0};
    const std::vector<double> slower{444.9, 442.3, 447.5, 443.8, 445.2, 443.1, 461.0, 444.4, 446.8, 442.9, 445.6, 444.0};

    constexpr double tolerated = 0.02; // a change of up to 2 % is accepted
    constexpr int resamples = 10'000;
    constexpr std::uint64_t seed = 20261127; // fixed: the verdict for given data is reproducible

    const Interval unchanged = bootstrap_relative_change(baseline, same, resamples, 0.95, seed);
    const Interval regressed = bootstrap_relative_change(baseline, slower, resamples, 0.95, seed);
    std::printf("same:   %+.2f%%  95%% interval [%+.2f%%, %+.2f%%]\n", unchanged.point * 100, unchanged.low * 100,
                unchanged.high * 100);
    std::printf("slower: %+.2f%%  95%% interval [%+.2f%%, %+.2f%%]\n", regressed.point * 100, regressed.low * 100,
                regressed.high * 100);

    const bool ok = judge(unchanged, tolerated) == Verdict::pass && judge(regressed, tolerated) == Verdict::regression;
    return ok ? 0 : 1;
}
```

Compiled without warnings and run on GCC 16.2, Clang 23.1 and MSVC 19.51. Output with the fixed
seed, the same on all three: the unchanged pair gives -0.05 % with a 95 % interval of
[-0.41 %, +0.49 %] (pass at a 2 % tolerance); the slower candidate gives +8.06 % with
[+7.56 %, +8.54 %] (regression). The percentile method used here is the simplest bootstrap interval;
with a dozen runs per side it is adequate for a gate with a tolerance of a few percent, not for
resolving differences near the noise. `std::mt19937_64` is fully specified by the standard, so the
resampling is reproducible across compilers; `std::uniform_int_distribution` is not, so the last
digits can differ on another standard library.

## Sources

- USE method: https://www.brendangregg.com/usemethod.html
- RED method: https://grafana.com/blog/2018/08/02/the-red-method-how-to-instrument-your-services/
- Off-CPU analysis: https://www.brendangregg.com/offcpuanalysis.html
- A. Yasin, "A Top-Down Method for Performance Analysis and Counters Architecture", IEEE ISPASS 2014,
  doi:10.1109/ISPASS.2014.6844459 (bibliographic record checked; the kernel's `topdown.txt` and
  perf-stat(1) were the sources for the category descriptions)
- T. Mytkowicz, A. Diwan, M. Hauswirth, P. F. Sweeney, "Producing wrong data without doing anything
  obviously wrong!", ASPLOS 2009, doi:10.1145/1508244.1508275 (bibliographic record checked)
- perf manual: perf-stat(1), `tools/perf/Documentation/topdown.txt`
- Kernel documentation: CPU frequency scaling (`scaling_governor`, `boost`), intel_pstate
  (`no_turbo`), SMT control (`/sys/devices/system/cpu/smt/control`): https://docs.kernel.org/admin-guide/pm/
  and https://docs.kernel.org/admin-guide/hw-vuln/l1tf.html
- Google Benchmark: `docs/user_guide.md`, `docs/reducing_variance.md`, `docs/tools.md`,
  `docs/perf_counters.md`: https://github.com/google/benchmark
- nanobench: https://github.com/martinus/nanobench , https://nanobench.ankerl.com
- Valgrind manual, Cachegrind chapter (reproducibility of instruction counts, layout effects):
  https://valgrind.org/docs/manual/cg-manual.html
