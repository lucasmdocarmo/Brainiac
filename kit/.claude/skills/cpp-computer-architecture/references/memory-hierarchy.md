# The memory hierarchy: caches, prefetchers, store buffer, TLB

How data reaches the core and what each step costs: cache geometry and why it matters, write
policies, hardware and software prefetching, the store buffer and store-to-load forwarding, false and
true sharing, the TLB and page walks. Every number names its source and its core, and section 10 gives
the commands that read the real values on the target.

Checked on 2026-11-26. "Intel ORM" is Intel's *Optimization Reference Manual*, volume 1, document
248966-051US (October 2026); "Fog" is Agner Fog's *The microarchitecture of Intel, AMD, and VIA CPUs*
(updated 2026-05-23); "AMD HC2024" is AMD's Hot Chips 2024 presentation of Zen 5. AMD's optimisation
guides could not be fetched. The four programs were compiled without warnings and run on GCC 16.2,
Clang 23.1 and MSVC 19.51.

Related kit content, not repeated here: the latency ladder, coherence states and NUMA topology in
`.claude/skills/low-latency-hpc-engineering/references/computer-architecture.md`; data layout (hot and
cold fields, AoS and SoA) in `.claude/skills/low-latency-hpc-engineering/references/memory-and-cache.md`;
huge pages, pre-faulting, `mlock` and NUMA policy calls in
`.claude/skills/cpp-memory-allocators/references/os-memory.md`.

## 1. Geometry: levels, sets, ways, lines

A cache is an array of **sets**; each set holds a fixed number of lines, its **ways**
(associativity). The address picks the set; the line may sit in any way of that set. So
`size = sets x ways x line size`.

| Core | L1 data | L1 instruction | L2 | L3 | Source |
|---|---|---|---|---|---|
| Intel Skylake client | 32 KB, 8 ways, 64 B lines, 4 cycles | 32 KB, 8 ways | 256 KB, 4 ways, 12 cycles | up to 2 MB per core, up to 16 ways, shared, 44 cycles | Intel ORM, table 2-16 (latencies are the "fastest" case) |
| Intel Golden Cove | 48 KB | 32 KB | 1.25 MB on client parts, 2 MB on server parts | part-dependent | Intel ORM 2.4 |
| Intel Skylake server | as client | as client | 1 MB | non-inclusive: a line in a core's L2 need not be in the L3 | Intel ORM 2.6.1.1, 2.6.1.2 |
| AMD Zen 5 | 48 KB, 12 ways | 32 KB, 8 ways | 1 MB, 16 ways | 32 MB per 8-core complex | AMD HC2024 |

All lines above are 64 bytes. The line is the unit of everything that follows: of a miss, of a
prefetch, of ownership between cores.

Read the geometry of the machine in front of you; the first program does it from C++:

```cpp
// C++17
#include <cstddef>
#include <cstdio>
#include <fstream>
#include <new>
#include <string>

#if defined(__linux__)
#include <unistd.h>

namespace {
// Reads one line of a sysfs attribute; empty when the file does not exist.
std::string read_attribute(const std::string& path) {
    std::ifstream file{path};
    std::string text;
    std::getline(file, text);
    return text;
}
}   // namespace

int main() {
    // What the kernel reports for CPU 0: one directory per cache.
    for (int index = 0; index < 8; ++index) {
        const std::string base = "/sys/devices/system/cpu/cpu0/cache/index" + std::to_string(index) + "/";
        const std::string level = read_attribute(base + "level");
        if (level.empty()) {
            break;
        }
        std::printf("L%s %-11s size %-7s line %s B, %s ways, %s sets, shared with CPUs %s\n", level.c_str(),
                    read_attribute(base + "type").c_str(), read_attribute(base + "size").c_str(),
                    read_attribute(base + "coherency_line_size").c_str(),
                    read_attribute(base + "ways_of_associativity").c_str(),
                    read_attribute(base + "number_of_sets").c_str(),
                    read_attribute(base + "shared_cpu_list").c_str());
    }
    // What the C library reports (glibc extension; 0 or -1 when unknown).
    std::printf("sysconf: L1d line %ld B, L1d %ld B, L2 %ld B, L3 %ld B, page %ld B\n",
                sysconf(_SC_LEVEL1_DCACHE_LINESIZE), sysconf(_SC_LEVEL1_DCACHE_SIZE),
                sysconf(_SC_LEVEL2_CACHE_SIZE), sysconf(_SC_LEVEL3_CACHE_SIZE), sysconf(_SC_PAGESIZE));
#ifdef __cpp_lib_hardware_interference_size
    // What the compiler assumed when it built this file: a constant, not a measurement.
    std::printf("compile-time: destructive %zu B, constructive %zu B\n",
                std::hardware_destructive_interference_size, std::hardware_constructive_interference_size);
#endif
    return 0;
}
#else
int main() {
#ifdef __cpp_lib_hardware_interference_size
    std::printf("compile-time: destructive %zu B, constructive %zu B\n",
                std::hardware_destructive_interference_size, std::hardware_constructive_interference_size);
#endif
    return 0;
}
#endif
```

