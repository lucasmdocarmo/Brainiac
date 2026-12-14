# Debugging concurrency: hangs, deadlocks, races and failures that will not repeat

How to get from "it hangs" or "it fails once a week" to a cause. The detectors themselves
(ThreadSanitizer, Helgrind, DRD) are described in `sanitizers-ub-threads-realtime.md`; GDB's thread
commands and `rr` in `gdb-and-rr.md`. Designing lock-free code and choosing memory orderings is
`.claude/skills/cpp-lock-free-concurrency/SKILL.md`. Checked on 2026-11-27 (sources at the end).
The two C++ programs were compiled without warnings on GCC 16.2, Clang 23.1 (libstdc++ 15 and
libc++ 23) and MSVC 19.51 and run, and run again under ThreadSanitizer on GCC and Clang. Debugger
sessions and shell commands were **not executed here**.

## 1. Classify the failure first

| What is observed | Likely class | First evidence to collect |
|---|---|---|
| process alive, no progress, **no CPU** | deadlock, lost wake-up, or blocked in a system call | every thread's stack (section 2) |
| process alive, no progress, **one or more cores at 100%** | livelock, a spin loop waiting for a condition that never comes, or an infinite loop on corrupted data | several stack snapshots of the busy thread a second apart |
| wrong result, sometimes | data race, atomicity violation (check-then-act), ordering bug | ThreadSanitizer on the failing test; then `rr --chaos` |
| crash in code that looks correct, different place each time | memory corrupted by another thread: race on a container, use after free across threads | AddressSanitizer and ThreadSanitizer, separately; `rr` with a watchpoint |
| fails only in the optimised build, or only on Arm | missing synchronisation that x86-64's stronger ordering or `-O0`'s memory traffic hides | ThreadSanitizer; review of every `memory_order` weaker than `seq_cst` |
| latency spike, not a failure | contention, priority inversion, false sharing, preemption | not this file: `.claude/skills/low-latency-hpc-engineering/SKILL.md` |

Name the threads. A stack list of forty anonymous threads is unreadable; with names the stuck
component is visible at once. On Linux `pthread_setname_np` sets a name of at most 15 characters
plus the terminator (pthread_setname_np(3)); GDB shows it in `info threads`, and it is the `%e` of
a core file name.

## 2. A process that makes no progress

Take a snapshot of every thread without keeping the process stopped longer than needed:

```bash
# not executed here; tools from gstack(1), the GDB manual and elfutils
gstack 12345 > stacks.1.txt                       # shipped with GDB: all threads, then detaches
eu-stack -p 12345 > stacks.1.txt                  # elfutils: the same without GDB
gdb -q -batch -ex 'thread apply all bt' -p 12345  # the long form, with whatever else you add
top -H -p 12345                                   # per-thread CPU: which threads are spinning
grep ctxt /proc/12345/task/*/status               # voluntary and involuntary context switches per thread
```

Take two or three snapshots a few seconds apart. A thread with the same stack in all of them and no
CPU is blocked; a thread whose stack changes is working; a thread with the same few frames and a
full core is spinning. `pstack` on some distributions is the same script as `gstack`. All of these
need `ptrace` permission (`gdb-and-rr.md` section 2) and stop the process briefly.

Reading the innermost frames of a blocked thread:

| Innermost frames mention | The thread is |
|---|---|
| a futex wait under `pthread_mutex_lock` (frame names vary with the glibc version) | waiting for a mutex: find the owner (below) |
| `pthread_cond_wait`, `pthread_cond_timedwait` | waiting on a condition variable: either correctly idle, or the wake-up was lost |
| `pthread_rwlock_rdlock`, `pthread_rwlock_wrlock` | waiting for a reader-writer lock |
| `epoll_wait`, `poll`, `read`, `recv`, `accept` | waiting for I/O: correct for an event loop, wrong for a thread that should be computing |
| `pthread_join`, `std::thread::join` | waiting for another thread to finish: follow that thread |
| a system call such as `fsync`, `write` to a full pipe, DNS resolution | blocked in the kernel on something external |
| user code only, with CPU time growing | spinning or looping |

### Finding the owner of a mutex

