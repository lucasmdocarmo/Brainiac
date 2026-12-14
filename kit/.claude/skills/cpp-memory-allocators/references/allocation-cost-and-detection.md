# Allocation cost and how to find hidden allocations

Why a call to `malloc` or `operator new` does not belong on a hot path, which library operations
allocate without saying so, and the tools that prove where allocations come from. Sources are listed at
the end; everything was checked on 2026-11-26. The program in section 3 was compiled and run on GCC 16.2
(libstdc++ 16), Clang 23.1 (libstdc++ 15 and libc++ 23) and MSVC 19.51, and under ASan and UBSan on GCC
and Clang.

## 1. What an allocation costs

The cost has a fixed part and a part with no upper bound. The second part is the reason for the rule.

| Step | When it happens | Why it is slow or unbounded |
|---|---|---|
| Fast path | the size has a cached free block for this thread or CPU | a few loads and stores, no lock: this is what a benchmark usually measures |
| Refill or flush of the cache | the cache is empty on allocation or full on deallocation | takes a lock on a shared structure; other threads may hold it |
| Growing the heap | no free block of the size is left | a system call (`brk` or `mmap`) |
| First touch of new memory | the first write to each new page | a page fault: the kernel finds and zeroes a physical page |
| Returning memory | the allocator decides to trim or purge | a system call (`munmap`, `madvise`), and later page faults when the range is used again |
| Cross-thread free | a block is freed by another thread than the one that allocated it | the block must travel back to its owner's structures: shared state, cache-line transfers |
| Cache and TLB misses | the block is cold | the metadata and the block itself are not in cache; a new page needs a TLB entry |

What the documentation of the default allocators says:

- **glibc** (Linux). Its `malloc` derives from ptmalloc. It keeps several memory areas called
  arenas so that threads can allocate at the same time; more arenas mean less contention and more
  memory. Requests above the mmap threshold (131072 bytes by default, adjusted while the program
  runs unless it is set explicitly) are served by `mmap` and returned to the system on `free`. A
  per-thread cache serves small requests without a lock: the manual for the current release gives a
  maximum cached request of 1032 bytes on 64-bit systems and 16 blocks per size by default
  (tunables `glibc.malloc.tcache_max` and `glibc.malloc.tcache_count`). These numbers changed between
  releases: read the manual of the glibc you deploy on.
- **The heap is trimmed only from its top.** `free` returns memory with `sbrk` when the free space
  at the top of the heap exceeds `M_TRIM_THRESHOLD` (128 KiB by default). A live block near the top
  pins everything below it. See `references/review-checklist.md`.

Page faults are easy to see. The program in `references/os-memory.md` maps 16 MiB and counts faults
with `getrusage`: on the Compiler Explorer host (Linux, transparent huge pages available) the first
write pass took 8 faults, one per 2 MiB, and 520 under ASan; the second pass took none. With 4 KiB
pages and no huge pages the same region is 4096 faults.

TLB reach is the number of TLB entries times the page size. The kernel's huge page documentation calls
the TLB a scarce resource for this reason: a working set larger than the reach pays a page-table walk
on access. Measure it, do not assume it: `perf stat -e dTLB-load-misses,dTLB-store-misses ./app`.

**The rule that follows.** A latency-critical path performs no allocation and no deallocation in
steady state. Everything is sized at start-up, or comes from an arena or a pool whose slow path cannot
run during the critical section. An allocator that is fast on average does not help: the tail is made
by the refill, the system call and the page fault.

## 2. Operations that allocate without saying so

The standard says little here: almost all of it is implementation behaviour, so it differs between
libraries and can change with a version. The table is a measurement made with the program in section
3 (calls to `operator new`), on x86-64, 2026-11-26.

| Operation | libstdc++ 16 (GCC 16.2) | libc++ 23 (Clang 23.1) | MSVC STL (19.51) |
|---|---|---|---|
| `sizeof(std::string)` | 32 | 24 | 32 |
| Longest `std::string` stored in the object (`char`) | 15 | 22 | 15 |
| `std::function<int()>`: largest trivially copyable capture stored in the object | 16 bytes | 24 bytes | 48 bytes |
| `std::any`: largest value stored in the object | 8 bytes (one pointer) | 24 bytes (three pointers) | 56 bytes if trivially copyable, 48 otherwise |
| `std::make_shared<T>()` | 1 | 1 | 1 |
| `std::shared_ptr<T>(new T)` | 2 | 2 | 2 |
| `std::vector<int>`: 1000 `push_back` without `reserve` | 11 | 11 | 18 |
| `std::list<int>` / `std::map<int,int>`: 100 insertions | 100 / 100 | 100 / 100 | 101 / 101 |
| `std::unordered_map<int,int>`: 100 insertions | 104 | 107 | 104 |
| `std::ostringstream` with a short text | 0 | 0 | 1 |

