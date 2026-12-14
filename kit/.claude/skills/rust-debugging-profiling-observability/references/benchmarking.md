# Benchmarking Rust code honestly

A benchmark answers a narrow question: how long does this code take, in this loop, on this
machine. This file covers the harnesses (`criterion`, `divan`, `gungraun`, libtest's
`#[bench]`), `black_box`, the hygiene that makes two runs comparable, a statistical
comparison you can run anywhere, and a CI gate that does not cry wolf. Latency under load,
with percentiles, is a different measurement: `latency-measurement.md`.

Checked on 2026-11-30 against docs.rs for criterion 0.8.2, divan 0.1.21 and gungraun
0.20.1, the Gungraun guide (installation, quickstart, regressions, migration from
iai-callgrind), the Criterion.rs FAQ, the `std::hint::black_box` documentation, the Valgrind
3.28.0 Cachegrind manual, and crates.io. The statistics example was built and run on the
Rust Playground (stable 1.100.0) and is clean under Clippy. The criterion, divan and gungraun
examples were **not compiled** (the crates are not on the Playground); every item they use
was checked against the version named. No benchmark was run on dedicated hardware for this
file. The template that the baseline file
`.claude/skills/advanced-rust-engineering/references/performance-tuning.md` gives for
criterion is not repeated here.

## 1. `std::hint::black_box`

Stable since Rust 1.66. It is an identity function that the optimiser is asked to treat as
opaque. Its documentation is precise about the limits:

- it is **best-effort**: how much optimisation it blocks depends on the platform and the
  backend, and it must not be relied on for correctness or for constant-time cryptography;
- it can generally be relied on **for benchmarking**, which is its purpose;
- it protects its argument and its result as **values**, not the expression that produced
  them: `black_box(5 * 10)` may still fold to 50; `black_box(5) * black_box(10)` cannot.

So wrap the inputs, so the code cannot be specialised for constants, and the output, so the
work cannot be deleted. When a result looks impossibly fast, read the assembly of the
benchmark loop (`.claude/skills/rust-compiler-codegen-build/references/pipeline-and-reading-output.md`).

## 2. Harnesses

| Harness | Version (date) | Measures | Use it for |
|---|---|---|---|
| libtest `#[bench]` | | Wall time, with `test::Bencher` | Nothing new: it needs `#![feature(test)]`, so nightly only |
| `criterion` | 0.8.2 (2026-02-04), minimum Rust 1.86, repository now under the `criterion-rs` organisation | Wall time, many samples, statistical change detection against a saved baseline | Comparing implementations on a quiet machine |
| `divan` | 0.1.21 (2025-04-10), minimum Rust 1.80 | Wall time per sample, plus allocation counts and bytes with its `AllocProfiler` | Comparing implementations, argument sweeps, allocation checks per iteration |
| `gungraun` | 0.20.1 (2026-11-28), minimum Rust 1.88; named `iai-callgrind` up to 0.16 | Instructions and simulated cache events under Valgrind (Callgrind by default; also Cachegrind, DHAT and others), or `perf` on Linux | A CI gate that does not depend on machine load |

All three crates need `harness = false` on their `[[bench]]` target in `Cargo.toml`, because
they replace libtest's harness.

### criterion

Its use is shown in the baseline file named above. What changed and what to know:

- `criterion::black_box` is **deprecated** in 0.8; use `std::hint::black_box`. Old examples
  with `use criterion::black_box` still compile, with a warning.
- `iter_batched` and `iter_batched_ref` with a `BatchSize` keep set-up out of the timed
  section; `Throughput` reports bytes or elements per second next to the time.
- `cargo bench -- --save-baseline main`, then `-- --baseline main` on the branch, compares
  against a stored run; the comparison prints, but nothing in criterion's documented options
  makes the process fail on a regression.
- Its FAQ advises against running it on shared CI machines, or at least against trusting the
  results there: virtualisation noise looks like performance change. It points to
  instruction counting instead, which is what `gungraun` does.

### divan

