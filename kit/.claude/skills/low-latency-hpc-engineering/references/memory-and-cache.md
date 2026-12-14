# Memory and Cache Mechanics

Data layout is the highest-leverage performance decision in both C++ and Rust, and the hardest to
retrofit. This file covers how to choose it, how to allocate for it, and how to verify it.

Commands in this file that write under `/proc` or `/sys`, mount a filesystem or reserve huge pages
change the whole machine and need root. They are shown so they can be explained; the user decides
and runs them. Tool options, kernel interfaces and library names were checked against their own
documentation on 2026-11-26. Allocators are covered at overview level;
`.claude/skills/cpp-memory-allocators/SKILL.md` owns the depth.

## Contents

1. The layout decision tree
2. Struct layout, padding, and field ordering
3. AoS, SoA, and AoSoA
4. Alignment, false sharing, and the interference sizes
5. Blocking and tiling for cache reuse
6. Allocators: what to use and when
7. Arenas, pools, and lifetime-bounded allocation
8. Huge pages in practice
9. NUMA placement and first touch
10. Bandwidth-bound kernels: recognizing and fixing
11. Verification: how to prove the layout works

---

## 1. The layout decision tree

```
Is the hot loop touching every field of each record?
├─ YES → Array of Structs (AoS) is fine. Optimize the record size to a cache-line multiple.
└─ NO  → What fraction of each line is used?
         ├─ < 50%  → Split. SoA, or hot/cold field splitting.
         └─ ≥ 50%  → Keep AoS; reorder fields so the hot ones are contiguous and co-resident.

Is the access pattern sequential?
├─ YES → prefetchers work. Focus on bytes/element and vectorization.
└─ NO  → Are addresses data-dependent (pointer chase) or computed (gather)?
         ├─ computed → software prefetch, batch multiple probes for MLP
         └─ chased   → restructure: flatten, open-address, cache-line-sized nodes,
                       or batch traversals so misses overlap

Is any line written by more than one thread?
├─ YES → pad to interference size, or shard per-thread and merge
└─ NO  → fine
```

## 2. Struct layout, padding, and field ordering

Both languages align each field to its natural alignment and pad accordingly. C++ keeps the
declaration order of the members (so bad ordering wastes space); Rust's default representation
leaves the order to the compiler unless `#[repr(C)]` is given.

```cpp
#include <cstdint>
struct Bad {                  // 24 bytes: 1 + 7 pad + 8 + 4 + 4 pad
    bool active{false};
    double price{0.0};
    std::uint32_t id{0};
};
struct Good {                 // 16 bytes: 8 + 4 + 1 + 3 pad
    double price{0.0};
    std::uint32_t id{0};
    bool active{false};
};
static_assert(sizeof(Bad) == 24 && sizeof(Good) == 16);   // x86-64 and AArch64 ABIs
```

```rust
#[repr(C)]                    // declaration order kept: same 24-byte layout as C++
pub struct Bad { pub active: bool, pub price: f64, pub id: u32 }

// default repr: field order is unspecified; rustc 1.100 lays this out in 16 bytes
pub struct Good { pub active: bool, pub price: f64, pub id: u32 }
```

Inspect rather than guess:

- C++: `pahole -C Bad ./binary` (from `dwarves`; needs debug information) prints offsets, holes,
  and cache-line boundaries. `clang++ -Xclang -fdump-record-layouts` prints the layout at compile
  time. `static_assert(sizeof(T) == N)` locks it in.
- Rust: `cargo +nightly rustc -- -Zprint-type-sizes` (an unstable compiler option), or
  `size_of`/`align_of` in a test (the only way to pin a default-repr layout, since the language
  does not specify it).
- Both: `scripts/struct_layout.py` models the layout before the code exists.

Smaller is not automatically better: shrinking a field to `uint16_t` that then needs conversion in
the hot loop can cost more than the bytes saved. The metric is **bytes moved per useful operation**,
not `sizeof`.

## 3. AoS, SoA, AoSoA

```
AoS   [x0 y0 z0 w0][x1 y1 z1 w1][x2 y2 z2 w2] ...
      good when all fields used together; bad for vectorizing one field

SoA   [x0 x1 x2 x3 ...][y0 y1 y2 y3 ...][z0 z1 ...]
      each field contiguous → perfect for SIMD and for touching one field only
      cost: more streams (watch prefetcher and TLB pressure), awkward for random single-record access

AoSoA [x0..x7 y0..y7 z0..z7][x8..x15 ...]     (block = SIMD width)
      the HPC compromise: vector-friendly and locality-friendly per block
```

Rule of thumb: kernels that stream over one or two fields of many records want SoA; code that
touches an entire record at random wants AoS; simulation and physics kernels usually end at AoSoA
with the block width equal to the widest vector the target supports.

