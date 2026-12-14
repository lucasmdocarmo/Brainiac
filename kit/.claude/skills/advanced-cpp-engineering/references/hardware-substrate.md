# Domain 1 — Hardware Substrate

The mandatory starting point for any latency or correctness question. Name the
hardware mechanism before proposing software changes.

Every size, cycle count and latency in this file names its source and the core it holds for; the
full table, with the commands that measure the same things on the target, is in
`cpp-hot-path-semantics.md`. "Fog" is Agner Fog, "The microarchitecture of Intel, AMD and VIA
CPUs", edition of 2026-05-23; "Intel-ORM" is the Intel 64 and IA-32 Architectures Optimization
Reference Manual, volume 1, document 248966-051US, October 2026. Read the target's own geometry
with `lscpu` and `getconf -a | grep CACHE`. Kernel tuning, NUMA and SIMD in depth:
`.claude/skills/low-latency-hpc-engineering/SKILL.md`.
Commands that change system settings (THP, huge pages, affinity of other processes) need root and
are for the user or an administrator to run.

## Cache hierarchy

- Published load-to-use latencies (Fog, tables 11.2, 24.1 and 25.1):

  | Core | L1 data | L2 | L3 (shared) |
  |---|---|---|---|
  | Intel Skylake family | 32 KB, 4 cycles | 256 KB to 1 MB, 14 cycles | 3-24 MB, 34-85 cycles |
  | AMD Zen 4 | 32 KB, 4 cycles | 1 MB, 14 cycles | 32-64 MB per 8 cores, 47 cycles |
  | AMD Zen 5 | 48 KB, 4 cycles | 1 MB, 14 cycles | 96 MB per 8 cores, about 55 cycles |

  The L3 sizes are Fog's and depend on the part: AMD's product pages list 32 MB for the 8-core
  Ryzen 7 9700X (Zen 5) and 96 MB for the 8-core Ryzen 7 9800X3D, which adds stacked 3D V-Cache.
  Intel-ORM gives 4, 12 and 44 cycles as the fastest latencies for Skylake client (table 2-16) and
  5 and 13 cycles for the 48 KB L1 and 512 KB L2 of Ice Lake client (table 2-9). A load that misses
  every level costs a memory access: 100 ns in J. Dean's 2009 "Numbers Everyone Should Know" (LADIS
  keynote, machine not named). Measure the target with lmbench's `lat_mem_rd` and count misses
  with `perf stat -d`.
- Cache line: 64 bytes on x86-64; other targets differ, so read it from the
  machine (`getconf LEVEL1_DCACHE_LINESIZE` on Linux, `sysctl hw.cachelinesize`
  on macOS). Lay out structs so hot fields fit in one line.
- Cache pollution: separate hot-path data from cold metadata; use
  `__attribute__((cold))` / `[[unlikely]]`; isolate error-handling paths.
- Prefetcher behavior: sequential and strided access patterns are prefetched;
  pointer-chasing (linked lists, trees) mostly is not, because the next address
  is known only when the load completes — restructure data to arrays.
- Software prefetch: `__builtin_prefetch(addr, rw, locality)` / `_mm_prefetch`;
  validate with a before/after measurement, for example Intel's
  `l1d_pend_miss.pending` event (`perf list` shows the events the CPU has).
- False sharing: two threads writing different variables on the same cache line
  causes coherence traffic — diagnose with `perf c2c` or VTune Memory Access
  analysis; fix with `alignas(64)` padding (or
  `std::hardware_destructive_interference_size`, C++17) or per-thread data.

## NUMA topology

- Socket-local vs remote memory access: a remote access is slower, by an amount
  that depends on the machine and hop count — list the nodes with
  `numactl --hardware` and measure: Intel Memory Latency Checker prints a matrix
  of local and cross-socket latencies (`mlc --latency_matrix`), and STREAM bound
  to each node with `numactl` gives the bandwidth.
- NUMA-aware allocation: `numa_alloc_onnode()`, `mbind()`, `set_mempolicy()`;
  `std::pmr` with a NUMA-pinned upstream resource.