```rust
// benches/decode.rs; Cargo.toml: [dev-dependencies] divan = "0.1.21",
// [[bench]] name = "decode", harness = false.
// Not compiled (divan is not on the Rust Playground); items checked against divan 0.1.21.
use divan::{AllocProfiler, Bencher, black_box};

// Counts allocations and bytes per benchmark iteration, per thread. Counting adds time
// to every allocation, so compare timings only between runs that both use it.
#[global_allocator]
static ALLOC: AllocProfiler = AllocProfiler::system();

fn main() {
    divan::main();
}

#[divan::bench(args = [64, 1_024, 16_384])]
fn checksum(bencher: Bencher, len: usize) {
    let frame: Vec<u8> = (0..len)
        .map(|i| u8::try_from(i % 251).expect("below 256"))
        .collect();
    bencher.bench_local(|| my_crate::checksum(black_box(&frame)));
}

#[divan::bench]
fn decode_owned(bencher: Bencher) {
    bencher
        .with_inputs(my_crate::sample_frame) // generated outside the timed section
        .bench_local_values(|frame| my_crate::decode(black_box(frame)));
}
```

divan prints, per benchmark and argument, the fastest, slowest, median and mean sample with
the sample and iteration counts, and with `AllocProfiler` the allocation counts and sizes. Its
documentation notes that allocations made on threads divan does not control are not
counted. The `threads` option of `#[divan::bench]` runs the benchmark on several threads at
once: the way to see contention, which a single-threaded loop never shows.

### gungraun (formerly iai-callgrind)

```rust
// benches/gate.rs; Cargo.toml: [dev-dependencies] gungraun = "0.20.1",
// [[bench]] name = "gate", harness = false.
// Not compiled (gungraun is not on the Rust Playground); macros checked against the
// Gungraun guide's quickstart for 0.20.1.
use gungraun::prelude::*;
use std::hint::black_box;

#[library_benchmark]
#[bench::small(64)]
#[bench::large(16_384)]
fn checksum(len: usize) -> u32 {
    let frame: Vec<u8> = (0..len)
        .map(|i| u8::try_from(i % 251).expect("below 256"))
        .collect();
    black_box(my_crate::checksum(black_box(&frame)))
}

library_benchmark_group!(name = decode_group, benchmarks = checksum);

main!(library_benchmark_groups = decode_group);
```

- **Requirements** (Gungraun guide): Valgrind (tested with 3.20.0 or later; Cachegrind mode
  needs 3.22 or later), and the `gungraun-runner` binary **of the same version as the
  library**, which the user installs (`cargo install` or `cargo binstall
  gungraun-runner@0.20.1`) and pins in CI. A `perf`-only configuration on Linux does not
  need Valgrind.
- **Output**: instructions, L1 hits, last-level hits, RAM hits, total reads and writes and
  "estimated cycles" per benchmark, with the change against the previous run. The hits come
  from Callgrind's cache simulation of a model cache, not from the machine's cache.
- **Gating**: regression checks are off until limits are set. A soft limit is a percentage
  per metric; a hard limit an absolute number. On the command line:
  `cargo bench --bench gate -- --callgrind-limits='ir=5%'` (environment variable
  `GUNGRAUN_CALLGRIND_LIMITS`). A regression fails the run with exit code 3.
- **Migrating** from iai-callgrind 0.16: rename the dependency, the runner
  (`gungraun-runner`), the macros' crate and the `IAI_CALLGRIND_*` environment variables;
  output moves from `target/iai` to `target/gungraun`. Material that still says
  "iai-callgrind" describes the old name. The last iai-callgrind release, 0.16.2
  (2026-12-04), only fixes documentation links and marks that crate end-of-life: it receives
  no further fixes.
- **What it cannot see**: anything the simulated CPU does not model, such as real cache and
  TLB behaviour of this machine, frequency, other threads competing for the core, system
  call time. An instruction count that stays flat while latency rises points at those.

## 3. Hygiene: making two runs comparable

A benchmark result is a statement about code, compiler, flags, input and machine together.
Change one at a time and keep the rest fixed:

- **The build**: benchmark the profile that ships (`cargo bench` uses the `bench` profile,
  which inherits from `release`; a custom profile with LTO or a target CPU must be passed
  with `--profile`). State the Rust version and the flags with every number.
