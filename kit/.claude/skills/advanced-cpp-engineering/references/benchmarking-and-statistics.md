# Benchmarking and Performance Statistics

A benchmark is an experiment. Most performance disputes are experimental-design failures, not
disagreements about code.

## Contents

1. What the benchmark must control
2. Microbenchmark hazards
3. Harnesses: C++ and Rust
4. Latency measurement and coordinated omission
5. Statistics that survive review
6. A/B comparison and regression gates
7. Machine quiescing checklist
8. PGO, LTO, and BOLT
9. Reporting format

---

## 1. What the benchmark must control

Every reported number carries these or it is not reproducible:

```
machine:     CPU model, core count, memory config, kernel version
build:       compiler + version, flags, LTO/PGO state, allocator
environment: pinned cores, frequency governor, turbo state, THP setting, other load
workload:    input size and distribution, warmup, iterations, threads
statistics:  N runs, percentiles or mean ± stddev, and the noise floor
```

The **noise floor** is the number people forget: run the *unchanged* binary twice and report the
difference. If that is 4%, then a 3% "improvement" is nothing. Establishing the noise floor before
optimizing takes two minutes and prevents weeks of chasing phantoms.

## 2. Microbenchmark hazards

**Dead code elimination.** The optimizer deletes work whose result is unused. Every harness has an
escape hatch; use it.

```cpp
// C++17, Google Benchmark
#include <benchmark/benchmark.h>
#include <functional>
#include <string>

static std::string make_key() { return std::string(64, 'k'); }

static void BM_Hash(benchmark::State& s) {
    std::string k = make_key();
    for (auto _ : s) {
        auto h = std::hash<std::string>{}(k);
        benchmark::DoNotOptimize(h);        // result is "used"
        benchmark::ClobberMemory();          // memory writes are observable
    }
}
BENCHMARK(BM_Hash);
BENCHMARK_MAIN();
```

The Rust equivalent with Criterion (a fragment from inside a benchmark function taking
`c: &mut Criterion`; `bench_function`, `Bencher::iter` and `std::hint::black_box` were checked
against docs.rs and the standard library documentation, but the fragment was not compiled: the
Rust Playground does not carry the `criterion` crate):

```rust
c.bench_function("hash", |b| {
    let k = make_key();
    b.iter(|| {
        let h = hash(std::hint::black_box(&k));
        std::hint::black_box(h)
    })
});
```

**Constant folding through the input.** If the input is a compile-time constant, the compiler may
compute the answer at build time. Randomize inputs or launder them through `black_box`/`DoNotOptimize`.

**Cache warming that does not match production.** A loop over the same 4 KiB buffer a million times
measures L1 behaviour; production streams cold data. Size the working set to the real one, or report
both.

**Branch predictor training.** Repeating identical inputs teaches the predictor a pattern production
will not have. Randomize the branch-relevant data.

**Loop-invariant hoisting.** The work moves out of the timed loop entirely. Check the disassembly
(`perf annotate`, `cargo asm`, Compiler Explorer) when a result looks impossibly good - "1.2 ns for
a hash of a 64-byte string" is a deleted function, not a fast one.

**Measuring at the wrong granularity.** A timestamp is not free: `RDTSC` alone takes 25 cycles on
Skylake and 35 on Zen 4 (uops.info), and `clock_gettime` costs more. Timing an operation of a few
nanoseconds with one clock read before and one after measures the clock. Batch: time N iterations
and divide, with N large enough that the clock overhead is <1%.

**Layout is a hidden variable.** Link order and the size of the environment variables move code
and stack addresses, and that alone changes measured time (Mytkowicz, Diwan, Hauswirth and Sweeney,
"Producing Wrong Data Without Doing Anything Obviously Wrong!", ASPLOS 2009). Curtsinger and
Berger's Stabilizer (ASPLOS 2013) re-randomized layout during the run and found the effect of
`-O3` over `-O2` on SPEC CPU2006 with LLVM "indistinguishable from random noise". A difference of
a percent or two between two builds is therefore not evidence until it survives several layouts
(different link orders, ASLR on, different environment sizes).

## 3. Harnesses

| Language | Harness | Notes |
|---|---|---|
| C++ | **Google Benchmark** | widely used; `--benchmark_repetitions=<n>`, `--benchmark_min_time=<t>s` (or `<n>x` for a fixed iteration count), aggregate statistics, user counters for custom rates |
| C++ | **nanobench** | single header; on Linux it can report instructions, cycles, branches and branch misses per operation from performance counters |
| Rust | **Criterion** | statistics-driven harness with comparison against a saved baseline; stable Rust. Development moved to the `criterion-rs` organisation on GitHub |
| Rust | **Divan** | a smaller harness; its README describes it as "fast and simple benchmarking" (0.1 series, Rust 1.80 or later) |
| Rust | `#[bench]` | unstable (`#![feature(test)]`, nightly only); avoid for anything reportable |

