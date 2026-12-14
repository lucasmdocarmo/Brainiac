# Mutexes done well, and how to measure contention

Lock-free is often the wrong choice. A mutex that is held briefly and rarely contended costs a few
atomic instructions and no system call, is easy to prove correct, works with every data structure,
and is understood by every tool. This file covers using mutexes properly and measuring whether
they are the problem. Linux is the platform for the measuring part.

## Contents

1. What a mutex costs: futex behaviour
2. `std::mutex`, `std::shared_mutex`, `std::scoped_lock`
3. Lock hierarchies
4. Priority inversion and `PTHREAD_PRIO_INHERIT`
5. Rules for critical sections
6. Measuring contention
7. When to leave the mutex
8. Sources

## 1. What a mutex costs: futex behaviour

On Linux with glibc, `std::mutex` is a pthread mutex, and the pthread mutex is built on the futex
system call. futex(7) states the design: "Futex operation occurs entirely in
user space for the noncontended case. The kernel is involved only to arbitrate the contended case."

- **Uncontended lock and unlock:** atomic operations on one word in user space. No system call.
- **Contended lock:** the thread calls `FUTEX_WAIT` with the value it expects the word to have. The
  kernel puts it to sleep only if the word still has that value; otherwise the call fails with
  `EAGAIN` and the thread retries. That comparison is what prevents lost wake-ups.
- **Unlock with waiters:** the owner calls `FUTEX_WAKE`.

So the cost of a contended mutex is not the lock instruction: it is two system calls, a context
switch out and in, a scheduler delay before the woken thread runs, and cold caches when it does.
Under contention that is where the tail latency comes from. Measure the round trip on the target
with `perf bench sched pipe`, and the futex paths with `perf bench futex` (suites `hash`, `wake`,
`wake-parallel`, `requeue`, `lock-pi`).

glibc also has an adaptive mutex type, `PTHREAD_MUTEX_ADAPTIVE_NP` (a GNU extension), which spins
briefly before sleeping; the tunable `glibc.pthread.mutex_spin_count` sets the maximum number of
spins and defaults to 100. `std::mutex` does not select that type.

On Windows `std::mutex` is implemented on the system's own primitives and none of the Linux tools
below apply; on any platform the rules of sections 2 to 5 hold.

## 2. `std::mutex`, `std::shared_mutex`, `std::scoped_lock`

```cpp
// C++17: scoped_lock for two mutexes, shared_mutex for read-mostly data, a checked lock hierarchy
#include <cstdio>
#include <map>
#include <mutex>
#include <optional>
#include <shared_mutex>
#include <stdexcept>
#include <string>
#include <thread>
#include <vector>

struct Account {
    std::mutex mutex;
    long balance{0};
};

// Two locks at once: scoped_lock takes both with a deadlock-avoidance algorithm, so transfer(a, b)
// and transfer(b, a) may run at the same time.
void transfer(Account& from, Account& to, long amount) {
    if (&from == &to) {
        return;  // locking one std::mutex twice is undefined behaviour
    }
    const std::scoped_lock lock(from.mutex, to.mutex);
    from.balance -= amount;
    to.balance += amount;
}

class Directory {  // many readers, few writers
public:
    [[nodiscard]] std::optional<int> find(const std::string& name) const {
        const std::shared_lock lock(mutex_);  // shared: readers do not exclude each other
        const auto it = entries_.find(name);
        return it == entries_.end() ? std::nullopt : std::optional<int>(it->second);
    }
    void set(const std::string& name, int value) {
        const std::unique_lock lock(mutex_);  // exclusive
        entries_[name] = value;
    }

private:
    mutable std::shared_mutex mutex_;
    std::map<std::string, int> entries_;
};

// A mutex with a level. A thread may only lock a mutex whose level is below every level it holds.
// A violation throws at the first wrong acquisition, on every run, instead of deadlocking on some.
class HierarchicalMutex {
public:
    explicit HierarchicalMutex(unsigned level) : level_(level) {}
    void lock() {
        if (level_ >= held_level) {
            throw std::logic_error("lock hierarchy violated");
        }
        mutex_.lock();
        previous_level_ = held_level;  // written while holding mutex_
        held_level = level_;
    }
    void unlock() {  // unlock in reverse order of locking
        held_level = previous_level_;
        mutex_.unlock();
    }

private:
    static thread_local unsigned held_level;
    std::mutex mutex_;
    const unsigned level_;
    unsigned previous_level_{0};
};
thread_local unsigned HierarchicalMutex::held_level = ~0U;  // nothing held

int main() {
    Account a;
    Account b;
    a.balance = 1000;
    Directory directory;
    std::vector<std::thread> threads;
    threads.emplace_back([&] {
        for (int i = 0; i < 20000; ++i) {
            transfer(a, b, 1);
        }
    });
    threads.emplace_back([&] {
        for (int i = 0; i < 20000; ++i) {
            transfer(b, a, 1);
        }
    });
    threads.emplace_back([&] {
        for (int i = 0; i < 2000; ++i) {
            directory.set("depth", i);
        }
    });
    threads.emplace_back([&] {
        for (int i = 0; i < 2000; ++i) {
            (void)directory.find("depth");
        }
    });
    for (std::thread& thread : threads) {
        thread.join();
    }

    HierarchicalMutex session_mutex(200);
    HierarchicalMutex cache_mutex(100);
    bool caught = false;
    {
        const std::lock_guard outer(session_mutex);
        const std::lock_guard inner(cache_mutex);  // 100 below 200: allowed
    }
    try {
        const std::lock_guard outer(cache_mutex);
        const std::lock_guard inner(session_mutex);  // 200 while holding 100: refused
    } catch (const std::logic_error&) {
        caught = true;
    }
    std::printf("total=%ld caught=%d\n", a.balance + b.balance, caught ? 1 : 0);
    return a.balance + b.balance == 1000 && caught ? 0 : 1;
}
```