- Thread-to-core binding: `pthread_setaffinity_np`, `sched_setaffinity`,
  `SetThreadAffinityMask` on Windows — pin to the local node.
- NUMA-aware data structures: per-node partitions, thread-local freelists,
  distributed work queues with local steal preference.

## TLB and huge pages

- TLB miss cost: variable. A miss in the first-level TLB that hits the second-level TLB
  is "a very small penalty that can usually be hidden" by out-of-order execution; a
  miss in the second-level TLB starts a page walk whose length depends on where the
  page-table entries are cached, "hundreds of cycles" once they have left the
  last-level cache (Intel-ORM). Average cost on the target: the walk-duration event
  divided by the completed-walks event of the `dtlb_load_misses` group (`perf list`
  shows the names for the CPU); `perf stat -d -d` counts the misses.
- Huge pages (2 MB, 1 GB): `mmap(MAP_HUGETLB)`, `madvise(MADV_HUGEPAGE)`,
  transparent huge pages (THP). For latency-sensitive processes set THP to
  `madvise` or `never` (`/sys/kernel/mm/transparent_hugepage/enabled`, written
  as root) because compaction and collapse can stall a thread.
- `mlockall(MCL_CURRENT | MCL_FUTURE)` plus prefault to eliminate page-fault
  jitter on the critical path.

## CPU pipeline

- Out-of-order execution depth: the reorder buffer has 224 entries on Skylake,
  256 µops on Zen 3 and 320 µops on Zen 4 (Fog, sections 11.1, 23.8 and 24.8).
- Store-to-load forwarding: on Skylake a load after a store to the same address
  takes 4 cycles for a 32- or 64-bit operand; a read that is larger than the
  write, or that covers written and unwritten bytes, costs about 11 cycles more
  (Fog, section 11.13) — avoid.
- Branch misprediction: 15-20 cycles on Haswell to Skylake-family cores, 15-18
  on Zen 4, 15-25 on Zen 5 (Fog, sections 3.8 and 3.13). Count with
  `perf stat -e branches,branch-misses`.
- Branch predictor: BTB, BHB, indirect branch predictor; branchless alternatives
  using `cmov`, bitwise select `(mask & a) | (~mask & b)`.
- Instruction throughput vs latency: latency = cycles before the result is
  ready; throughput = how many can start per cycle (tables usually give its
  reciprocal) — a dependency chain is bound by latency, independent work by
  throughput.
- IPC measurement: `perf stat -e instructions,cycles` → `instructions / cycles`.

## SIMD and vectorization

- SSE2 is the x86-64 baseline (128-bit); SSE4.2 arrives with the `x86-64-v2`
  level, AVX2 (256-bit) with `x86-64-v3`, AVX-512 (512-bit) with `x86-64-v4`
  (`-march=x86-64-v2` and so on in GCC and Clang).
- Intrinsic families: `_mm256_*`, `_mm512_*`; type tags `__m256i` / `__m256` /
  `__m256d`.
- Alignment: `_mm_malloc` / `std::aligned_alloc(64, n)` (C++17; `n` must be a
  multiple of the alignment; not available on MSVC, which has `_aligned_malloc`)
  for AVX-512. The aligned-load forms (`_mm256_load_ps`, `vmovaps`) raise a
  general-protection fault on a misaligned address; the unaligned forms
  (`_mm256_loadu_ps`) accept any address; an access that straddles a cache
  line or a page is the case to measure.
- Auto-vectorization reports: `-O2 -march=native -fopt-info-vec` (GCC; add
  `-fopt-info-vec-missed` for the loops it gave up on), `-Rpass=loop-vectorize`
  and `-Rpass-missed=loop-vectorize` (Clang).
- Horizontal reductions, gather/scatter, masking with `__mmask16`.
- AoS vs SoA: array-of-structures forces gathers or shuffles to vectorize one
  field; structure-of-arrays gives the vectorizer contiguous lanes.
