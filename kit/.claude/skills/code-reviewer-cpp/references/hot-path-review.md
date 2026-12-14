# Hot-Path Review: Catching Latency Regressions in a Diff

Use this file when the change under review touches code the repo treats as latency-critical: a
message handler, a matching or pricing loop, a packet path, an audio or control callback, an inner
loop of a solver. It lists what to look for in the diff, why each item costs time, the command that
proves or disproves the suspicion, and the fix.

Checked on 2026-11-26 against cppreference, the libstdc++ (GCC 16), libc++ (LLVM 23) and Microsoft
STL sources, the Linux man-pages (perf, strace, numactl, vdso, futex, mlockall, set_mempolicy), and
the Clang and GCC manuals. Every C++ block was compiled with GCC 16.2, Clang 23.1 and MSVC 19.51
with warnings as errors and run; blocks marked "Linux only" were built and run with GCC and Clang.
The sources are listed at the end.

## Ground rules

1. **"Hot path" is a property the repo declares, not one the reviewer guesses.** Look for a latency
   budget, a benchmark, a comment or an annotation that names the path, or ask. Say in the report
   which evidence made the path hot. Code that runs once at start-up is not reviewed with this file.
2. **A cost named here is a hypothesis until it is measured** (`.claude/rules/cpp/performance.md`). The
   review states the construct, the mechanism and the command that would confirm it. It does not
   state a speed-up. The exceptions are the correctness defects in part B (data race, wrong memory
   ordering, ABA, deadlock) and leaks: those are defects whether or not anyone measures them.
3. **The commands are for the user to run.** perf needs access to performance counters, some tools
   need root, and the workload must be the repo's own benchmark or a replay of real traffic. The
   review names the command and what its output would show; it installs nothing.
4. **Measure the tail.** A latency finding is stated against percentiles (p50, p99, p99.9, p99.99)
   and the maximum, never against an average (part C1).
5. **Linux is the platform for the tools below.** perf, strace, heaptrack, numactl and the bcc tools
   are Linux tools. The C++ facts hold on every platform; where a number is specific to one standard
   library it says so.

## Severity for hot-path findings

The scale is the one in `SKILL.md`. Applied to a hot path:

| Finding | Severity | What decides it |
|---|---|---|
| Data race, wrong memory ordering on a publication, ABA or use-after-free in a lock-free structure, lock-order inversion that two threads can reach | **Blocker** | Undefined behaviour or a hang on a path that can execute. No measurement needed |
| Memory that grows without bound on the steady-state path (a leak, a cycle of `shared_ptr`, a container that is only appended to) | **Blocker** if the process is long-running and the growth is per message; **Major** otherwise | Whether the growth is per event or per session |
| A measured regression against a latency or throughput budget the repo states | **Blocker** | The number, the budget, and how both were taken |
| The diff adds a heap allocation, a system call, a lock acquisition, a blocking call or logging to a path the repo declares hot, not yet measured | **Major** | State it as a hypothesis with the confirming command; it becomes Blocker or is dropped once measured |
| False sharing between fields written by different threads, shown by `perf c2c` | **Major** | The report's HITM lines for the cache line |
| Pointer-chasing container, virtual call or unpredictable branch in the inner loop, unmeasured | **Minor** | A hypothesis; give the command |
| The same constructs on a path nobody declared hot | Not a finding | Mention at most as a Nit |

## Reading the diff: what to search for

| In the diff | Possible cost | Part |
|---|---|---|
| `std::string` built, concatenated (`+`, `+=`), returned or copied; `std::to_string`, `std::format`, `std::ostringstream` | Heap allocation once the text is longer than the small-string buffer | A |
| `push_back`/`emplace_back`/`insert` on a `std::vector` or `std::string` with no `reserve` | Reallocation and a move of every element | A |
| `std::function` constructed or copied; a lambda with captures passed where a `std::function` is expected | Heap allocation when the callable does not fit the small buffer; an indirect call | A, C4 |
| `std::shared_ptr` created (`make_shared`, `shared_ptr<T>(new T)`), passed or captured by value | An allocation for the control block; an atomic reference-count update per copy and per destruction | A, B |
| `std::map`, `std::set`, `std::list`, `std::unordered_map` and the `multi` forms | One allocation per element, one pointer to follow per element visited | A, C2 |
| `new`, `make_unique`, `malloc` inside the loop or the handler | Allocation and deallocation per event | A |
| `throw` on an expected outcome | Allocation of the exception object and stack unwinding | A |
| `std::mutex`, `lock_guard`, `unique_lock`, `scoped_lock`, `condition_variable` | A futex system call and a context switch when contended | B |
| `std::atomic` with `memory_order_relaxed`, or `compare_exchange` on a pointer | Correctness: ordering and ABA | B |
| Two atomics or counters declared next to each other and written by different threads | False sharing | B |
| `virtual`, a `std::function` call, a function pointer in the inner loop | Indirect call that the compiler usually cannot inline | C4 |
| Logging, `std::endl`, `std::cout`, file or socket I/O, `sleep`, `std::this_thread::yield` | System calls on the path | C3 |
| A new large buffer first written on the hot path | Page faults on first touch | C3 |
| A new field in a struct that is iterated in bulk | Fewer elements per cache line | C2 |

`scripts/codebase-inventory.sh` prints how often several of these appear in a tree, which shows
where to start reading. A count is not a finding.

---

## A. Allocation regressions and leaks

### Why an allocation matters here

A call to the allocator has no time bound in the standard: it may take a lock shared with other
threads, ask the operating system for memory (a system call, then page faults on first touch), or
search free lists. It costs something on every call and occasionally a lot, and the occasional case
is what shows up in the tail. The fix for a hot path is therefore "no allocation after start-up",
proved by a count, not "a faster allocator".

### What allocates, with the facts checked

**`std::string`.** The standard does not require a small-string buffer, but the three major
libraries have one. Measured on 2026-11-26 with the program below (64-bit targets, `char`):

| Library | `sizeof(std::string)` | Longest string stored without allocating | Source |
|---|---|---|---|
| libstdc++ (GCC 16.2) | 32 | 15 chars | Run of the program; `_S_local_capacity = 15 / sizeof(_CharT)` in `bits/basic_string.h` |
| libc++ (LLVM 23.1) | 24 | 22 chars | Run of the program; `__min_cap` in `<string>` |
| Microsoft STL (MSVC 19.51) | 32 | 15 chars | Run of the program; `_BUF_SIZE = 16`, `_Small_string_capacity = _BUF_SIZE - 1` in `<xstring>` |

So a 16-character key allocates with GCC's and Microsoft's libraries and not with libc++. Things
that produce a `std::string` and are easy to miss in a diff: `a + b` (a temporary per `+`),
`std::to_string`, `std::format` (C++20, returns a `std::string`), `substr`, a `const std::string&`
parameter given a string literal or a `std::string_view` (a temporary is built), and passing
`std::string` by value.