Compiled as C++17 on GCC 16.2, Clang 23.1 and MSVC 19.51; run on GCC and Clang, also under
`-fsanitize=thread`.

- **Always lock through a guard**: `std::lock_guard` or `std::scoped_lock` (C++17) for a scope,
  `std::unique_lock` when the lock must be released early or handed to a condition variable.
  Never call `lock()` and `unlock()` by hand: an exception or early return leaves the mutex locked.
- **Two or more mutexes at once: `std::scoped_lock lock(a, b);`.** It locks them with a
  deadlock-avoidance algorithm, as if by `std::lock`, so the order of the arguments does not matter.
  Locking the same `std::mutex` twice from one thread is undefined behaviour, hence the
  self-transfer check in the example.
- **`std::shared_mutex` (C++17)** lets readers run together. It pays off only when read sections are
  long enough and reads greatly outnumber writes: taking a shared lock still writes the mutex's
  state, so readers contend for that cache line, and for short sections a plain `std::mutex` is
  often as good or better. Measure. The standard does not say whether readers or writers are
  preferred, so a steady stream of readers may starve a writer on one implementation and not on
  another. For read-mostly data on a hot path the tools are a seqlock or RCU
  (`seqlock-spinlock-rcu.md`), or `std::atomic<std::shared_ptr<T>>` to a snapshot (`reclamation.md`).
- **Condition variables:** wait with a predicate, because wake-ups can be spurious; change the
  shared state while holding the mutex, then notify.
- **`std::recursive_mutex`** hides a design problem (a function that does not know whether its
  caller holds the lock). Split the function into a locking public part and a non-locking private
  part instead.

## 3. Lock hierarchies

A deadlock needs two threads that take the same two locks in opposite orders. If every lock has a
fixed rank and a thread only ever takes locks of lower rank than those it holds, no cycle can form.

- Write the order down where the mutexes are declared ("session before cache before log").
- Enforce it in debug and test builds. `HierarchicalMutex` in the example does it with one
  `thread_local`: the first acquisition in the wrong order throws, on every run, in any thread,
  whether or not a deadlock would have happened this time. A timing-dependent deadlock becomes a
  deterministic test failure.
- ThreadSanitizer has a deadlock detector as well (run-time flag `detect_deadlocks`, on by default
  in Clang 23), for the locks and orders a run actually exercises.
- Do not call code you do not control (callbacks, virtual functions of user types, logging that may
  lock) while holding a lock: you cannot know which locks it takes.
- When two locks of the same rank are needed (two accounts), take them together with
  `std::scoped_lock`.

## 4. Priority inversion and `PTHREAD_PRIO_INHERIT`

A low-priority thread holds a mutex; a high-priority thread waits for it; a medium-priority thread
preempts the low one. The high-priority thread is now delayed by the medium one for as long as it
likes to run. With real-time scheduling this turns a microsecond critical section into an unbounded
delay.

POSIX mutexes have a protocol attribute:

- `PTHREAD_PRIO_NONE` (the default): ownership does not affect priority.
- `PTHREAD_PRIO_INHERIT`: while a thread blocks higher-priority threads on the mutex, it runs at
  the highest priority among them.
