# Domain 10 — HPC and Parallelism

Read this for data-parallel workloads, rayon, SIMD, NUMA partitioning, GPU offload, and
any "adding cores did not help" question.

## Choose the parallelism shape first

| Shape | Mechanism | Fits |
| --- | --- | --- |
| Data parallel | `rayon` par_iter, SIMD | Same operation over many elements |
| Task parallel | `rayon::join`, `scope`, thread pool | Independent heterogeneous units, divide and conquer |
| Pipeline | Bounded channels between stages | Streaming with per-stage state; each stage can be pinned |
| Shard-per-core | Thread-per-core with partitioned state | State that can be partitioned by key |

Shard-per-core deserves the default consideration in latency work: no shared mutable
state means no locks, no false sharing, and no cross-core cache traffic. The
prerequisite is a partition key with even distribution — verify with a histogram before
committing to it.

## rayon

```rust
// A fragment: `prices` is a `&[f64]`. Cargo.toml: rayon = "1"
use rayon::prelude::*;

let total: f64 = prices
    // One task per chunk, not per element: a task has to be worth its scheduling.
    .par_chunks(8192)
    .map(|chunk| chunk.iter().sum::<f64>())
    // rayon chooses the order in which the partial sums are combined.
    .sum();
```

The chunk size is the whole game. Too small and per-task scheduling cost dominates; too
large and load imbalance leaves cores idle at the end. Pick a first value, measure, and
adjust. `par_iter()` without chunking splits the input adaptively; `with_min_len(n)`
stops it from splitting below `n` items, which is the lever for uniform cheap work.
Because the partial sums are combined in a different order than a sequential loop, a
floating-point total can differ in the last digits from the sequential one.

rayon's work-stealing pool is global by default. In a service that also runs tokio,
build a dedicated pool with `ThreadPoolBuilder` and a bounded `num_threads` (pin the
workers in `start_handler` if needed; rayon does not pin them itself), so CPU work
cannot starve the async runtime.

Two rayon hazards worth stating: `par_iter` inside a tokio task blocks the async worker
until the parallel region finishes (hand the work to the pool with `rayon::spawn` and
return the result over a oneshot channel instead), and
accumulating into a shared `Mutex<Vec<_>>` inside a parallel loop reintroduces the
serialization you were escaping — use `map`/`collect` or `fold`/`reduce`.

## SIMD

Three routes, in the order to try them:

1. **Autovectorization.** Write a simple loop over a contiguous slice with iterators
   and no early exits. LLVM may vectorize it; nothing guarantees it. Confirm with
   `cargo asm` (the `cargo-show-asm` tool) — look for `ymm`/`zmm` registers on x86-64.
   It costs nothing in source and stays portable.
2. **`std::simd` (portable SIMD).** Nightly-only (feature `portable_simd`, as of Rust
   1.100). Explicit lanes with a portable API. Use when autovectorization fails and
   portability matters.
3. **`core::arch` intrinsics.** Stable, architecture-specific, gated behind
   `#[target_feature]`. Since Rust 1.86 a `#[target_feature]` function can be a safe
   `fn`: calling it is safe from a function that enables the same features and `unsafe`
   from anywhere else. Since Rust 1.87 the intrinsics that are unsafe only because of
   the feature requirement are safe to call inside such a function; those that take
   raw pointers (loads, stores) still need `unsafe`. Use for shuffles and horizontal
   operations the vectorizer cannot express.

```rust
// Rust 1.88 or later, x86-64 only.
// A safe fn (Rust 1.86 or later): the unsafe step is calling it when AVX2 is not available.
#[target_feature(enable = "avx2")]
fn sum_avx2(v: &[f32]) -> f32 {
    use core::arch::x86_64::*;
    let mut acc = _mm256_setzero_ps();
    let (chunks, rem) = v.as_chunks::<8>();
    for c in chunks {
        // SAFETY: `c` is a `&[f32; 8]`, so 8 `f32` are readable; `loadu` has no
        // alignment requirement.
        let x = unsafe { _mm256_loadu_ps(c.as_ptr()) };
        // No `unsafe`: an intrinsic that takes only values is safe to call inside a
        // function that enables its feature (Rust 1.87 or later).
        acc = _mm256_add_ps(acc, x);
    }
    let mut out = [0f32; 8];
    // SAFETY: `out` has exactly 8 `f32` slots, the width of the register; `storeu` has
    // no alignment requirement.
    unsafe { _mm256_storeu_ps(out.as_mut_ptr(), acc) };
    out.iter().sum::<f32>() + rem.iter().sum::<f32>()
}

pub fn sum(v: &[f32]) -> f32 {
    if is_x86_feature_detected!("avx2") {
        // SAFETY: the CPU was just checked to support AVX2.
        unsafe { sum_avx2(v) }
    } else {
        // A different order of additions than the AVX2 path: the result can differ in
        // the last bits.
        v.iter().sum()
    }
}
```

