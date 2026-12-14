# Computer Architecture for Performance Engineers

What a modern server core actually does with your instructions, and which structure you exhausted
when it stops going fast.

Every number in this file names its source and the core it holds for. The sources, fetched on
2026-11-26, are: Intel's *Optimization Reference Manual*, volume 1 (document 248966-051US,
October 2026; "Intel ORM" below); Agner Fog, *The microarchitecture of Intel, AMD, and VIA CPUs*
(updated 2026-05-23; "Fog"); uops.info instruction measurements; AMD's Hot Chips 2024 presentation
"Next Generation Zen 5 Core" (Cohen, Subramony; "AMD HC2024"); and vendor product pages. A number
for one core says little about another: §11 collects the figures and the commands that measure
the same things on the target machine.

## Contents

1. The core as a pipeline of finite resources
2. Front end: fetch, decode, µop cache, branch prediction
3. Back end: rename, scheduler, ports, retirement
4. The memory hierarchy and its latency ladder
5. Virtual memory, TLB, and huge pages
6. Prefetchers: what they catch and what they miss
7. Coherence, the store buffer, and what an atomic costs
8. NUMA and chiplet topology
9. Current server microarchitectures (2026)
10. Deriving a cycle budget from first principles

---

## 1. The core as a pipeline of finite resources

A core issues a fixed number of **pipeline slots** per cycle. Its width differs by core: 5-wide
allocation on Intel Ice Lake and 6-wide on Golden Cove (Intel ORM), 8-wide dispatch on AMD Zen 5
(AMD HC2024). Every
slot in every cycle is either retiring a µop or being wasted. Performance work is the accounting of
wasted slots.

```
        FRONT END                          BACK END
  ┌──────────────────────┐        ┌──────────────────────────────┐
  │ L1i → decode → µop$  │  µops  │ rename → scheduler → ports   │ → retire (in order)
  │ branch prediction    │ ─────► │ ROB, RS, load/store buffers  │
  └──────────────────────┘        └──────────────────────────────┘
        starves if:                      stalls if:
  i-cache/ITLB miss,               dependency chain, port conflict,
  mispredict, decode limit         cache miss, full buffer, divider
```

Two failure shapes, and they need opposite fixes:

- **Front-end bound**: the back end is idle because instructions did not arrive. Causes: huge code
  footprint, cold i-cache, indirect-call-heavy code (virtual dispatch, interpreters), branch
  mispredicts. Fixes: reduce code size on the hot path, PGO/BOLT for layout, devirtualize, replace
  branches with data.
- **Back-end bound**: instructions arrived but cannot execute. Split further into **core bound**
  (ports, dependency chains, long-latency ALU ops) and **memory bound** (waiting on a cache level).
  Fixes differ completely: ILP restructuring vs data layout.

IPC (instructions per cycle) is the crude summary: it cannot exceed the width, and a value far
below the width means slots are being wasted on stalls or mispredicts. Compare it with the same
code on a small input that fits in cache. IPC is not a goal in itself - a
vectorized loop can have *lower* IPC and 8x the throughput, because each instruction did more.
Always pair IPC with a work-per-instruction metric (elements/cycle, bytes/cycle, FLOP/cycle).

## 2. Front end

**Fetch** pulls from L1i (32 KB on Intel Skylake and on AMD Zen 5). Miss cost is the same ladder as data, but i-cache
misses are less visible in profiles because they inflate every function equally.

**Decode** turns x86 instructions into µops (Arm decodes fixed-width, so this stage is cheaper and
wider). x86 cores cache decoded µops in a **µop cache / DSB**; loops that fit stream from it and
skip decode entirely. Loop bodies that spill out of the µop cache lose throughput abruptly - a
classic cause of "I added one line and it got slower".

**Branch prediction** is what makes speculative execution profitable. Modern predictors (TAGE-like,
plus indirect-branch predictors and a return-stack buffer) handle regular patterns nearly perfectly.
They fail on:

- Data-dependent unpredictable branches (a random 50/50 test) - each mispredict costs roughly the
  pipeline depth. Measured penalties (Fog): 15 to 20 cycles on Intel Haswell, Broadwell and
  Skylake-family cores, about 18 on AMD Zen 1 to 3, 15 to 18 on Zen 4, 15 to 25 on Zen 5.