On one Compiler Explorer host this printed `sysconf: L1d line 64 B, L1d 49152 B, L2 1310720 B, L3
56623104 B, page 4096 B`, on another `L1d 32768 B, L2 262144 B, L3 47185920 B`, and on all of them
`compile-time: destructive 64 B, constructive 64 B` (GCC 16.2, Clang 23.1 with libstdc++ 15 and with
libc++ 23, MSVC 19.51). The per-cache lines were absent there: a sandbox may hide
`/sys/devices/system/cpu`, so code that reads it needs a fallback. On Windows the equivalent call is
`GetLogicalProcessorInformationEx` (not shown).

### Why associativity shows up in code

With 32 KB and 8 ways there are 64 sets, so two addresses 4,096 bytes apart use the same set of
the first-level cache. A loop that touches nine or more locations at a stride of 4 KiB (the columns of
a matrix whose row is a multiple of 4 KiB, several buffers allocated at page-aligned addresses and
walked in step) keeps evicting lines although the cache is nearly empty. Intel describes the general
case as addresses of a given stride competing for the same set (Intel ORM 3.6.7). Two related effects
on Intel cores:

- **4K aliasing.** A load whose address matches an earlier, still pending store in its low 12 bits
  is held back until the processor knows they are different addresses: "a five-cycle penalty on the
  load latency", counted by the event `LD_BLOCKS_PARTIAL.ADDRESS_ALIAS` (Intel ORM 15.8). Typical
  trigger: copying between two buffers whose addresses differ by a multiple of 4 KiB.
- **Line and page splits.** An access that crosses a line boundary is two accesses; one that
  crosses a page boundary also needs two translations. The page-split load penalty was 100 cycles
  before Skylake and 5 cycles from Skylake on (Intel ORM 2.7.3). Aligning large arrays to 64 bytes
  removes the first; it is why `alignas(64)` on a buffer that is read with vector loads is cheap
  insurance.

The fix for set conflicts is a different stride (pad the row length by one line, give buffers
different offsets inside their pages), not a bigger cache.

## 2. Writes: ownership, write-back, non-temporal stores

- **Write-back.** Stores go to the cache and reach memory later, when the line is evicted. Intel's
  cache tables list the update policy of every level as "Writeback".
- **Read for ownership.** To store into a line that is not in the cache, the core first fetches the
  line and takes exclusive ownership of it, even if the program is about to overwrite all 64 bytes.
  A large `memset` or copy therefore reads its destination from memory before writing it.
- **Non-temporal stores** (`_mm_stream_si128`, `_mm256_stream_ps`, `_mm512_stream_si512`,
  `movnti`) bypass that: they are collected in write-combining buffers and written to memory as
  whole lines, with no read for ownership (Intel ORM 3.6.9 to 3.6.11). They are for data that is
  larger than the cache and will not be read again soon. They need the full vector alignment, they
  are weakly ordered (finish with `_mm_sfence()` before another thread relies on the data), and
  they leave the destination out of the cache: reading it back right away is a miss. For anything
  smaller than the cache they are a loss. glibc's `memcpy` already uses them above a size
  threshold (the tunable `glibc.cpu.x86_non_temporal_threshold`), so measure before hand-writing one.
- **Inclusive or not.** In a non-inclusive hierarchy (Skylake server and later Intel servers) the
  L3 behaves as a victim cache of the L2s; "fits in L3" and "fits in L2 plus a share of L3" are
  different statements. Size blocked algorithms for L2.

## 3. Latency: independent misses overlap, dependent misses queue

A miss to DRAM costs far more than the instructions around it, but the core does not stop: it
keeps executing until the reorder buffer is full, and it can have several misses outstanding at once
(16 fill buffers for the first-level cache and 48 entries in the L2 miss queue on Golden Cove, Intel
ORM 2.4). So what matters is whether the *next* address is known before the current load returns.

- **Independent**: `sum += values[indices[i]]`. Every address comes from the index array, which
  is read in order. Many misses are in flight together.
