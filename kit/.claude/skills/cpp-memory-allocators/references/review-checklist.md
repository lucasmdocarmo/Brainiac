# Review checklist: allocation regressions, leaks and fragmentation

What to check when reviewing code that allocates on or near a hot path, and how to tell the three
causes of growing memory apart. The program was compiled and run on GCC 16.2 and Clang 23.1 (libstdc++
and libc++) on Linux with glibc; `mallinfo2` and `malloc_trim` are glibc interfaces, so on other
platforms only its empty fallback is built (compiled on MSVC 19.51). It is not meant to run under ASan:
the sanitizer replaces `malloc`, `mallinfo2` then does not describe the allocator in use, and the
program's assertions fail (observed on both compilers). Checked on 2026-11-26.

## 1. Reviewing a change for allocations

Read the diff for these, in the functions on the stated hot path and everything they call:

| Look for | Why | Ask for |
|---|---|---|
| a `std::string` built, concatenated, returned by value or passed where a `const std::string&` is expected from a literal | allocates beyond the small buffer (15 or 22 characters, by library) | `std::string_view` parameters; a preallocated buffer with `std::format_to` or `std::to_chars` |
| `push_back`, `emplace_back`, `insert` on a container without a preceding `reserve` | growth reallocates and moves | `reserve` at start-up; a fixed-capacity container |
| `std::function` created or copied | may allocate, depending on the target and the library | a template parameter, a function pointer, or (C++26) `std::function_ref` |
| `std::make_shared`, `std::shared_ptr<T>(new T)`, `shared_ptr` copies | one or two allocations; atomic count updates | a single owner; a pool; passing `const T&` |
| `std::map`, `std::set`, `std::list`, `std::unordered_map` insertions | one node allocation per element | a flat or preallocated structure; a `pmr` container on a pool |
| `throw` | allocates the exception object; unwinding is slow | an error code or `std::expected` (C++23) on the hot path, if the repo's error strategy allows it |
| stream formatting, `std::to_string`, `std::regex`, logging that formats eagerly | strings and locale machinery | format into a preallocated buffer; defer formatting to another thread |
| `new`, `malloc`, `std::make_unique` | direct allocation | a pool or an arena |
| a lambda captured into a type-erased callback | the capture may not fit the small buffer | check the capture size against the library's limit; capture a pointer to state |
| a `pmr` container constructed without a resource, or copied | silently uses the default resource | pass the resource; test with the null default resource |

Then ask for the proof, not the argument:

- a test that wraps the hot function in a counting `operator new` or a counting memory resource and
  asserts zero (`references/allocation-cost-and-detection.md`, section 3);
- a `heaptrack` diff of the benchmark before and after the change (`heaptrack_print --diff`);
- `perf stat -e page-faults` over the steady state of the benchmark, before and after.

## 2. Reviewing a custom allocator

- Where do the bytes come from, and what returns them? Is every block freed with the same function,
  size and alignment it was allocated with?
- Is alignment handled for every type that can be passed, including over-aligned ones?
- Is every object created by placement new or `construct_at` and destroyed before its storage is
  reused? Who runs destructors when an arena is reset?
- Is the arithmetic on sizes overflow-safe, and does any bounds check form a pointer outside its
  block?
- What happens at exhaustion, and is that path tested?
- Which threads may call it? Is that asserted? What happens when an object is freed on another thread
  than the one that allocated it?
- Does a resource or buffer outlive everything that uses it, including containers returned or stored
  elsewhere?
- Can ASan still see a use after free (poisoning, or a pass-through build mode)?
- Is there a measurement, as a latency distribution and a memory figure, that justifies it over the
  standard resource or the general allocator?

## 3. Memory that grows: leak, retention or fragmentation