Reading the table:

- **`std::string`.** The small buffer sizes come from the library sources: libstdc++
  `_S_local_capacity = 15 / sizeof(_CharT)`; libc++ `__min_cap` derived from the 24-byte layout; MSVC
  `_BUF_SIZE = 16 / sizeof(value_type)`. One character more allocates. The old libstdc++ string ABI
  (`_GLIBCXX_USE_CXX11_ABI=0`, still selectable) is a different, reference-counted implementation:
  check which one the build uses before relying on 15. Concatenation with `+`, `std::to_string`,
  `substr` and passing a `const char*` to a `const std::string&` parameter each build a new string.
- **`std::function`.** libstdc++ stores the target in the object only when it is trivially copyable
  and fits in two pointers (`__stored_locally` in `bits/std_function.h`). A lambda that captures a
  `std::string` or a `std::shared_ptr` therefore always allocates there, whatever its size. The
  limits of the other two libraries in the table are measured for trivially copyable captures only.
  C++26 `std::function_ref` owns nothing and never allocates; a template parameter is the other
  allocation-free choice.
- **`std::any`.** The MSVC figures come from `_Any_trivial_space_size` and `_Any_small_space_size`
  in `stl/inc/any` and were confirmed by counting calls on 19.51; the small form also requires a
  `noexcept` move constructor and an alignment no larger than `alignof(std::max_align_t)`.
- **`std::shared_ptr`.** The control block is a second allocation unless `make_shared` or
  `allocate_shared` joins it with the object. Copying a `shared_ptr` does not allocate, but it
  writes the reference count atomically.
- **`std::vector`.** Growth reallocates and moves every element: 11 allocations for 1000 elements
  where the growth factor is 2, 18 where it is 1.5. `reserve` makes it one. The same applies to
  `std::string` and to the bucket array of unordered containers (`reserve` there takes an element
  count).
- **Node containers** (`list`, `forward_list`, `map`, `set`, `unordered_*`) allocate one node per
  element. MSVC's `list` and `map` also allocate a sentinel node on construction, so an empty one
  already allocated, and their move constructors are not `noexcept` (checked with `std::is_nothrow_move_constructible` on
  19.51).
- **Exceptions.** Under the Itanium C++ ABI (GCC and Clang on Linux and macOS) a `throw` obtains the
  exception object from `__cxa_allocate_exception`. That call does not go through `operator new`, so
  a counting `operator new` does not see it; `std::runtime_error` also copies its message into
  storage of its own. A path that throws is not allocation-free.
- **Streams.** `std::ostringstream`, `std::stringstream` and `std::to_string` build `std::string`s.
  `std::to_chars` into a stack buffer and `std::format_to` into a preallocated buffer do not.
- **Others to check in a review:** `std::regex` construction and matching, `std::promise` and
  `std::async` (shared state), `std::thread` construction, `std::stable_sort` and
  `std::inplace_merge` (they try to get a temporary buffer), `std::filesystem::path`, type-erased
  callbacks in third-party APIs, logging calls that format eagerly, and coroutine frames (the
  compiler may elide the allocation but is not required to).

## 3. A counting `operator new` for tests

Replacing the global allocation functions is the cheapest proof. It works on every platform, it runs
in the unit tests, and it fails the build when someone adds an allocation to a path that must not have
one. It sees only `operator new`: `malloc` called directly, and the exception object, need the tools
of section 4.

Counts depend on the optimisation level. The standard lets an implementation omit a call to a
replaceable global allocation function and provide the storage another way ([expr.new]/14 in the
current draft), and compilers do: the `cpp-design-architecture` review measured 2, 0 and 1 calls for
the same copy on GCC 16.2 at `-O0`, `-O1` and `-O2`. Build the test with the flags the production
code uses, and assert what the path promises (no allocation in the steady state, or at most the
stated number) rather than an exact count copied from another build. Treat the exact counts quoted
in this file as what one build showed, and measure them again with your own compiler and flags.