- **Dependent**: `node = node->next`. The next address is the data being waited for. One miss at
  a time, whatever the core.

The program measures the second case. It builds a random single-cycle permutation, so each step is
a load whose address came from the previous load, and compares it with the same walk in address
order. Run it with a size below L1, L2 and L3 and far above L3 to read the latency of each level,
and under `numactl --membind=<other node>` to read the cost of remote memory.

```cpp
// C++20
#include <chrono>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <numeric>
#include <random>
#include <vector>

#if defined(_MSC_VER)
#pragma warning(disable : 4324)   // "structure was padded due to alignment specifier": that is the intent
#endif

// One node per 64-byte line, so every step of the walk touches a new line.
struct alignas(64) Node {
    std::uint32_t next = 0;
};

// Walks `steps` links. Each load needs the result of the previous one, so nothing overlaps:
// the time per step is the latency of one access to wherever the nodes live.
[[nodiscard]] std::uint32_t walk(const std::vector<Node>& nodes, std::size_t steps) noexcept {
    std::uint32_t current = 0;
    for (std::size_t step = 0; step < steps; ++step) {
        current = nodes[current].next;
    }
    return current;
}

int main(int argc, char** argv) {
    // Size in KiB: choose one well inside L1 (16), then inside L2, inside L3, and far above L3.
    const std::size_t kibibytes = argc > 1 ? std::strtoull(argv[1], nullptr, 10) : 64 * 1024;
    if (kibibytes == 0 || kibibytes > 64 * 1024 * 1024) {   // checked before it is multiplied: 1 KiB to 64 GiB
        std::fprintf(stderr, "size out of range\n");
        return 2;
    }
    const std::size_t count = kibibytes * 1024 / sizeof(Node);   // 16 to 2^30 nodes: fits uint32_t
    std::vector<std::uint32_t> order(count);
    std::iota(order.begin(), order.end(), std::uint32_t{0});
    std::mt19937_64 generator{7};
    // Sattolo's algorithm: a random permutation that is one single cycle, so the walk visits every node.
    for (std::size_t i = count - 1; i > 0; --i) {
        std::uniform_int_distribution<std::size_t> pick{0, i - 1};
        std::swap(order[i], order[pick(generator)]);
    }
    std::vector<Node> random_chain(count);
    std::vector<Node> sequential_chain(count);
    for (std::size_t i = 0; i < count; ++i) {
        random_chain[i].next = order[i];
        sequential_chain[i].next = static_cast<std::uint32_t>((i + 1) % count);
    }

    // Whole cycles only, so the walk ends where it started; at least 4 Mi steps, so that a small
    // chain is walked many times and its first, cold pass does not dominate the time.
    const std::size_t steps = count * ((std::size_t{1} << 22U) / count + 1);
    const auto time_ns = [&](const std::vector<Node>& nodes, std::uint32_t& end) {
        const auto start = std::chrono::steady_clock::now();
        end = walk(nodes, steps);
        const std::chrono::duration<double, std::nano> elapsed = std::chrono::steady_clock::now() - start;
        return elapsed.count() / static_cast<double>(steps);
    };
    std::uint32_t end_random = 1;
    std::uint32_t end_sequential = 1;
    const double sequential_ns = time_ns(sequential_chain, end_sequential);
    const double random_ns = time_ns(random_chain, end_random);
    std::printf("%zu KiB, %zu nodes: sequential order %.2f ns/step, random order %.2f ns/step\n", kibibytes,
                count, sequential_ns, random_ns);
    const bool ok = end_random == 0 && end_sequential == 0;
    std::printf("checks %s\n", ok ? "passed" : "FAILED");
    return ok ? 0 : 1;
}
```

Runs on shared Compiler Explorer hosts with the default 64 MiB (seven on 2026-11-26, four on
2026-11-30 with the program above, GCC, Clang and MSVC builds): 7 to 10.4 ns per step in address
order (the prefetcher keeps up) and 117 to 257 ns per step in random order. On the same class of host
the independent-miss loop of section 5 took 7 to 14 ns per element over a 64 MiB table. The ratio between those
two is the memory-level parallelism the pointer chase gives up. Take your own figures: these depend
on the DRAM, the page size and the TLB.

What to do with a dependent chain, in order of preference: replace the linked structure with a
contiguous one; make the nodes wider so that fewer steps are needed (a B-tree node per line instead
of a binary node); process several lookups at once so that their misses overlap; prefetch
(section 5), when the address of a later node is known early.

## 4. Hardware prefetchers

The core watches its own misses and fetches ahead. Intel documents four data prefetchers (Intel
ORM 3.7.2, 3.7.3), and what each needs from the program:

| Prefetcher | Works on | Needs |
|---|---|---|
| First-level, next line | ascending accesses to recently loaded data | sequential lines, increasing addresses |
| First-level, instruction-pointer stride | one load instruction that walks at a constant stride, forward or backward | a constant stride per load; it tells loads apart by the low 8 bits of their address, so in a loop larger than 256 bytes two loads can collide |
| Second-level streamer | a stream of line requests in either direction; also fetches the other line of an aligned 128-byte pair | data laid out in consecutive lines |
| Second-level data prefetch logic | regular patterns of L2 requests | accesses inside one 4 KiB page: both L2 prefetchers "prefetch only inside page boundary" |

Consequences:

- A sequential walk over a contiguous array is close to free; the prefetchers were built for it.
- A stream restarts at every 4 KiB page. Intel added a next-page prefetcher and, on recent cores,
  a last-level-cache page prefetcher (Intel ORM 2.1.1.6); 2 MiB pages make the page boundary 512
  times rarer.
- A hash table probe, a tree descent, an index array: no stride, no stream. Redwood Cove added a
  prefetcher for the narrow case of an array of pointers (Intel ORM 2.1.1.5).
- The pair-line behaviour of the streamer is why some libraries separate concurrently written data
  by 128 bytes instead of 64: see `.claude/skills/low-latency-hpc-engineering/references/memory-and-cache.md`,
  section 4.

## 5. Software prefetch

`__builtin_prefetch(address, rw, locality)` (GCC, Clang) emits the target's prefetch instruction.
`rw` is 0 for a read (the default), 1 to prepare for a write; `locality` runs from 0 (no need to
keep the line after use) to 3 (keep it in every level, the default). The address need not be valid:
a prefetch does not fault, but the expression that computes the address must be valid (`p->next`
is evaluated, so `p` must be dereferenceable). On x86 `_mm_prefetch(pointer, _MM_HINT_T0)` from
`<xmmintrin.h>` is the portable spelling, with `_MM_HINT_T0`, `_T1`, `_T2` and `_MM_HINT_NTA`.
MSVC has only the intrinsic.

What the instruction does and does not do (Intel ORM 3.7.1): it behaves like a load, except that
it retires as soon as the address is translated, and if the translation would need a page fault it
retires without fetching anything. It is a hint. Intel adds: avoid prefetching a null address.

It helps in one situation: **the address is known well before the data is needed, and the core
would not have found it by itself.** That excludes two large families:

- Sequential or constant-stride access: the hardware already does it; the extra instructions cost
  slots and can fetch lines that are never used.
- A loop of *independent* loads with a small body: the out-of-order window already contains the
  next several loads and has issued their misses.

The program is the second family, written honestly: it sums values at random indices, with and
without a prefetch `distance` iterations ahead.

```cpp
// C++20
#include <chrono>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <random>
#include <span>
#include <vector>

#if defined(__GNUC__) || defined(__clang__)
// Arguments: address, 0 = read (1 = write), locality 3 = keep in all cache levels (0 = no need to keep).
#define PREFETCH_READ(address) __builtin_prefetch((address), 0, 3)
#elif defined(_MSC_VER) && (defined(_M_X64) || defined(_M_IX86))
#include <xmmintrin.h>
#define PREFETCH_READ(address) _mm_prefetch(reinterpret_cast<const char*>(address), _MM_HINT_T0)
#else
#define PREFETCH_READ(address) static_cast<void>(address)
#endif

// The addresses come from `indices`, so the hardware prefetchers cannot guess them:
// each values[...] load is a likely cache miss once `values` is larger than the cache.
[[nodiscard]] std::uint64_t sum_indirect(std::span<const std::uint32_t> values,
                                         std::span<const std::uint32_t> indices) noexcept {
    std::uint64_t sum = 0;
    for (const std::uint32_t index : indices) {
        sum += values[index];
    }
    return sum;
}

// The index array itself is read sequentially, so the address needed `distance` iterations from now
// is known now. Ask for that line early; the loop body is otherwise unchanged.
[[nodiscard]] std::uint64_t sum_indirect_prefetch(std::span<const std::uint32_t> values,
                                                  std::span<const std::uint32_t> indices,
                                                  std::size_t distance) noexcept {
    std::uint64_t sum = 0;
    const std::size_t count = indices.size();
    for (std::size_t i = 0; i < count; ++i) {
        if (i + distance < count) {
            PREFETCH_READ(&values[indices[i + distance]]);
        }
        sum += values[indices[i]];
    }
    return sum;
}

int main() {
    constexpr std::size_t value_count = std::size_t{1} << 24U;   // 64 MiB of uint32_t
    constexpr std::size_t index_count = std::size_t{1} << 22U;
    std::vector<std::uint32_t> values(value_count);
    for (std::size_t i = 0; i < value_count; ++i) {
        values[i] = static_cast<std::uint32_t>(i * 2654435761U);
    }
    std::mt19937 generator{2026};
    std::uniform_int_distribution<std::uint32_t> pick{0, static_cast<std::uint32_t>(value_count - 1)};
    std::vector<std::uint32_t> indices(index_count);
    for (std::uint32_t& index : indices) {
        index = pick(generator);
    }

    const auto time_ns = [&](auto&& function) {
        const auto start = std::chrono::steady_clock::now();
        const std::uint64_t result = function();
        const std::chrono::duration<double, std::nano> elapsed = std::chrono::steady_clock::now() - start;
        return std::pair{result, elapsed.count() / static_cast<double>(index_count)};
    };
    const auto [plain, plain_ns] = time_ns([&] { return sum_indirect(values, indices); });
    bool ok = true;
    std::printf("no prefetch: %.2f ns/element\n", plain_ns);
    for (const std::size_t distance : {std::size_t{1}, std::size_t{4}, std::size_t{16}, std::size_t{64}}) {
        const auto [sum, ns] = time_ns([&] { return sum_indirect_prefetch(values, indices, distance); });
        ok = ok && sum == plain;
        std::printf("distance %2zu: %.2f ns/element\n", distance, ns);
    }
    std::printf("checks %s\n", ok ? "passed" : "FAILED");
    return ok ? 0 : 1;
}
```