- `PTHREAD_PRIO_PROTECT`: the owner runs at the mutex's configured priority ceiling.

On Linux, priority inheritance is implemented by PI futexes (`FUTEX_LOCK_PI`); the uncontended path
still stays in user space. The futex manual describes what is inherited: the waiter's priority if
the waiter runs under `SCHED_FIFO` or `SCHED_RR`, or its bandwidth under `SCHED_DEADLINE`. Nothing
is described for ordinary `SCHED_OTHER` waiters, so the protocol matters for real-time threads and
does not help otherwise.

`std::mutex` offers no way to set the protocol. Wrap a pthread mutex and keep the standard guards:

```cpp
// C++17, POSIX: a mutex with priority inheritance, usable with std::lock_guard and std::unique_lock
#include <pthread.h>

#include <cassert>
#include <cstdio>
#include <mutex>
#include <system_error>
#include <thread>

class PriorityInheritMutex {
public:
    PriorityInheritMutex() {
        pthread_mutexattr_t attributes;
        check(pthread_mutexattr_init(&attributes));
        const int protocol_result = pthread_mutexattr_setprotocol(&attributes, PTHREAD_PRIO_INHERIT);
        const int init_result = protocol_result == 0 ? pthread_mutex_init(&mutex_, &attributes) : protocol_result;
        [[maybe_unused]] const int destroy_result = pthread_mutexattr_destroy(&attributes);
        assert(destroy_result == 0);  // only an invalid attribute object makes this fail
        check(init_result);
    }
    PriorityInheritMutex(const PriorityInheritMutex&) = delete;
    PriorityInheritMutex& operator=(const PriorityInheritMutex&) = delete;
    ~PriorityInheritMutex() {
        [[maybe_unused]] const int result = pthread_mutex_destroy(&mutex_);
        assert(result == 0);  // a failure is a bug in the caller (destroyed while locked)
    }

    void lock() { check(pthread_mutex_lock(&mutex_)); }
    [[nodiscard]] bool try_lock() noexcept { return pthread_mutex_trylock(&mutex_) == 0; }  // EBUSY: held
    void unlock() noexcept {
        [[maybe_unused]] const int result = pthread_mutex_unlock(&mutex_);
        assert(result == 0);  // a failure is a bug in the caller (it does not own the mutex)
    }

private:
    static void check(int result) {
        if (result != 0) {
            throw std::system_error(result, std::generic_category());
        }
    }
    pthread_mutex_t mutex_;
};

int main() {
    PriorityInheritMutex mutex;
    long counter = 0;
    std::thread other([&] {
        for (int i = 0; i < 100000; ++i) {
            const std::lock_guard guard(mutex);
            ++counter;
        }
    });
    for (int i = 0; i < 100000; ++i) {
        const std::lock_guard guard(mutex);
        ++counter;
    }
    other.join();
    std::printf("counter=%ld\n", counter);
    return counter == 200000 ? 0 : 1;
}
```

POSIX only; compiled as C++17 and run on GCC 16.2 and Clang 23.1, also under `-fsanitize=thread`.
Not applicable to MSVC. With `std::condition_variable_any` this type can also be waited on.

A lock-free queue between the real-time thread and the rest is the other standard answer: the
real-time thread never takes a lock that a lower-priority thread can hold. This is one of the cases
where lock-free earns its cost.

## 5. Rules for critical sections

- Keep them short: copy out under the lock, compute outside it.
- No system call, no allocation, no I/O, no logging under a lock on a hot path. Each can block or
  take another lock, and the holder being descheduled is what hurts every waiter.
- One mutex protects one invariant. Say in a comment which members a mutex guards (Clang's
  `-Wthread-safety` annotations can check it).
- Reduce contention before reaching for lock-free: split the data so threads rarely meet (one lock
  per shard or per bucket), or give each thread its own data and merge.
- Keep a mutex and the data it guards together, and away from data that other threads write
  (`false-sharing.md`).

## 6. Measuring contention

Start from the symptom: latency percentiles (p99, p99.9, p99.99, maximum; recorded without
coordinated omission, for example with HdrHistogram) get worse as threads are added, or CPU use is
low while throughput is flat. Then find where threads wait. The user runs these; most need elevated
privileges.