- **The input**: production-shaped sizes and distributions. A working set that fits in L1
  measures a different program from one that misses to memory. Put set-up outside the timed
  section (`iter_batched`, `with_inputs`).
- **The machine**: a fixed frequency (the `performance` governor, turbo as in production),
  the benchmark pinned to one core (`taskset -c <n>`) with its hyper-thread sibling idle,
  nothing else heavy running. On a laptop or a shared CI runner, wall-clock numbers drift by
  more than the change you are looking for. Changing machine settings is the owner's call.
- **Layout effects**: Mytkowicz, Diwan, Hauswirth and Sweeney ("Producing wrong data without
  doing anything obviously wrong!", ASPLOS 2009) showed that the size of the environment and
  the link order alone change measured performance. A small difference between two builds
  can be an accident of code placement: confirm a gain with a second, unrelated change to
  the layout (another input order, another function order) or with counters that explain
  the mechanism.
- **Warm-up and steady state**: the first iterations pay for page faults, cold caches and
  lazy initialisation. Harnesses warm up; a hand-written loop must too, and must say whether
  it measures cold or warm behaviour.
- **Several processes**: run the benchmark binary several times, not once, and treat each
  run as one sample. Variation between processes (address-space layout, page placement) is
  part of the noise a decision must survive.

## 4. Deciding whether a change is real

Two means that differ say nothing until the noise is known. Collect one timing per run for
each version, then ask for an interval on the relative change, and decide against a
threshold fixed before looking: the smallest change worth acting on.

A percentile bootstrap of the ratio of medians needs no assumption about the shape of the
distribution and is robust to the occasional slow run:

```rust
//! Did the change make it slower? A percentile bootstrap of the ratio of medians.
//! Input: one timing per run (per process or per benchmark sample), from any harness.
#![forbid(unsafe_code)]

/// xorshift64*: small and deterministic, so a CI verdict can be reproduced.
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// An index below `len`. The modulo bias is below 1e-15 for these sizes.
    fn index(&mut self, len: usize) -> usize {
        let len64 = u64::try_from(len).expect("slice length fits in u64");
        usize::try_from(self.next_u64() % len64).expect("result is below len")
    }

    /// Uniform in [0, 1), with 24 bits of resolution.
    fn unit(&mut self) -> f64 {
        let bits = u32::try_from(self.next_u64() >> 40).expect("24 bits fit in u32");
        f64::from(bits) / 16_777_216.0
    }
}

fn median(sorted: &[f64]) -> f64 {
    let mid = sorted.len() / 2;
    if sorted.len().is_multiple_of(2) {
        (sorted[mid - 1] + sorted[mid]) / 2.0
    } else {
        sorted[mid]
    }
}

fn resampled_median(data: &[f64], rng: &mut Rng, scratch: &mut Vec<f64>) -> f64 {
    scratch.clear();
    for _ in 0..data.len() {
        scratch.push(data[rng.index(data.len())]);
    }
    scratch.sort_by(f64::total_cmp);
    median(scratch)
}

/// 95 % interval of `median(after) / median(before) - 1`.
fn relative_change(before: &[f64], after: &[f64], resamples: usize, seed: u64) -> (f64, f64) {
    let mut rng = Rng(seed);
    let mut scratch = Vec::with_capacity(before.len().max(after.len()));
    let mut ratios: Vec<f64> = (0..resamples)
        .map(|_| {
            let b = resampled_median(before, &mut rng, &mut scratch);
            let a = resampled_median(after, &mut rng, &mut scratch);
            a / b - 1.0
        })
        .collect();
    ratios.sort_by(f64::total_cmp);
    // Nearest-rank 2.5th and 97.5th percentiles of the resampled ratios.
    let last = ratios.len() - 1;
    (ratios[last * 25 / 1000], ratios[last * 975 / 1000])
}

#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    Regression,
    Improvement,
    NoConclusion,
}

/// `threshold` is the smallest change worth acting on, as a fraction (0.02 = 2 %).
fn verdict(low: f64, high: f64, threshold: f64) -> Verdict {
    if low > threshold {
        Verdict::Regression
    } else if high < -threshold {
        Verdict::Improvement
    } else {
        Verdict::NoConclusion
    }
}

/// Synthetic timings in microseconds: a base time, noise, and a rare slow run.
fn runs(rng: &mut Rng, count: usize, base: f64) -> Vec<f64> {
    (0..count)
        .map(|_| {
            let noise = (rng.unit() - 0.5) * 0.06 * base;
            let outlier = if rng.unit() < 0.05 { 0.5 * base } else { 0.0 };
            base + noise + outlier
        })
        .collect()
}

fn main() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let before = runs(&mut rng, 40, 100.0);
    let slower = runs(&mut rng, 40, 105.0);
    let same = runs(&mut rng, 40, 100.0);

    let (low, high) = relative_change(&before, &slower, 2_000, 1);
    println!(
        "slower: change in [{:+.1} %, {:+.1} %]",
        low * 100.0,
        high * 100.0
    );
    assert_eq!(verdict(low, high, 0.02), Verdict::Regression);

    let (low, high) = relative_change(&before, &same, 2_000, 2);
    println!(
        "same:   change in [{:+.1} %, {:+.1} %]",
        low * 100.0,
        high * 100.0
    );
    assert_eq!(verdict(low, high, 0.02), Verdict::NoConclusion);
}
```

Output (deterministic: the seeds are fixed):

```text
slower: change in [+3.5 %, +5.9 %]
same:   change in [-1.8 %, +0.6 %]
```

How to use it and where it stops:

- **"No conclusion" is an answer.** It means the data cannot tell a change of the threshold's
  size from noise. More runs narrow the interval; a quieter machine narrows it more. While
  writing this example, a 4 % slowdown measured with 30 runs of this noise gave an interval
  whose lower end was below the 2 % threshold: undetected.
- **Each sample must be independent**: one per process, or one per harness sample after
  warm-up. Iterations of one loop are not independent samples.
- **Medians compare typical runs.** To compare tails, compare the distributions' high
  percentiles from latency histograms with many samples behind them, not medians of runs.
- **Several benchmarks at 95 % each**: among twenty unchanged benchmarks, about one will show
  an interval that excludes zero by chance. Gate on the threshold, not on "any change".

## 5. A CI gate that does not cry wolf

| Check | Where | Fails the build when |
|---|---|---|
| Allocations on the hot path | Every PR: a counting-allocator test (`.claude/skills/rust-memory-allocators/references/hidden-allocations.md`) or `dhat`'s testing mode | Any steady-state allocation |
| Instruction counts | Every PR: `gungraun` with `--callgrind-limits` on the hot-path benchmarks | A limit is exceeded (exit code 3) |
| Wall-clock comparison | A dedicated, quiet machine, nightly or on demand: the bootstrap above over repeated runs of both versions | The interval's lower end is above the threshold |
| Latency at the production rate | Dedicated hardware like production, before release: the open-loop test of `latency-measurement.md` | p99, p99.9, p99.99 or the maximum exceed the budget |

The instruction gate is deterministic and cheap; the latency test is the one that matters.
Neither replaces the other: instruction counts miss cache, contention and system-call
effects, and latency tests are too noisy for every pull request.

## Sources

- docs.rs: criterion 0.8.2 (crate page: `black_box` deprecated, `BatchSize`, `Throughput`),
  divan 0.1.21 (`#[divan::bench]` options, `Bencher`, `AllocProfiler`), gungraun 0.20.1.
- Gungraun guide (gungraun.github.io/gungraun/latest/html/): "Prerequisites",
  "Library Benchmarks: Quickstart", "Detecting Performance Regressions", "Migration from
  iai-callgrind", "Command-line arguments and environment variables".
- Criterion.rs book, FAQ ("How Should I Run Criterion.rs Benchmarks In A CI Pipeline?").
- doc.rust-lang.org: `std::hint::black_box`; Cargo book, "Profiles" (`bench` inherits
  `release`).
- T. Mytkowicz, A. Diwan, M. Hauswirth, P. F. Sweeney, "Producing wrong data without doing
  anything obviously wrong!", ASPLOS 2009.
- crates.io API for versions, dates and minimum Rust versions.