The program replaces the four functions that every other non-aligned form forwards to by default,
counts calls, and prints the numbers that fill the table above. In a test, wrap the hot function in
`probe::count` and assert that the result is zero.

```cpp
// C++17
// Counts every call to the replaceable global allocation functions, then measures
// how many calls common library operations make on this standard library.
#include <any>
#include <array>
#include <atomic>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <functional>
#include <list>
#include <map>
#include <memory>
#include <new>
#include <sstream>
#include <stdexcept>
#include <string>
#include <unordered_map>
#include <vector>

namespace probe {
std::atomic<std::size_t> news{0};
std::atomic<std::size_t> bytes{0};

void* allocate(std::size_t size) {
    news.fetch_add(1, std::memory_order_relaxed);
    bytes.fetch_add(size, std::memory_order_relaxed);
    if (void* const p = std::malloc(size != 0 ? size : 1)) {
        return p;
    }
    throw std::bad_alloc{};
}

// Number of operator new calls made while `work` runs on this thread's watch.
template <class Work>
std::size_t count(Work&& work) {
    const std::size_t before = news.load(std::memory_order_relaxed);
    work();
    return news.load(std::memory_order_relaxed) - before;
}
}   // namespace probe

// The replacements. Every other form of operator new and operator delete that takes no
// alignment forwards to these four by default ([new.delete.single], [new.delete.array]).
void* operator new(std::size_t size) { return probe::allocate(size); }
void* operator new[](std::size_t size) { return probe::allocate(size); }
void operator delete(void* p) noexcept { std::free(p); }
void operator delete[](void* p) noexcept { std::free(p); }
void operator delete(void* p, std::size_t) noexcept { std::free(p); }
void operator delete[](void* p, std::size_t) noexcept { std::free(p); }

struct Big {
    std::array<char, 64> payload{};
};

int main() {
    using probe::count;

    // Strings: the capacity of an empty string is the small-string buffer.
    const std::size_t sso = std::string().capacity();
    std::printf("sizeof(string)=%zu small capacity=%zu\n", sizeof(std::string), sso);
    const std::size_t fits = count([&] { const std::string s(sso, 'x'); });
    const std::size_t spills = count([&] { const std::string s(sso + 1, 'x'); });
    std::printf("string of %zu chars: %zu, of %zu chars: %zu\n", sso, fits, sso + 1, spills);

    // Vector growth: without reserve, one allocation per capacity step.
    const std::size_t grown = count([] {
        std::vector<int> v;
        for (int i = 0; i < 1000; ++i) { v.push_back(i); }
    });
    const std::size_t reserved = count([] {
        std::vector<int> v;
        v.reserve(1000);
        for (int i = 0; i < 1000; ++i) { v.push_back(i); }
    });
    std::printf("vector 1000 push_back: %zu, with reserve: %zu\n", grown, reserved);

    // std::function: whether the target is stored inside the wrapper depends on its size.
    for (const std::size_t capture : {std::size_t{8}, std::size_t{16}, std::size_t{24}, std::size_t{32},
                                      std::size_t{48}, std::size_t{56}, std::size_t{64}}) {
        std::size_t calls = 0;
        switch (capture) {
        case 8:  calls = count([] { std::array<char, 8> c{};  const std::function<int()> f = [c] { return int{c[0]}; }; (void)f; }); break;
        case 16: calls = count([] { std::array<char, 16> c{}; const std::function<int()> f = [c] { return int{c[0]}; }; (void)f; }); break;
        case 24: calls = count([] { std::array<char, 24> c{}; const std::function<int()> f = [c] { return int{c[0]}; }; (void)f; }); break;
        case 32: calls = count([] { std::array<char, 32> c{}; const std::function<int()> f = [c] { return int{c[0]}; }; (void)f; }); break;
        case 48: calls = count([] { std::array<char, 48> c{}; const std::function<int()> f = [c] { return int{c[0]}; }; (void)f; }); break;
        case 56: calls = count([] { std::array<char, 56> c{}; const std::function<int()> f = [c] { return int{c[0]}; }; (void)f; }); break;
        default: calls = count([] { std::array<char, 64> c{}; const std::function<int()> f = [c] { return int{c[0]}; }; (void)f; }); break;
        }
        std::printf("function, %zu-byte capture: %zu\n", capture, calls);
    }

    // shared_ptr: object and control block.
    const std::size_t separate = count([] { const std::shared_ptr<Big> p(new Big); });
    const std::size_t joined = count([] { const auto p = std::make_shared<Big>(); });
    std::printf("shared_ptr(new T): %zu, make_shared: %zu\n", separate, joined);

    // any: small values may be stored inside.
    const std::size_t any_int = count([] { const std::any a = 1; });
    const std::size_t any_ptr2 = count([] { const std::any a = std::array<void*, 2>{}; });
    const std::size_t any_ptr3 = count([] { const std::any a = std::array<void*, 3>{}; });
    const std::size_t any_big = count([] { const std::any a = Big{}; });
    std::printf("any(int): %zu, any(2 pointers): %zu, any(3 pointers): %zu, any(64 bytes): %zu\n",
                any_int, any_ptr2, any_ptr3, any_big);

    // Node containers: one allocation per element (unordered_map also allocates its buckets).
    const std::size_t list_nodes = count([] { std::list<int> l; for (int i = 0; i < 100; ++i) { l.push_back(i); } });
    const std::size_t map_nodes = count([] { std::map<int, int> m; for (int i = 0; i < 100; ++i) { m.emplace(i, i); } });
    const std::size_t hash_nodes = count([] { std::unordered_map<int, int> m; for (int i = 0; i < 100; ++i) { m.emplace(i, i); } });
    std::printf("100 elements: list %zu, map %zu, unordered_map %zu\n", list_nodes, map_nodes, hash_nodes);

    // Streams and exceptions.
    const std::size_t stream = count([] { std::ostringstream os; os << "order " << 42 << " filled"; });
    const std::size_t thrown = count([] {
        try { throw std::runtime_error("a message long enough to need storage of its own"); }
        catch (const std::exception&) {}
    });
    std::printf("ostringstream: %zu, throw runtime_error: %zu\n", stream, thrown);

    // What holds on every implementation.
    if (fits != 0 || spills != 1 || reserved != 1 || grown <= 1 || joined != 1 || separate != 2 ||
        any_big != 1 || list_nodes < 100 || map_nodes < 100 || hash_nodes < 100) {
        return 1;
    }
}
```