- Indirect calls with many targets: virtual dispatch over a heterogeneous container, interpreter
  dispatch loops, function-pointer tables.
- Deep or mismatched call/return patterns that overflow the return-stack buffer (setjmp, coroutine
  switching, some unwinding).

Fixes, in order of preference: sort or partition the data so the branch becomes predictable; make
the branch *branchless* (`cmov`, arithmetic masking, `select`, blend/mask in SIMD); hoist the branch
out of the loop; specialize the hot type to devirtualize. Branchless is not automatically faster -
it converts a mispredict penalty into a dependency chain, which loses when the branch was
predictable. Measure both.

```
    predictable branch      unpredictable branch
    ┌──────────────┐        ┌──────────────┐
    │ ~0 cycles    │        │ 15-25 cycles │  ← per mispredict (Fog, cores above); at a 50%
    │ (predicted)  │        │  flush+refill│    mispredict rate this dominates a short loop body
    └──────────────┘        └──────────────┘
```

## 3. Back end

**Rename** removes false dependencies (WAR, WAW) by mapping architectural registers onto a large
physical file. What it cannot remove is a **true dependency chain**: `x = f(x)` in a loop serializes
at the latency of `f`, no matter how wide the machine.

The single most useful back-end concept: **latency vs throughput of an instruction**. A 256-bit
FMA (`vfmadd231pd ymm`) has 4-cycle latency and 0.5-cycle reciprocal throughput on Intel
Skylake-X, Ice Lake and Golden Cove cores and on AMD Zen 4 and Zen 5 (uops.info). A dependent chain of FMAs runs
at 4 cycles/FMA; eight independent chains run at 0.5 cycles/FMA - **8x from accumulator unrolling
alone**, with no change to the math:

```
  serial:      acc = fma(a[i], b[i], acc)              → 4 cycles/element
  unrolled:    acc0..acc7 interleaved, summed at end   → ~0.5 cycles/element
```

This is why a naive reduction loop runs far below peak FLOPS, and why `-ffast-math` (GCC and
Clang; Rust has no such flag) "helps" - it lets the compiler reassociate floating-point additions
and do this for you, at the cost of changed results. Prefer explicit multiple accumulators over
global fast-math.