A thread blocked in `pthread_mutex_lock` has the mutex as its argument. In glibc the
`pthread_mutex_t` has a member `__data.__owner` that holds the kernel thread ID (LWP) of the owner
(glibc source, `struct __pthread_mutex_s`). GDB's `info threads` prints the LWP of every thread, so
the wait-for graph can be built by hand:

```gdb
# not executed here
(gdb) thread 7
(gdb) bt                              # ... pthread_mutex_lock (mutex=0x55555576b2a0) ... OrderBook::add ...
(gdb) frame 3                         # a frame of your code that names the std::mutex
(gdb) p book_mutex                    # libstdc++: the pthread_mutex_t is the member _M_mutex
(gdb) p book_mutex._M_mutex.__data.__owner
$1 = 48213                            # LWP of the owner
(gdb) info threads                    # find "LWP 48213": say it is thread 4
(gdb) thread 4
(gdb) bt                              # what the owner is doing; if it waits for a mutex, repeat
```

- glibc ships GDB pretty-printers for its lock types (`nptl-printers.py`): when they are loaded,
  `p mutex` prints "Status", "Owner ID" and the mutex type directly.
- In an optimised build the argument may show as `<optimized out>` in the glibc frame. Use a
  frame of your own code where the mutex is a member or a global, or install glibc's debug
  information (debuginfod, `core-dumps-and-debug-info.md` section 4).
- A cycle in the graph is a deadlock. A chain that ends in a thread which is running, or blocked in
  I/O while holding the lock, is not a deadlock: it is a lock held across a slow operation.
- An owner of 0 with a blocked waiter, or an owner LWP that is not in `info threads`, means the
  owner thread exited or was cancelled while holding the lock, or the mutex memory was overwritten.
- `std::shared_mutex`, condition variables and semaphores record no owner. For those, look for the
  thread that should have released or signalled, and ask why it did not.
- Everything here works the same on a core file (`gcore`, or a core from `kill -ABRT`), which is
  the way to analyse a production hang: capture, restart the service, analyse offline.

### The usual causes

- **Lock order inversion**: thread A holds M1 and wants M2, thread B holds M2 and wants M1.
- **Self-deadlock**: a thread locks a non-recursive mutex it already holds, usually through a
  callback invoked under the lock. The owner field equals the waiter's own LWP.
- **Lost wake-up**: `notify_one` ran before the waiter started waiting and the waiter does not
  re-check a predicate, or the state was changed without holding the mutex the waiter uses. The
  waiter sits in `pthread_cond_wait` while the condition it waits for is true: print the predicate's
  variables.
- **A callback or a destructor run under a lock** that takes another lock, logs synchronously, or
  blocks on I/O.
- **Joining a thread from itself, or from a thread it waits for.**
- **Fork in a multi-threaded process**: the child has one thread and copies of mutexes that other
  threads held at the time of the fork; the first `malloc` in the child can block forever.
- **A signal handler that takes a lock** the interrupted thread already holds.

## 3. Finding lock-order problems before they deadlock

A lock-order inversion deadlocks only when two threads interleave in a narrow window. Tools that
look at the order itself find it on any run that takes both paths.

| Tool | How | Limits |
|---|---|---|
| ThreadSanitizer | records the order in which each thread acquires mutexes and reports a cycle (`lock-order-inversion (potential deadlock)`) even when no deadlock happened | sees `pthread` mutexes, rwlocks and spinlocks; both orders must be executed by the tests |
| Helgrind | the same idea under Valgrind, no rebuild | slow; serialises threads |
| Clang Thread Safety Analysis | compile time: `ACQUIRED_BEFORE` / `ACQUIRED_AFTER` on mutex declarations, `EXCLUDES` on functions that must not be called with a lock held | needs annotated mutex wrappers; no alias analysis; new checks start in `-Wthread-safety-beta`, which is off by default |
| a lock hierarchy checked at run time | every mutex gets a level; taking a mutex whose level is not below the lowest level currently held is an error (program below) | you assign the levels; only as good as the tests that run with it on |
| `std::scoped_lock(m1, m2)` | locks several mutexes with a deadlock-avoidance algorithm | only helps where both are taken at one place |

The hierarchy check is portable and cheap enough to leave on in debug and test builds:

<!-- test: gcc | -O1 -g | args invert | expect /lock order violation: level 200 requested while holding level 100/ | exit 134 -->
<!-- test: clang | -O1 -g | args invert | expect /lock order violation: level 200 requested while holding level 100/ | exit 134 -->
<!-- test: gcc | -O1 -g -fsanitize=thread | exit 0 -->
<!-- test: clang | -O1 -g -fsanitize=thread | exit 0 -->
```cpp
// C++20
// A mutex with a level. A thread may only take a mutex whose level is lower than every level it
// already holds; a violation is reported at the point of the wrong acquisition, on every run.
#include <climits>
#include <cstdio>
#include <cstdlib>
#include <mutex>
#include <string_view>
#include <thread>

class OrderedMutex {
public:
    explicit OrderedMutex(unsigned level) : level_(level) {}
    OrderedMutex(const OrderedMutex&) = delete;
    OrderedMutex& operator=(const OrderedMutex&) = delete;

    void lock() {
        check_order();
        mutex_.lock();
        previous_level_ = lowest_held_level;  // written only while the mutex is held
        lowest_held_level = level_;
    }
    void unlock() {
        lowest_held_level = previous_level_;  // assumes release in reverse order of acquisition
        mutex_.unlock();
    }

private:
    void check_order() const {
        if (level_ >= lowest_held_level) {
            std::fprintf(stderr, "lock order violation: level %u requested while holding level %u\n",
                         level_, lowest_held_level);
            std::abort();  // a core here shows the stack of the wrong acquisition
        }
    }

    static inline thread_local unsigned lowest_held_level = UINT_MAX;
    std::mutex mutex_;
    unsigned level_;
    unsigned previous_level_ = UINT_MAX;
};

namespace {

OrderedMutex book_mutex{200};  // outer
OrderedMutex risk_mutex{100};  // inner: may be taken while holding book_mutex, never the reverse
int accepted_orders = 0;

void accept_order() {
    const std::scoped_lock book(book_mutex);
    const std::scoped_lock risk(risk_mutex);
    ++accepted_orders;
}

void recompute_limits_wrongly() {
    const std::scoped_lock risk(risk_mutex);
    const std::scoped_lock book(book_mutex);  // inversion: reported even with a single thread
    ++accepted_orders;
}

}  // namespace

int main(int argc, char** argv) {
    const bool invert = argc > 1 && std::string_view(argv[1]) == "invert";
    {
        std::jthread first(accept_order);
        std::jthread second(accept_order);
    }
    if (invert) recompute_limits_wrongly();
    std::printf("accepted=%d\n", accepted_orders);
    return 0;
}
```

With `invert` the program aborts with "lock order violation: level 200 requested while holding
level 100" on GCC 16.2 and Clang 23.1, although only one thread is running and no deadlock is
possible at that moment. Trade-offs: a thread-local read and a compare per acquisition (compile it
out of the release build if a measurement says so); the levels are a design decision that must be
written down; locks released out of order need a different bookkeeping.

## 4. Triage of a data race report

A ThreadSanitizer report is a fact about the program, not a suggestion: two unsynchronised
accesses, one of them a write, is undefined behaviour whatever the hardware does with it. Work
through it in this order:

1. **Which object?** The "Location" line: a global, a heap block with its allocation stack, or a
   stack variable of another thread.
2. **Who is supposed to own it?** One thread exclusively, a mutex, an atomic, or a hand-off through
   a queue. If nobody can say, that is the bug, and the two stacks are only where it showed.
3. **Which of the two accesses broke the rule?** Usually one side follows the rule (it holds the
   mutex; the report lists it under "Mutex ... held") and the other does not.
4. **Fix the design, not the line.** Typical fixes, from least to most shared state: give each
   thread its own copy and merge; hand the object over through a queue; make the field atomic
   (when it is one independent value); protect the whole invariant with one mutex (when several
   fields must change together).
5. **Run the test again under TSan**, and keep it running there.

Patterns that come back in every code base:

| Report | Usual cause | Wrong fix | Right fix |
|---|---|---|---|
| race on a counter or flag | "it is only a statistic" | suppress it | `std::atomic` with relaxed ordering: on x86-64 the load and store are plain moves |
| race inside `std::string`, `std::vector`, `std::map`, `shared_ptr` *object* | a container or pointer read while another thread modifies it | atomics around the size | a mutex, a copy handed over, or `std::atomic<std::shared_ptr<T>>` (C++20) |
| race between a destructor and a method | an object destroyed while a callback or a worker still uses it | a sleep before destruction | stop and join the users first; `std::jthread` and a stop token (C++20) |
| race on a lazily initialised pointer | hand-written double-checked locking | `volatile` | a function-local static, or `std::call_once` |
| race on `errno`-like or cached state in a "const" method | hidden mutable cache | making the method non-const | a mutex inside, or no cache |
| race in a third-party library | library documented as not thread-safe and used from two threads | a suppression | one owner thread, or external locking |