Seven runs on Compiler Explorer hosts (three compilers): 6.6 to 14.0 ns per element without
prefetch, and between 5.9 and 16.2 ns with it at distances 1, 4, 16 and 64. Within one run the
prefetching versions were never more than about a tenth faster than the plain loop, and at distance
1 they were slower in every run. That is the expected result for this loop, and the reason the kit's
rule says not to add prefetches on a guess. Software prefetch pays when each element needs enough work
that the window does not reach the next miss (a hash join that hashes, probes and compares; batched
lookups in a tree, one level per pass over the batch), or when the address comes out of a slow
computation that finishes long before the data is used. In every case:

- tune the distance by measurement: too short and the line is not there yet, too long and it has
  been evicted or the prefetch ran past the end of the data;
- measure on the target, with the real data size, and keep the measurement with the code;
- count what it does: `perf stat -e cache-misses,L1-dcache-load-misses` before and after, and the
  latency distribution of the operation, not only its mean.

## 6. The store buffer and store-to-load forwarding

A store does not write the cache when it executes. Its address and data wait in the **store
buffer** until the instruction retires, and are written to the cache afterwards, in order. Two
consequences reach C++ code.

**Forwarding.** A load that reads what a pending store wrote takes the data straight from the store
buffer. Intel's two rules for that to work (Intel ORM 3.6.4.1, rules 41 and 42): the load must start
at the same address as the store, and its bytes must be completely contained in the store's.
Golden Cove can also forward when the store covers only part of the load, provided both start at
the same address (Intel ORM 2.4.1.1). When forwarding fails, the load
waits until the store has reached the cache.

| Case | Cost | Source |
|---|---|---|
| Store, then load of the same address and size | 4 cycles for 32 and 64-bit operands, 5 for other sizes (Skylake); 2 for general-purpose registers, 9 for vectors up to 256 bits, 11 for 512 bits (Zen 5) | Fog 11.13, 25.17 |
| Small load fully inside an earlier larger store, at an offset | 1 to 3 cycles extra (Skylake, stores of 64 bits or less); up to 28 if unaligned (Zen 5) | Fog 11.13, 25.17 |
| Load larger than the store, or covering written and unwritten bytes | about 11 cycles extra (Skylake); about 12 (Zen 5) | Fog 11.13, 25.17 |
| Blocked forward, as Intel's own estimate for its counter | 13 cycles per `LD_BLOCKS.STORE_FORWARD` event | Intel ORM, performance-monitoring chapter |

Where this hides in C++:

- **Narrow writes, then a wide read.** Filling a struct member by member (four `uint16_t`) and
  then copying, hashing or comparing it as one 64-bit word; writing a length byte and reading the
  word that contains it; bit-field updates followed by a read of the whole storage unit.