**Ports** are the execution units. A core can start only a few loads and stores per cycle: three
loads per cycle on Golden Cove, up from two (Intel ORM); four loads or two stores per cycle on
Zen 5, of which at most two loads and one store at 512 bits (AMD HC2024). Vector FMA units are
few: Intel's product pages list the count per part (two AVX-512 FMA units on a Xeon 6980P).
Division has low throughput. When a loop
is core-bound, the question is which port is saturated - `perf`/VTune/uProf expose port utilization,
or reason from an instruction-cost table (uops.info, Agner Fog's tables).

**Retirement** is in program order. A single long-latency op at the head of the reorder buffer stalls
retirement even when everything behind it finished - this is why one uncached load in a hot loop can
cost more than its own latency suggests.

## 4. The memory hierarchy

```
   level       load-to-use latency                      size                          source
   L1d         4 cycles (Skylake client)                32 KB                         Intel ORM, table 2-16
               5 cycles (Ice Lake client)               48 KB                         Intel ORM, table 2-9
   L2          12 cycles (Skylake client)               256 KB                        Intel ORM, table 2-16
               13 cycles (Ice Lake client)              512 KB                        Intel ORM, table 2-9
               14 cycles minimum (Skylake server)       1 MB                          Intel ORM, 2.6.1.1
                                                        2 MB (Golden Cove server)     Intel ORM, 2.4
                                                        1 MB (Zen 5)                  AMD HC2024
   L3 / LLC    44 cycles (Skylake client);              up to 2 MB per core (Skylake  Intel ORM, table 2-16
               on servers it depends on core count      client); 32 MB per 8-core     AMD HC2024
                                                        complex (Zen 5); 504 MB on    Intel product page
                                                        a 128-core Xeon 6980P
   DRAM        not in a vendor table: measure it (§11); remote NUMA nodes and CXL memory are slower
```

Intel marks its cache latencies as the fastest case: "software-visible latency will vary depending
on access patterns and other factors".

Three consequences that drive most data-structure decisions:

1. **A cache line (64 B on x86-64 and most AArch64 server cores) is the unit of transfer.**
   Touching one byte costs a full line. A 4-byte field in a 64-byte struct wastes 94% of the fetch
   if you only read that field - the entire argument for SoA layouts.
2. **Latency is hidden only by independent work.** The core can keep a limited number of line
   fills outstanding (16 fill buffers on Golden Cove, Intel ORM). Dependent (pointer-chasing) loads cannot use that
   parallelism at all: linked lists and trees run at one miss latency per node. Memory-level
   parallelism is the resource; dependent chains squander it.
3. **Bandwidth and latency are separate ceilings.** A single core can rarely saturate DRAM
   bandwidth; the full socket can. A kernel can be latency-bound at
   low thread counts and bandwidth-bound at high ones, and its optimal fix flips at that boundary.

Set-associativity matters when strides are powers of two: iterating a 2D array with a stride that is
a multiple of the cache-set stride maps every access to the same set and turns a large cache into an
8-way one. Padding rows by one cache line (or using non-power-of-two leading dimensions) fixes it.
This is a frequent cause of "my matrix code slows down at exactly 1024x1024".

## 5. Virtual memory, TLB and huge pages

Every access translates a virtual to a physical address. The TLB caches translations; a miss walks
the page table (4 levels on x86-64, 5 with 5-level paging). A first-level DTLB miss that hits the
second-level TLB costs seven cycles on the Intel cores the manual's performance-monitoring chapter
describes; a miss there starts a page walk whose cost "varies depending on the location of the
page table entries" (Intel ORM).

With 4 KiB pages, a second-level TLB with 2048 entries (Ice Lake client; 1536 on Skylake client,
Intel ORM) covers 8 MiB. **A working set much larger than the TLB reach takes a page walk on a large fraction of
accesses**, regardless of cache hit rate. Symptoms: a high dTLB miss count (`dTLB-load-misses`;
on Intel also `dtlb_load_misses.walk_active`), IPC low, but cache miss rates unremarkable.

Fixes:

- **2 MiB huge pages**: the same 2048 entries now cover 4 GiB. Via `madvise(MADV_HUGEPAGE)`,
  transparent hugepages (THP), or explicit `hugetlbfs` reservations. Latency-critical services
  usually prefer explicit hugetlbfs over THP, because THP's `khugepaged` compaction is a jitter
  source (see `os-and-kernel-tuning.md`).
- **1 GiB pages** for very large mappings (databases, HPC arrays, DPDK mempools).
- Reduce the footprint, or make access patterns sequential so the prefetcher and the page walker
  amortize.

Also remember that a fresh anonymous mapping is **not backed until first touch**: the first write to
each page takes a minor fault. Latency-sensitive systems pre-fault and pre-touch at
startup (`MAP_POPULATE`, or an explicit memset), and pin memory (`mlock`) so it is never reclaimed.

## 6. Prefetchers

Hardware prefetchers exist in L1 and L2 and typically detect:

- Sequential forward and backward streams.
- Constant strides within a page (stride prefetchers).
- Some pointer-adjacency patterns on recent cores.

A stream that runs into the next 4 KiB page is a special case: Intel documents a next-page
prefetcher for it and, on recent cores, an LLC page prefetcher (Intel ORM, 2.1.1.6), one more
reason huge pages help. None of them can follow a pointer chase with data-dependent addresses,
apart from the narrow array-of-pointers pattern Intel added in Redwood Cove.

Software prefetch (`__builtin_prefetch` on GCC and Clang, `_mm_prefetch` on x86; in Rust
`core::arch::x86_64::_mm_prefetch`, while `core::intrinsics::prefetch_*` is nightly-only) helps
exactly one situation: **a known future address, far enough ahead** (the distance is tuned
empirically) that the line arrives before use, in a loop the hardware prefetcher cannot
predict - hash-table probes, indirect-indexed gathers, tree traversals with a queue of pending
nodes. It hurts when it evicts useful lines or when the distance is wrong. Always A/B it.

The structural alternative is better: convert dependent loads into independent ones. Batch tree
searches (search 8 keys at once so misses overlap), use open addressing instead of chaining, store
hot fields in a separate array, or use a B-tree-shaped node sized to a cache line instead of a
binary node.

## 7. Coherence, the store buffer, and the cost of an atomic

Caches are kept coherent by a MESI-family protocol (MOESI on AMD, plus directory/snoop filters at
scale). Every line is in one of: Modified, Exclusive, Shared, Invalid (plus Owned).

The rule that explains most concurrency performance: **writing a line requires exclusive ownership,
which invalidates every other copy.** Two cores alternately writing the same line ping-pong that
line between them at LLC or interconnect latency per write.

```
   core A writes X ──► needs M state ──► invalidates B's copy
   core B writes X ──► needs M state ──► invalidates A's copy      ← per-write coherence miss
   ...both are "just incrementing a counter"
```

**False sharing** is this exact cost with none of the benefit: two unrelated variables share a line.
Fix by padding/aligning to the cache-line size (`alignas(64)` in C++, where
`std::hardware_destructive_interference_size` from C++17 is the implementation's compile-time
guess; `#[repr(align(64))]` in Rust; see `memory-and-cache.md` §4 for when a larger value is used).

An atomic RMW (`lock xadd` or `lock cmpxchg` on x86; an `ldaxr`/`stlxr` loop or, with the LSE
extension, a single instruction such as `casal` on AArch64) is not expensive because of the
instruction - it is expensive because it needs the line exclusive and, on x86, waits for the
**store buffer** to drain. The store buffer is what lets a core retire stores before they are
globally visible; a `seq_cst` store on x86-64 compiles to `xchg` (or `mov` + `mfence`) and forces
that drain. Uncontended, a `lock xadd` on memory measures 18 to 20 cycles on Intel cores from
Skylake to Golden Cove and Arrow Lake, 8 on AMD Zen 3 and Zen 4 and 15 on Zen 5 (uops.info,
memory-to-memory latency of `LOCK XADD m64, r64`). Contended, the cost is the line transfer, not
the instruction. This is the practical content of memory-ordering choice - see
`lock-free-and-memory-model.md`.

## 8. NUMA and chiplet topology

A modern socket is not uniform internally. Chiplet designs (AMD CCDs, Intel tiles) mean L3 is
sliced, and a miss may cross a die-to-die link before reaching the memory controller. Multi-socket
adds a further latency penalty and a hard bandwidth limit on the interconnect.

```
   ┌───────────── socket 0 ─────────────┐   ┌───────────── socket 1 ─────────────┐
   │ CCD0  CCD1   ... │ IOD │ mem ctrl  │◄─►│ mem ctrl │ IOD │ ...   CCD0  CCD1  │
   │  L3    L3        │     │ local DRAM│   │local DRAM│     │        L3    L3   │
   └────────────────────────────────────┘   └───────────────────────────────────┘
         local                                     remote: slower, shared link bandwidth
```

Operational rules:

- **First touch decides placement** under the default policy. Initialize data from the thread that
  will use it, or set policy explicitly (`numactl --membind`, `libnuma`, `mbind`,
  `set_mempolicy`, `hwloc`).
- Pin threads (`taskset`, `sched_setaffinity`, `numactl --cpunodebind`, `hwloc-bind`,
  `OMP_PLACES=cores OMP_PROC_BIND=close|spread`). Unpinned threads migrate, and a migrated thread
  has cold caches and remote memory.
- Pin the NIC and the GPU too: device-to-node affinity is in
  `/sys/class/net/<dev>/device/numa_node` and `nvidia-smi topo -m`. Doing DMA across sockets costs
  bandwidth and latency on every packet or transfer.
- Inspect topology with `lstopo` (hwloc), `numactl -H`, `lscpu`, and
  `/sys/devices/system/cpu/cpu*/cache/`.

## 9. Current server microarchitectures (2026)

Each row is one part or family as its vendor documents it; the source and its date are in the
last column. Parts that were only announced are not listed, because no vendor specification page
could be fetched for them. Check the page of the exact part before quoting a number.

| Part or family | Cores | Memory | Vector ISA | Source (read 2026-11-26) |
|---|---|---|---|---|
| Intel Xeon 6980P ("Granite Rapids", launched Q3 2024) | 128 cores, 256 threads; 504 MB cache; base 2.0 GHz | 12 channels; DDR5-6400, MRDIMM-8800 | AVX-512 (2 FMA units), AMX | Intel product specification page (ark.intel.com, SKU 240777) |
| Intel Xeon 6780E ("Sierra Forest", launched Q2 2024) | 144 cores, 144 threads; 108 MB cache | 8 channels; DDR5-6400 | AVX2 | Intel product specification page (SKU 240362) |
| AMD EPYC 9005 series ("Turin") | up to 128 Zen 5 cores (256 threads) or 192 Zen 5c cores (384 threads) | 12 channels DDR5 per socket (DDR5-6000 expected at the time of that document) | AVX-512 with a 512-bit data path | SUSE Best Practices, "Optimizing Linux for AMD EPYC 9005 Series Processors with SUSE Linux Enterprise 15 SP6" (written with AMD); AMD HC2024 |
| NVIDIA Grace CPU Superchip | 144 Arm Neoverse V2 cores (two 72-core CPUs) | LPDDR5X, up to 1 TB/s stated memory bandwidth | Armv9 (Neoverse V2) | NVIDIA Grace CPU product page |
| Arm Neoverse V2 (core design) | configurable; up to 2 MB L2 per core | set by the chip vendor | Armv9 | Arm product page for Neoverse V2 |
| AWS Graviton5 | 192 cores | set by the instance type | Arm | AWS Graviton page |

AMD's own product pages could not be fetched (amd.com did not respond to the fetch), which is why
the EPYC row cites the SUSE document and AMD's Hot Chips presentation. Theoretical DRAM bandwidth
follows from the channel count and the DIMM speed: channels x MT/s x 8 bytes, so 12 x 6400 x 8 =
614 GB/s for the Xeon 6980P with DDR5-6400 and 12 x 6000 x 8 = 576 GB/s for an EPYC 9005 with
DDR5-6000 (the SUSE document gives the same 576 GB/s). STREAM measures less: see §11.

Three implications for code:

- **Vector width is no longer a single answer.** AVX-512 is on the P-core Xeon and on EPYC 9005
  but not on the E-core Xeon above (AVX2). Intel's AVX10.2 specification (revision 7.0, April
  2026) defines the versioned successor and requires 512-bit support on every part that
  implements it. Arm servers offer NEON and, on some cores, SVE/SVE2, where the width is not
  known at compile time. Write kernels whose width is a parameter, or dispatch at runtime.