The **hot/cold split** is the cheap 80% version: keep the fields touched in the hot loop in one
array, move rarely used fields (names, debug info, timestamps) into a parallel array indexed the
same way.

## 4. Alignment, false sharing, and the interference sizes

Two different constants matter and are frequently confused:

- **Destructive interference size**: the minimum offset between two objects to *avoid* false
  sharing. Pad concurrently-written data to this. The cache line is 64 B on x86-64 and on most
  AArch64 server cores; some cores use larger lines, and some libraries pad to 128 B to also keep
  apart lines that an adjacent-line prefetcher fetches together.
- **Constructive interference size**: the maximum size of contiguous memory that still shares a
  line. Pack fields that are used together within this.

C++17 names them `std::hardware_destructive_interference_size` and
`std::hardware_constructive_interference_size` (`<new>`, feature-test macro
`__cpp_lib_hardware_interference_size`). The values are implementation-defined and are compile-time
guesses, not a query of the machine the program runs on: GCC 16.2 gives 64 and 64 on x86-64, and
256 and 64 on AArch64. A type whose layout depends on them changes ABI when the value changes, so
many code bases write the number.

```cpp
#include <atomic>
#include <cstdint>
struct alignas(64) Counter {             // alignas also pads the size to 64 (MSVC /W4 reports
                                         // that padding as C4324; it is the intent)
    std::atomic<std::uint64_t> value{0};
};
static_assert(sizeof(Counter) == 64 && alignof(Counter) == 64);
// or: alignas(std::hardware_destructive_interference_size), with the caveats above
```

```rust
#[repr(align(64))]
pub struct Counter(pub core::sync::atomic::AtomicU64);
// crossbeam_utils::CachePadded<T> does this with a per-architecture alignment: its documentation
// gives 128 bytes on x86-64, aarch64 and powerpc64, and calls the value "a reasonable guess"
```

Diagnose false sharing rather than assuming it:

- `perf c2c record -a -- sleep 5 && perf c2c report` names the cache lines and the two offsets
  fighting over them. It is the tool built for this problem on Linux.
- Symptom pattern: throughput *decreases* as threads are added, `HITM` events are high, and the
  code contains no visible contention.

Alignment for SIMD and DMA: an access that crosses a cache-line boundary carries a penalty, and
one that crosses a page boundary a larger one (Intel's optimization manual; the size depends on
the core: it reports the page-split load penalty falling from 100 cycles to 5 with Skylake).
Align large buffers to 64 B (`alignas`; `std::aligned_alloc`, C++17, whose size argument must be a
multiple of the alignment and which the Microsoft C runtime does not provide: it has
`_aligned_malloc` / `_aligned_free`; `posix_memalign`; Rust
`std::alloc::Layout::from_size_align`), and to 2 MiB for huge-page-backed regions.

## 5. Blocking and tiling for cache reuse

The canonical example is matrix multiply, but the principle applies to any kernel that reuses data:
**restructure the loop nest so the working set of the inner loops fits in a cache level.**

```
naive:      for i, for j, for k:  C[i][j] += A[i][k] * B[k][j]
            B (row-major) is traversed column-wise → one cache line per element; once a
            column's lines no longer fit in the cache, every access to B misses

blocked:    for ii, for jj, for kk (steps of Bs):
              for i in ii..ii+Bs, j in jj..jj+Bs, k in kk..kk+Bs:
                C[i][j] += A[i][k] * B[k][j]
            choose Bs so 3*Bs^2*sizeof(T) fits in L2
```

Sizing: block for **L2 first** (private to the core, low latency), then a second level for L3 if
the problem justifies it. Blocking for a shared LLC across many cores usually fails because the
effective per-core share is small and variable.

Companion techniques: loop interchange (make the innermost loop stride-1), loop fusion (merge two
passes over the same array to halve traffic), loop fission (split a loop whose body has too many
live streams for the prefetcher or registers), and padding leading dimensions to avoid the
power-of-two set-conflict pathology.

Before hand-rolling: for dense linear algebra, use a tuned BLAS (OpenBLAS, BLIS, MKL, AOCL) or a
GPU library; they already block, vectorize and thread. Hand-blocking is for kernels no library
covers.

## 6. Allocators

The default system allocator is a reasonable general choice. On a hot path any general-purpose
allocator is a risk: beyond its per-thread cache it takes locks, it has slow paths (refilling a
cache, asking the kernel for memory, returning memory), and those show up in the latency tail. The
table is a list of starting points, not a ranking: measure with your allocation pattern.

| Allocator | Use when |
|---|---|
| glibc malloc (ptmalloc) | default; fine for cold paths |
| **tcmalloc** | high thread counts, many small allocations (per-thread or per-CPU caches) |
| **jemalloc** | long-running services; purging controls, built-in statistics, heap profiling when built with it |
| **mimalloc** | a general-purpose allocator from Microsoft that is easy to drop in and try |
| **arena/pool** (below) | hot paths, request-scoped lifetimes, bounded latency |
| **no allocation** | the actual answer for latency-critical inner loops |

