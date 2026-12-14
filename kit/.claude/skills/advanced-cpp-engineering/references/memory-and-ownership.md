# Memory: Ownership, Allocation Architecture, Layout, NUMA, Implementation

Memory in C++ is decided twice: once as **architecture** (who owns what, which subsystem allocates
how, how bytes are laid out) and once as **implementation** (the allocator you actually write, the
lifetime rules you actually obey). Retrofitting the first is a rewrite; getting the second wrong is
UB. This file covers both, in that order.

Smart-pointer and RAII idioms per standard are in `.claude/skills/cpp-modern-idioms/SKILL.md`;
container guarantees are in `.claude/skills/cpp-stl/SKILL.md`. Timing figures here name their
source; the full table with hardware, year and measuring commands is in
`cpp-hot-path-semantics.md`. Allocator internals in depth:
`.claude/skills/low-latency-hpc-engineering/SKILL.md`.

## Table of contents

1. Ownership as the type system's job (design)
2. Allocation architecture: decide domains, not call sites (design)
3. Data layout as design (design)
4. NUMA and huge pages (design)
5. Zero-copy pipelines (design)
6. Allocator implementations (build)
7. Fragmentation and heap hygiene (build)
8. Object lifetime and pointer safety (build)
9. Review checklist

---

## 1. Ownership as the type system's job

Design rule: every object has exactly one narratable owner; the narration compiles.

- `std::unique_ptr<T>`: the default owning edge. Transfer = `std::move`, visible at the call site.
- Values in containers: the *preferred* ownership - `std::vector<Widget>` beats
  `std::vector<std::unique_ptr<Widget>>` unless polymorphism or address stability is required
  (locality + one allocation class instead of N).
