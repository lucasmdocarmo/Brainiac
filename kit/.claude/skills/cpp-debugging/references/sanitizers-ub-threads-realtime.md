# UBSan, TSan, RealtimeSanitizer, TypeSanitizer and library assertion modes

The checks that are not about addressability: undefined behaviour in arithmetic, conversions and
casts; data races and lock order; blocking calls in real-time code; strict-aliasing violations; and
the checking modes of the standard libraries. Memory tools are in `sanitizers-memory.md`. Checked on
2026-11-27 against the Clang 23.1 and GCC 16.2 documentation and the run-time sources (sources at
the end). Each program compiles without warnings on GCC 16.2, Clang 23.1 (libstdc++ 15 and libc++
23) and MSVC 19.51 and runs clean with no argument; each report quoted below was reproduced on
Compiler Explorer with the flags shown.

## 1. UndefinedBehaviorSanitizer

### 1.1 What it is

UBSan is a set of independent checks inserted at the operations that can have undefined behaviour.
There is no shadow memory and no change of layout or ABI, so it combines with ASan and with TSan
and is the cheapest sanitizer; Clang's documentation calls the cost "small" without a figure.

Two things decide what a UBSan build is worth:

- **By default a failed check prints and the program continues**, and the exit status stays 0. A
  test suite passes with reports in its log. Build with `-fno-sanitize-recover=all` (GCC and
  Clang) so that the first report ends the process with a non-zero status. `UBSAN_OPTIONS=halt_on_error=1`
  does the same at run time for checks that were built recoverable.
- **The check groups differ between compilers**, and differ from what the name "undefined" suggests
  (table below).

| Check | In `-fsanitize=undefined` on GCC 16.2 | on Clang 23.1 | Notes |
|---|---|---|---|
| `signed-integer-overflow`, `shift`, `integer-divide-by-zero` | yes | yes | |
| `null`, `alignment`, `bounds`, `object-size`, `bool`, `enum`, `return`, `unreachable`, `vla-bound`, `pointer-overflow`, `builtin`, `nonnull-attribute`, `returns-nonnull-attribute` | yes | yes | Clang also has `function` (indirect call through a pointer of the wrong type) in the group |
| `vptr` | yes | **no**: Clang 23.1 documents `vptr` as outside the group; add `-fsanitize=vptr` | needs RTTI; measured below |
| `float-cast-overflow` | **no** (manual: "not enabled by `-fsanitize=undefined`") | yes | |
| `float-divide-by-zero` | no | no | defined by IEEE 754 on these targets; opt in if a division by zero is a bug for you |
| `bounds-strict` | no; GCC only | n/a | also checks flexible-array-like trailing arrays |
| `local-bounds` | n/a | no; Clang only | |
| `unsigned-integer-overflow`, `implicit-conversion`, `integer` (group) | n/a | no; Clang only | not undefined behaviour: wrap-around and lossy implicit conversions, reported because they are often bugs |
| `nullability-*` | n/a | no; Clang only | for `_Nonnull` annotations |

### 1.2 The reports