```cpp
// C++: link-time replacement, no code change. The link line is the repository's decision:
// g++ ... -ltcmalloc     (the gperftools build of tcmalloc)
// or link jemalloc or mimalloc the same way
```

```rust
// Rust: a global allocator is one item (not compiled here: the crate is not on the Playground;
// the form is the one in the mimalloc crate's documentation)
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;
// or tikv_jemallocator::Jemalloc
```

Measure allocation, do not assume: `heaptrack` and `massif` (C++), `dhat` and `dhat-rs` (Rust),
`jemalloc`'s `prof`, or a `LD_PRELOAD` counting shim. The metric that matters on a hot path is
**allocations per operation** - target zero - and the p999 of allocation latency, not the mean.

## 7. Arenas, pools, and lifetime-bounded allocation

When every allocation in a phase dies at the end of that phase, an arena replaces N frees with one
pointer reset:

```cpp
// C++17
#include <array>
#include <cstddef>
#include <memory_resource>
#include <vector>

struct Order {
    long id{0};
    double price{0.0};
};

[[nodiscard]] double total_price(std::size_t count) {
    std::array<std::byte, 4096> buffer{};          // the arena's storage: no heap involved
    // The third argument is the upstream resource used when the buffer is full. The default
    // upstream is the heap; null_memory_resource() makes exhaustion throw std::bad_alloc
    // instead of allocating behind your back.
    std::pmr::monotonic_buffer_resource arena{buffer.data(), buffer.size(),
                                              std::pmr::null_memory_resource()};
    std::pmr::vector<Order> orders{&arena};        // allocation bumps a pointer; deallocation is a no-op
    orders.reserve(count);
    for (std::size_t i = 0; i < count; ++i) {
        orders.push_back(Order{static_cast<long>(i), 1.5});
    }
    double total = 0.0;
    for (const Order& order : orders) {
        total += order.price;
    }
    return total;
}                                                  // the whole arena is released here, at once
```

```rust
// Rust: bumpalo (fragment; `bumpalo::collections` needs the crate's `collections` feature)
let arena = bumpalo::Bump::new();
let orders: bumpalo::collections::Vec<Order> = bumpalo::collections::Vec::new_in(&arena);
```

C++17 also has pool resources: `std::pmr::unsynchronized_pool_resource` (single thread) and
`std::pmr::synchronized_pool_resource` keep a set of pools, one per block size, and free
everything on destruction.

Object pools serve the other pattern: fixed-size objects recycled at high rate (connections,
messages, nodes). Preallocate at startup, hand out indices rather than pointers where possible
(smaller, relocatable, and cache-friendlier), and keep the free list as a stack so the most
recently freed - and therefore hottest - object is reused first.

For latency-critical systems the discipline is stronger: **allocate everything at startup**, touch
it (to pre-fault), `mlock` it, and let the steady-state path perform zero allocations, zero frees,
and zero syscalls. Then a `perf stat` showing zero page-faults during the measurement window is
part of the acceptance criteria.

## 8. Huge pages in practice

```bash
# Read-only: what the system currently offers
cat /sys/kernel/mm/transparent_hugepage/enabled     # e.g. always [madvise] never
grep -i huge /proc/meminfo

# Machine-wide, root only, run by the user: explicit reservation
echo 2048 > /proc/sys/vm/nr_hugepages              # 2048 * 2 MiB = 4 GiB
mount -t hugetlbfs none /mnt/huge                  # needed for mmap of files on hugetlbfs
```

Per-allocation opt-in, from the program (the shape of the C calls; check each result: `madvise`
returns -1, and `mmap` returns `MAP_FAILED` when the reserved pool has no free huge page):

```
madvise(ptr, len, MADV_HUGEPAGE);                  /* transparent huge pages for this range */
mmap(NULL, len, PROT_READ | PROT_WRITE,
     MAP_PRIVATE | MAP_ANONYMOUS | MAP_HUGETLB | MAP_HUGE_2MB, -1, 0);   /* from the reserved pool */
```

Trade-offs to state whenever recommending them: THP gives most of the TLB benefit with no code
change, but `khugepaged` and allocation-time compaction are **jitter sources**; services
with hard tail requirements typically set THP to `madvise` or `never` and use explicit hugetlbfs
reservations made at boot (before fragmentation makes 2 MiB contiguous allocation hard). In
Kubernetes, hugepages are a first-class resource (`hugepages-2Mi` requests) and must be pre-allocated
on the node.

## 9. NUMA placement and first touch