- **Core counts grew faster than memory bandwidth per core.** Arithmetic intensity - FLOPs per
  byte moved - is the design variable that decides whether more cores help at all.
- **LLC is large but far.** Hundreds of megabytes of L3 (504 MB on the Xeon 6980P) change what
  "fits in cache" means for blocked algorithms, but L3 is several times slower to reach than the
  core's own L2 (44 against 12 cycles on Skylake client, and more on servers). Block for L2 first.

## 10. Deriving a cycle budget

Do this before writing the kernel; it turns "is this fast?" into arithmetic.

```
Given: 3.0 GHz core, kernel processes 1e9 elements, target 500 ms.
  cycles available   = 3.0e9 * 0.5             = 1.5e9 cycles
  cycles per element = 1.5e9 / 1e9             = 1.5 cycles/element

Now check feasibility against three ceilings:
  1. ISSUE   : how many µops per element does the loop need? At 4 µops/cycle,
               1.5 cycles/element allows ~6 µops/element. Scalar code with a
               load, compare, branch, two ALU ops and a store is already at the limit.
  2. MEMORY  : bytes touched per element / bytes-per-cycle available.
               If each element reads 16 B and the socket sustains 400 GB/s across
               64 cores at 3 GHz => ~2 B/cycle/core => 16 B/element needs 8 cycles.
               ► memory bound: the 1.5 cycle target is impossible without
                 reducing bytes/element (compression, SoA, better reuse).
  3. LATENCY : is there a dependent chain? A 4-cycle FMA chain caps at 4 cycles/element
               regardless of everything above, unless split into independent accumulators.
```