- `std::shared_ptr<T>`: shared *lifetime*, not "I couldn't decide." Costs: control block
  allocation (`std::make_shared` folds it into the object's allocation), an atomic reference-count
  update on every copy and every destruction (a locked instruction on x86: latency 18 cycles on
  Skylake and 8-9 on Zen 4 uncontended, per uops.info; far worse when threads contend for the
  count's cache line), and - the architectural hazard - ownership cycles (break with `weak_ptr`)
  and unclear destruction thread (the last release runs the destructor *wherever it happens*,
  including a latency-critical thread - route destruction to a reclamation thread if it matters).
- Non-owning: raw `T*`/`T&`, `std::span<T>`, `std::string_view` - only pointing *down* the
  lifetime graph (callee borrows from caller). Storing a view in a longer-lived object is the
  paradigm dangling bug; in review, every stored view demands a written lifetime argument.
- Rule of Zero for domain types (let members manage resources); Rule of Five only in the resource
  wrappers at the bottom - and then complete the whole matrix, remembering that a user-declared
  destructor suppresses implicit move generation.

## 2. Allocation architecture (decide domains, not call sites)

General-purpose `malloc` is a shared service whose cost per call is not bounded: per-thread caches
make the common case cheap, but a miss takes a lock, and mixed sizes fragment over time.
Architecture assigns each subsystem an allocation *strategy*:

| Strategy | Mechanism | Fits |
|---|---|---|
| Steady-state zero allocation | Pre-size everything at init (`reserve`, fixed-capacity types); allocation after startup is a bug caught by a counting allocator in CI | Hot loops, real-time/control, HFT order path |
| Arena / monotonic | Bump pointer; free is a no-op; whole region reset at phase end (`std::pmr::monotonic_buffer_resource`) | Request-scoped, frame-scoped, parse-tree data - anything with a collective lifetime |
| Object pool / slab | Free-list of fixed-size slots | High-churn uniform objects: messages, nodes, connections |
| Per-thread / sharded heaps | tcmalloc/jemalloc-style; or explicit per-thread pools | Multithreaded churn - the common case takes no shared lock |
| PMR plumbing | `std::pmr::vector<T>` etc. with injected `memory_resource` | Making the strategy swappable and testable without new container types |

Architectural wins to teach: an arena converts N frees into one pointer reset (destructor cost
vanishes for trivially-destructible data), gives perfect locality (sequential addresses), and
eliminates fragmentation for the domain. The cost: no individual free - which is why lifetime
*design* (collective lifetimes) precedes allocator *choice*.

Fragmentation is an architecture-level failure: long-running processes with mixed-size churn
slowly lose usable memory. Answers: size-class pools, arenas per lifetime class, restartable
workers, jemalloc stats monitoring in production.

Cost anchors for the trade-off argument: TCMalloc's thread-cache fast path takes 18-20 cycles with
cache hits on a Haswell core (Kanev et al., "Mallacc", ASPLOS 2017), and a miss in that cache has no
bound; an arena bump is an add and a compare; the stack is a pointer bump. Every heap call is a
potential slow path and every fresh page a potential page fault, which is why the hot path bans
allocation rather than optimizing it. Measure the distribution of allocation time, not its mean.

## 3. Data layout as design

- **Hot/cold splitting**: fields touched every iteration live together; rarely-touched bulk moves
  behind a pointer or into a parallel array. A 64-byte cache line holding 8 hot bytes wastes 87%
  of every fetch.
- **SoA vs AoS**: per-field sweeps want structure-of-arrays; per-entity access wants
  array-of-structures. The choice belongs to the access pattern of the *hot* loop, decided at
  design time - migrating later touches every call site.
- **Flat over pointer-based**: `vector` + indices for graphs/trees/tries (arena-style node
  storage); sorted vector or open-addressing tables over node-based maps. A pointer chase that
  misses every cache level costs a memory access (100 ns in J. Dean's 2009 list; measure the
  target with lmbench's `lat_mem_rd`), and the prefetcher cannot
  help because the next address is not known until the load completes.
- **Size discipline**: order members by alignment to kill padding (`static_assert(sizeof(Order) <=
  64)` as an executable design decision); a 32-bit index is half the size of a 64-bit pointer, so
  link-heavy nodes shrink and more of them fit per cache line; bitfields/bitsets for dense flags.
- **False sharing**: any two fields written by different threads must not share a 64-byte line;
  `alignas(std::hardware_destructive_interference_size)` (C++17, `<new>`) on per-thread slots. This is a layout
  decision, i.e., architecture. Diagnose with `perf c2c` before and after.

## 4. NUMA and huge pages

- Memory is local to a socket; a remote access is slower than a local one, by a ratio that depends
  on the machine: measure it (Intel Memory Latency Checker, `mlc --latency_matrix`). Architecture answer: **partition work and data by NUMA node** (thread pinned to node
  allocates and touches its own shard - first-touch policy places pages); cross-node traffic only
  at explicit hand-off queues.
- Interleaving (`numactl --interleave`) is the fallback for genuinely shared read-mostly data.
- Huge pages (2 MB) cut TLB misses for multi-GB working sets (databases, in-memory indexes);
  transparent huge pages can cause latency spikes at compaction - use explicit hugepage allocation
  (`MAP_HUGETLB`, `hugetlbfs`) for latency-sensitive systems and set THP to `madvise` or `never`
  (`/sys/kernel/mm/transparent_hugepage/enabled`; a system setting an administrator changes).

## 5. Zero-copy pipelines

Design data flow so payload bytes are written once and never copied: ownership moves
(`std::move` through queues), views (`span`) into ring buffers, scatter/gather I/O, memory-mapped
files for large read-mostly data, flatbuffers/SBE-style serialization read in place. Every copy on
a 1M msg/s × 1 KB path is 1 GB/s of memory bandwidth spent on nothing - state the arithmetic in
designs.

---

## 6. Allocator implementations

### Arena (monotonic) allocator

Bump-pointer allocation, O(1) alloc, O(1) free-all; no individual deallocation - ideal for
request-scoped or frame-scoped lifetimes.

```cpp
// C++17. Fixed-capacity bump allocator; N bytes of inline storage.
#include <cstddef>
#include <new>

template <std::size_t N>
class ArenaAllocator {
    alignas(64) std::byte buf_[N];  // 64: every alignment up to a cache line is an offset from here
    std::size_t used_ = 0;
public:
    // align must be a power of two no larger than 64 (the alignment of buf_).
    [[nodiscard]] void* alloc(std::size_t n, std::size_t align = alignof(std::max_align_t)) {
        const std::size_t start = (used_ + align - 1) & ~(align - 1);
        // Compare sizes, never pointers: buf_ + start + n past the end would be UB before the test.
        if (start > N || n > N - start) throw std::bad_alloc{};
        used_ = start + n;
        return buf_ + start;
    }
    void reset() noexcept { used_ = 0; }  // frees everything at once; no destructors are run
};
```

The bounds check compares sizes, not pointers: forming `p + n` past the end of the buffer is
itself undefined behaviour, so a check written as `p + n > end` can be optimized away. Compiled and
run on GCC 16.2 (with ASan and UBSan) and Clang 23.1, compiled on MSVC 19.51, as C++17.

### Other allocators

- Slab allocator: fixed-size object pool; freelist intrusion (store the next pointer in unused
  object memory); per-size-class slabs; thread-local magazine caching.
- `std::pmr::monotonic_buffer_resource`, `std::pmr::unsynchronized_pool_resource` and
  `std::pmr::synchronized_pool_resource` (C++17, `<memory_resource>`): the standard polymorphic
  allocator interface; pass `std::pmr::memory_resource*` to containers. This is how an
  architectural allocation strategy becomes swappable and testable.
- TCMalloc (github.com/google/tcmalloc): per-CPU size-class caches by default (per-thread is the
  legacy mode) for objects up to 256 KiB with the default page size, central free lists, span-based
  large-object management; linked into the binary. The older gperftools tcmalloc can also be loaded
  with `LD_PRELOAD`.
- jemalloc: multiple arenas (default four per CPU; one arena per CPU is the opt-in `percpu_arena`),
  size-segregated bins, optional background purging threads (`background_thread`, off by default);
  `MALLOC_CONF` for runtime tuning; `malloc_stats_print` for diagnostics.
- mimalloc: per-thread heaps with free lists sharded per page (separate lists for local and
  cross-thread frees).

## 7. Fragmentation and heap hygiene

- External fragmentation: free space exists but is not contiguous - a monotonic arena has none inside its region, because nothing is freed individually.
- Internal fragmentation: padding within allocations - size-class allocators control it.
- Heap profiling: Heaptrack (`heaptrack ./binary`), Valgrind Massif
  (`--tool=massif --pages-as-heap=yes`), jemalloc `mallctl("prof.dump", ...)` (needs a jemalloc built
  with `--enable-prof`).
- Memory pressure on latency: kernel reclaim (`kswapd`) causes jitter - lock pages with `mlockall`
  and pre-fault with `memset`.

## 8. Object lifetime and pointer safety

- Placement new: construct in pre-allocated storage; must call the destructor explicitly.
- `std::launder` (C++17): needed to reach a new object through a pointer that does not
  automatically refer to it. Two cases: the pointer is to the storage (`reinterpret_cast<T*>(buf)`
  for a `T` created in a byte array; using the pointer returned by placement new avoids the
  question), or it is to an old object the new one did not transparently replace (for example, in
  C++20 and C++23, either is a potentially-overlapping subobject - a base class or a
  `[[no_unique_address]]` member - or, before C++20, the type has a `const` or reference member;
  details in `value-semantics-and-lifetime.md`).
  Name the UB category being avoided (object lifetime) whenever this appears.
- `std::bit_cast<To>(from)` (C++20): reinterprets the bytes of a value without UB; both types must
  be trivially copyable and the same size. `std::memcpy` is the well-defined way before C++20;
  reading through a `reinterpret_cast` pointer of an unrelated type is the aliasing violation.
- Smart-pointer cost: `unique_ptr` with the default deleter is the size of a raw pointer and adds
  no indirection; passed or returned by value it travels in memory, not in a register, under the
  Itanium ABI because its destructor is non-trivial. `shared_ptr` - two pointers of storage plus
  the control block, atomic ref-count on every copy/destroy; avoid copying it in hot paths.

## 9. Review checklist (memory)

- Can every object's owner and destruction thread be narrated? Any stored view/pointer with an
  unproven lifetime?
- Which allocation strategy does each subsystem use, and is it written down? Any allocation on the
  stated hot path (verified by a counting allocator, not by reading)?
- Does the layout match the hot access pattern (SoA/AoS, hot/cold, padding)?
- Any shared mutable line across threads (false sharing)? Any `shared_ptr` on a contended path or
  with an ambiguous destruction thread?
- Footprint arithmetic: objects × bytes vs budget; growth over time; fragmentation story for
  long-running processes.
- For raw-storage code: placement new paired with an explicit destructor call, `launder` where
  storage is reused, and the UB category named.