<!-- test: gcc | -O1 -g -fsanitize=undefined -fno-sanitize-recover=all | args signed-overflow | expect /signed integer overflow/ | exit nonzero -->
<!-- test: clang | -O1 -g -fsanitize=undefined -fno-sanitize-recover=all | args signed-overflow | expect /signed integer overflow/ | exit nonzero -->
<!-- test: gcc | -O1 -g -fsanitize=undefined | args signed-overflow | expect /signed integer overflow/ | exit 0 -->
<!-- test: gcc | -O1 -g -fsanitize=undefined -fno-sanitize-recover=all | args shift | expect /shift exponent 40 is too large/ | exit nonzero -->
<!-- test: clang | -O1 -g -fsanitize=undefined -fno-sanitize-recover=all | args shift | expect /shift exponent 40 is too large/ | exit nonzero -->
<!-- test: gcc | -O1 -g -fsanitize=undefined -fno-sanitize-recover=all | args divide | expect /division by zero/ | exit nonzero -->
<!-- test: clang | -O1 -g -fsanitize=undefined -fno-sanitize-recover=all | args divide | expect /division by zero/ | exit nonzero -->
<!-- test: gcc | -O1 -g -fsanitize=undefined -fno-sanitize-recover=all | args null | expect /null pointer/ | exit nonzero -->
<!-- test: clang | -O1 -g -fsanitize=undefined -fno-sanitize-recover=all | args null | expect /null pointer/ | exit nonzero -->
<!-- test: gcc | -O1 -g -fsanitize=undefined -fno-sanitize-recover=all | args misaligned | expect /misaligned address/ | exit nonzero -->
<!-- test: clang | -O1 -g -fsanitize=undefined -fno-sanitize-recover=all | args misaligned | expect /misaligned address/ | exit nonzero -->
<!-- test: gcc | -O1 -g -fsanitize=undefined -fno-sanitize-recover=all | args bounds | expect /index 8 out of bounds/ | exit nonzero -->
<!-- test: clang | -O1 -g -fsanitize=undefined -fno-sanitize-recover=all | args bounds | expect /index 8 out of bounds/ | exit nonzero -->
<!-- test: gcc | -O1 -g -fsanitize=undefined -fno-sanitize-recover=all | args bool | expect /not a valid value for type 'bool'/ | exit nonzero -->
<!-- test: clang | -O1 -g -fsanitize=undefined -fno-sanitize-recover=all | args bool | expect /not a valid value for type 'bool'/ | exit nonzero -->
<!-- test: gcc | -O1 -g -fsanitize=undefined -fno-sanitize-recover=all | args float-cast | exit 0 -->
<!-- test: gcc | -O1 -g -fsanitize=undefined,float-cast-overflow -fno-sanitize-recover=all | args float-cast | expect /outside the range of representable values/ | exit nonzero -->
<!-- test: clang | -O1 -g -fsanitize=undefined -fno-sanitize-recover=all | args float-cast | expect /outside the range of representable values/ | exit nonzero -->
<!-- test: gcc | -O1 -g -fsanitize=undefined -fno-sanitize-recover=all | args vptr | expect /does not point to an object of type/ | exit nonzero -->
<!-- test: clang | -O1 -g -fsanitize=undefined -fno-sanitize-recover=all | args vptr | exit 0 -->
<!-- test: clang | -O1 -g -fsanitize=undefined,vptr -fno-sanitize-recover=all | args vptr | expect /does not point to an object of type/ | exit nonzero -->
<!-- test: gcc | -O0 -g -fsanitize=undefined -fno-sanitize-recover=all | args overflow-check | exit 0 -->
<!-- test: clang | -O0 -g -fsanitize=undefined -fno-sanitize-recover=all | args overflow-check | expect /signed integer overflow/ | exit nonzero -->
<!-- test: gcc | -O1 -g -fsanitize=undefined -fno-sanitize-recover=all | exit 0 -->
<!-- test: clang | -O1 -g -fsanitize=undefined,vptr -fno-sanitize-recover=all | exit 0 -->
<!-- test: gcc | -O1 -g -fsanitize=undefined -fsanitize-trap=all | args shift | exit 132 -->
```cpp
// C++20
// One kind of undefined behaviour per argument. With no argument the program does nothing wrong.
#include <climits>
#include <cstdio>
#include <cstring>
#include <string_view>

#if defined(_MSC_VER) && !defined(__clang__)
#  define NOINLINE __declspec(noinline)
#else
#  define NOINLINE [[gnu::noinline]]
#endif

namespace {

struct Order {
    int quantity = 0;
};

struct Instrument {
    virtual ~Instrument() = default;
    virtual int tick_size() const { return 1; }
};
struct Future : Instrument {
    int tick_size() const override { return 5; }
    int multiplier = 50;
};
struct Option : Instrument {
    int tick_size() const override { return 2; }
    double strike = 100.0;
};

NOINLINE int signed_overflow(int value) { return value + 1; }
NOINLINE int shift(int count) { return 1 << count; }
NOINLINE int divide(int divisor) { return 100 / divisor; }
NOINLINE int null_member(const Order* order) { return order->quantity; }

NOINLINE int misaligned(const unsigned char* bytes) {
    // The defect: an int read through a pointer that is not aligned for int.
    return *reinterpret_cast<const int*>(bytes + 1);
}

NOINLINE int bounds(int index) {
    int table[8] = {1, 2, 3, 4, 5, 6, 7, 8};
    return table[index];
}

NOINLINE bool invalid_bool(unsigned char raw) {
    bool flag = false;
    std::memcpy(&flag, &raw, 1);  // any value other than 0 or 1 is not a bool
    return flag;
}

NOINLINE int float_cast(double value) { return static_cast<int>(value); }

NOINLINE int wrong_downcast(Instrument& instrument) {
    return static_cast<Future&>(instrument).multiplier;  // the object is an Option
}

// A check that relies on overflow. The compiler may assume it is always true.
NOINLINE bool can_increment(int value) { return value + 1 > value; }

}  // namespace

int main(int argc, char** argv) {
    const std::string_view which = argc > 1 ? argv[1] : "";
    volatile int zero = 0;
    alignas(int) unsigned char bytes[16] = {};
    if (which == "signed-overflow") return signed_overflow(INT_MAX + zero) != 0 ? 0 : 1;
    if (which == "shift") return shift(40 + zero) != 0 ? 0 : 1;
    if (which == "divide") return divide(zero);
    if (which == "null") {
        const Order* volatile none = nullptr;
        return null_member(none);
    }
    if (which == "misaligned") return misaligned(bytes);
    if (which == "bounds") return bounds(8 + zero) != 0 ? 0 : 1;
    if (which == "bool") return invalid_bool(static_cast<unsigned char>(2 + zero)) ? 0 : 0;
    if (which == "float-cast") return float_cast(1e10 + zero) != 0 ? 0 : 1;
    if (which == "vptr") {
        Option option;
        return wrong_downcast(option) != 0 ? 0 : 0;
    }
    if (which == "overflow-check") return can_increment(INT_MAX + zero) ? 0 : 0;
    std::puts("no defect selected");
    return 0;
}
```