```c
/* C17 with OpenMP (-fopenmp) */
#include <stddef.h>
#include <stdlib.h>

double f(double x);

/* The single most common NUMA bug */
double* numa_bug(size_t N) {
    double* a = malloc(N * sizeof(double));
    if (!a) return NULL;
    for (size_t i = 0; i < N; i++) a[i] = 0.0;        /* one thread touches everything:    */
                                                      /* every page lands on its NUMA node */
    #pragma omp parallel for
    for (size_t i = 0; i < N; i++) a[i] = f(a[i]);    /* all threads then pull from that node */
    return a;
}

/* The fix: initialize with the same parallel loop and the same (static) schedule */
double* numa_first_touch(size_t N) {
    double* a = malloc(N * sizeof(double));
    if (!a) return NULL;
    #pragma omp parallel for schedule(static)
    for (size_t i = 0; i < N; i++) a[i] = 0.0;
    #pragma omp parallel for schedule(static)
    for (size_t i = 0; i < N; i++) a[i] = f(a[i]);
    return a;
}
```

The fix is to perform the initialization with the same parallel decomposition as the computation, so
first touch places each page on the node that will use it. This needs pinned threads
(`OMP_PROC_BIND`, `OMP_PLACES`), otherwise the thread that touched a page may not be the one that
uses it later. Verify with `numastat -p <pid>` (per-node memory of the process) and, where the PMU
offers them, perf's `node-loads` / `node-load-misses` cache events or the vendor's remote-access
counters.

From code, libnuma gives the same control (numa(3)): `numa_alloc_onnode()` allocates on a given
node and `numa_alloc_local()` on the caller's node (both are documented as slow compared with
`malloc`, so use them for large buffers allocated once, and release with `numa_free()`), and
`numa_run_on_node()` keeps the current task on one node's CPUs.

Explicit control from the command line:

```bash
numactl --cpunodebind=0 --membind=0 ./app          # bind both
numactl --interleave=all ./app                     # bandwidth-oriented: spread pages round-robin
lstopo --of console                                # hwloc: cores, caches and I/O devices per node
```

Interleaving is right for bandwidth-bound workloads with no locality (large streaming reductions);
binding is right for latency-sensitive or locality-rich workloads. Say which case you are in.

## 10. Bandwidth-bound kernels

Recognize with: low IPC, high L3 miss rate, achieved GB/s near the STREAM ceiling, and - the
decisive test - **adding threads stops improving throughput**.

```
Measure the ceiling first:
  likwid-bench -t stream -w S0:2GB:8         # STREAM triad, socket domain 0, 2 GB, 8 threads
                                             # (or the classic STREAM benchmark)
  likwid-perfctr -C 0-7 -g MEM_DP ./app      # achieved bandwidth and FLOP rate in one run
  (workgroup syntax <domain>:<size>:<threads> and options as in the LIKWID wiki. Group names
   depend on the processor: MEM_DP exists for Skylake-X, for example; `likwid-perfctr -a`
   lists the groups of the machine)
```

Once bandwidth-bound, only these help:

1. **Move fewer bytes.** Smaller types (fp32 vs fp64, bf16/fp16 where accuracy allows, integer
   quantization), compression, better layout, removing redundant passes.
2. **Move each byte fewer times.** Fusion, blocking, in-place transforms, streaming stores
   (`_mm512_stream_ps` needs AVX-512F, a 64-byte-aligned address and an `_mm_sfence` afterwards)
   for write-only data that would otherwise trigger read-for-ownership: a fill then moves one
   line per line written instead of two, a copy two instead of three.
3. **Increase arithmetic intensity.** Restructure the algorithm to do more math per byte (this is
   what blocking accomplishes for matmul: intensity grows with block size).
4. **Use more memory controllers.** Interleave, spread across NUMA nodes, or move to a
   higher-bandwidth tier (HBM device memory).

Adding cores is not on the list. Quantify with `scripts/roofline.py` before deciding.

## 11. Verification

A layout change is unproven until these move in the expected direction:

| Claim | Counter / tool |
|---|---|
| Fewer bytes moved | `perf stat -e cache-misses,LLC-load-misses`, achieved GB/s vs STREAM |
| Better locality | L1/L2 hit rate (`perf stat -d`), `perf c2c` for sharing, a LIKWID cache group (`likwid-perfctr -a` lists them) |
| Fewer TLB walks | `perf stat -e dTLB-load-misses`; on Intel also `dtlb_load_misses.walk_active` |
| No false sharing | `perf c2c report` shows no HITM on the padded lines |
| NUMA-local | `numastat -p`, remote-access counters, `perf mem` |
| No hidden allocation | `perf stat -e page-faults`, `heaptrack`/`dhat` allocation counts |

Report the counter delta alongside the wall-clock delta. A speedup with no corresponding counter
movement usually means the benchmark changed, not the program.