Three different causes look the same on a dashboard. Read two numbers together: the bytes the program
holds (from the allocator's statistics) and the resident set size (from the kernel).

| Bytes held by the program | Resident set size | Diagnosis | Confirm with | Typical fix |
|---|---|---|---|---|
| grows without bound | grows with it | a leak: memory no longer reachable | LeakSanitizer at exit; `heaptrack_print -l` | fix ownership: a missing `delete`, a `shared_ptr` cycle (break it with `weak_ptr`), a missing free across a C boundary |
| grows without bound | grows with it | retention: still reachable, never used again (a cache, a map of sessions, a queue that only grows) | LeakSanitizer finds nothing; heaptrack shows the allocation site growing over time | a bound, an eviction policy, back-pressure |
| flat, or returns to its base after load | stays high, or creeps up over days | fragmentation, or memory the allocator keeps for reuse | allocator statistics show a large free total inside the heap; the experiment below | separate lifetimes (arenas per request, pools per type), a different allocator or decay setting, `malloc_trim` |
| flat | flat, but far above what the data needs | overhead: size-class rounding, per-thread caches, many arenas | allocator statistics per size class and per arena | fewer arenas or smaller caches; better-fitting sizes |

The numbers, per allocator:

- **glibc**: `mallinfo2()` (glibc 2.33 or later; `mallinfo` has `int` fields that overflow):
  `uordblks` is the bytes in use, `fordblks` the bytes free inside the heap, `hblkhd` the bytes in
  blocks served by `mmap`, `arena` the non-mmapped total. `malloc_info(0, stream)` writes an XML
  report per arena.
- **jemalloc**: `stats.allocated`, `stats.active`, `stats.resident`, `stats.retained` after writing
  to `epoch`. A wide gap between allocated and active is fragmentation inside pages; between active
  and resident, pages waiting to be purged.
- **mimalloc**: `MIMALLOC_SHOW_STATS=1`. **TCMalloc**: `MallocExtension`.
- **The kernel's view**: the second field of `/proc/<pid>/statm` is the resident set in pages;
  `/proc/<pid>/smaps` breaks it down per mapping.

Read the statistics of the allocator that is in use: with a replacement allocator loaded, the glibc
manual says `mallinfo2` returns incorrect statistics.

The program makes fragmentation visible: it allocates 32768 blocks of 1 KiB, frees fifteen of every
sixteen, and prints both numbers at each step.

```cpp
// C++17
// Linux with glibc 2.33 or later: tell a leak from fragmentation by reading two numbers
// together, the bytes the program holds (from the allocator) and the resident set size
// (from the kernel).
#include <cassert>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <vector>

#if defined(__GLIBC__) && defined(__GLIBC_PREREQ)
#if __GLIBC_PREREQ(2, 33)
#define HAVE_MALLINFO2 1
#endif
#endif

#if defined(HAVE_MALLINFO2)
#include <malloc.h>
#include <unistd.h>

struct Sample {
    std::size_t in_use;     // bytes in blocks the program has not freed (main heap and mmapped blocks)
    std::size_t free_held;  // bytes the allocator keeps in free blocks
    std::size_t resident;   // resident set size of the process
};

Sample sample() {
    const struct mallinfo2 info = mallinfo2();
    Sample result{info.uordblks + info.hblkhd, info.fordblks, 0};
    // /proc/self/statm: sizes in pages; the second field is the resident set.
    if (std::FILE* const statm = std::fopen("/proc/self/statm", "r")) {
        unsigned long total = 0;
        unsigned long resident = 0;
        if (std::fscanf(statm, "%lu %lu", &total, &resident) == 2) {
            result.resident = resident * static_cast<std::size_t>(sysconf(_SC_PAGESIZE));
        }
        std::fclose(statm);
    }
    return result;
}

void print(const char* label, const Sample& s) {
    std::printf("%-22s in use %8zu KiB   free in heap %8zu KiB   RSS %8zu KiB\n", label,
                s.in_use / 1024, s.free_held / 1024, s.resident / 1024);
}

int main() {
    constexpr std::size_t count = 32768;
    constexpr std::size_t block = 1024;
    std::vector<void*> blocks(count, nullptr);

    const Sample start = sample();
    print("start", start);

    for (void*& pointer : blocks) {
        pointer = std::malloc(block);
        if (pointer == nullptr) {           // a run-time condition, not a bug: not an assert
            return 1;
        }
        *static_cast<char*>(pointer) = 1;   // touch it, so the page is resident
    }
    const Sample peak = sample();
    print("peak", peak);

    // Free 15 blocks out of every 16. The survivors are spread over the whole heap, so the
    // heap cannot shrink from its top, and free() alone returns nothing to the kernel.
    for (std::size_t i = 0; i < count; ++i) {
        if (i % 16 != 0) {
            std::free(blocks[i]);
            blocks[i] = nullptr;
        }
    }
    const Sample fragmented = sample();
    print("after freeing 15/16", fragmented);

    // This is not a leak: the program holds about 1/16 of the peak. It is fragmentation: the
    // freed bytes are still inside the heap, and the resident set has not gone down with them.
    assert(fragmented.in_use - start.in_use < (peak.in_use - start.in_use) / 8);
    assert(fragmented.free_held > (peak.in_use - start.in_use) / 2);
    assert(fragmented.resident - start.resident > (peak.resident - start.resident) / 2);

    // malloc_trim gives the whole free pages between the survivors back to the kernel.
    malloc_trim(0);
    print("after malloc_trim(0)", sample());

    for (void* const pointer : blocks) {
        std::free(pointer);
    }
}
#else
int main() {}   // mallinfo2 and malloc_trim are glibc interfaces
#endif
```

Output on the Compiler Explorer host (glibc, x86-64, GCC 16.2 build, 2026-11-26):

```text
start                  in use      332 KiB   free in heap       59 KiB   RSS     3848 KiB
peak                   in use    33617 KiB   free in heap       38 KiB   RSS    37260 KiB
after freeing 15/16    in use     2424 KiB   free in heap    31231 KiB   RSS    37260 KiB
after malloc_trim(0)   in use     2424 KiB   free in heap    31195 KiB   RSS    14228 KiB
```

The program holds 2.4 MiB and the process occupies 37 MiB: nothing leaked, and the memory is not coming
back by itself, because glibc trims the heap only from its top and the survivors are spread over it.
`malloc_trim(0)` returns the free pages between them (since glibc 2.8 it releases whole free pages in
all arenas); what remains above the in-use figure is the pages the survivors pin. A service that calls
`malloc_trim` periodically is treating the symptom; grouping allocations by lifetime removes the cause.

## 4. Soak tests

Fragmentation and retention do not show in a short benchmark.

- **Duration and load.** Run for hours with a load generator that replays production traffic shape,
  including its bursts, connection churn and idle periods. Include at least one cycle of everything
  periodic (reconnects, snapshot rebuilds, log rotation, end-of-day jobs).
- **Record over time**, at a fixed interval: resident set size, the allocator's in-use and free
  totals, the number of live objects of the main types if the code can report it, and the latency
  histogram (p50, p99, p99.9, p99.99, maximum) per interval.
- **Pass criteria, written before the run**: after warm-up, in-use bytes at equal load are flat; the
  resident set size reaches a plateau; the latency percentiles of the last hour match those of the
  first hour after warm-up.
- **When it fails**: bytes in use growing means a leak or retention. Take two heap profiles some
  time apart (`heaptrack`, or jemalloc's `prof.dump`) and diff them: the growing allocation site is
  the answer. Resident size growing while bytes in use are flat means fragmentation or allocator
  retention: read the allocator statistics, then try the same run with another allocator or decay
  setting to confirm.
- **Run the leak check too**: the same scenario, shorter, under ASan with LeakSanitizer, and under
  Valgrind Massif (`--pages-as-heap=yes` to count every mapped page) when the growth is outside
  `malloc`, such as direct `mmap` calls.
- **A debug allocator changes what you measure.** Sanitizer and Valgrind runs find the bug; the
  numbers that decide pass or fail come from the production build with the production allocator.

## Sources

Retrieved 2026-11-26.

- Linux man-pages, `https://man7.org/linux/man-pages/`: `man3/mallinfo.3.html`,
  `man3/malloc_trim.3.html`, `man3/malloc_info.3.html`, `man3/mallopt.3.html`,
  `man5/proc_pid_smaps.5.html`.
- glibc manual: `https://sourceware.org/glibc/manual/latest/html_node/The-GNU-Allocator.html`,
  `Replacing-malloc.html`.
- jemalloc manual page: `https://jemalloc.net/jemalloc.3.html`.
- heaptrack: `https://github.com/KDE/heaptrack`.
- LeakSanitizer: `https://clang.llvm.org/docs/LeakSanitizer.html`.
- Valgrind Massif: `https://valgrind.org/docs/manual/ms-manual.html`.