Two facts to state whenever recommending SIMD: floating-point reduction order changes
results, which is why the compiler does not reorder an `f32` sum into vector lanes on
its own. Rust has no global fast-math flag; since Rust 1.98 the per-operation opt-in is
`f32::algebraic_add` and its siblings, whose results are documented as having
unspecified precision. And SIMD on a memory-bound loop buys little, because the
bottleneck is memory bandwidth, not arithmetic. Check the cache-miss rate first.

## NUMA

```
socket 0                           socket 1
+-------------------+  inter-   +-------------------+
| cores 0-15        |<-socket-->| cores 16-31       |
| local DRAM        |   link    | local DRAM        |
+-------------------+ (slower)  +-------------------+
```

With Linux's default policy (local allocation), a page is placed on the node of the CPU
whose thread **first touches** it, not the one that called the allocator. So the
pattern that works is: pin the worker, then have that worker initialize its own
partition. A single-threaded initialization loop followed by parallel processing puts
all memory on one node, and every worker on the other socket then reads across the
link. How much that costs depends on the machine: measure it.

Verify with `numastat -p <pid>` and with `perf stat -e node-loads,node-load-misses`.
perf builds these names from its generic cache-event table (`node` with `load` and
`misses`; the kernel constant is `PERF_COUNT_HW_CACHE_NODE`, Linux 3.1 or later), but
the CPU's PMU driver has to provide the event: `perf list cache` shows whether the
machine has it. `numactl
--cpunodebind=0 --membind=0` pins a whole process when sharding at the process level is
acceptable.

## Scaling diagnosis

When throughput does not scale with cores, measure in this order:

1. **Serial fraction (Amdahl).** If 10% is serial, the ceiling is 10× regardless of core
   count. Measure the serial fraction by timing the parallel region against the total.
2. **Memory bandwidth.** `perf stat -e LLC-load-misses` — a saturated memory system does
   not care how many cores ask.
3. **False sharing.** `perf c2c` — see `concurrency-and-memory-model.md`.
4. **Lock or allocator contention.** Contention counters, or swap the allocator and
   re-measure.
5. **Load imbalance.** Instrument per-worker item counts; the busiest worker sets the
   finish time, so skew leaves the other cores idle.
6. **NUMA placement.** As above.

Gustafson's counterpoint is worth stating when the conclusion is discouraging: Amdahl
holds the problem size fixed. If the problem grows with the machine (more instruments,
more shards, larger batches), the serial fraction shrinks relatively and scaling
continues. Which law applies depends on whether the workload is fixed-size or
fixed-time.

## GPU offload

| Crate | Model | Fits |
| --- | --- | --- |
| `cudarc` / `cust` | CUDA kernels, explicit memory transfer | Existing CUDA kernels, NVIDIA-only |
| `wgpu` | Portable compute shaders | Cross-vendor, portable pipelines |
| `candle` (crate `candle-core`) / `burn` | Tensor frameworks | ML inference and training |

Check maintenance before choosing: on 2026-12-07 `cudarc`, `wgpu`, `candle-core` and
`burn` all had releases in the last three months (crates.io), while the newest `cust` on
crates.io is 0.3.2 from 2022 and its project (Rust-CUDA) describes itself as rebooted
and in early development.

The decision rule is arithmetic intensity: FLOPs per byte transferred. Host-to-device
transfer is bounded by the bus, so a kernel doing a few operations per byte spends its
life on the bus. Batch enough work per transfer, keep data resident on the device across
kernels, and measure end-to-end including transfer — a kernel benchmark that excludes
transfer is not a result.

## Distributed compute

For multi-node HPC, the shapes are MPI-style collectives (the `mpi` crate, from the
rsmpi project, binding to an installed MPI implementation), or a Rust-native
scatter/gather over gRPC or a custom protocol. The constraint that dominates design is
that a network round trip is orders of magnitude slower than a memory access; measure
both on the target fabric. So the partitioning must minimize
communication volume and frequency, not just balance compute. Overlap communication with
computation (issue the next transfer before processing the current block) or the network
latency serializes into the critical path.