Measured with `-O1 -g -fsanitize=undefined -fno-sanitize-recover=all` (reports have the form
`file:line:column: runtime error: ...`):

| Argument | GCC 16.2 | Clang 23.1 |
|---|---|---|
| `signed-overflow` | `signed integer overflow: 2147483647 + 1 cannot be represented in type 'int'` | same |
| `shift` | `shift exponent 40 is too large for 32-bit type 'int'` | same |
| `divide` | `division by zero` | same |
| `null` | `member access within null pointer of type 'const struct Order'` | same idea, Clang's wording |
| `misaligned` | `load of misaligned address ... for type 'const int', which requires 4 byte alignment` | same |
| `bounds` | `index 8 out of bounds for type 'int [8]'` | same |
| `bool` | `load of value 2, which is not a valid value for type 'bool'` | same |
| `float-cast` | **nothing**; reported after adding `-fsanitize=float-cast-overflow` | `1e+10 is outside the range of representable values of type 'int'` |
| `vptr` | `member access within address ... which does not point to an object of type 'Future'` | **nothing**; reported after adding `-fsanitize=vptr` |
| `overflow-check` | **nothing, even at `-O0`**: GCC folds `value + 1 > value` to `true` before the instrumentation | `signed integer overflow` at `-O0` |

Without `-fno-sanitize-recover=all`, GCC printed the `signed-overflow` report and the process exited
with 0.

The last row is the general limit of UBSan: it checks operations that still exist when the
instrumentation runs. An operation the front end or an early pass removed because it "cannot
happen" leaves nothing to check. UBSan finding nothing is not a proof.

### 1.3 Recover, abort, trap and the minimal run-time

| Mode | Flag | Behaviour | Use |
|---|---|---|---|
| recover (default for most checks) | `-fsanitize-recover=...` | print, continue | exploring a legacy code base: collect all reports in one run |
| no-recover | `-fno-sanitize-recover=all` | print, exit non-zero | tests and CI |
| trap | `-fsanitize-trap=all` (GCC 16.2 and Clang 23.1 both document it) | execute a trap instruction: no message, no run-time library; the process dies from `SIGILL` (x86-64 `ud2`) | freestanding code; checks left on in a release build |
| minimal run-time | `-fsanitize-minimal-runtime` (Clang) | very small logging run-time, no `vptr` | Clang's documentation offers it for production use |

- With `-fsanitize=undefined -fsanitize-trap=all` the `shift` case above exits with status 132
  (128 + `SIGILL`) on GCC 16.2 and prints nothing. The core file or the debugger gives the location.
- A trap-mode check on a hot path is a compare and a never-taken branch per checked operation. That
  is cheap, not free: measure the release build with and without it before deciding.
- `-fsanitize-trap=vptr` is not allowed on either compiler: that check needs the run-time.
- Stack traces: `UBSAN_OPTIONS=print_stacktrace=1`, with `-g -fno-omit-frame-pointer` and
  `llvm-symbolizer` in `PATH` for Clang. `report_error_type=1` puts the check name in the summary
  line.
- Suppress one known report at run time with `UBSAN_OPTIONS=suppressions=file` and lines
  `check-name:file-or-function` (only for recoverable checks, and the binary needs symbols), or in
  source with `__attribute__((no_sanitize("signed-integer-overflow")))`.