Notes:

- A replacement function must not be `inline` and must be defined once in the program
  ([replacement.functions]). Put it in the test executable, not in a library header.
- The aligned forms (`operator new(std::size_t, std::align_val_t)` and the matching deletes) are
  separate functions. Replace them as well if over-aligned types are on the path.
- The counter here is process-wide. For a multithreaded test, count in a `thread_local` variable so
  another thread's allocations do not fail this thread's assertion.
- With ASan the replacement still works; ASan intercepts the `malloc` underneath.

## 4. Tools

All commands below are run by the user. `perf probe` needs privileges to add probes.

| Question | Tool and command | What the output says |
|---|---|---|
| Does this path allocate at all? | the counting `operator new` above; or `ltrace -c -e malloc+free+realloc ./app` | a count per function; `ltrace` traces calls through the PLT and slows the program a lot |
| Who allocates, how often, how much? | `heaptrack ./app args`, then `heaptrack_print <file>` or `heaptrack_gui <file>` | sections for most calls to allocation functions, peak memory consumers and most temporary allocations, each with call stacks |
| Same, on a running process | `heaptrack --pid <pid>` | attaches through GDB |
| Did a change add allocations? | `heaptrack_print --diff <base file> <new file>` | the difference between two recordings |
| Which code path calls `malloc` on a live system? | `perf probe -x <path to libc.so.6> malloc` (it prints the name of the event it created), then `perf record -e <event> -g -p <pid>` and `perf report` | call stacks of every `malloc`; delete the probe afterwards with `perf probe -d <event>` |
| Is the allocator entering its slow path? | glibc's static probes: `memory_sbrk_more`, `memory_arena_new`, `memory_heap_new`, `memory_malloc_retry` and others (SDT events; `perf-probe(1)` gives the `sdt_PROVIDER:EVENT` syntax) | each event is a slow path; on a hot thread there should be none after warm-up |
| Is it making system calls? | `strace -f -c -e trace=%memory ./app` | counts of `mmap`, `munmap`, `brk`, `madvise`, `mprotect` |
| Page faults and TLB misses | `perf stat -e page-faults,minor-faults,major-faults,dTLB-load-misses ./app` | faults during the measured window should be zero for a pre-faulted hot path |
| Leaks | build with `-fsanitize=address` (LeakSanitizer is included and on by default on Linux) or `-fsanitize=leak` | "detected memory leaks" with the allocation stack, at process exit |
| Heap size over time | `valgrind --tool=massif ./app`, `ms_print massif.out.<pid>` | snapshots of heap size with allocation trees; `--pages-as-heap=yes` counts all mapped pages |
| Allocation lifetimes and access counts | `valgrind --tool=dhat ./app`, open the output in `dh_view.html` | short-lived blocks and blocks that are never accessed |
| Sampling profile in production | jemalloc built with `--enable-prof`: `MALLOC_CONF=prof:true,lg_prof_sample:19`, dump with the `prof.dump` control, read with `jeprof` | sampled live heap by call stack; see `references/replacement-allocators.md` |