```bash
# 1. Is the process sleeping on futexes, and how often?
perf stat -e context-switches,cpu-migrations -p <pid>     # stop with Ctrl-C
perf trace -s -e futex -p <pid>                   # per-thread summary of futex calls: count, min, avg, max
strace -c -f -e trace=futex -p <pid>              # same idea with strace; much higher overhead

# 2. How long do threads wait to run once they are woken?
perf sched record -- sleep 10                     # system-wide scheduler events for 10 seconds
perf sched latency                                # per task: runtime, switches, average and maximum delay
perf sched timehist                               # per event: wait time, sch delay, run time

# 3. Which code path blocks? Off-CPU stacks (bcc tools).
offcputime -df -p <pid> 30 > out.stacks           # folded stacks, kernel and user, for 30 seconds
flamegraph.pl --color=io --countname=us < out.stacks > offcpu.svg
offwaketime -p <pid> 30                           # blocked stack together with the stack of the waker

# 4. Kernel locks (not pthread mutexes).
perf lock contention -a -b -- sleep 10            # BPF-based, no lockdep kernel needed
```

How to read them:

- **`perf trace -s`**: many futex calls with a long total time means threads really sleep on locks
  or condition variables. Few calls means the mutexes are uncontended; look elsewhere.
- **`perf sched latency` and `timehist`**: "sch delay" is the time between becoming runnable and
  running. A large maximum means the wake-up path, not the lock hold time, is the tail: fewer
  runnable threads than cores, pinning and scheduling policy are the fixes
  (`.claude/skills/low-latency-hpc-engineering/SKILL.md`).
- **Off-CPU flame graph**: the width of a tower is time spent blocked with that stack. Towers that
  end in the futex wait path under `pthread_mutex_lock` name the contended mutex by its caller.
  Off-CPU analysis is the method that directly answers "which lock"; build with frame pointers
  (`-fno-omit-frame-pointer`) so that user stacks are complete.
- **`perf lock contention`** reports locks inside the kernel (spinlocks, kernel mutexes, rw
  semaphores), using the `lock:contention_begin` and `lock:contention_end` tracepoints (Linux 5.19
  and later). It is the tool when the time goes into contended kernel locks, for example
  `mmap_lock` from many threads faulting or mapping memory at once. `perf lock report` needs the
  older lockdep tracepoints (`lock:lock_acquire` and the rest), which exist only in a kernel built
  with `CONFIG_LOCKDEP` and `CONFIG_LOCK_STAT`. Without them, `perf lock record` records the
  contention tracepoints instead, and `perf lock contention` without `-b` reads that recording
  (`tools/perf/builtin-lock.c`).
- **`perf c2c`** (`false-sharing.md`) when threads are running, not sleeping, and still do not
  scale: a contended spinlock or atomic shows up as a hot cache line.

To count acquisitions and hold times of one particular mutex, the reliable way is to instrument it:
wrap the mutex, call `try_lock()` first and count the failures, and time the critical section with a
cheap clock, in a build made for the measurement.

## 7. When to leave the mutex

Move from a mutex to one of the structures in this skill when a measurement shows all of:

1. The lock is contended (section 6), and
2. the critical section is already minimal and the data cannot be split or made per-thread, and
3. the requirement is a bound on tail latency that a preempted lock holder breaks, or one side must
   never block (a real-time or interrupt-like thread).

Then choose the weakest structure that fits (an SPSC ring before an MPMC queue), keep the mutex
version as the baseline for both correctness tests and benchmarks, and report percentiles of both.

## 8. Sources

- futex(7), futex(2) and its per-operation pages (`FUTEX_WAIT`, `FUTEX_LOCK_PI`) on man7.org.
- Linux kernel documentation, "Lightweight PI-futexes" (locking/pi-futex).
- POSIX `pthread_mutexattr_getprotocol`; `pthread_mutexattr_setrobust(3)`.
- glibc manual, "POSIX Thread Tunables" (`glibc.pthread.mutex_spin_count`).
- cppreference: `std::scoped_lock`, `std::shared_mutex`, `std::lock`.
- perf-stat(1), perf-trace(1), perf-sched(1), perf-lock(1), perf-bench(1); `tools/perf/builtin-lock.c`
  for the tracepoints; strace(1).
- B. Gregg, "Off-CPU Analysis" (brendangregg.com/offcpuanalysis.html); bcc `offcputime` and
  `offwaketime` documentation.
- H. Franke, R. Russell, M. Kirkwood, "Fuss, Futexes and Furwocks: Fast Userlevel Locking in Linux",
  Ottawa Linux Symposium 2002; U. Drepper, "Futexes Are Tricky", 2011.