- GCC's `-ftrapv` is not a substitute: GCC's manual says of UBSan that `-ftrapv` traps without a
  message, and Clang's that `signed-integer-overflow` covers everything `-ftrapv` does.

## 2. ThreadSanitizer

### 2.1 What it sees

TSan records, for each 8 bytes of application memory, a few recent accesses (thread, logical time,
read or write) in shadow memory, and keeps a vector clock per thread that is updated at every
synchronisation operation it knows: mutex lock and unlock, thread create and join, atomic
operations, condition variables, and more. On each instrumented access it compares with the recorded
accesses: two accesses to the same location, at least one a write, from different threads, with no
happens-before relation between them, is a data race. It also reports lock-order inversions,
destroying a locked mutex, thread leaks, and signal-unsafe calls in signal handlers (sanitizer
wiki, "ThreadSanitizerDetectableBugs").

What follows from the mechanism:

- **It reports races that happened in this execution**, not all races in the program. The two
  accesses must both be executed, on the code path the test takes. It does not need the "bad"
  interleaving in wall-clock terms: the two accesses only have to be unordered by synchronisation.
  That is why TSan finds races that never visibly fail in testing.
- **Only a bounded number of previous accesses is remembered per location**, so an old access can be
  evicted before the conflicting one arrives. The wiki states there is a small probability of
  missing a race for this reason. `TSAN_OPTIONS=history_size=7` enlarges the per-thread history used
  to restore the *stack* of the earlier access (reports that say "failed to restore the stack").
- **It understands the synchronisation it intercepts.** Hand-written synchronisation is understood
  through the atomic operations it is built from; a lock built on raw `futex` system calls or
  shared memory with another process is invisible, which gives false reports. Code not compiled
  with `-fsanitize=thread` gives both false reports and missed races.
- **It does not judge memory orderings.** A lock-free structure whose atomics use an ordering that
  is too weak for another architecture has no data race in the language sense on the accesses TSan
  sees, and runs clean on x86-64. See `.claude/skills/cpp-lock-free-concurrency/SKILL.md` for the
  tools that explore orderings. The option `force_seq_cst_atomics=1` treats every atomic operation
  as sequentially consistent, which helps to tell an ordering bug from a logic bug.
- **A race-free program can still be wrong**: atomicity violations (check-then-act on two atomics),
  deadlocks that need a specific timing, lost wake-ups.

### 2.2 Building and running

```bash
# not executed here; flags as in the GCC 16.2 and Clang 23.1 manuals
clang++ -std=c++20 -O1 -g -fsanitize=thread app.cpp
g++     -std=c++20 -O1 -g -fsanitize=thread app.cpp
TSAN_OPTIONS="halt_on_error=1 second_deadlock_stack=1 history_size=4" ./a.out
```

- Everything is compiled with the flag, including libraries where possible. Clang's documentation:
  static linking of libc or libstdc++ is not supported, and the executable is built position
  independent (Clang adds `-fPIE -pie` itself).
- Not combinable with ASan or LSan. Combinable with UBSan.
- Cost by Clang's documentation: 5x to 15x time, 5x to 10x memory.
- Options are separated by spaces in `TSAN_OPTIONS`. The default exit status after a report is 66,
  and `halt_on_error` is 0: the program continues and reports each distinct race once.
- **GCC**: a call to `std::atomic_thread_fence` compiled with `-fsanitize=thread` gives
  `warning: 'atomic_thread_fence' is not supported with '-fsanitize=thread' [-Wtsan]` on GCC 16.2
  (an error under `-Werror`). Code that uses fences, such as a seqlock, needs `-Wno-error=tsan`
  in that configuration and a note that TSan does not model the fence.
- **Address space layout.** TSan needs its shadow at fixed addresses. Clang's documentation: with
  ASLR disabled it can fail with "FATAL: ThreadSanitizer can not mmap the shadow memory", and GDB
  disables ASLR by default, so debug a TSan binary with
  `gdb -ex 'set disable-randomization off' --args ./a.out`.
- New in the Clang 23.1 documentation: `enable_adaptive_delay=1` injects delays at synchronisation
  points to reach more interleavings (off by default).

### 2.3 Reports