- **A value that goes through memory when it could stay in a register**: an argument passed on the
  stack, a struct returned through a hidden pointer and read back at once, a `volatile` or global
  written and re-read in a loop. Intel's rule 40 asks compilers to pass parameters in registers
  for this reason; `references/abi-and-calling-conventions.md` shows which C++ types the ABI
  sends through memory.
- **Type punning through a buffer** with different widths on the two sides (`memcpy` of 8 bytes
  into a buffer, then two 4-byte reads, forwards; the reverse does not).

A successful forward still costs 4 to 5 cycles on Skylake, so the first fix is to keep hot scalars
in locals, where they live in registers. Detect the failures on Intel with
`perf stat -e ld_blocks.store_forward` (the name appears in `perf list` on cores that have the
event), then `perf record -e ld_blocks.store_forward:pp` to find the load.

**Ordering.** The store buffer is also why a store becomes visible to other cores later than it
executes, and why `std::memory_order_seq_cst` stores cost more than relaxed ones on x86: see
`.claude/skills/cpp-lock-free-concurrency/SKILL.md`.

## 7. False sharing and true sharing

A core must own a line exclusively to write it. Two cores writing the same line take it from each
other on every write. When they write the same variable, that is **true sharing**; when they write
different variables that happen to share a line, it is **false sharing**. The cost is the same;
only false sharing is removed by layout.

```cpp
// C++20
#include <atomic>
#include <chrono>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <functional>
#include <thread>

// 64 bytes is the line size of current x86-64 cores and of most AArch64 server cores. Read the real
// value on the target (see the cache geometry program) before relying on it.
inline constexpr std::size_t cache_line_bytes = 64;

#if defined(_MSC_VER)
#pragma warning(disable : 4324)   // "structure was padded due to alignment specifier": that is the intent
#endif

struct SharedLine {
    std::atomic<std::uint64_t> first{0};
    std::atomic<std::uint64_t> second{0};   // 8 bytes after `first`: same line
};

struct SeparateLines {
    alignas(cache_line_bytes) std::atomic<std::uint64_t> first{0};
    alignas(cache_line_bytes) std::atomic<std::uint64_t> second{0};
};
static_assert(sizeof(SeparateLines) == 2 * cache_line_bytes);
static_assert(alignof(SeparateLines) == cache_line_bytes);

template <typename Counters>
[[nodiscard]] double run(Counters& counters, std::uint64_t iterations) {
    const auto work = [iterations](std::atomic<std::uint64_t>& counter) {
        for (std::uint64_t i = 0; i < iterations; ++i) {
            counter.fetch_add(1, std::memory_order_relaxed);
        }
    };
    const auto start = std::chrono::steady_clock::now();
    {
        std::jthread a{work, std::ref(counters.first)};
        std::jthread b{work, std::ref(counters.second)};
    }   // both threads joined here
    const std::chrono::duration<double, std::milli> elapsed = std::chrono::steady_clock::now() - start;
    return elapsed.count();
}

int main() {
    constexpr std::uint64_t iterations = 20'000'000;
    SharedLine shared;
    SeparateLines separate;
    const double shared_ms = run(shared, iterations);
    const double separate_ms = run(separate, iterations);
    const bool ok = shared.first == iterations && shared.second == iterations &&
                    separate.first == iterations && separate.second == iterations;
    std::printf("same line %.1f ms, separate lines %.1f ms (hardware threads: %u)\n", shared_ms, separate_ms,
                std::thread::hardware_concurrency());
    std::printf("checks %s\n", ok ? "passed" : "FAILED");
    return ok ? 0 : 1;
}
```

Read the result with care. On a Compiler Explorer host the two cases were within noise of each
other, and sometimes reversed, because the sandbox offered two hardware threads that may be the two
hyper-threads of one core: those share one first-level cache, so no line travels between them. The
effect appears when the two threads run on different cores. Pin them
(`taskset -c 0,2 ./app` with CPUs of two different cores, see `references/thread-placement.md`) and
prove it with the tool made for the purpose:

```bash
# not executed here; options from perf-c2c(1). Needs a CPU and kernel with memory-access sampling.
perf c2c record -- ./app
perf c2c report --stats            # totals: look at the HITM counts
perf c2c report                    # per cache line: offsets written, and by which code
```

A HITM is a load that found the line modified in another core's cache. `perf c2c report` lists the
lines with the most HITMs and, for each, the offsets inside the line and the functions that touched
them: two offsets written by different threads is false sharing; one offset is true sharing. Intel
gives the same procedure with a worked example (Intel ORM 3.11.5).

Rules:

- **Per-thread data that is written often gets its own line**: counters, queue head and tail
  indices, the `size` of a per-thread buffer. `alignas(64)` on the object, and check `sizeof`.