The tightest of the three is the real limit, and it names the fix. This calculation, done in two
minutes before implementation, prevents the most common failure in performance work: optimizing the
wrong ceiling for a week.

Automate the memory-vs-compute half with `scripts/roofline.py`.

## 11. Sourced numbers, and how to measure them on the target

The figures used in this skill, in one place. Abbreviations for the sources are in the note at the
top of this file. Treat each as "this core, as that source measured or specified it".

| Quantity | Value and the core it holds for | Source |
|---|---|---|
| L1d load-to-use | 4 cycles (Skylake client, 32 KB); 5 cycles (Ice Lake client, 48 KB) | Intel ORM, tables 2-16 and 2-9 |
| L2 load-to-use | 12 cycles (Skylake client); 13 (Ice Lake client); 14 minimum (Skylake server, 1 MB L2) | Intel ORM, tables 2-16, 2-9; 2.6.1.1 |
| L3 load-to-use | 44 cycles (Skylake client); core-count dependent on servers | Intel ORM, table 2-16 |
| DTLB miss that hits the second-level TLB | 7 cycles | Intel ORM, performance-monitoring chapter |
| Second-level TLB entries | 1536 (Skylake client); 2048 (Ice Lake client) | Intel ORM, tables 2-17 and 2-10 |
| Branch misprediction | 15-20 cycles (Haswell to Skylake family); about 18 (Zen 1-3); 15-18 (Zen 4); 15-25 (Zen 5) | Fog, sections 3.8 and 3.13 |
| Uncontended `lock xadd` on memory | 18-20 cycles (Intel Skylake to Golden Cove, Arrow Lake); 8 (Zen 3, Zen 4); 15 (Zen 5) | uops.info, `LOCK XADD m64, r64` |
| 256-bit FMA | latency 4 cycles, 2 per cycle (Skylake-X, Ice Lake, Golden Cove, Zen 4, Zen 5) | uops.info, `VFMADD231PD ymm` |
| Loads per cycle | 3 (Golden Cove; 2 before it); 4, of which 2 at 512 bits (Zen 5) | Intel ORM 2.4; AMD HC2024 |
| Line-fill buffers | 16 (Golden Cove) | Intel ORM 2.4 |
| Page-split load penalty | 5 cycles on Skylake, 100 on the generation before | Intel ORM 2.7 |
| Theoretical DRAM bandwidth per socket | 614 GB/s (Xeon 6980P, 12 x DDR5-6400); 576 GB/s (EPYC 9005, 12 x DDR5-6000) | arithmetic on the vendor figures in §9 |
| GPU memory bandwidth | 2,039 GB/s (NVIDIA A100 80GB SXM); 3.35 TB/s (H100 SXM) | NVIDIA product specifications |