<!-- test: gcc | -O1 -g -fsanitize=thread | args race | expect /ThreadSanitizer: data race/ | exit 66 -->
<!-- test: clang | -O1 -g -fsanitize=thread | args race | expect /ThreadSanitizer: data race/ | exit 66 -->
<!-- test: libcxx | -O1 -g -fsanitize=thread | args race | expect /ThreadSanitizer: data race/ | exit 66 -->
<!-- test: gcc | -O1 -g -fsanitize=thread | args lock-order | expect /lock-order-inversion/ | exit 66 -->
<!-- test: clang | -O1 -g -fsanitize=thread | args lock-order | expect /lock-order-inversion/ | exit 66 -->
<!-- test: gcc | -O1 -g -fsanitize=thread | exit 0 -->
<!-- test: clang | -O1 -g -fsanitize=thread | exit 0 -->
```cpp
// C++20
// "race": two threads increment a plain int. "lock-order": two mutexes taken in both orders.
// With no argument the counter is atomic and the lock order is consistent.
#include <atomic>
#include <cstdio>
#include <mutex>
#include <string_view>
#include <thread>

namespace {

int plain_counter = 0;
std::atomic<int> atomic_counter{0};
std::mutex book_mutex;
std::mutex risk_mutex;

void count(bool racy) {
    for (int i = 0; i < 10'000; ++i) {
        if (racy) {
            ++plain_counter;  // unsynchronised read-modify-write from two threads
        } else {
            atomic_counter.fetch_add(1, std::memory_order_relaxed);
        }
    }
}

void book_then_risk() {
    const std::scoped_lock book(book_mutex);
    const std::scoped_lock risk(risk_mutex);
}

void risk_then_book() {
    const std::scoped_lock risk(risk_mutex);
    const std::scoped_lock book(book_mutex);
}

}  // namespace

int main(int argc, char** argv) {
    const std::string_view which = argc > 1 ? argv[1] : "";
    const bool racy = which == "race";
    {
        std::jthread first(count, racy);
        std::jthread second(count, racy);
    }
    {
        // The two threads never run at the same time, so this cannot deadlock here.
        std::jthread first(book_then_risk);
        first.join();
        std::jthread second(which == "lock-order" ? risk_then_book : book_then_risk);
    }
    std::printf("plain=%d atomic=%d\n", plain_counter, atomic_counter.load());
    return 0;
}
```

- `race`: GCC 16.2 and Clang 23.1 (both libraries) print `WARNING: ThreadSanitizer: data race`, with
  "Write of size 4 at ... by thread T2", "Previous write of size 4 at ... by thread T1", the
  location ("Location is global 'plain_counter'") and where each thread was created. Exit status 66.
- `lock-order`: `WARNING: ThreadSanitizer: lock-order-inversion (potential deadlock)` with the cycle
  "M0 => M1 => M0" and the stacks of both acquisitions, although the program did not deadlock and
  cannot in this run. `second_deadlock_stack=1` adds the stack of the first lock of each pair.
- Read a race report in this order: the location line (which object), the two access stacks (which
  code), the mutexes held by each ("Mutex M1 ... is held" lines, when present) and the thread
  creation stacks (which threads). The fix is decided by ownership of the object, not by the two
  lines: who is supposed to own it, and through which mechanism the other thread should have gone.

### 2.4 Suppressing and annotating

- `TSAN_OPTIONS=suppressions=file` with lines `race:<function, file or global>`,
  `thread:<leaked thread name>`, `called_from_lib:<library>`, `deadlock:<function>`. Use it for
  third-party code only, with the narrowest pattern.
- `__attribute__((no_sanitize("thread")))` on a function turns off instrumentation of its plain
  loads and stores; Clang's `-fsanitize-ignorelist` removes instrumentation of a file or function
  entirely and, by its documentation, can cause false reports because synchronisation there is no
  longer seen.
- A benign-looking race (a statistics counter read without a lock) is still undefined behaviour.
  Make it a relaxed atomic; on x86-64 the load and store compile to the same instructions.
- Compile-time help, Clang only: Thread Safety Analysis (`-Wthread-safety` with `GUARDED_BY` and
  related annotations on mutex wrappers) reports access to guarded data without its lock on every
  path, executed or not.

## 3. Helgrind and DRD

Valgrind's two thread checkers work on the unmodified binary and understand POSIX threads
primitives.

- **Helgrind** reports misuse of the pthreads API, lock-order inconsistencies and data races.
- **DRD** reports data races, API misuse, and locks held longer than a threshold
  (`--exclusive-threshold`, `--shared-threshold`, in milliseconds), which makes it a lock
  contention finder as well.
- Both serialise the threads onto one core and are much slower than TSan, and both need help to
  understand lock-free code and custom primitives (client requests from `valgrind/helgrind.h`,
  `valgrind/drd.h`). Use them when the program cannot be rebuilt with TSan.