**`std::vector` growth.** `push_back` reallocates when `size()` would exceed `capacity()`; all
elements are then moved or copied and every iterator, pointer and reference is invalidated. The
growth factor is not in the standard: libstdc++ and libc++ double the capacity, the Microsoft STL
grows by half (their sources, and the run below: 8 allocations for 100 `push_back` with libstdc++
and libc++, 13 with the Microsoft STL, 1 with `reserve(100)`). The reallocation copies instead of
moving when the element's move constructor is not `noexcept` and the type is copyable.

**`std::function`.** It stores the callable inside itself only when the callable is small enough;
otherwise it allocates. The standard guarantees in-place storage only for a function pointer and a
`std::reference_wrapper`. Measured thresholds for a trivially copyable callable:

| Library | `sizeof(std::function<void()>)` | Largest callable state stored in place | Note |
|---|---|---|---|
| libstdc++ (GCC 16.2) | 32 | 16 bytes | The callable must also be trivially copyable (`__stored_locally` in `bits/std_function.h`): a lambda that captures one `std::shared_ptr` allocates |
| libc++ (LLVM 23.1) | 48 | 24 bytes | A lambda capturing a `std::shared_ptr` was stored in place |
| Microsoft STL (MSVC 19.51) | 64 | 48 bytes | A lambda capturing a `std::shared_ptr` was stored in place |

A lambda that captures two pointers and an integer (24 bytes) therefore allocates on GCC and not on
the other two. Copying a `std::function` copies the callable, which allocates again when the
original did.

**`std::shared_ptr`.** `std::make_shared<T>` performs one allocation for the object and the control
block together (recommended by the standard, done by all three libraries: measured). `std::shared_ptr<T>(new T)`
performs two. Copying a `shared_ptr` does not allocate, but it increments the reference count and
destroying the copy decrements it; the counts are updated with atomic operations so that copies in
different threads are safe (cppreference, `std::shared_ptr`, implementation notes). A `shared_ptr`
passed by value into a function called per message is two atomic updates per call on a cache line
that every other owner also writes: see false sharing in part B.

**Node-based containers.** `std::map`, `std::set`, `std::list` and `std::unordered_map` allocate
one node per element (100 allocations for 100 insertions in the run below; `std::unordered_map` adds
a few for its bucket array). Erasing frees the node. Insert and erase on the hot path are therefore
an allocation and a deallocation each.

**Exceptions.** A `throw` creates the exception object and unwinds the stack. The standard leaves
the object's storage unspecified, except that it never comes from the global `operator new`, so the
counting `operator new` below does not see it. Under the Itanium C++ ABI, which GCC and Clang use
on Linux, `__cxa_allocate_exception` takes the storage from the heap when it can. An exception for
an outcome that is expected on the hot path ("no such order", "would block") is an allocation
regression as well as a design smell.

The program that produced the numbers above. Run it with the repo's own compiler, standard library
and build type before quoting a threshold in a finding:

```cpp
// C++20
// Counts heap allocations of common constructs on the standard library in use.
#include <array>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <functional>
#include <list>
#include <map>
#include <memory>
#include <new>
#include <string>
#include <unordered_map>
#include <vector>

static std::size_t g_allocations = 0;

void* operator new(std::size_t size) {
    ++g_allocations;
    if (void* p = std::malloc(size == 0 ? 1 : size)) {
        return p;
    }
    throw std::bad_alloc{};
}
void operator delete(void* p) noexcept { std::free(p); }
void operator delete(void* p, std::size_t) noexcept { std::free(p); }

template <class F>
std::size_t allocations_in(F&& run) {
    const std::size_t before = g_allocations;
    run();
    return g_allocations - before;
}

// A callable that carries N bytes of trivially copyable state.
template <std::size_t N>
struct Callable {
    std::array<unsigned char, N> state{};
    void operator()() const {}
};

template <std::size_t N>
std::size_t function_allocations() {
    return allocations_in([] {
        std::function<void()> f = Callable<N>{};
        f();
    });
}

int main() {
    std::printf("std::string: sizeof %zu, capacity when empty %zu\n", sizeof(std::string),
                std::string().capacity());
    for (const std::size_t length : {15U, 16U, 22U, 23U}) {
        std::printf("  %zu chars: %zu allocation(s)\n", length,
                    allocations_in([length] { const std::string s(length, 'x'); static_cast<void>(s); }));
    }

    std::printf("std::function<void()>: sizeof %zu\n", sizeof(std::function<void()>));
    std::printf("  callable state of 8/16/24/32/48/56/64 bytes: %zu %zu %zu %zu %zu %zu %zu allocation(s)\n",
                function_allocations<8>(), function_allocations<16>(), function_allocations<24>(),
                function_allocations<32>(), function_allocations<48>(), function_allocations<56>(),
                function_allocations<64>());
    const auto shared = std::make_shared<int>(1);
    std::printf("  callable holding a shared_ptr: %zu allocation(s)\n",
                allocations_in([&] { std::function<void()> f = [shared] {}; f(); }));

    std::printf("make_shared<int>: %zu, shared_ptr<int>(new int): %zu, copy of a shared_ptr: %zu\n",
                allocations_in([] { const auto p = std::make_shared<int>(1); static_cast<void>(p); }),
                allocations_in([] { const std::shared_ptr<int> p(new int(1)); static_cast<void>(p); }),
                allocations_in([&] { const auto copy = shared; static_cast<void>(copy); }));

    std::vector<int> grown;
    std::vector<int> reserved;
    std::printf("100 x push_back: %zu allocation(s) without reserve, %zu with reserve(100)\n",
                allocations_in([&] { for (int i = 0; i < 100; ++i) grown.push_back(i); }),
                allocations_in([&] { reserved.reserve(100); for (int i = 0; i < 100; ++i) reserved.push_back(i); }));

    std::map<int, int> tree;
    std::list<int> linked;
    std::unordered_map<int, int> hashed;
    std::printf("100 inserts: std::map %zu, std::list %zu, std::unordered_map %zu allocation(s)\n",
                allocations_in([&] { for (int i = 0; i < 100; ++i) tree.emplace(i, i); }),
                allocations_in([&] { for (int i = 0; i < 100; ++i) linked.push_back(i); }),
                allocations_in([&] { for (int i = 0; i < 100; ++i) hashed.emplace(i, i); }));
    return 0;
}
```

Replacing the global `operator new` is allowed by the standard and is the portable way to count
allocations in a test. It does not see `malloc` called directly or memory mapped by the program.

### The fixes