A suppression is for a report in code you cannot change, with a comment that says who was asked
to fix it. A report that is "known and harmless" trains everyone to ignore the next one.

What ThreadSanitizer will not report, so the absence of reports does not close the investigation:
atomicity violations built from individually synchronised steps, a memory ordering that is too
weak but involves only atomic accesses, races in code paths the test did not run, and races
through memory shared with another process.

## 5. Failures that will not repeat

A failure that disappears when a log line is added, under the debugger, or at `-O0` depends on
timing or on memory layout. Do not try to reason from one occurrence. Make it frequent, or make it
replayable.

**Make it replayable.** `rr record --chaos` in a loop until it fails, then `rr replay`
(`gdb-and-rr.md` section 8). One recorded failure can be examined as often as needed, backwards.
This is the first choice whenever `rr` runs on the machine and the failure does not depend on real
parallel execution.

**Make the detector find it without the failure.** ThreadSanitizer needs the two conflicting
accesses to be executed, not to collide. Clang 23.1's `TSAN_OPTIONS=enable_adaptive_delay=1`
perturbs scheduling at synchronisation points to reach more interleavings.

**Make it frequent.**

- Start all threads at the same instant (a `std::latch`), run the racy section in a loop, and run
  the whole test thousands of times.
- Change the scheduling pressure: more threads than cores (`taskset -c 0,1` to confine the process
  to two cores) makes preemption inside critical sections likely; the opposite, one thread per
  core, makes real simultaneous access likely. Different bugs need different pressure.
- Insert yields or short sleeps at the suspected points, chosen by a seeded random generator, and
  **print the seed**, so that a failing schedule can be tried again.
- Shrink the window's opposite side: make the non-racy part smaller, so the threads spend a larger
  fraction of their time in the window.
- Run under load from other processes; run on the slowest and on the largest machine available.

**Record instead of printing.** `printf` takes locks and system calls and hides races. A flight
recorder does not: a fixed-size ring per thread into which the hot path writes a timestamp and a
few integers with plain stores, dumped by the crash handler or read from the core. It costs a
handful of instructions and stays in the release build. Design it with the logging skill of your
code base; from a core, the ring is just memory to print.

**State the invariant and check it.** An assertion at the place where the invariant is first
broken turns a mysterious late crash into an immediate, local one, and gives `rr` or a core a
precise stopping point.

A small harness that implements the first and third points:

<!-- test: gcc | -O1 -g -fsanitize=thread | exit 0 -->
<!-- test: clang | -O1 -g -fsanitize=thread | exit 0 -->
```cpp
// C++20
// Stress harness: all threads start together, each iteration may yield at a seeded random point,
// and the seed is printed so that a failing run can be repeated with the same decisions.
#include <atomic>
#include <cstdio>
#include <cstdlib>
#include <latch>
#include <mutex>
#include <random>
#include <thread>
#include <vector>

#if defined(__linux__)
#include <pthread.h>
#endif

namespace {

void name_this_thread(unsigned index) {
#if defined(__linux__)
    char name[16];  // at most 15 characters plus the terminator
    std::snprintf(name, sizeof name, "stress-%u", index);
    // A failure only costs the name in stack listings; report it instead of dropping it.
    if (pthread_setname_np(pthread_self(), name) != 0) std::fputs("could not name a thread\n", stderr);
#else
    static_cast<void>(index);
#endif
}

template <typename Body>
void run_together(unsigned thread_count, unsigned iterations, unsigned seed, Body body) {
    std::latch start(1);
    std::vector<std::jthread> threads;
    threads.reserve(thread_count);
    for (unsigned t = 0; t < thread_count; ++t) {
        threads.emplace_back([&, t] {
            name_this_thread(t);
            std::minstd_rand random(seed + t);  // per-thread generator: no shared state
            start.wait();
            for (unsigned i = 0; i < iterations; ++i) {
                if (random() % 8 == 0) std::this_thread::yield();
                body(t, i);
            }
        });
    }
    start.count_down();
}  // jthread joins here

struct Account {
    std::mutex mutex;
    long balance = 0;
};

}  // namespace

int main(int argc, char** argv) {
    const unsigned seed = argc > 1 ? static_cast<unsigned>(std::strtoul(argv[1], nullptr, 10)) : 12345U;
    constexpr unsigned thread_count = 4;
    constexpr unsigned iterations = 20'000;

    Account account;
    std::atomic<long> expected{0};
    run_together(thread_count, iterations, seed, [&](unsigned thread, unsigned) {
        const long amount = static_cast<long>(thread) + 1;
        {
            const std::scoped_lock lock(account.mutex);
            account.balance += amount;  // the invariant under test
        }
        expected.fetch_add(amount, std::memory_order_relaxed);
    });

    const bool ok = account.balance == expected.load();
    std::printf("seed=%u balance=%ld expected=%ld %s\n", seed, account.balance, expected.load(),
                ok ? "ok" : "MISMATCH");
    return ok ? 0 : 1;
}
```