```bash
# not executed here; tool names and options from the Valgrind 3.28 manual
valgrind --tool=helgrind ./app
valgrind --tool=drd --exclusive-threshold=10 ./app
```

## 4. RealtimeSanitizer

RTSan (Clang 20 and later, `-fsanitize=realtime`) answers the question a latency-critical thread
cares about: did this function, or anything it called, enter code with unbounded execution time?
A function is declared real-time with `[[clang::nonblocking]]`. While such a function is on the
stack, an intercepted call to `malloc`, `free`, `pthread_mutex_lock`, a blocking system call
wrapper and similar functions is reported as `unsafe-library-call`; a call to a function you
marked `[[clang::blocking]]` is reported as `blocking-call`. Clang's documentation calls the
slowdown negligible.

<!-- test: clang | -O1 -g -fsanitize=realtime | args grow | expect /RealtimeSanitizer: unsafe-library-call/ | exit nonzero -->
<!-- test: libcxx | -O1 -g -fsanitize=realtime | args grow | expect /RealtimeSanitizer: unsafe-library-call/ | exit nonzero -->
<!-- test: clang | -O1 -g -fsanitize=realtime | exit 0 -->
```cpp
// C++20
// A hot-path function that must not allocate. The vector is reserved at start-up; with the
// argument "grow" one message too many arrives and push_back reallocates.
#include <cstddef>
#include <cstdio>
#include <string_view>
#include <vector>

#if defined(__clang__) && defined(__has_cpp_attribute)
#  if __has_cpp_attribute(clang::nonblocking)
#    define NONBLOCKING [[clang::nonblocking]]
#  endif
#endif
#if !defined(NONBLOCKING)
#  define NONBLOCKING
#endif

namespace {

constexpr std::size_t expected_messages = 64;

void on_message(std::vector<int>& window, int price) NONBLOCKING {
    window.push_back(price);  // no allocation while size() < capacity()
}

}  // namespace

int main(int argc, char** argv) {
    const bool grow = argc > 1 && std::string_view(argv[1]) == "grow";
    std::vector<int> window;
    window.reserve(expected_messages);  // start-up: allocation is allowed here
    const std::size_t messages = grow ? expected_messages + 1 : expected_messages;
    for (std::size_t i = 0; i < messages; ++i) on_message(window, static_cast<int>(i));
    std::printf("stored %zu prices\n", window.size());
    return 0;
}
```

With `grow`, Clang 23.1 prints `ERROR: RealtimeSanitizer: unsafe-library-call` and "Intercepted call
to real-time unsafe function `malloc` in real-time context!" with the stack through
`std::vector::push_back` to `on_message`, and exits non-zero. Without the argument it is silent.

- It is a run-time check: it reports what the tests execute. The 65th message has to be in the test.
- The compile-time counterpart is Clang's Function Effect Analysis: the same attribute, checked by
  `-Wfunction-effects`, which warns when a `nonblocking` function calls anything not known to be
  `nonblocking`. Clang 23.1 with that option reports `push_back` above whatever the capacity:
  "function with 'nonblocking' attribute must not call non-'nonblocking' function
  'std::vector<int>::push_back'". It is not part of `-Wall -Wextra`. The two are designed to be
  used together: the static check for code you can annotate, RTSan for what goes through libraries.
- Options in `RTSAN_OPTIONS` (colon separated): `halt_on_error` (default true),
  `suppressions=file` with lines `function-name-matches:<pattern>` and
  `call-stack-contains:<pattern>`. In code, `__rtsan::ScopedDisabler` from
  `<sanitizer/rtsan_interface.h>` disables the check for a scope.
- It catches calls it intercepts. A page fault, a preemption, a spin that waits on another thread
  or a slow system call it does not know are not reported; those need the measurements in
  `.claude/skills/low-latency-hpc-engineering/SKILL.md`.
- GCC and MSVC have no equivalent. The counting `operator new` test in
  `.claude/skills/cpp-memory-allocators/references/allocation-cost-and-detection.md` covers
  allocation on any compiler.

## 5. TypeSanitizer

TySan (`-fsanitize=type`, Clang 20 and later) detects strict-aliasing violations: an access through
an lvalue of a type that the type-based alias analysis says cannot alias the stored object. That is
the class of undefined behaviour behind "works at `-O0`, breaks at `-O2`, works again with
`-fno-strict-aliasing`".