| Regression | Fix | Standard, and what it costs |
|---|---|---|
| Text built per event | Format into a caller-owned buffer: `std::to_chars` (C++17) into a `std::array<char, N>`, or `std::format_to_n` (C++20) | The buffer size becomes a decision; truncation must be handled |
| Read-only string parameter | `std::string_view` (C++17) | The view must not outlive the buffer and is not null-terminated |
| Vector grows on the path | `reserve` at start-up, `clear()` per event (keeps capacity), or a fixed-capacity container (`std::array`, `boost::container::static_vector`; `std::inplace_vector` is C++26 draft, in libstdc++ 16 only) | The capacity is a limit that needs an overflow policy |
| `std::function` parameter | A template parameter constrained with `std::invocable` (C++20) when the callee can be a template; `std::function_ref` (C++26 draft, libstdc++ 16 only) for a non-owning parameter; `std::move_only_function` (C++23: libstdc++ 12, MSVC 19.32, not in libc++ 23.1) still has a small buffer and can allocate | A template moves the code into a header and creates one instantiation per callable type |
| `shared_ptr` by value | `const T&` or `T*` for a callee that does not keep the object; move the `shared_ptr` where ownership is handed over | The caller must keep the object alive during the call |
| Node container updated per event | Sorted `std::vector`, `std::flat_map` (C++23: libstdc++ 15, libc++ 20, MSVC 19.51), an open-addressing table, or a pool that recycles nodes (`std::pmr::unsynchronized_pool_resource` with a `std::pmr` container, C++17) | Insertion into a sorted vector is linear; open addressing invalidates references on rehash |
| Object created per event | An object pool or an arena sized at start-up (`std::pmr::monotonic_buffer_resource`, C++17) | Memory is held for the lifetime of the pool; a monotonic resource frees nothing until it is released |

A hot function before and after, with the test that makes the regression impossible to reintroduce
unnoticed:

```cpp
// C++20
#include <algorithm>
#include <array>
#include <charconv>
#include <concepts>
#include <cstddef>
#include <cstdint>
#include <cstdlib>
#include <functional>
#include <new>
#include <string>
#include <string_view>
#include <vector>

static std::size_t g_allocations = 0;

void* operator new(std::size_t size) {
    ++g_allocations;
    if (void* p = std::malloc(size == 0 ? 1 : size)) {
        return p;
    }
    throw std::bad_alloc{};
}
void operator delete(void* p) noexcept { std::free(p); }
void operator delete(void* p, std::size_t) noexcept { std::free(p); }

struct Fill {
    std::uint64_t order_id;
    std::uint32_t quantity;
};

// Before: three temporaries from operator+, two from std::to_string, a possible allocation
// inside std::function, and a vector that grows.
void report_slow(const Fill& fill, std::vector<std::string>& journal,
                 const std::function<void(const std::string&)>& sink) {
    const std::string line =
        "fill " + std::to_string(fill.order_id) + " qty " + std::to_string(fill.quantity);
    sink(line);
    journal.push_back(line);
}

// After: the text is formatted into a buffer on the stack, the sink is a template parameter,
// and nothing is stored as a std::string.
template <std::invocable<std::string_view> Sink>
void report_fast(const Fill& fill, Sink&& sink) noexcept(noexcept(sink(std::string_view{}))) {
    std::array<char, 64> buffer{};
    char* out = buffer.data();
    char* const end = buffer.data() + buffer.size();
    const auto append = [&](std::string_view text) {
        const std::size_t count = std::min(text.size(), static_cast<std::size_t>(end - out));
        out = std::copy_n(text.data(), count, out);
    };
    append("fill ");
    out = std::to_chars(out, end, fill.order_id).ptr;
    append(" qty ");
    out = std::to_chars(out, end, fill.quantity).ptr;
    sink(std::string_view(buffer.data(), static_cast<std::size_t>(out - buffer.data())));
}

int main() {
    const Fill fill{18'446'744'073'709'551'615ULL, 4'000'000'000U};

    std::vector<std::string> journal;
    std::size_t slow_length = 0;
    const std::size_t before_slow = g_allocations;
    report_slow(fill, journal, [&](const std::string& line) { slow_length = line.size(); });
    const std::size_t slow_allocations = g_allocations - before_slow;

    std::size_t fast_length = 0;
    const std::size_t before_fast = g_allocations;
    report_fast(fill, [&](std::string_view line) { fast_length = line.size(); });
    const std::size_t fast_allocations = g_allocations - before_fast;

    // The allocation-free version is asserted, not assumed.
    const bool ok = fast_allocations == 0 && slow_allocations > 0 && fast_length == slow_length;
    return ok ? 0 : 1;
}
```

The last lines are the point: a test that counts allocations around the hot function and fails
when the count is not zero. Ask for one when a diff claims a path is allocation-free.

### Leaks and growth

What to look for:

- **Ownership.** A `new` with no owner on every path; a custom deleter that does not match the
  allocation (`delete` for `new[]`, `free` for `new`, the wrong library's release function); a
  resource returned by a C API that the wrapper never releases; `release()` on a `unique_ptr` whose
  result is dropped.
- **Cycles.** Two objects that hold a `std::shared_ptr` to each other, or an object whose callback
  captures a `shared_ptr` to itself, never reach a count of zero. The back edge is a
  `std::weak_ptr`. Take the object with `lock()` and test the result; `expired()` followed by a use
  is a race when another thread can drop the last owner.
- **Growth that is not a leak.** A cache, a queue or a map of sessions that is only inserted into;
  a `std::vector` used as a queue with `erase(begin())`; `clear()` on a container that then keeps
  its peak capacity for ever. Every byte is reachable, so a leak checker reports nothing, and the
  process still grows.
- **Fragmentation.** The resident set size grows while the sum of live allocations is flat. The
  heap profile separates the two cases: live bytes by call site grow in a leak and stay flat under
  fragmentation.

How to prove it:

| Question | Command (the user runs it) | What the output shows |
|---|---|---|
| Does the hot function allocate at all? | A test with a counting `operator new`, as above | A number per call: the assertion fails on a regression |
| Which call sites allocate, and how often? | `heaptrack ./bench`, then `heaptrack_print <file>` or `heaptrack_gui <file>` with the data file name heaptrack prints at the end; attach to a running process with `heaptrack --pid <pid>` | Allocation hot spots, temporary allocations (freed right after being made), peak consumers and leaks, each with stack traces |
| Is memory leaked at exit? | Build with `-fsanitize=address -g` (GCC, Clang) and run the tests; leak detection is on by default on Linux and is enabled with `ASAN_OPTIONS=detect_leaks=1` on macOS. `-fsanitize=leak` links the leak detector alone | "LeakSanitizer: detected memory leaks" with the allocation stack; the process exits with a failure |
| How does the heap evolve over time? | `valgrind --tool=massif ./bench` then `ms_print massif.out.<pid>` | Heap size over time with the call sites that hold the memory at each snapshot. The program runs much slower under Valgrind: use a short scenario |
| Does the allocator get called on the path in production-like runs? | `perf record -g -- ./bench` then `perf report`, and look for `malloc`, `operator new`, `free` under the hot function | Samples attributed to allocation, with the callers. Needs frame pointers (`-fno-omit-frame-pointer`) or `--call-graph dwarf` for usable stacks |

LeakSanitizer finds memory that is unreachable at exit. It does not find the reachable growth
cases; those need the heap profile over a long run.

---

## B. Contention and concurrency hazards

### B1. Lock contention

Look for: a mutex that guards more than one logical piece of state; a lock held across I/O,
logging, an allocation, a callback or a call into code the author does not control; a
`condition_variable` wait on the hot thread; `std::shared_mutex` chosen for "mostly reads" without
a measurement; a lock taken per element inside a loop.

Why it costs: on Linux the thread library (NPTL) builds its mutexes and condition variables on
futexes. A futex operation stays entirely in user space when there is no contention. A contended
lock enters the kernel with a `futex` system call and the thread sleeps;
it runs again only after a wake-up and a context switch, and how long that takes is decided by the
scheduler, not by the program (futex(7), futex(2)). Hold time multiplies the effect: while one
thread holds the lock across a write to a log file, every other thread that needs it waits for the
disk.

Priority inversion: a high-priority thread waits for a lock held by a low-priority thread that is
itself preempted by medium-priority work. Linux has priority-inheritance futexes for this; a
pthread mutex opts in with the protocol attribute `PTHREAD_PRIO_INHERIT` (the default is
`PTHREAD_PRIO_NONE`). `std::mutex` has no interface for it; the code must use the pthread API or
remove the shared lock.

How to prove it:

| Question | Command | What the output shows |
|---|---|---|
| Do the threads block in the kernel on locks? | `perf trace -s -- ./bench`, or `strace -c -f ./bench` | A per-thread (perf) or total (strace) table of system calls with counts and times. Many `futex` calls with time in them is contention or condition-variable traffic. strace slows the program considerably |
| Are the hot threads descheduled? | `perf stat -e context-switches,cpu-migrations -- ./bench`; `perf sched record -- ./bench` then `perf sched latency` | Counts of context switches and migrations; per task, the run time and the average and maximum delay between being ready and running |
| How long do the lock calls take? | `funclatency -u pthread:pthread_mutex_lock -p <pid>` (bcc; needs root) | A histogram of the time spent inside the function |
| Where does the time go inside the critical section? | `perf record -g -- ./bench`, `perf report` | Samples under the locked region |

Fixes, in the order to try them: do not share (one owner thread per piece of state, hand work over
through a queue); shrink the critical section (compute outside, swap inside); split the lock by the
data it guards; replace a lock around a counter or a flag with an atomic; a single-producer
single-consumer ring between two threads. A lock-free structure is the last step and needs the
checks in B3 and B4.

### B2. False sharing

Look for: two `std::atomic` members, or two plain counters, declared next to each other and written
by different threads; an array of per-thread counters or slots indexed by thread; the head and tail
indices of a queue in one struct; a frequently written field next to read-mostly fields that other
threads read; a `shared_ptr` copied in several threads (the reference count is written by all of
them).

Why it costs: caches keep data coherent per cache line, not per variable. When one core writes a
variable, every other core that uses anything on the same line has to reload the whole line, even
though the program shares no data between them (Linux kernel documentation, "False Sharing"). Two
conditions make it harmful: the line is used by several cores, and at least one of them writes.

How to prove it: `perf c2c record -- ./bench`, then `perf c2c report`. The report lists the cache
lines with the most HITM accesses (loads that hit a line held modified in another core's cache),
and for each line the offsets, the code addresses and the CPUs involved. Two different offsets of
one line written from different threads is false sharing. The tool needs hardware support: the
perf-c2c man page lists Intel (load-latency and precise-store events), AMD (IBS; not supported on
Zen 3), Arm64 (SPE) and PowerPC.

The fix is to put each independently written variable on its own line:

```cpp
// C++17
#include <atomic>
#include <cstddef>
#include <cstdint>
#include <new>
#include <thread>

#ifdef _MSC_VER
#pragma warning(disable : 4324)  // "structure was padded due to alignment specifier": intended here
#endif

// Before: both counters share one cache line, so the two writer threads contend for it.
struct StatsShared {
    std::atomic<std::uint64_t> received{0};
    std::atomic<std::uint64_t> sent{0};
};

// After: each counter starts its own cache line.
struct StatsPadded {
    alignas(std::hardware_destructive_interference_size) std::atomic<std::uint64_t> received{0};
    alignas(std::hardware_destructive_interference_size) std::atomic<std::uint64_t> sent{0};
};

static_assert(offsetof(StatsShared, sent) - offsetof(StatsShared, received) == sizeof(std::uint64_t));
static_assert(offsetof(StatsPadded, sent) - offsetof(StatsPadded, received) >=
              std::hardware_destructive_interference_size);
static_assert(alignof(StatsPadded) >= std::hardware_destructive_interference_size);

int main() {
    StatsPadded stats;
    constexpr std::uint64_t rounds = 100'000;
    std::thread receiver([&] {
        for (std::uint64_t i = 0; i < rounds; ++i) {
            stats.received.fetch_add(1, std::memory_order_relaxed);  // a statistic: no ordering needed
        }
    });
    std::thread sender([&] {
        for (std::uint64_t i = 0; i < rounds; ++i) {
            stats.sent.fetch_add(1, std::memory_order_relaxed);
        }
    });
    receiver.join();
    sender.join();
    return stats.received.load() == rounds && stats.sent.load() == rounds ? 0 : 1;
}
```

`std::hardware_destructive_interference_size` (C++17, `<new>`; libstdc++ 12, libc++ 19, MSVC
19.11) is 64 on x86-64 with the three compilers. GCC derives it from the `-mtune` setting and warns
(`-Winterference-size`) when it is used where it can affect an ABI, such as a public header: there,
use a named constant the project fixes itself. Do not assume 64 on other architectures; print the
constant for the target. Padding costs memory, and an array of padded elements holds one element
per line, so pad only what `perf c2c` or the design shows to be written from several threads.

### B3. Memory-ordering bugs

Audit every atomic operation in the diff. For each one, the author must be able to say which other
operation it has to be ordered with.

| Pattern in the diff | Verdict |
|---|---|
| `memory_order_relaxed` on a counter or statistic that no other data depends on | Correct |
| `memory_order_relaxed` on a flag, index or pointer whose value tells another thread that non-atomic data is ready | Wrong: no happens-before relation is created, so the reader's access to the data is a data race. The store needs `release` and the load `acquire` |
| A `release` store whose matching load is `relaxed`, or the reverse | Wrong for the same reason: both halves are needed |
| No ordering written (the default, `seq_cst`) | Correct, and the strongest; raise it only as a question on a measured hot path |
| `compare_exchange_weak` outside a loop | Wrong: it may fail spuriously; use the loop or `compare_exchange_strong` |
| A check of one atomic followed by an action on another ("if not full, then write") with other writers | A race in the logic even if every operation is `seq_cst`: two atomic steps are not one |
| "It passes the tests on x86" as the argument for an ordering | Not evidence: see below |

Why x86 hides these bugs: on x86 a release store and an acquire load need no extra instruction, so
the hardware gives acquire/release behaviour to most code whatever ordering was written; only
compiler optimizations differ. ARM and PowerPC are weakly ordered and use different instructions
for the different orderings (cppreference, `std::memory_order`). Code that publishes with `relaxed`
can pass every test on x86-64 and fail on an Arm64 server. The orderings are a contract with the
language, not with the machine at hand.

The correct publication, and the check:

```cpp
// C++17
// ThreadSanitizer: also built with -fsanitize=thread and run without a report.
#include <atomic>
#include <thread>

struct Snapshot {
    int bid = 0;
    int ask = 0;
};

Snapshot g_snapshot;                 // plain data, written before publication
std::atomic<bool> g_ready{false};    // the publication flag

void publish() {
    g_snapshot = Snapshot{100, 101};
    // release: everything written above happens before a load that observes `true` with acquire.
    g_ready.store(true, std::memory_order_release);
}

int main() {
    std::thread producer(publish);
    while (!g_ready.load(std::memory_order_acquire)) {
        std::this_thread::yield();
    }
    const Snapshot seen = g_snapshot;  // safe: ordered after the write by the release/acquire pair
    producer.join();
    return seen.bid == 100 && seen.ask == 101 ? 0 : 1;
}
```

With both orderings changed to `memory_order_relaxed`, the same program built with
`-fsanitize=thread` reported "data race" on the read of the plain data on GCC 16.2 and Clang 23.1
(x86-64, 2026-11-26; reported in nine of ten runs, which is the nature of a dynamic tool). The
version above ran clean.

How to prove it:

- Build the tests with `-fsanitize=thread -g` (GCC and Clang; not available with MSVC) in a build
  of their own: it cannot be combined with AddressSanitizer. Clang's documentation gives a typical
  slowdown of 5x to 15x and a memory overhead of 5x to 10x. ThreadSanitizer reports data races it
  observes in the run; a path that did not execute, or an interleaving that did not occur, is not
  checked. A clean run is not a proof.
- `TSAN_OPTIONS=force_seq_cst_atomics=1` treats every atomic operation as `seq_cst`. Clang's
  documentation offers it for debugging relaxed-ordering bugs: a failure that disappears with it
  points at an ordering.
- Run the stress tests on the weakest hardware the product supports (Arm64 when it ships there).
- Ask for the reasoning in a comment next to each ordering weaker than `seq_cst`. A reviewer who
  cannot reconstruct the argument should ask for `seq_cst` until the author can.

### B4. ABA and memory reclamation

Look for: a lock-free stack, queue or free list whose `pop` or `dequeue` does
`compare_exchange(head, head->next)`; `delete` of a node that another thread may still be reading;
a node pool that recycles addresses.

Why it is wrong: `compare_exchange` compares the pointer value only. Thread 1 reads `head == A` and
`A->next == B` and is preempted. Thread 2 pops A, pops B, frees B, and pushes A back (or a new node
that the allocator placed at A's address). Thread 1's compare-exchange sees A, succeeds, and
installs B, which is freed memory. The same code has a second defect: thread 1 reads `A->next`
after another thread may already have freed A.

```cpp
// C++17
// Defective on purpose, to show what to reject. Run here on one thread only.
#include <atomic>
#include <utility>

template <class T>
class TreiberStack {
public:
    void push(T value) {
        Node* node = new Node{std::move(value), head_.load(std::memory_order_relaxed)};
        while (!head_.compare_exchange_weak(node->next, node, std::memory_order_release,
                                            std::memory_order_relaxed)) {
        }
    }

    bool pop(T& out) {
        Node* old_head = head_.load(std::memory_order_acquire);
        // DEFECT 1: `old_head->next` is read while another thread may already have deleted old_head.
        // DEFECT 2 (ABA): the exchange succeeds if head_ equals old_head again, even when the
        // stack below it changed in between, and then installs a stale `next`.
        while (old_head != nullptr &&
               !head_.compare_exchange_weak(old_head, old_head->next, std::memory_order_acquire,
                                            std::memory_order_acquire)) {
        }
        if (old_head == nullptr) {
            return false;
        }
        out = std::move(old_head->value);
        delete old_head;  // immediate reclamation is what makes both defects reachable
        return true;
    }

    ~TreiberStack() {
        T ignored{};
        while (pop(ignored)) {
        }
    }

private:
    struct Node {
        T value;
        Node* next;
    };
    std::atomic<Node*> head_{nullptr};
};

int main() {
    TreiberStack<int> stack;
    stack.push(1);
    stack.push(2);
    int value = 0;
    const bool popped = stack.pop(value);
    return popped && value == 2 ? 0 : 1;
}
```

What a correct design needs is deferred reclamation: a node is freed only when no thread can still
hold a pointer to it. The established schemes are hazard pointers, epoch-based reclamation and
read-copy-update; a version tag stored next to the pointer and incremented on every update removes
the ABA comparison problem but not the read of freed memory. Hazard pointers and RCU are in the
C++26 draft (`<hazard_pointer>`, `<rcu>`); no standard library ships them as of November 2026
(cppreference compiler support table), so today this means a maintained library.

Review position: a hand-written lock-free structure with dynamic nodes is a Blocker unless the
change names its reclamation scheme, has a stress test under ThreadSanitizer, and the author can
walk through the ABA case. Prefer a bounded ring that never frees (indices instead of pointers have
no reclamation problem) or a maintained library.

### B5. Deadlock and livelock

Look for: two locks taken in different orders on different paths; a callback, a virtual call or a
user-supplied function invoked while a lock is held; a lock held across a blocking wait for another
thread; `lock()` on two mutexes one after the other; a retry loop where both sides back off and
retry in step; spin loops (`while (!flag.load()) {}`) when the process can have more runnable
threads than cores, where the thread that would release the resource is not running and the
spinner burns its time slice.

```cpp
// C++17
// ThreadSanitizer: also built with -fsanitize=thread and run without a report.
#include <mutex>
#include <thread>

struct Account {
    std::mutex mutex;
    long balance = 0;
};

// Wrong (not compiled into the program): transfer(a, b) and transfer(b, a) lock in opposite
// orders and can each hold one mutex while waiting for the other.
//     std::lock_guard first(from.mutex);
//     std::lock_guard second(to.mutex);

// Right: std::scoped_lock locks both with a deadlock-avoidance algorithm.
void transfer(Account& from, Account& to, long amount) {
    if (&from == &to) {
        return;
    }
    const std::scoped_lock lock(from.mutex, to.mutex);
    from.balance -= amount;
    to.balance += amount;
}

int main() {
    Account a;
    Account b;
    a.balance = 1000;
    b.balance = 1000;
    std::thread forward([&] { for (int i = 0; i < 10'000; ++i) transfer(a, b, 1); });
    std::thread backward([&] { for (int i = 0; i < 10'000; ++i) transfer(b, a, 1); });
    forward.join();
    backward.join();
    return a.balance == 1000 && b.balance == 1000 ? 0 : 1;
}
```

How to prove it: ThreadSanitizer records the order in which locks are taken and reports a
lock-order inversion (a potential deadlock) even when the run did not hang; the run-time flag is
`detect_deadlocks`, on by default (Clang ThreadSanitizer documentation). Clang's
`-Wthread-safety` analysis checks statically that annotated data is accessed with its mutex held.
For a hang that already happened, the stacks of all threads in a debugger show who waits for what.

Fixes: one documented lock order for the module; `std::scoped_lock` (C++17) when two locks are
needed at once; never call unknown code under a lock; bounded spinning followed by a blocking wait
(`std::atomic::wait`, C++20, or a condition variable) unless the threads are pinned to dedicated
cores.

---

## C. The hot-path checklist

### C1. Tail latency, not averages

Look for: a benchmark or a dashboard that reports a mean; a load generator that sends the next
request only after the previous reply; a latency taken as "reply time minus send time" in such a
loop; a histogram with a fixed upper bound that clips the outliers.

Why: users and downstream systems meet the slow requests, and the mean hides them. Report p50,
p99, p99.9, p99.99 and the maximum, with the number of samples (a p99.99 from ten thousand samples
rests on one sample).

Coordinated omission: when the load generator waits for a slow reply before sending the next
request, the requests that would have been sent during the stall are never sent, so the stall
appears as one bad sample instead of many. The measurement and the system under test have
coordinated. HdrHistogram's documentation describes the effect and offers a correction that
back-fills the missing samples from the expected interval (`recordValueWithExpectedInterval` in the
Java library, `hdr_record_corrected_value` in HdrHistogram_c). The better fix is in the generator:
send at the planned times, and measure each latency from the time the request was due.

```cpp
// C++17
// One stall in a closed-loop measurement, with and without measuring from the intended start.
#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <vector>

// Value at quantile q (0 < q <= 1) by the nearest-rank method: the smallest sample with at
// least q of all samples at or below it, rank ceil(q * n).
std::int64_t percentile(std::vector<std::int64_t> samples, double q) {
    const auto rank = static_cast<std::size_t>(std::ceil(q * static_cast<double>(samples.size())));
    const std::size_t index = std::min(samples.size() - 1, rank == 0 ? 0 : rank - 1);
    std::nth_element(samples.begin(), samples.begin() + static_cast<std::ptrdiff_t>(index), samples.end());
    return samples[index];
}

int main() {
    constexpr std::int64_t interval_us = 1'000;  // one request planned every millisecond
    constexpr std::int64_t normal_us = 100;      // normal service time
    constexpr std::int64_t stall_us = 500'000;   // one request takes half a second
    constexpr int requests = 10'000;

    std::vector<std::int64_t> from_actual_send;
    std::vector<std::int64_t> from_intended_send;
    std::int64_t now = 0;  // simulated clock: the generator sends when the previous reply is in
    for (int i = 0; i < requests; ++i) {
        const std::int64_t intended = static_cast<std::int64_t>(i) * interval_us;
        const std::int64_t sent = std::max(now, intended);
        const std::int64_t service = (i == 5'000) ? stall_us : normal_us;
        now = sent + service;
        from_actual_send.push_back(now - sent);        // what a naive closed loop records
        from_intended_send.push_back(now - intended);  // what a request due at `intended` waited
    }

    const std::int64_t naive_p99 = percentile(from_actual_send, 0.99);
    const std::int64_t honest_p99 = percentile(from_intended_send, 0.99);
    // The naive view has one slow sample in ten thousand, so its p99 is the normal service time.
    // Measured from the intended start, every request queued behind the stall is late.
    return naive_p99 == normal_us && honest_p99 > 100 * normal_us ? 0 : 1;
}
```

Fix in review: ask for percentiles and the maximum, the sample count, the load model (open loop at
a fixed rate, or closed loop) and whether latencies are taken from the intended send time.
Benchmark design is in `references/benchmarking-and-statistics.md`.

### C2. Cache and memory access

Look for: a node-based container (`std::list`, `std::map`, `std::set`, `std::unordered_map`) or a
tree of individually allocated nodes traversed in the loop; a `std::vector<std::unique_ptr<T>>` or
`std::vector<std::shared_ptr<T>>` iterated in bulk; a field added to a struct that is scanned by
the million; rarely used fields (names, timestamps for logging, error text) between the fields the
loop reads; `std::vector<bool>` or bit-packed fields updated from several threads.

Why it costs: memory is fetched a cache line at a time. The elements of a contiguous range lie next
to each other, so one line serves several small elements and the address of the next element is
known in advance. Each element of a node-based container is a separate allocation reached through a
pointer, so each step can be a cache miss, and the next address is not known until the current node
has been loaded. A larger element means fewer elements per line for the same loop. How hardware
prefetching changes the picture is in
`.claude/skills/low-latency-hpc-engineering/references/computer-architecture.md`; the counters
below decide for the code at hand.

How to prove it: `perf stat -d -- ./bench` adds the L1 data cache and last-level cache events to the
default counters (`-d -d` adds the data and instruction TLB events). Compare the miss counts and
the instructions per cycle before and after the change with the same input. `perf record -e
cache-misses -g -- ./bench` followed by `perf report` attributes the misses to code;
`perf mem record` and `perf mem report` sample the data addresses on hardware that supports it.

Fixes: `std::vector` or `std::array` for what is iterated; a sorted vector or `std::flat_map`
(C++23) for small ordered lookups; an open-addressing hash table for large ones; indices into one
array instead of pointers to separate nodes; hot fields in one struct and cold fields in another
that shares the index; a struct of arrays when the loop reads one or two fields of many objects.

```cpp
// C++17
#include <cstddef>
#include <cstdint>
#include <string>
#include <vector>

// Before: the matching loop reads price and quantity, but each element also carries the cold data.
struct OrderWide {
    std::int64_t price;
    std::uint32_t quantity;
    std::uint32_t flags;
    std::string client_reference;  // cold: read only when reporting
    std::int64_t created_ns;       // cold
};

// After: hot fields together, cold fields in a parallel array under the same index.
struct OrderHot {
    std::int64_t price;
    std::uint32_t quantity;
    std::uint32_t flags;
};
struct OrderCold {
    std::string client_reference;
    std::int64_t created_ns;
};

static_assert(sizeof(OrderHot) == 16, "four hot orders per 64-byte cache line");
static_assert(sizeof(OrderWide) > 2 * sizeof(OrderHot));

struct Book {
    std::vector<OrderHot> hot;
    std::vector<OrderCold> cold;  // cold[i] belongs to hot[i]
};

std::uint64_t quantity_at_or_below(const Book& book, std::int64_t limit) {
    std::uint64_t total = 0;
    for (const OrderHot& order : book.hot) {  // touches 16 bytes per order, in address order
        if (order.price <= limit) {
            total += order.quantity;
        }
    }
    return total;
}

int main() {
    Book book;
    book.hot = {{100, 5, 0}, {101, 7, 0}, {103, 9, 0}};
    book.cold.resize(book.hot.size());
    return quantity_at_or_below(book, 101) == 12 ? 0 : 1;
}
```

The split costs a second array to keep in step with the first. It is justified by the counters, not
by the diagram.

### C3. System calls and context switches

Look for, on the hot thread: logging through a stream or a synchronous logger; `std::endl` (it
flushes, and a flush of a file stream writes the pending output to the file); file, socket or pipe
I/O that is not the path's purpose; `sleep_for`, `yield`, a mutex or condition-variable wait;
memory acquired from the operating system (a large `new`, growth of a container, `mmap`); the first
write to memory that was allocated but never touched.

Why it costs: a system call switches to the kernel and back and may block. A blocked thread is
rescheduled when the kernel decides. The first access to a page that is mapped but not yet backed
by memory raises a page fault, and the thread waits while the kernel provides the page.

What is not a system call: on x86-64 Linux, `clock_gettime`, `gettimeofday`, `time` and `getcpu`
are provided by the vDSO and run in user space (vdso(7)); libstdc++'s `std::chrono::steady_clock`
and `system_clock` call `clock_gettime` (its `chrono.cc`). Reading the clock on the hot path is
therefore normally cheap there, and because vDSO calls do not appear in `strace` output (vdso(7)),
a `clock_gettime` line in a trace means the fast path is not being used on that system.

How to prove it:

| Question | Command | What the output shows |
|---|---|---|
| Which system calls does the path make? | `strace -f -c ./bench` for totals; `strace -f -T -e trace=write,futex -p <pid>` for individual calls with their duration; `perf trace -s -- ./bench` for a per-thread summary with lower overhead | Counts, errors and time per system call. The hot thread's row should hold only the calls the path exists to make |
| Does it fault? | `perf stat -e page-faults,context-switches,cpu-migrations -- ./bench`; `perf trace -F all --no-syscalls -- ./bench` lists each fault with its address | Fault and switch counts for the run; the faults should stop after warm-up |
| Does the thread get descheduled? | `perf sched record -- ./bench`, then `perf sched latency` or `perf sched timehist` | Per task: run time, number of switches, average and maximum scheduling delay |

A check that can live in the test suite, because the kernel already counts for the process:

```cpp
// C++17
// Linux only: getrusage, mlockall.
#include <cstdio>
#include <cstddef>
#include <vector>

#include <sys/mman.h>
#include <sys/resource.h>

struct Usage {
    long minor_faults;
    long major_faults;
    long voluntary_switches;
    long involuntary_switches;
};

// getrusage(2) fails only for an invalid `who` or an invalid pointer, but a failure would leave
// the counters unset, so it is checked rather than assumed.
bool usage_now(Usage& out) {
    rusage r{};
    if (getrusage(RUSAGE_SELF, &r) != 0) {
        return false;
    }
    out = {r.ru_minflt, r.ru_majflt, r.ru_nvcsw, r.ru_nivcsw};
    return true;
}

int main() {
    // Start-up: lock current and future pages into memory if the process is allowed to
    // (it needs CAP_IPC_LOCK or a sufficient RLIMIT_MEMLOCK), then touch every page once.
    if (mlockall(MCL_CURRENT | MCL_FUTURE) != 0) {
        std::puts("mlockall not permitted here; pages are only pre-touched");
    }
    std::vector<unsigned char> buffer(64U * 1024U * 1024U, 1);  // value-initialised: every page written

    Usage before{};
    if (!usage_now(before)) {
        std::perror("getrusage");
        return 1;
    }
    unsigned long sum = 0;
    for (std::size_t i = 0; i < buffer.size(); i += 64) {  // the "hot loop"
        buffer[i] = static_cast<unsigned char>(i);
        sum += buffer[i];
    }
    Usage after{};
    if (!usage_now(after)) {
        std::perror("getrusage");
        return 1;
    }

    std::printf("hot loop: %ld minor faults, %ld major faults, %ld voluntary and %ld involuntary switches (sum %lu)\n",
                after.minor_faults - before.minor_faults, after.major_faults - before.major_faults,
                after.voluntary_switches - before.voluntary_switches,
                after.involuntary_switches - before.involuntary_switches, sum);
    return 0;
}
```

A voluntary context switch is the thread blocking; an involuntary one is the scheduler preempting
it (getrusage(2)). A regression test can assert that the faults and the voluntary switches of the
measured section are zero; involuntary switches depend on what else the machine runs.

Fixes: log by handing a fixed-size record to another thread over a lock-free queue and formatting
there; reserve, pre-fault and, where the deployment allows, lock memory at start-up
(`mlockall(MCL_CURRENT | MCL_FUTURE)`; `MAP_POPULATE` pre-faults a mapping); keep blocking calls on
other threads; replace a wait with polling only when the thread owns its core.

### C4. Branching and dispatch

Look for: a `virtual` call, a `std::function` call or a call through a function pointer inside the
inner loop; a `switch` or `if` chain on data that arrives in no predictable order; a
`dynamic_cast` per element; `[[likely]]`/`[[unlikely]]` or `__builtin_expect` added without a
measurement.

Why it costs: an indirect call is resolved at run time, so the compiler normally cannot inline the
callee, and everything inlining would have enabled (constant propagation, vectorizing the loop) is
lost with it. A branch the predictor gets wrong discards the work done past it.

What the compiler can do: when it can prove the dynamic type, the call becomes direct. Declaring
the class or the function `final` gives it that proof. Checked on Compiler Explorer with `-O2`: for
a call through a reference to a `final` class, GCC 16.2 and Clang 23.1 both inlined the callee; for
the same call through the base class, Clang emitted an indirect jump and GCC a guarded direct call
(its speculative devirtualization; GCC enables `-fdevirtualize` at `-O2`). GCC's
`-Wsuggest-final-types` and `-Wsuggest-final-methods` name the classes and functions where `final`
would help.

```cpp
// C++17
#include <variant>
#include <vector>

// 1. Run-time polymorphism: one indirect call per element unless the compiler devirtualizes.
struct Handler {
    virtual ~Handler() = default;
    virtual int apply(int value) const = 0;
};
struct AddOne final : Handler {  // `final`: a call through AddOne& is direct
    int apply(int value) const override { return value + 1; }
};

int run_virtual(const Handler& handler, const std::vector<int>& values) {
    int total = 0;
    for (const int value : values) {
        total += handler.apply(value);
    }
    return total;
}

// 2. Static polymorphism: the handler type is a template parameter, so the call is direct.
template <class H>
int run_static(const H& handler, const std::vector<int>& values) {
    int total = 0;
    for (const int value : values) {
        total += handler.apply(value);
    }
    return total;
}

// 3. A closed set of alternatives: std::variant, dispatched once outside the loop.
struct Doubler {
    int apply(int value) const { return value * 2; }
};
using AnyHandler = std::variant<AddOne, Doubler>;

int run_variant(const AnyHandler& handler, const std::vector<int>& values) {
    return std::visit([&](const auto& concrete) { return run_static(concrete, values); }, handler);
}

int main() {
    const std::vector<int> values{1, 2, 3};
    const AddOne add_one;
    const bool ok = run_virtual(add_one, values) == 9 && run_static(add_one, values) == 9 &&
                    run_variant(AnyHandler{Doubler{}}, values) == 12;
    return ok ? 0 : 1;
}
```

The third form shows the general fix: move the decision out of the loop. One dispatch per batch
costs nothing measurable; one per element may.

How to prove it: `perf stat -e branches,branch-misses -- ./bench` gives the misprediction rate
(perf prints it as a percentage of all branches); `perf record -e branch-misses -g -- ./bench` and
`perf annotate` show which branch. For dispatch, read the generated code of the loop (Compiler
Explorer, or `perf annotate`) and look for an indirect `call` or `jmp`.

Fixes and their price: `final`, templates or CRTP (more code in headers, one instantiation per
type); `std::variant` for a closed set (adding an alternative recompiles the users); sorting or
partitioning the input so that the branch becomes predictable, when the order is free; a branchless
formulation only after the counters show the branch and the generated code shows the improvement.
`.claude/rules/cpp/performance.md` forbids adding likelihood attributes on a guess.

### C5. NUMA and thread pinning

Applies to machines with more than one NUMA node (`numactl --hardware` lists the nodes with their
CPUs and memory).

Look for: memory allocated and initialised by a start-up thread and then used by worker threads
pinned elsewhere; a worker thread that is not pinned while its data is; threads pinned to the two
hyper-threads of one core, or to a core that also serves interrupts; a network thread on a
different node from its network card.

Why it costs: Linux's default policy is local allocation: a page is allocated on the node of the
CPU that triggered the allocation (set_mempolicy(2)), and a page is allocated when it is first
touched, not when it is reserved (mbind(2): a policy affects only pages not yet touched). A buffer
zero-filled by the main thread on node 0 lives on node 0 even if its only user is pinned to node 1,
and every access then crosses to the other node's memory.

How to prove it:

| Question | Command | What the output shows |
|---|---|---|
| Where does the process's memory live? | `numastat -p <pid>` | Memory per node for the process, by category |
| Which node is the network card on? | `cat /sys/bus/pci/devices/<pci-address>/numa_node` | The node number, or -1 when the firmware did not say |
| Does the placement matter? | Run the benchmark as `numactl --cpunodebind=0 --membind=0 ./bench`, then with `--membind=1`, and compare the percentiles | The cost of remote memory for this workload |
| Do the threads stay put? | `perf stat -e cpu-migrations -- ./bench`; `taskset -cp <tid>` prints a thread's affinity | Migrations should be zero for pinned threads |

Fixes: pin the worker (`pthread_setaffinity_np`, or `taskset`/`numactl` from outside) and let the
worker itself allocate and first-touch its memory after pinning; keep a thread, its memory and the
device it serves on one node; isolating cores from the scheduler and steering interrupts away are
deployment settings, outside the code under review, but the review should ask whether the
measurement was taken with them.

---

## Writing the finding

A hot-path finding uses the format in `SKILL.md` and adds two things: the evidence that the path is
hot, and the command that confirms the cost.

```markdown
### [MAJOR] `on_fill` builds a std::string per fill
**Location:** src/gateway/fill_handler.cpp:88
**Smell / mechanism:** `"fill " + std::to_string(id) + ...` creates temporaries; the result is
longer than the small-string buffer of the standard library in use (15 chars, libstdc++), so each
fill allocates and frees at least once.
**Why it matters here:** `on_fill` is on the path covered by the latency budget in
docs/latency.md. An allocation has no time bound and can take the allocator's lock.
**Confirm:** an allocation-count test around `on_fill` (expected 0); `heaptrack ./bench_gateway`
and look for `on_fill` among the temporary allocations; p99.9 of `bench_gateway` before and after.
**Fix:** format with `std::to_chars` into a stack buffer and pass a `std::string_view` to the sink.
**Effort:** S
```

## Sources

- cppreference: `std::function` constructors (small object optimization guaranteed only for
  function pointers and `reference_wrapper`), `std::shared_ptr` (control block, single allocation
  with `make_shared`, atomic reference counts), `std::vector::push_back`, `std::memory_order`
  (strongly and weakly ordered systems), `std::hardware_destructive_interference_size`,
  `std::flat_map`, `std::weak_ptr::expired`, compiler support tables for C++17, C++23 and C++26;
  https://en.cppreference.com
- libstdc++ (GCC 16): `bits/basic_string.h`, `bits/std_function.h`, `bits/stl_vector.h`,
  `src/c++11/chrono.cc`; https://github.com/gcc-mirror/gcc/tree/releases/gcc-16/libstdc++-v3
- libc++ (LLVM 23): `<string>`, `__functional/function.h`, `__vector/vector.h`;
  https://github.com/llvm/llvm-project/tree/release/23.x/libcxx
- Microsoft STL: `<xstring>`, `<functional>`, `<vector>`; https://github.com/microsoft/STL
- Linux man-pages: perf-stat(1), perf-record(1), perf-c2c(1), perf-sched(1), perf-trace(1),
  strace(1), vdso(7), futex(2), futex(7), getrusage(2), mlockall(2), mmap(2), set_mempolicy(2),
  mbind(2), numactl(8), numastat(8), pthread_mutexattr_getprotocol(3p); https://man7.org/linux/man-pages/
- Linux kernel: `Documentation/ABI/testing/sysfs-bus-pci` (`numa_node`);
  https://www.kernel.org/doc/Documentation/ABI/testing/sysfs-bus-pci
- Clang: ThreadSanitizer, AddressSanitizer, LeakSanitizer and Thread Safety Analysis;
  https://clang.llvm.org/docs/
- GCC 16 manual: Instrumentation Options (`-fsanitize=`), Optimize Options (`-fdevirtualize`),
  Warning Options (`-Winterference-size`), C++ Dialect Options (`-Wsuggest-final-types`);
  https://gcc.gnu.org/onlinedocs/gcc/
- heaptrack README, https://github.com/KDE/heaptrack ; Valgrind Massif manual,
  https://valgrind.org/docs/manual/ms-manual.html ; bcc `funclatency`,
  https://github.com/iovisor/bcc/blob/master/tools/funclatency_example.txt
- HdrHistogram (Java README, "Corrected vs. Raw value recording calls") and HdrHistogram_c
  (`hdr_histogram.h`); https://github.com/HdrHistogram
- Compiler Explorer runs, 2026-11-26: GCC 16.2 (libstdc++), Clang 23.1 (with the site's libstdc++ 15.2, and
  with `-stdlib=libc++` for the libc++ figures), MSVC 19.51.
