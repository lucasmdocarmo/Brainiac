# False sharing

Two threads write two different variables that sit on the same cache line. There is no data race
and the program is correct, but each write forces the line to move to the writing core, so the two
threads run as if they shared one variable. It is the most common reason a "lock-free" design does
not scale, and it is invisible in the source.

## Contents

1. The mechanism, and a program that shows it
2. `alignas` and what to pad
3. `std::hardware_destructive_interference_size` and why a fixed constant is safer
4. Finding it with `perf c2c`
5. Fixes, in order of preference
6. Sources

## 1. The mechanism, and a program that shows it

A core must hold a cache line in exclusive state to write it. When another core wrote the line
last, the line has to be fetched from that core's cache in modified state. `perf` calls such a load
a HITM ("hit in a modified cacheline"). Every transfer stalls the requesting core for much longer
than the instruction itself takes. With false sharing the transfers happen on every write although
the threads never touch each other's data.

```cpp
// C++17: two counters, each written by its own thread, first on one cache line, then on two
#include <atomic>
#include <chrono>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <thread>

#ifdef _MSC_VER
#pragma warning(disable : 4324)  // padding from alignas is intended
#endif

inline constexpr std::size_t cache_line = 64;  // a fixed project constant (see the text)

struct Shared {  // both counters on one line
    std::atomic<std::uint64_t> first{0};
    std::atomic<std::uint64_t> second{0};
};
struct Separated {  // one line each; alignas also rounds sizeof up to a multiple of the alignment
    alignas(cache_line) std::atomic<std::uint64_t> first{0};
    alignas(cache_line) std::atomic<std::uint64_t> second{0};
};
static_assert(sizeof(Shared) == 16);
static_assert(alignof(Separated) == cache_line && sizeof(Separated) == 2 * cache_line);

template <class Counters>
[[nodiscard]] std::chrono::microseconds run(Counters& counters, std::uint64_t iterations) {
    const auto start = std::chrono::steady_clock::now();
    std::thread other([&counters, iterations] {
        for (std::uint64_t i = 0; i < iterations; ++i) {
            counters.second.fetch_add(1, std::memory_order_relaxed);
        }
    });
    for (std::uint64_t i = 0; i < iterations; ++i) {
        counters.first.fetch_add(1, std::memory_order_relaxed);
    }
    other.join();
    return std::chrono::duration_cast<std::chrono::microseconds>(std::chrono::steady_clock::now() - start);
}

int main() {
    constexpr std::uint64_t iterations = 2000000;
    Shared shared;
    Separated separated;
    const auto shared_time = run(shared, iterations);
    const auto separated_time = run(separated, iterations);
    std::printf("one line: %lld us, two lines: %lld us\n", static_cast<long long>(shared_time.count()),
                static_cast<long long>(separated_time.count()));
    return shared.first.load() == iterations && separated.second.load() == iterations ? 0 : 1;
}
```

Compiled as C++17 on GCC 16.2, Clang 23.1 and MSVC 19.51; run on GCC and Clang, also under
`-fsanitize=thread`. The program prints two durations and asserts nothing about them: the ratio
depends on the machine, and whether the two threads run on different cores at all. One run on
Compiler Explorer's two-core x86-64 host (GCC 16.2, `-O2`, 2026-11-26) printed `one line: 30238 us,
two lines: 4501 us`; under ThreadSanitizer the two were equal, because the instrumentation dominates.
Treat that as an illustration, run it on the target, and use `perf c2c` (section 4) for the real
answer.

## 2. `alignas` and what to pad

- `alignas(N)` on a member starts that member at a multiple of `N` and raises the alignment of the
  class to at least `N`; `sizeof` the class is then a multiple of `N`, so the tail is padded too
  and the next object in an array starts on a fresh line.
- Group by writer, not by variable. Fields written by the same thread belong together on one line
  (the SPSC ring in `queues.md` keeps the producer's counter and its cached copy of the consumer's
  counter side by side). Put the alignment on the first field of each group.
- Read-only fields can share lines freely with each other. Keep them off lines that are written.
- Objects of an over-aligned class allocated with `new` are correctly aligned from C++17 on. In
  C++11 and C++14 plain `new` ignores the extra alignment.
- Per-thread slots in an array (`std::array<Slot, threads>`): align the slot type, as the hazard
  pointer and epoch slots in `reclamation.md` do.
- Heap neighbours: two small objects allocated one after the other can land on one line. If each
  is written by a different thread, give the type cache-line alignment.
- MSVC at `/W4` reports C4324 ("structure was padded due to alignment specifier") for such types.
  The padding is the purpose; the examples in this skill disable that warning in the file.

Padding costs memory and cache capacity: an 8-byte counter padded to 64 bytes uses eight times the
space. Pad what is written by different threads at a high rate, not everything.

## 3. `std::hardware_destructive_interference_size` and why a fixed constant is safer

C++17 defines two constants in `<new>` (feature-test macro `__cpp_lib_hardware_interference_size`):

- `std::hardware_destructive_interference_size`: the minimum offset between two objects to avoid
  false sharing.
- `std::hardware_constructive_interference_size`: the maximum size of memory that is likely to
  share one line (for data you *want* together).

Values printed on Compiler Explorer on 2026-11-26:

| Compiler and library | Target | Destructive | Constructive |
|---|---|---|---|
| GCC 16.2, libstdc++ | x86-64 | 64 | 64 |
| Clang 23.1 with libstdc++ 15, and with libc++ 23 | x86-64 | 64 | 64 |
| GCC 16.2, libstdc++ | AArch64 | 256 | 64 |

The catch is that the value is a property of the *compilation*, not of the machine the program
runs on, and it can change. GCC says so when the constant is used in a header (`-Winterference-size`,
on by default):

```
warning: use of 'std::hardware_destructive_interference_size' [-Winterference-size]
note: its value can vary between compiler versions or with different '-mtune' or '-mcpu' flags
note: if this use is part of a public ABI, change it to instead use a constant variable you define
note: the default value for the current CPU tuning is 64 bytes
note: you can stabilize this value with '--param hardware_destructive_interference_size=64', or
      disable this warning with '-Wno-interference-size'