- **`std::hardware_destructive_interference_size`** (C++17, `<new>`) is the implementation's
  compile-time constant for this purpose: 64 on x86-64 with GCC 16.2, Clang 23.1 (libstdc++ and
  libc++) and MSVC 19.51, as the first program printed. It is not a measurement of the machine the
  program runs on, and a type whose layout uses it changes when the constant does. Many code bases
  write the number and assert it at start-up against `sysconf(_SC_LEVEL1_DCACHE_LINESIZE)`.
- **Padding has a price**: one line per object. Pad the few objects that are written from
  different threads, not every struct.
- **True sharing has no layout fix.** Write less often (batch and publish), give each thread its
  own shard and combine on read, or pass ownership instead of sharing. A lock is one shared line
  too: its owner field is written by every thread that takes it.
- **Read-mostly data next to write-heavy data** is false sharing for the readers. Separate
  configuration that every thread reads from statistics that one thread writes.

## 8. Address translation: TLB, page walks, page size

Every access translates a virtual address. The TLB caches translations; a miss in both TLB levels
starts a page walk through the page tables: four levels on x86-64, five when 5-level paging is in
use (which raises the virtual address space from 256 TiB to 128 PiB; kernel documentation,
"5-level paging").

| Core | First-level data TLB | Second-level TLB | Walks in parallel | Source |
|---|---|---|---|---|
| Intel Skylake client | 64 entries for 4 KiB pages, 32 for 2 MiB/4 MiB, 4 for 1 GiB | 1,536 entries shared by 4 KiB and 2 MiB/4 MiB pages; 16 for 1 GiB | 2 | Intel ORM, table 2-17, 2.7.3 |
| Intel Ice Lake client | 64 (4 KiB), 32 (2 MiB/4 MiB), 8 (1 GiB) for loads | 2,048 entries for all page sizes (1,024 usable by 2 MiB/4 MiB pages, the other 1,024 by 1 GiB pages) | not stated | Intel ORM, table 2-10 |
| Intel Golden Cove | 96 entries for 4 KiB pages (loads) | not restated | 4 | Intel ORM 2.4.1.1 |
| AMD Zen 5 | 96 entries; 64-entry instruction TLB | 4,096 entries for data ("everything but 1G"); 2,048 for instructions | not stated | AMD HC2024 |

**Reach** is entries times page size. 2,048 entries of 4 KiB cover 8 MiB; the same entries with
2 MiB pages cover 4 GiB. A working set beyond the reach pays a walk on a growing share of accesses,
and a walk is several memory references of its own. A miss in the first-level data TLB that hits the
second level costs 7 cycles on the Intel cores the manual describes; a full walk "varies depending on
the location of the page table entries" (Intel ORM).

- **Measure it**: `perf stat -d -d ./app` adds the dTLB and iTLB events; `perf stat -e
  dTLB-load-misses,dTLB-store-misses,iTLB-load-misses ./app` names them.
- **The fix is larger pages or a smaller footprint.** How to get huge pages, and why explicit
  huge pages are preferred over transparent ones on a latency path, is in
  `.claude/skills/cpp-memory-allocators/references/os-memory.md`.
- **The base page size is not 4 KiB everywhere.** x86-64 uses 4 KiB; the AArch64 Linux kernel
  documentation describes configurations with 4 KiB and with 64 KiB pages. Never hard-code 4096:
  ask `sysconf(_SC_PAGESIZE)`.
- **Code has a TLB too.** A large, scattered hot path misses the instruction TLB; this is one of
  the things profile-guided layout fixes.

## 9. NUMA in one paragraph

Memory belongs to a node; a core reaches its own node's memory faster than another node's. Linux
places a page on the node of the thread that first writes it, so the thread that will use the
memory must be pinned before it touches it. The calls and commands are in
`.claude/skills/cpp-memory-allocators/references/os-memory.md`; the pinning code is in
`references/thread-placement.md`. The pointer-chase program above, run once with
`numactl --cpunodebind=0 --membind=0` and once with `--membind=1`, gives the local and remote
latency of the machine.

## 10. The numbers, and how to read them on the target