```bash
# Google Benchmark: repetitions and aggregate statistics
./bench --benchmark_repetitions=20 --benchmark_report_aggregates_only=true \
        --benchmark_out=out.json --benchmark_out_format=json

# Criterion: compare against a saved baseline
cargo bench -- --save-baseline before
# ... change code ...
cargo bench -- --baseline before
```

For end-to-end (not micro) latency, do not use a microbenchmark harness at all. Use a load generator
that models open-loop arrivals (see §4) - `wrk2` (constant-throughput load), `oha` with a rate
limit (`-q`) and `--latency-correction`, k6 with one of its two open-model executors
(`constant-arrival-rate`, `ramping-arrival-rate`), or a purpose-built one.

## 4. Latency measurement and coordinated omission

**Coordinated omission** (the name is Gil Tene's, 2013) is a measurement defect that understates
tail latency. A closed-loop load generator sends the next request only after the previous response. When the system
stalls for 200 ms, the generator also stalls - so the stall is recorded as *one* slow request instead
of the thousands of requests that should have been sent during it. The p99 comes out beautiful and
the users are furious.

```
CLOSED LOOP (wrong for latency):        OPEN LOOP (correct):
  send → wait → send → wait               schedule at fixed rate λ, regardless of responses
  a stall suppresses load                 a stall creates a backlog, which is the truth
  p99 understated                         p99 reflects what a user experiences
```

Corrections:

1. Generate requests on a **schedule** (Poisson or fixed-rate), not on completion.
2. Measure latency from **intended send time**, not actual send time.
3. If stuck with closed-loop data, apply the correction: for a request that took `t` when the
   interval was `i`, also record synthetic samples at `t - i`, `t - 2i`, ... for as long as the
   value is still at least `i` (this is what HdrHistogram's `recordValueWithExpectedInterval` does;
   in the C port, `hdr_record_corrected_value`).
   `.claude/skills/low-latency-hpc-engineering/scripts/latency_stats.py --correct-co --interval N`
   implements this (`N` in the same unit as the samples).

Record histograms, not means: HdrHistogram (`HdrHistogram_c` for C and C++, the `hdrhistogram`
crate for Rust) keeps a configured number of significant digits across the whole value range in a
fixed memory footprint, and histograms merge across threads and hosts. Report p50, p99, p99.9,
p99.99 and the maximum; the maximum is the only one a single stall cannot hide from.
**Never average percentiles across shards** - p99 of the union is not the mean of the p99s.

## 5. Statistics that survive review

- **Report percentiles for latency, mean±stddev for throughput.** Latency distributions are
  right-skewed and multi-modal; the mean describes none of the modes.
- **Repeat at every level that varies: builds, process executions, iterations.** Within-process
  iterations share allocator state, page tables, and CPU placement, so they understate the real
  variance. Kalibera and Jones ("Rigorous Benchmarking in Reasonable Time", ISMM 2013) show how to
  choose the repetition count per level from the variance observed at that level; Georges,
  Buytaert and Eeckhout (OOPSLA 2007) make the same case for multiple process invocations. Five
  process runs is a floor for seeing the spread at all, not a result of either paper.
- **Use the median of run medians** as the point estimate and report the spread. The minimum is
  defensible for pure-compute microbenchmarks: Chen and Revels ("Robust benchmarking in noisy
  environments", arXiv:1608.04295) argue that it is a robust estimator of a benchmark's location
  because noise only adds time. It is wrong for systems with queueing, where the delay is the
  signal.
- **Give a confidence interval.** The percentile bootstrap (Efron and Tibshirani, "An Introduction
  to the Bootstrap", 1993) needs no normality assumption: resample the runs with replacement and
  take the 2.5th and 97.5th percentiles of the resampled statistic for a 95% interval. It assumes
  the values are drawn at random and independently, and it cannot invent information: 5 runs have
  only 126 distinct resamples, so an interval from 5 runs is coarse. Resample per-run summaries,
  and use more runs when the interval decides something. SciPy's `scipy.stats.bootstrap` defaults
  to 9,999 resamples and the bias-corrected `BCa` method;
  `.claude/skills/low-latency-hpc-engineering/scripts/latency_stats.py` uses the percentile
  method (2,000 resamples by default, `--bootstrap N` to change).
- **For A/B, use a rank test, not a t-test.** Latency samples are not normal. The Mann-Whitney U
  test does not assume normality, but it requires independent samples, and its null hypothesis is
  that the two underlying distributions are the same - it is not a test of medians. Consecutive
  latencies from one run are correlated, so apply it to per-run summaries or to thinned samples.
  Report **effect size** - the median difference in ns and in percent - because with a million
  samples everything is "significant".
- **Distinguish variance from drift.** Plot the metric against run order. A monotone trend means the
  machine is heating up, a cache is filling, or a neighbour arrived - not that the change worked.

## 6. A/B comparison and regression gates

```
1. Build both binaries from the same toolchain and flags; differ only in the change.
2. Interleave the runs: A B A B A B ... never all-A-then-all-B (drift becomes the effect).
3. Same machine, same core set, same load, same input data and order.
4. ≥5 process runs each; report median with bootstrap CI of the difference.
5. Gate on: does the CI of the difference exclude zero, and is the effect larger than the
   pre-established noise floor and worth its complexity cost?
```

In CI, a benchmark suite gates only if it is stable enough to have a low false-positive rate. Prefer
counting **deterministic proxies** in CI (instruction counts via `valgrind --tool=cachegrind` or
`--tool=callgrind`, or `perf stat -e instructions:u`; allocation counts; bytes moved). Cachegrind
"measures the exact number of instructions executed", and the SQLite project, which tunes with it,
reports results "repeatable to 7 or more significant digits" (sqlite.org/cpu.html); counts from
`perf stat` on real hardware vary a little more (interrupts, and anything the program does that
depends on time or addresses). An instruction count is a proxy: it does not see cache misses or
mispredictions. Keep wall-clock benchmarking on a dedicated, quiesced machine, run nightly, and
use `perf stat -r 10` there to get the mean and standard deviation of every counter.

## 7. Machine quiescing checklist

Linux. Most of these lines need root and change the whole machine until reboot or until they are
undone, so the owner of the benchmark host runs them, on a machine set aside for measurement.

```bash
# Frequency: stop the governor from changing the answer mid-run
cpupower frequency-set -g performance
echo 1 > /sys/devices/system/cpu/intel_pstate/no_turbo      # intel_pstate driver only; or document turbo behaviour

# Isolation: keep the OS off the measurement cores (boot args:
# .claude/skills/low-latency-hpc-engineering/references/os-and-kernel-tuning.md)
taskset -c 4-7 ./bench
chrt -f 80 taskset -c 4 ./bench          # only with isolated cores, never on a shared box

# Address-space randomization changes layout run to run. -R turns it off: the result is
# repeatable, but it is the result for ONE layout (see "Layout is a hidden variable")
setarch $(uname -m) -R ./bench

# Transparent huge pages: pick one and state it
echo madvise > /sys/kernel/mm/transparent_hugepage/enabled

# Hyperthreading: sibling threads share L1/L2 and ports. core_cpus_list names the CPUs of one
# core (thread_siblings_list is the deprecated name of the same file)
cat /sys/devices/system/cpu/cpu*/topology/core_cpus_list

# Drop caches for cold-start I/O measurement (never on a production host)
sync && echo 3 > /proc/sys/vm/drop_caches
```

State explicitly what was **not** controlled. A benchmark on a shared cloud VM with noisy neighbours
is still useful if it is honest about its error bars; it is misleading if reported to three
significant figures.

## 8. PGO, LTO, and BOLT

These optimizations need no source change, only build-process work, and they belong in the
measurement conversation because they change what a profile means. Published figures are quoted
under "Published magnitudes" below; your own gain is something to measure.

```bash
# C++ PGO (clang)
clang++ -O2 -fprofile-generate=prof ...            # 1. instrument
./app <representative workload>                    # 2. collect (representativeness is everything)
llvm-profdata merge -output=app.profdata prof/*    # 3. merge
clang++ -O2 -fprofile-use=app.profdata ...         # 4. rebuild

# Rust PGO
RUSTFLAGS="-Cprofile-generate=/tmp/pgo" cargo build --release
./target/release/app <workload>
llvm-profdata merge -o /tmp/pgo/merged.profdata /tmp/pgo
RUSTFLAGS="-Cprofile-use=/tmp/pgo/merged.profdata" cargo build --release

# BOLT: post-link block reordering from perf data (helps front-end-bound binaries the most).
# The binary must have been linked with -Wl,--emit-relocs; with GCC 8 or later also compile with
# -fno-reorder-blocks-and-partition, which BOLT cannot handle (BOLT README).
perf record -e cycles:u -j any,u -o perf.data -- ./app <workload>
perf2bolt -p perf.data -o app.fdata ./app
llvm-bolt ./app -o ./app.bolt -data=app.fdata -reorder-blocks=ext-tsp \
          -reorder-functions=cdsort -split-functions -split-all-cold -split-eh -dyno-stats

# Rust release profile worth setting explicitly
# [profile.release] lto = "fat"  codegen-units = 1  panic = "abort"  debug = true
```

### Sampling PGO (AutoFDO), when you cannot ship an instrumented binary

Instrumented PGO slows the instrumented binary and needs a separate build; sampling PGO profiles
the *production* binary with a hardware sampling profiler and is the practical route for services
where the representative workload is production itself.

```bash
# The profiled binary needs line tables: build it with
#   -gline-tables-only -fdebug-info-for-profiling -funique-internal-linkage-names
perf record -b -e cycles:u -o perf.data -- ./app <workload>   # -b = branch records (LBR on Intel)
llvm-profgen --binary=./app --perfdata=perf.data --output=app.afdo
clang++ -O3 -flto=thin -gline-tables-only -fdebug-info-for-profiling \
        -funique-internal-linkage-names -fprofile-sample-use=app.afdo ...
# GCC (as in the GCC manual): perf record -e br_inst_retired:near_taken -b -o perf.data -- ./app
#   create_gcov --binary=./app --profile=perf.data --gcov=app.afdo    (from the autofdo tools)
#   g++ -O2 -fauto-profile=app.afdo ...
```

Sampling profiles are lossier than instrumented ones: the AutoFDO paper (Chen, Li and Moseley,
CGO 2016) reports about 85% of the instrumented gain on Google's workloads. In exchange the
workload is the real one. Context sensitivity recovers some of the gap on codebases dominated by
shared helper functions: for sampling, Clang's pseudo-probe mode (`-fpseudo-probe-for-profiling`);
for instrumentation, a second profiling stage with `-fcs-profile-generate`.

### GCC flavor, and the flags that are easy to miss

```bash
g++ -O2 -flto=auto -fprofile-generate -fprofile-dir=./prof ...
./app.inst <workload>
g++ -O3 -flto=auto -fprofile-use -fprofile-dir=./prof \
    -fprofile-correction -fprofile-partial-training ...
```

- `-fprofile-partial-training`: without it, GCC treats *unprofiled* code as cold and optimizes it
  for size. On a binary where the profiling scenario covers only the main path, this pessimizes
  every path the scenario missed - a common cause of "PGO made it slower".
- `-fprofile-correction` tolerates the inconsistent counters that multithreaded instrumented runs
  produce; without it GCC reports an inconsistent profile as an error. `-fprofile-update=atomic`
  on the instrumented build avoids the lost updates in the first place, at a runtime cost.
- LTO across static libraries requires the plugin-aware wrappers `gcc-ar`/`gcc-ranlib` (or
  `llvm-ar`/`llvm-ranlib`), otherwise the IR in the archive is invisible to the linker.
- Clang with lld: `-flto=thin` plus `-Wl,--thinlto-cache-dir=` keeps incremental link times
  workable at scale; full LTO is for the final release build, not the edit-compile loop.
- GCC: `-fno-semantic-interposition` (plus `-Wl,-Bsymbolic-functions` where the ABI allows) for
  shared libraries: without it GCC must assume that every exported symbol can be replaced at load
  time (an `LD_PRELOAD`, for example), which blocks inlining and interprocedural optimization of
  calls inside your own library.
- CMake covers the LTO half only: `set(CMAKE_INTERPROCEDURAL_OPTIMIZATION ON)` after
  `check_ipo_supported()`. PGO has no portable abstraction - wire it as two presets.

### Published magnitudes and the order to apply them

Each row is what one publication measured on its own programs and hardware. None is a prediction
for other code.

| Step | Published figure | Programs, hardware, year | Source |
|---|---|---|---|
| ThinLTO compared with full LTO | No average is stated: ThinLTO "already performs well compared to LTO, in many cases matching its performance". With a profile, cross-module indirect-call promotion adds "close to 6%" on 453.povray and "around 5%" on 483.xalancbmk | SPEC CPU2006, LLVM at `-O2`, 8-core 2.6 GHz Xeon E5-2689, 2017 | Johnson, Amini and Li, "ThinLTO: Scalable and Incremental LTO", CGO 2017 |
| Instrumented PGO | Page loads "up to 10% faster at the median"; Speedometer 2.0 7.7% faster on Mac and 11.4% on Windows | Chrome M85 built with Clang, user machines, 2020 | Chromium blog, "Chrome just got faster with Profile Guided Optimization", 2020-08-25 |
| Instrumented PGO | "decrease overall compile time by 20%" (reported by users) | Clang and LLVM built with a profile; no hardware given | LLVM documentation, "How To Build Clang and LLVM with Profile-Guided Optimizations" |
| Instrumented PGO | 10-16% lower build wall time, about 5% fewer instructions | rustc, AMD Ryzen 1700X, 2020 | Inside Rust blog, "Exploring PGO for the Rust compiler", 2020-11-11 |
| Sampling PGO (AutoFDO) | geometric mean 10.5%; "85% of the gains of traditional FDO" | Google's benchmarks; no hardware given, 2016 | Chen, Li and Moseley, "AutoFDO", CGO 2016 |
| BOLT | up to 8.0% on data-center applications on top of profile-guided function reordering and LTO (7.0% in the CGO 2019 version of the abstract); up to 20.4% on the GCC and Clang binaries on top of FDO and LTO | Facebook services on Intel servers; compilers on a 20-core Xeon E5-2680 v2 (Ivy Bridge), GCC 8.2, 2018-2019 | Panchenko, Auler, Nell and Ottoni, "BOLT", arXiv:1807.06735 and CGO 2019 |
| Propeller | 1.1% to 8% beyond PGO and ThinLTO; Clang 7%, MySQL 1% | Google warehouse-scale applications and open-source programs; no hardware given, 2023 | Shen et al., "Propeller: A Profile Guided, Relinking Optimizer for Warehouse-Scale Applications", ASPLOS 2023 |

GCC's manual and the Clang manual give no figure for `-flto` or `-fprofile-use`.

To measure a step on the target, build the binary with and without it from the same sources and
compare them with the A/B procedure of section 6:

```bash
perf stat -r 10 -e cycles,instructions,branches,branch-misses ./app.before <workload>
perf stat -r 10 -e cycles,instructions,branches,branch-misses ./app.after  <workload>
perf stat --topdown ./app.before <workload>    # front-end bound? then layout (PGO, BOLT) can help
```

The gains are **sub-additive** - measure each step, do not sum the published numbers. Apply in
order: LTO, then PGO, then BOLT or Propeller, re-measuring at each step, because the value of a
post-link layout pass depends on what PGO already laid out.

### Caveats to state every time you recommend this

- A profile binds the optimization to the workload used to collect it; a profile from a synthetic
  benchmark can pessimize production. Treat the profiling scenario as a maintained CI artifact.
- Profiles go stale as the code drifts. Decide the refresh cadence up front, or the build silently
  degrades over months.
- BOLT needs `-Wl,--emit-relocs` at link time, and `perf record -j any,u` (LBR) for useful data.
- Debuggability: keep `-g`, and use `-gsplit-dwarf` (debug information in separate `.dwo` files)
  with the linker's `--gdb-index` (lld) to keep link time and binary size down, or the fastest
  binary you ship is also the one whose crash dumps nobody can read.
- Reproducibility: profile data makes the build input-dependent. Version the profile with the
  source, or the build stops being hermetic.
- `-march=native` is not deployable when the build host differs from the fleet. Pick the real floor
  (`-march=x86-64-v3` is the usual modern answer), pair with `-mtune=` for the dominant part, or use
  `__attribute__((target_clones(...)))` on the few hot functions that justify multiversioning.

## 9. Reporting format

Use `.claude/skills/low-latency-hpc-engineering/assets/optimization-report-template.md`. The
minimum viable report (every number below is invented to show the format):

```
Change:      SoA layout for the order book price levels
Machine:     EPYC 9654, 2x96c, 12ch DDR5-4800, Linux 6.8, cores 8-15 isolated
Build:       clang 19, -O3 -march=znver4 -flto=thin, mimalloc
Workload:    replay of 2026-04-13 session, 41M messages, open-loop at 1.2M msg/s

                 before          after           delta
  p50            412 ns          291 ns          -29%
  p99            1.83 µs         0.94 µs         -49%
  p999           7.1 µs          2.2 µs          -69%
  throughput     2.41 Mmsg/s     3.88 Mmsg/s     +61%   [CI: +57%..+64%]
  L3 misses/msg  3.9             1.1             -72%   ← mechanism confirmed
  IPC            0.61            1.44

Mechanism:   each message previously touched 4 cache lines to read 3 hot fields; SoA reduces this
             to 1.2 lines/message, confirmed by the L3 miss delta.
Noise floor:  ±2.1% (20 runs of unchanged binary)
Cost:        random single-record access is now 2 indirections; the admin path is ~15% slower.
```

The mechanism line and the noise floor are what turn a claim into evidence.