What no vendor table gives, and must be measured: the latency of a DRAM access on this machine,
local and remote; the cost of a system call, a context switch, a futex wake and a page fault under
this kernel and its mitigations; and the bandwidth a socket really sustains.

```bash
# What the machine has (all read-only)
lscpu                                   # model, sockets, cores, threads, flags, NUMA nodes
lscpu -C                                # one line per cache: level, size, ways, line size, sharing
getconf -a | grep CACHE                 # glibc: LEVEL1_DCACHE_SIZE, LEVEL1_DCACHE_LINESIZE, LEVEL2_CACHE_SIZE ...
ls /sys/devices/system/cpu/cpu0/cache/  # index0..N, each with level, type, size,
                                        # coherency_line_size, ways_of_associativity, shared_cpu_list
numactl --hardware                      # nodes, their CPUs and memory, the distance table

# What it sustains
#   STREAM (https://www.cs.virginia.edu/stream/): sustainable memory bandwidth; build it with
#   OpenMP and an array far larger than the caches, pin the threads, report the Triad rate.
likwid-bench -t stream -w S0:1GB:4      # LIKWID's STREAM triad: socket domain 0, 1 GB, 4 threads

# What its kernel paths cost (perf's own micro-benchmarks)
perf bench sched pipe                   # two tasks passing a token through a pipe; usecs/op
perf bench syscall basic                # a minimal system call; usecs/op
perf bench futex wake                   # time to wake all waiting threads, in ms
perf bench mem memcpy -s 1GB            # memory copy throughput
```

For DRAM latency, time a pointer chase over a random permutation much larger than the last-level
cache (one dependent load per step), once bound to the local node and once to a remote one with
`numactl --membind`. For instruction costs on the exact core, look the instruction up on uops.info
or in Fog's instruction tables instead of estimating.
