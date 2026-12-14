# Domain 8 — Performance Tuning, Profiling, Benchmarking

Read this before recommending any optimization. The order of operations here is the
answer to most "how do I make this faster" questions. The short rules (measure in
release mode, report numbers, `black_box`, no profile changes as a side effect) are in
`.claude/rules/rust/performance.md`; this file is the method behind them.

## Order of operations

1. **State the goal in a number.** Throughput target, or a latency percentile and
   budget. Without it, "faster" has no stopping condition.
2. **Measure the current state** with the same metric. If p999 is the goal, a mean is
   not a measurement.
3. **Find where the time goes** — `perf record` + flamegraph for CPU, `dhat` for
   allocations, `perf stat` for the hardware counters, `tokio-console` for async
   stalls, `strace -c` for syscalls.
4. **Form a mechanism hypothesis**: cache miss, branch mispredict, lock contention,
   allocator slow path, syscall, algorithmic complexity, scheduler throttling.
5. **Confirm the mechanism with a counter**, not with intuition.
6. **Change one thing. Re-measure.** Keep the harness identical.
7. **Guard it in CI** so it does not regress silently.

Skipping step 5 is how teams end up with unsafe code that buys nothing.

## Tools by question

| Question | Tool | Reads |
| --- | --- | --- |
| Where is CPU time? | `perf record --call-graph dwarf`, or `cargo flamegraph` (which runs `perf` on Linux) | Stack-attributed samples |
| A first look at one run? | `perf stat -d` | Cycles, instructions, branches and branch misses, plus L1 and last-level data-cache loads and misses (`-d -d` adds the TLB events) |
| Is it memory-bound? | `perf stat -e cycles,instructions,cache-misses,LLC-load-misses` | Instructions per cycle falling while last-level-cache misses rise, compared between two runs of the same code |
| Branch behavior? | `perf stat -e branches,branch-misses` | The miss rate of the hot loop, compared before and after a change |
| False sharing? | `perf c2c record` / `perf c2c report` | The contended cache lines and the accesses that hit them |
| How many allocations? | `dhat` (the crate, or Valgrind's DHAT), `heaptrack`, `valgrind --tool=massif` | Allocation counts, sizes, call sites (Massif: heap size over time). heaptrack and the Valgrind tools see only what goes through the C `malloc`: not a statically linked jemalloc or mimalloc |
| Which microbench is faster? | `criterion`, `divan` | Statistical comparison of repeated timings |
| Instruction-exact comparison? | `gungraun` (the successor of `iai-callgrind`; needs Valgrind) | Instruction counts from Callgrind, which do not depend on machine load |
| Async stalls? | `tokio-console` | Per-task polls, busy time, wakes |
| Syscall load? | `strace -c -f`, `perf trace` | Counts and time per syscall |
| Whole-binary A/B? | `hyperfine` | End-to-end wall time with warmup |

## Benchmarking that does not lie

With lld as the linker (the default on x86-64 Linux since Rust 1.90), the flamegraph
README says to link with `-Clink-arg=-Wl,--no-rosegment`, or `perf` cannot produce
accurate stacks.

```rust
// benches/costs.rs
// Cargo.toml: [dev-dependencies] criterion = "0.8"
//             [[bench]] name = "costs", harness = false
// Not compiled for this page: criterion is not on the Rust Playground. Every criterion
// item was checked against the criterion 0.8.2 documentation on docs.rs, and the file
// compiles against a stand-in module with those signatures.
// `make_representative_input` and `decode` are the code under test.
use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use std::hint::black_box;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

fn primitives(c: &mut Criterion) {
    // `black_box` on the shared value: without it the optimizer may fold the whole
    // loop into one addition, and the benchmark would time nothing.
    let counter = AtomicU64::new(0);
    c.bench_function("atomic/fetch_add_relaxed", |b| {
        b.iter(|| black_box(&counter).fetch_add(1, Ordering::Relaxed))
    });

    let guarded = Mutex::new(0_u64);
    c.bench_function("mutex/lock_unlock_uncontended", |b| {
        b.iter(|| {
            // A poisoned lock still holds the counter, and a benchmark has no invariant to protect.
            let mut value = black_box(&guarded)
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            *value += 1;
        })
    });

    // The returned value is dropped inside the timed loop, so these two time the pair:
    // increment and decrement, allocation and free.
    let shared = Arc::new([0_u8; 64]);
    c.bench_function("arc/clone_and_drop", |b| {
        b.iter(|| Arc::clone(black_box(&shared)))
    });
    c.bench_function("box/alloc_and_free_64_bytes", |b| {
        b.iter(|| Box::new(black_box([0_u8; 64])))
    });
}

fn decode_4kb(c: &mut Criterion) {
    // Production-shaped input: a best-case input measures a path production rarely takes.
    let input = make_representative_input();
    c.bench_function("decode/4kb", |b| {
        b.iter_batched(
            // Setup runs outside the timed section.
            || input.clone(),
            // `black_box` on the input stops constant folding; on the output, dead-code elimination.
            |data| black_box(decode(black_box(&data))),
            BatchSize::SmallInput,
        )
    });
}

criterion_group!(benches, primitives, decode_4kb);
criterion_main!(benches);
```

```bash
cargo bench --bench costs
```

The first four benchmarks are the measuring method for the cost tables in
`concurrency-and-memory-model.md`, `memory-and-allocation.md` and
`low-latency-and-tail.md`: they give the time of each primitive on the machine that
runs them. Run them on the target hardware, pinned to one core (`taskset -c <n>`),
with nothing else on that core; an uncontended figure says nothing about the
contended case, which needs a benchmark with one thread per core. `divan` (0.1) is
the alternative harness: attribute-based, with the same `harness = false` set-up.

The four ways a microbenchmark lies, and the fix for each:

1. **Dead code elimination** — the optimizer deletes work whose result is unused. Fix:
   `black_box` the output. (`std::hint::black_box` is documented as best-effort, so
   check that the numbers are plausible.)
2. **Constant folding** — the input is a literal the optimizer precomputes. Fix:
   `black_box` the input.
3. **Unrepresentative cache state** — the benchmark's working set fits in L1 while
   production's does not. Fix: size the data to production, and interleave other work.
4. **Ignoring the tail** — the mean improves while p999 regresses. Fix: report
   percentiles, and benchmark under the concurrency level you actually run.

`gungraun` (named `iai-callgrind` up to 0.16) complements criterion for CI: it runs each
benchmark once under Valgrind's Callgrind and counts instructions and simulated cache
events, so it does not need a quiet machine. Criterion's own FAQ advises against
trusting its wall-clock results on shared CI runners. Use criterion on a quiet machine,
an instruction-count benchmark for the CI gate.

## Coordinated omission

A load generator that waits for a response before sending the next request stops
sending during a stall — so the stall is measured once instead of on every request that
should have been in flight, and the reported tail is too low. The fix is
an **open-loop** generator: requests are issued on a schedule regardless of completion,
and latency is measured from the *intended* send time. `wrk2` (constant rate with `-R`)
does this; `oha` does it when run with a rate (`-q`) and `--latency-correction`;
a hand-written generator must use a fixed-rate schedule. A loop that sends, waits and
sends again does not.

## Latency measurement in-process

```rust
// A fragment (it runs inside a function; `handle_request` is the code under test).
// Cargo.toml: hdrhistogram = "7"
use hdrhistogram::Histogram;
use std::time::Instant;

// 1 µs to 60 s at 3 significant digits. Fixed bounds mean fixed memory: `record` does
// not allocate, so the measurement does not add allocator noise to what it measures.
let mut hist: Histogram<u64> = Histogram::new_with_bounds(1, 60_000_000, 3)
    .expect("1 to 60_000_000 at 3 significant digits is a valid range");
for _ in 0..1_000_000 {
    let t0 = Instant::now();
    handle_request();
    // `saturating_record` clamps a value above the upper bound instead of returning an
    // error: the slowest request is the one that must not be dropped.
    hist.saturating_record(u64::try_from(t0.elapsed().as_micros()).unwrap_or(u64::MAX));
}
println!(
    "p50={} p99={} p99.9={} p99.99={} max={} (µs, {} samples)",
    hist.value_at_quantile(0.50),
    hist.value_at_quantile(0.99),
    hist.value_at_quantile(0.999),
    hist.value_at_quantile(0.9999),
    hist.max(),
    hist.len(),
);
```

This closed loop times each request from its own start, which is right for a function
called in a loop and wrong for a load test (see "Coordinated omission" above);
`low-latency-and-tail.md`, "Measuring the tail", has the open-loop version as a
complete program.

`Instant::now()` is not free: std documents it as a `clock_gettime` call on Unix.
Measure its cost on the target machine (an empty loop of timestamp pairs), and when it
is a visible share of the budget, sample rather than timing every operation, or use
RDTSC with a calibrated frequency.

## Optimizations that actually pay in Rust, ranked

1. **Algorithmic complexity.** Nothing below matters if the loop is O(n²).
2. **Allocation removal on the hot path.** Usually cheap to do and it removes the
   allocator's slow path from the tail. See `memory-and-allocation.md`.
3. **Data layout.** SoA, hot/cold splitting, shrinking structs so more fit per line.
   Verified with cache-miss counters.
4. **Syscall batching.** io_uring, vectored I/O, buffering.
5. **Avoiding lost inlining.** Replace a `dyn` in an inner loop with a generic; enable
   LTO.
6. **Lock scope reduction / sharding.** Compute outside the guard.
7. **Branch layout.** `#[cold]` on error-path functions, `std::hint::cold_path()` inside
   a cold branch (Rust 1.95 or later; `std::hint::likely` is still nightly-only), PGO.
8. **SIMD.** Only after layout is right — a loop that waits on cache misses is limited
   by memory, not by arithmetic.
9. **`unsafe` micro-optimizations.** Last, and only with a before/after measurement and
   a Miri run.

## Regression gates in CI

```yaml
# on the main branch; keep target/criterion (cache or artifact) for the PR job
- run: cargo bench --bench hot -- --save-baseline main      # stores the measurements under the name "main"
# on the PR, with target/criterion restored
- run: cargo bench --bench hot -- --baseline main           # compares against "main" without overwriting it
- run: cargo test --release --features alloc-count          # a test asserting allocations-per-op stays at 0
```

Criterion prints the comparison ("Performance has regressed") but its documented options
have no switch that makes the process fail on a regression, so the benchmark step alone
gates nothing: a gate needs a step that reads the output, or an instruction-count
benchmark. The names `hot` and `alloc-count` are this example's own.

The allocation-count test deserves emphasis: it is cheap, deterministic, and catches the
regression class that benchmarks miss on a noisy runner. Wrap the global allocator in a
counting shim behind a feature flag and assert the count in a unit test.

## Reporting a performance result

State all five: the workload, the hardware, the metric and percentile, the before and
after with variance, and the mechanism that explains the difference. A result without a
mechanism is a coincidence until proven otherwise — and the mechanism is what
generalizes to the next problem.