<!-- test: clang | -O1 -g -fsanitize=type | args pun | expect /TypeSanitizer: type-aliasing-violation/ -->
<!-- test: clang | -O1 -g -fsanitize=type | exit 0 -->
```cpp
// C++20
// Reading the bits of a float: through a pointer cast (undefined behaviour) or with std::bit_cast.
#include <bit>
#include <cstdint>
#include <cstdio>
#include <string_view>

#if defined(_MSC_VER) && !defined(__clang__)
#  define NOINLINE __declspec(noinline)
#else
#  define NOINLINE [[gnu::noinline]]
#endif

namespace {

NOINLINE std::uint32_t bits_by_cast(const float* value) {
    return *reinterpret_cast<const std::uint32_t*>(value);  // the defect
}

NOINLINE std::uint32_t bits_by_bit_cast(const float* value) { return std::bit_cast<std::uint32_t>(*value); }

}  // namespace

int main(int argc, char** argv) {
    volatile float price = 101.25F;
    const float copy = price;
    const bool pun = argc > 1 && std::string_view(argv[1]) == "pun";
    const std::uint32_t bits = pun ? bits_by_cast(&copy) : bits_by_bit_cast(&copy);
    std::printf("%08x\n", static_cast<unsigned>(bits));
    return 0;
}
```

With `pun`, Clang 23.1 prints `ERROR: TypeSanitizer: type-aliasing-violation` and "READ of size 4
... with type int accesses an existing object of type float". It prints and continues by default
(`TYSAN_OPTIONS=halt_on_error=1` stops; `print_stacktrace=1` gives full stacks).

Status, from Clang 23.1's own page: "still experimental" and "brand new, and still in development".
Documented limits: about 8x memory, 2x to 3x time in the best case; it cannot run together with
another sanitizer; violations that an earlier optimisation pass removed are not seen; unions and
struct-initialised variables are not reliably instrumented; it follows LLVM's aliasing rules, which
can differ from the standard's. Treat a TySan report as a strong lead and its silence as no
evidence. GCC has no such sanitizer; `-Wstrict-aliasing` catches a few simple cases at compile time.

## 6. Standard library checking modes

These are assertions inside the library, not compiler instrumentation. They find misuse of the
library's own preconditions (index out of range, `front()` on an empty container, invalid iterator)
with a message that names the precondition, and the cheap ones can stay on in production.

| Library | Macro | What it does | ABI |
|---|---|---|---|
| libstdc++ | `_GLIBCXX_ASSERTIONS` | precondition checks such as bounds in `operator[]`; implied at `-O0` since GCC 15 unless `_GLIBCXX_NO_ASSERTIONS` is defined | unchanged |
| libstdc++ | `_GLIBCXX_DEBUG` | debug mode: safe iterators that know their container and detect invalidation; implies `_GLIBCXX_ASSERTIONS` | **changes container sizes**: the manual allows mixing with normal code only if no container instantiation crosses the boundary |
| libstdc++ | `_GLIBCXX_DEBUG_PEDANTIC`, `_GLIBCXX_DEBUG_BACKTRACE` | reject extensions; print a backtrace at the failure (link `-lstdc++exp`) | |
| libc++ | `_LIBCPP_HARDENING_MODE=_LIBCPP_HARDENING_MODE_FAST`, `_EXTENSIVE`, `_DEBUG` (or `_NONE`) | fast: security-critical checks intended for production; extensive: more checks, still cheap; debug: everything, not for production | "no impact on the ABI" (libc++ 23 documentation) |
| MSVC STL | `_ITERATOR_DEBUG_LEVEL` (2 in debug builds, 0 in release) | iterator debugging in debug builds | differs between debug and release builds |

<!-- test: gcc | -O2 -g -D_GLIBCXX_ASSERTIONS | args index | expect /Assertion '__n < this->size\(\)' failed/ | exit 134 -->
<!-- test: libcxx | -O2 -g -D_LIBCPP_HARDENING_MODE=_LIBCPP_HARDENING_MODE_FAST | args index | exit nonzero -->
<!-- test: libcxx | -O2 -g -D_LIBCPP_HARDENING_MODE=_LIBCPP_HARDENING_MODE_DEBUG | args index | expect /vector\[\] index out of bounds/ | exit nonzero -->
<!-- test: gcc | -O2 -g | args index | exit 0 -->
<!-- test: gcc | -O0 -g -D_GLIBCXX_DEBUG | args stale-iterator | expect /attempt to dereference a singular iterator/ | exit 134 -->
<!-- test: gcc | -O2 -g -D_GLIBCXX_ASSERTIONS | args stale-iterator | exit 0 -->
```cpp
// C++20
// "index": operator[] one past the size. "stale-iterator": an iterator used after reallocation.
#include <cstddef>
#include <cstdio>
#include <string_view>
#include <vector>

int main(int argc, char** argv) {
    const std::string_view which = argc > 1 ? argv[1] : "";
    std::vector<int> prices;
    prices.reserve(4);
    prices.assign({100, 101, 102});
    volatile std::size_t three = 3;

    if (which == "index") {
        const std::size_t index = three;
        return prices[index] == 0 ? 0 : 0;  // index 3: inside the capacity, outside the size
    }
    if (which == "stale-iterator") {
        const auto first = prices.begin();
        prices.resize(1024);  // reallocates: every iterator is invalid
        return *first == 0 ? 0 : 0;
    }
    std::printf("%zu prices\n", prices.size());
    return 0;
}
```