```

(Diagnostic of GCC 16.2 for `struct alignas(std::hardware_destructive_interference_size)` in an
included header, x86-64, re-checked 2026-11-30; Clang 23.1 gives no warning for the same code.) If two translation units, or a
library and its user, are built with different tuning flags, they disagree about the size and
layout of the type: a one-definition-rule violation with no diagnostic.

Rules:

- **In a header, or in any type whose layout crosses a library boundary, use a constant the project
  defines** (`inline constexpr std::size_t cache_line = 64;`), chosen per target architecture. This
  is what GCC's note recommends and what every example in this skill does.
- Use the standard constant only inside one translation unit, for a type that never leaves it.
- 64 bytes is the line size of current x86-64 processors. It is not universal: GCC's choice of 256
  for AArch64 covers processors with larger lines, and adjacent-line prefetching can make two
  neighbouring lines interfere. `perf c2c report --double-cl` detects that case. When in doubt on a
  target, measure with two sizes.

## 4. Finding it with `perf c2c`

`perf c2c` ("cache to cache") samples loads and stores with their data addresses and reports the
cache lines where HITM events happen, with the code and the offsets within the line. It needs
hardware support: on Intel it uses load-latency and precise-store events; on AMD it uses IBS (in
the kernel's perf since Linux 6.1; the manual says it is not supported on Zen 3); on Arm64 it uses
SPE. It usually needs elevated privileges; the user runs these commands.

```bash
# Record. Options before "--" belong to perf c2c, options after it to perf record.
perf c2c record --all-user -- -g ./app args      # one program, user space only, with call graphs
perf c2c record -- -g -a sleep 10                # whole system for 10 seconds

# Report.
perf c2c report --stdio                          # text report of perf.data
perf c2c report --stdio -c pid,iaddr             # group each line's accesses by process and code address
perf c2c report --stdio --double-cl              # treat pairs of adjacent lines as one
perf c2c report --stdio -d lcl                   # sort by local HITM (rmt, lcl, tot or peer)
```

How to read the report:

1. **"Shared Data Cache Line Table"**: one row per cache line, most expensive first. Look at the
   HITM columns: `Rmt` (the modified copy was on another NUMA node, the most expensive kind) and
   `Lcl` (on another core of the same node). The store columns show how many stores hit or missed
   L1. A line near the top with many HITMs is contended.
2. **"Shared Cache Line Distribution Pareto"**: for each of those lines, one row per *offset within
   the line* and code address, with the share of HITMs, the share of stores, the symbol and source
   line, and the number of CPUs involved.
3. Decide which kind of sharing it is:
   - Different offsets, written by different threads: **false sharing**. Separate them (section 5).
   - The same offset from several threads: **true sharing**. Padding will not help; the design must
     change (shard the variable, batch the updates, make one thread the only writer).
4. Fix, record again, and check that the line has left the table. Then check the latency
   percentiles of the application: the purpose is the tail, not the report.

On Arm64 the report defaults to the `peer` display instead of total HITMs (perf-c2c manual, `-d`).

A cheap first signal, before `perf c2c`: throughput that stops improving or drops as threads are
added, while `perf stat -d` shows L1 data-cache misses rising with the thread count.

## 5. Fixes, in order of preference

1. **Stop sharing.** Give each thread its own counter or buffer and combine on read.
2. **One writer per line.** Group fields by the thread that writes them.
3. **Pad** with `alignas` on a project constant.
4. **Write less often.** Accumulate locally and publish every N events; cache the other side's
   value (the cached indices of the SPSC ring).

## 6. Sources

- perf-c2c(1) (man7.org and `tools/perf/Documentation/perf-c2c.txt` in the kernel tree); J. Mario,
  "C2C - False Sharing Detection in Linux Perf" (joemario.github.io/blog/2016/09/01/c2c-blog/),
  which the manual page refers to, for the meaning of HITM and remote against local.
- cppreference, `std::hardware_destructive_interference_size`.
- GCC 16.2 diagnostics for `-Winterference-size` and values, observed on Compiler Explorer.