It passes as written, also under ThreadSanitizer. With the lock removed, three native runs on
Compiler Explorer (GCC 16.2) all printed a mismatch, and ThreadSanitizer reported the data race on
the first run. The sanitizer reports the race whether or not the totals happen to differ, which
is the reason to run stress tests under it and not only natively. A
seed reproduces the yield decisions, not the operating system's scheduling; for the latter, record
with `rr`.

## 6. Lock-free and wait-free code

The debugger is the wrong first tool here: the failing interleaving involves a handful of
instructions and vanishes when observed. The order that works:

1. Read the algorithm against its published description and write down the invariant each atomic
   variable carries.
2. ThreadSanitizer on a stress test, for missing synchronisation on the non-atomic data.
3. A test on a weakly ordered machine (AArch64) for orderings that are too weak; x86-64 hides
   those. `TSAN_OPTIONS=force_seq_cst_atomics=1` making a failure disappear points at an ordering.
4. A model checker or an exhaustive interleaving tool for the core of the algorithm.
5. `rr --chaos` for failures that involve preemption at a bad point (rr serialises execution, so it
   does not reproduce effects of real simultaneity).

The tools for steps 3 and 4, the ABA problem, and reclamation are in
`.claude/skills/cpp-lock-free-concurrency/SKILL.md`.

## 7. Checklist for a hang or an intermittent failure

- [ ] Stacks of all threads captured (twice), with thread names; a core taken if the process had to
      be restarted
- [ ] Each blocked thread classified: mutex, condition variable, I/O, join, spin
- [ ] For each mutex waiter: owner found, chain followed to its end
- [ ] The test that reproduces it runs under ThreadSanitizer with no report, and under
      AddressSanitizer with no report
- [ ] If intermittent: attempted with `rr --chaos`; stress harness with printed seed; run count and
      failure rate written down before and after the fix (a fix that moves 1 in 2000 to 0 in 2000
      proves little: run enough iterations to see several failures before, none after)
- [ ] The fix names the owner of the shared state and the mechanism that protects it; no sleeps,
      no retry loops added to hide the window
- [ ] A regression test that fails without the fix, at least under the sanitizer

## Sources

- "Debugging with GDB" (GDB 18): Threads, All-Stop Mode, Attach, Core File Generation.
- glibc sources: `sysdeps/x86/nptl/bits/struct_mutex.h` (`__owner`), `nptl/nptl-printers.py`.
- Linux man-pages: gstack(1), pthread_setname_np(3), proc_pid_status(5), ptrace(2), top(1).
- elfutils 0.198: `src/stack.c` (`eu-stack` options).
- Clang 23.1: ThreadSanitizer, Thread Safety Analysis.
- Sanitizer wiki: ThreadSanitizerCppManual, ThreadSanitizerDeadlockDetector,
  ThreadSanitizerPopularDataRaces.
- Valgrind 3.28 manual: Helgrind.
- cppreference: `std::scoped_lock`, `std::latch`, `std::jthread`, `std::atomic<std::shared_ptr>`.
- rr: wiki "Usage"; `rr record --help` (`--chaos`).