| Quantity | Value and the core it holds for | Source | Read or measure on the target |
|---|---|---|---|
| Line size | 64 B on the x86-64 cores above | Intel ORM table 2-16; AMD HC2024 | `getconf LEVEL1_DCACHE_LINESIZE`; `cat /sys/devices/system/cpu/cpu0/cache/index0/coherency_line_size` |
| Cache sizes, ways, sharing | section 1 | Intel ORM; AMD HC2024 | `lscpu -C`; the files under `/sys/devices/system/cpu/cpu0/cache/index*/` |
| L1d, L2, L3 latency | 4, 12, 44 cycles (Skylake client, fastest case) | Intel ORM table 2-16 | the pointer-chase program at sizes inside each level |
| DRAM latency, local and remote | not in a vendor table | none | the pointer-chase program at a size far above L3, under `numactl --membind` |
| Outstanding misses | 16 fill buffers, 48 L2 miss-queue entries (Golden Cove) | Intel ORM 2.4 | compare independent and dependent miss loops (sections 3 and 5) |
| Store forwarding | section 6 | Fog 11.13, 25.17 | `perf stat -e ld_blocks.store_forward` (Intel) |
| 4K aliasing | 5 cycles on the load | Intel ORM 15.8 | `perf stat -e ld_blocks_partial.address_alias` (Intel) |
| Page-split load | 5 cycles from Skylake, 100 before | Intel ORM 2.7.3 | align the data; count with the core's split-load event from `perf list` |
| TLB entries | section 8 | Intel ORM; AMD HC2024 | the vendor's manual for the exact core; misses with `perf stat -d -d` |
| Second-level TLB hit | 7 cycles (Intel) | Intel ORM | `perf stat -e dTLB-load-misses` with and without huge pages |
| False sharing | no fixed cost: one line transfer per write | Intel ORM 3.11.5 | `perf c2c record`, `perf c2c report` |

```bash
# read-only, not executed here; options from lscpu(1), getconf(1), numactl(8), perf-stat(1)
lscpu -C                                   # one line per cache: size, ways, line size, sharing
getconf -a | grep -i cache                 # what glibc reports
numactl --hardware                         # nodes, their CPUs and memory, distances
perf stat -d -d ./app                      # L1, LLC, dTLB and iTLB counters for one run
```

## 11. Review checklist

- Is the hot data contiguous and walked in address order? If not, is the next address known early
  (independent) or produced by the previous load (dependent)?
- Does anything walk several page-aligned buffers in step, or a matrix whose row length is a
  multiple of 4 KiB?
- Which objects are written by more than one thread, and which of them share a line? Is there a
  `perf c2c` report, or only a belief?
- Is `alignas(64)` applied to the objects that need it, with a `static_assert` on size, and not
  sprayed over everything?
- Does a hot path write narrow fields and read them back wide, or pass a struct through memory?
- Is every software prefetch backed by a before-and-after measurement at the production data size,
  with the distance recorded?
- Are non-temporal stores used only for data larger than the cache that is not read back?
- Is the working set inside the TLB reach, and if not, was a huge-page run measured?
- Does the code assume a 4 KiB page or a 64-byte line without checking?

## Sources

- Intel, *Optimization Reference Manual*, volume 1, 248966-051US, October 2026: sections 2.1.1.5,
  2.1.1.6, 2.4, 2.4.1.1, 2.5 (table 2-10), 2.6.1.1, 2.6.1.2, 2.7.3 (tables 2-16, 2-17), 3.6.3, 3.6.4,
  3.6.7, 3.6.9 to 3.6.11, 3.7.1 to 3.7.3, 3.11.5, 15.8, and the performance-monitoring chapter
  (`LD_BLOCKS.STORE_FORWARD`). https://cdrdv2.intel.com/v1/dl/getContent/671488
- Agner Fog, *The microarchitecture of Intel, AMD, and VIA CPUs*, 2026-05-23: sections 11.12, 11.13,
  25.17. https://www.agner.org/optimize/microarchitecture.pdf
- B. Cohen, M. Subramony, "Next Generation Zen 5 Core", Hot Chips 2024.
- GCC 16 manual, "Other Built-in Functions" (`__builtin_prefetch`).
- Intel SDM volume 2, PREFETCHh, read at https://www.felixcloutier.com/x86/prefetchh.
- Linux kernel documentation: "5-level paging" (docs.kernel.org/arch/x86/x86_64/5level-paging.html);
  `Documentation/ABI/testing/sysfs-devices-system-cpu` (cache attributes).
- Linux kernel documentation, "Memory Layout on AArch64 Linux" (docs.kernel.org/arch/arm64/memory.html).
- glibc manual, "Hardware Capability Tunables" (`glibc.cpu.x86_non_temporal_threshold`).
- cppreference: `std::hardware_destructive_interference_size`.
- `perf-c2c(1)`, `perf-stat(1)`, `lscpu(1)`, `numactl(8)`, `sysconf(3)` (man7.org).