Measured:

- `index`, GCC 16.2 `-O2`: no diagnostic, exit 0. With `-D_GLIBCXX_ASSERTIONS`: the message
  "Assertion '__n < this->size()' failed" with the header file and line, then `abort` (exit status
  134).
- `index`, libc++ 23 with the fast mode: the process is terminated by a trap instruction without
  a message (exit status 132). With the debug mode: "libc++ Hardening assertion __n < size()
  failed: vector[] index out of bounds", then `abort`.
- `stale-iterator`, GCC 16.2 with `-D_GLIBCXX_DEBUG`: "Error: attempt to dereference a singular
  iterator", with the iterator's state and its container. With `_GLIBCXX_ASSERTIONS` alone it is
  not detected: plain iterators are raw pointers there. ASan reports this case as a
  heap-use-after-free instead.

For a low-latency build: the cost of `_GLIBCXX_ASSERTIONS` or libc++'s fast mode is a compare and a
predictable branch per checked call, which the optimiser removes where it can prove the index in
range. Whether that is acceptable on the hot path is a measurement on the release build, not a
guess; many latency-critical code bases keep it on everywhere and remove it only in loops where a
profile shows it. `_GLIBCXX_DEBUG` is a test configuration only: it changes complexity and layout.

## 7. Which combinations to run

| Configuration | Flags | Finds |
|---|---|---|
| A | `-fsanitize=address,undefined -fno-sanitize-recover=all` plus library assertions; on Clang add `-fsanitize=vptr`, on GCC `-fsanitize=float-cast-overflow` | memory errors, leaks, undefined behaviour |
| B | `-fsanitize=thread` (optionally with `undefined`) | data races, lock order |
| C (Clang) | `-fsanitize=memory -fsanitize-memory-track-origins` with an instrumented libc++ | uninitialised reads |
| D (Clang) | `-fsanitize=realtime` | blocking calls on annotated real-time paths |
| E (Clang, exploratory) | `-fsanitize=type` | strict-aliasing violations |

A and B on every change; C where the investment in an instrumented dependency chain was made; D for
the hot-path tests; E when a miscompilation is suspected (`method-and-triage.md`). CMake wiring is
in `.claude/skills/cpp-testing/references/coverage-sanitizers-fuzzing.md`.

## Sources

- Clang 23.1: UndefinedBehaviorSanitizer, ThreadSanitizer, RealtimeSanitizer, TypeSanitizer,
  Function Effect Analysis, Thread Safety Analysis; https://releases.llvm.org/23.1.0/tools/clang/docs/
- LLVM sources, `compiler-rt/lib/ubsan/ubsan_flags.inc`, `tsan/rtl/tsan_flags.inc`,
  `rtsan/rtsan_flags.inc` (main branch, 2026-11-27).
- GCC 16.2 manual: "Program Instrumentation Options" (`-fsanitize=undefined` and its sub-options,
  `-fsanitize-recover`, `-fsanitize-trap`, `-fsanitize=thread`), "Warning Options" (`-Wtsan`).
- Sanitizer wiki: ThreadSanitizerCppManual, ThreadSanitizerAlgorithm, ThreadSanitizerDetectableBugs,
  ThreadSanitizerSuppressions, ThreadSanitizerDeadlockDetector, ThreadSanitizerFlags.
- Valgrind 3.28 manual: "Helgrind: a thread error detector", "DRD: a thread error detector".
- libstdc++ manual: "Macros", "Debug Mode" (using, semantics).
- libc++ 23.1: "Hardening Modes"; https://releases.llvm.org/23.1.0/projects/libcxx/docs/Hardening.html
- Microsoft Learn: "_ITERATOR_DEBUG_LEVEL".