Details that matter:

- **heaptrack** records every allocation with a stack, without serialising threads; its
  documentation states that the cost is paid only when memory is allocated. It prints the name of the
  data file when it starts. `heaptrack_print` options checked in its source: `-p` peaks, `-l` leaks,
  `-T` temporary allocations, `-a` allocators, `-n` number of entries per section, `-F <file>`
  collapsed stacks for a flame graph, `-M <file>` Massif format, `-d <file>` diff base.
- **A temporary allocation** in heaptrack is one directly followed by its deallocation. A function
  that produces many of them is the first candidate for an arena or a reused buffer.
- **`ltrace`** options used above: `-c` counts, `-e` filters, `-f` follows children, `-p` attaches,
  `-S` shows system calls as well.
- **LeakSanitizer** runs at exit and reports memory that is no longer reachable. Memory that is
  still referenced but never used again (a cache that only grows) is not a leak to it: that is found
  with heaptrack or with the allocator's statistics over time.
- **Valgrind** runs the program on a synthetic CPU and serialises threads: use it for correctness
  and for small reproductions, not for timing.

## Sources

Retrieved 2026-11-26.

- glibc manual, `https://sourceware.org/glibc/manual/latest/html_node/`: `The-GNU-Allocator.html`,
  `Memory-Allocation-Tunables.html`, `Malloc-Tunable-Parameters.html`,
  `Memory-Allocation-Probes.html`, `Replacing-malloc.html`.
- Linux man-pages, `https://man7.org/linux/man-pages/`: `man3/mallopt.3.html`, `man2/mmap.2.html`,
  `man2/getrusage.2.html`, `man1/perf-probe.1.html`, `man1/perf-stat.1.html`,
  `man1/perf-record.1.html`, `man1/ltrace.1.html`, `man1/strace.1.html`.
- Kernel documentation: `https://docs.kernel.org/admin-guide/mm/hugetlbpage.html`.
- Library sources (main branches): libstdc++ `include/bits/basic_string.h`,
  `include/bits/std_function.h`, `include/std/any`; libc++ `include/string`, `include/any`,
  `include/__functional/function.h`; microsoft/STL `stl/inc/xstring`, `stl/inc/functional`,
  `stl/inc/any`.
- libstdc++ manual, dual ABI: `https://gcc.gnu.org/onlinedocs/libstdc++/manual/using_dual_abi.html`.
- Itanium C++ ABI, exception handling: `https://itanium-cxx-abi.github.io/cxx-abi/abi-eh.html`.
- Working draft: `https://eel.is/c++draft/replacement.functions`, `new.delete.single`,
  `new.delete.array`.
- heaptrack: `https://github.com/KDE/heaptrack` (`README.md`,
  `src/analyze/print/heaptrack_print.cpp`).
- Valgrind manual: `https://valgrind.org/docs/manual/ms-manual.html`, `dh-manual.html`.
- Sanitizers: `https://clang.llvm.org/docs/AddressSanitizer.html`,
  `https://clang.llvm.org/docs/LeakSanitizer.html`,
  `https://gcc.gnu.org/onlinedocs/gcc/Instrumentation-Options.html`.
- Microsoft: `https://learn.microsoft.com/en-us/cpp/overview/visual-cpp-language-conformance`.
