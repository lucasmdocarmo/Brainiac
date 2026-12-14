# Seqlock, spinlocks done properly, and RCU

Three tools for data that is read far more often than it is written, or held for a few
instructions. Programs were compiled with `-Wall -Wextra -Wpedantic -Werror -pthread` on GCC 16.2
and Clang 23.1, run, run under `-fsanitize=thread`, and compiled on MSVC 19.51, at the standard on
their first line; exceptions are stated next to the program.

## Contents

1. Seqlock
2. Spinlocks
3. Spin, then sleep (C++20)
4. RCU
5. Sources

## 1. Seqlock

A writer increments a sequence counter to an odd value, writes the data, and increments it to an
even value. A reader loads the counter, copies the data, loads the counter again, and retries if the
counter was odd or changed. Readers write nothing shared, so they do not slow each other or the
writer. Use it for small, plain, read-mostly values: a quote, a clock, a configuration snapshot.

### The data-race problem

The textbook reader copies a plain struct while the writer may be storing into it. Under the C++
rules that is a data race ([intro.races]): two conflicting accesses in different threads, not
atomic, neither happens before the other. The behaviour is undefined at the moment of the racing
read; discarding the copy afterwards does not undo it. Hans Boehm's paper on seqlocks (MSPC 2012)
works through this and through which orders a correct reader needs; a reader with relaxed data loads
and no fence is marked incorrect there.

In practice the compiler may assume the plain object does not change during the copy (reload a
field and expect the same value, or reuse an earlier load), and ThreadSanitizer reports the race,
so such a seqlock cannot be tested under TSan without a suppression.

### The correct formulation

Keep the payload in atomic words. Every access is then an atomic operation and no data race exists;
the sequence counter and two fences make a torn copy detectable.

```cpp
// C++17: seqlock for any trivially copyable T, with no data race; one writer at a time
#include <array>
#include <atomic>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <thread>
#include <type_traits>
#include <vector>

template <class T>
class Seqlock {
    static_assert(std::is_trivially_copyable_v<T>, "the payload is copied as raw words");
    static constexpr std::size_t word_count = (sizeof(T) + sizeof(std::uint64_t) - 1) / sizeof(std::uint64_t);
    using Words = std::array<std::uint64_t, word_count>;

public:
    void store(const T& value) noexcept {  // writers must be serialized by the caller
        Words image{};
        std::memcpy(image.data(), &value, sizeof(T));
        const std::uint64_t start = sequence_.load(std::memory_order_relaxed);
        sequence_.store(start + 1, std::memory_order_relaxed);  // odd: a write is in progress
        std::atomic_thread_fence(std::memory_order_release);    // a reader that sees any word stored below
                                                                // also sees the odd value (or a later one)
        for (std::size_t i = 0; i < word_count; ++i) {
            words_[i].store(image[i], std::memory_order_relaxed);
        }
        sequence_.store(start + 2, std::memory_order_release);  // even: publishes all the words
    }

    [[nodiscard]] bool try_load(T& out) const noexcept {  // false: a write overlapped, call again
        const std::uint64_t before = sequence_.load(std::memory_order_acquire);
        if ((before & 1U) != 0) {
            return false;
        }
        Words image{};
        for (std::size_t i = 0; i < word_count; ++i) {
            image[i] = words_[i].load(std::memory_order_relaxed);
        }
        std::atomic_thread_fence(std::memory_order_acquire);  // pairs with the writer's release fence
        if (sequence_.load(std::memory_order_relaxed) != before) {
            return false;
        }
        std::memcpy(static_cast<void*>(&out), image.data(), sizeof(T));  // the image is one whole write
        return true;
    }

    [[nodiscard]] T load() const noexcept {
        T value{};
        while (!try_load(value)) {
        }
        return value;
    }

private:
    std::atomic<std::uint64_t> sequence_{0};
    std::array<std::atomic<std::uint64_t>, word_count> words_{};
};

struct Quote {
    std::int64_t bid{0};
    std::int64_t ask{0};
    std::int32_t bid_size{0};
    std::int32_t ask_size{0};
};

int main() {
    constexpr std::int64_t updates = 200000;
    Seqlock<Quote> quote;
    quote.store(Quote{0, 1, 0, 0});  // before any reader exists
    std::atomic<bool> consistent{true};
    std::vector<std::thread> readers;
    for (int r = 0; r < 2; ++r) {
        readers.emplace_back([&quote, &consistent] {
            std::int64_t last_bid = 0;
            while (last_bid < updates) {
                const Quote q = quote.load();
                if (q.ask != q.bid + 1 || q.ask_size != q.bid_size || q.bid < last_bid) {
                    consistent.store(false, std::memory_order_relaxed);
                }
                last_bid = q.bid;
            }
        });
    }
    for (std::int64_t i = 1; i <= updates; ++i) {
        quote.store(Quote{i, i + 1, static_cast<std::int32_t>(i % 100), static_cast<std::int32_t>(i % 100)});
    }
    for (std::thread& reader : readers) {
        reader.join();
    }
    std::printf("consistent=%d\n", consistent.load() ? 1 : 0);
    return consistent.load() ? 0 : 1;
}
```

**Why it is correct.** Let a write be W, with odd value `2k - 1` and final value `2k`.

1. *A reader that starts on `2k` sees W's words or newer ones.* It read `2k` with `acquire` from
   W's final `release` store, so all of W's word stores happen before the reader's word loads, and a
   load that happens after a store returns that store or a later one (write-read coherence).
2. *A reader that copied any word from a write in progress fails the final check.* Suppose a word
   load Y reads a value stored by a later write W' (store X). The writer's release fence is
   sequenced before X; Y is sequenced before the reader's acquire fence. By [atomics.fences] the
   release fence synchronizes with the acquire fence. So W' storing its odd value happens before
   the reader's final load of the sequence, which therefore returns that odd value or a later one,
   not `before`.
3. From 1 and 2: when `try_load` returns `true`, every word comes from the single write W.
4. *Why the fences.* Without them the word accesses are `relaxed` and nothing relates a word a
   reader saw to the sequence value it will see next. An `acquire` on the reader's first load does
   not help with that: it orders what comes before the writer's final store, not what the next
   write does.
5. `memcpy` into `out` happens only after validation, so `out` never holds a torn value.

**A version without fences.** Store the words with `release` and load them with `acquire`, and
delete both fences. Then a reader that reads a word of W' is directly ordered after W' set the odd
value, and the same argument holds. On x86-64 the instructions are the same `mov`s; on AArch64 the
word accesses become `stlr` and `ldar`. This version was compiled and run the same way and is the
one to use where GCC's ThreadSanitizer is part of the build, because GCC refuses fences there:
`'atomic_thread_fence' is not supported with '-fsanitize=thread' [-Wtsan]` (GCC 11 and later; an
error under `-Werror`). The fence version above was run under GCC's TSan with `-Wno-error=tsan` and
under Clang's TSan as is; both ran clean, which is expected, since no access in it is non-atomic.

**Limits of any seqlock.**

- One writer at a time. Serialize several writers with a lock taken around `store`.
- A reader can retry without bound while writes keep coming: readers are not wait-free. Bound the
  retries and fall back to something else if the write rate can be high.
- A writer that is suspended in the middle leaves the sequence odd, and every reader spins until it
  runs again. On a machine without isolated cores this is the tail-latency risk.
- The payload must be trivially copyable and must not contain pointers that a reader follows: a
  reader can see a stale or mixed value before it retries, and would dereference it.
- Splitting into 64-bit words fits payloads of a few words. For a large payload, publish an
  immutable copy through a pointer instead (section 4).

### What the Linux kernel does

The kernel has two layers (kernel documentation, "Sequence counters and sequential locks"):
`seqcount_t` is the bare counter, whose writers "must be serialized by an external lock" and be
non-preemptible, and `seqlock_t` adds a spinlock for the writers. Readers call `read_seqbegin()`
and `read_seqretry()` (or `read_seqcount_begin()` / `read_seqcount_retry()`), writers
`write_seqlock()` / `write_sequnlock()`. `seqcount_latch_t` keeps two copies of the data so that a
reader which interrupts the writer (an NMI) always has a consistent one. The documentation also
gives the pointer rule: the mechanism "cannot be used if the protected data contains pointers".

Kernel readers do read plain data inside the read section. That is not licence to do so in C++:
the kernel is GNU C with its own memory model (`tools/memory-model`, checked with herd7), and
`include/linux/seqlock.h` tells the kernel's race detector to treat the section as atomic
(`kcsan_atomic_next()` in the read path, `kcsan_nestable_atomic_begin()` in the write path). Its
read side also spins with `cpu_relax()` while the count is odd. None of that applies to a C++
program built under the ISO rules.

If a code base keeps a plain-payload seqlock anyway (shared with C code, or a payload too large to
split), treat it as a documented exception: trivially copyable payload without pointers, a comment
at the read that the access races by design, the compilers and flags it was validated on, and a
ThreadSanitizer suppression that names it.

## 2. Spinlocks

A spinlock is the right tool only when the critical section is a few instructions, never blocks,
and the threads that contend each have their own core. Otherwise use a mutex
(`mutexes-and-contention.md`): `std::mutex` on Linux already avoids the kernel when uncontended.

```cpp
// C++17: test-and-test-and-set spinlock with a CPU pause hint and bounded exponential backoff
#include <atomic>
#include <cstdint>
#include <cstdio>
#include <mutex>
#include <thread>
#include <vector>

#if defined(__x86_64__) || defined(_M_X64) || defined(__i386__) || defined(_M_IX86)
#include <immintrin.h>
inline void cpu_relax() noexcept { _mm_pause(); }  // the PAUSE instruction
#elif defined(__aarch64__) && (defined(__GNUC__) || defined(__clang__))
inline void cpu_relax() noexcept { __asm__ __volatile__("yield"); }  // the YIELD hint
#else
inline void cpu_relax() noexcept {}
#endif

class Spinlock {
public:
    void lock() noexcept {
        std::uint32_t pauses = 1;
        for (;;) {
            if (!locked_.exchange(true, std::memory_order_acquire)) {  // the only write: try to take it
                return;
            }
            while (locked_.load(std::memory_order_relaxed)) {  // wait with loads only: the line stays shared
                for (std::uint32_t i = 0; i < pauses; ++i) {
                    cpu_relax();
                }
                if (pauses < max_pauses) {
                    pauses *= 2;
                } else {
                    std::this_thread::yield();  // the holder may have been descheduled: give up the core
                }
            }
        }
    }
    [[nodiscard]] bool try_lock() noexcept {
        return !locked_.load(std::memory_order_relaxed) && !locked_.exchange(true, std::memory_order_acquire);
    }
    void unlock() noexcept { locked_.store(false, std::memory_order_release); }

private:
    static constexpr std::uint32_t max_pauses = 64;
    std::atomic<bool> locked_{false};
};

int main() {
    constexpr int threads_count = 4;
    constexpr int iterations = 50000;
    Spinlock lock;
    long long counter = 0;  // plain variable: the lock is what makes this correct
    std::vector<std::thread> threads;
    for (int t = 0; t < threads_count; ++t) {
        threads.emplace_back([&lock, &counter] {
            for (int i = 0; i < iterations; ++i) {
                const std::lock_guard<Spinlock> guard(lock);  // lock/unlock/try_lock make it a Lockable
                ++counter;
            }
        });
    }
    for (std::thread& thread : threads) {
        thread.join();
    }
    std::printf("counter=%lld\n", counter);
    return counter == static_cast<long long>(threads_count) * iterations ? 0 : 1;
}
```

What makes this version correct and well behaved:

- **Test-and-test-and-set.** An `exchange` needs the cache line in exclusive state even when it
  fails, so a waiter that loops on `exchange` takes the line away from the holder and from every
  other waiter on each attempt. Waiting with `relaxed` loads keeps the line shared among waiters
  until the holder writes it once to unlock. Only then does a waiter attempt the `exchange`.
- **The pause hint.** On x86, `_mm_pause()` emits `PAUSE`. Intel documents it as improving the
  performance of spin-wait loops: without it, leaving the loop triggers a memory-order
  mis-speculation, and it also reduces power use while spinning. On AArch64 the equivalent hint is
  `YIELD` (`__yield()` in `<arm_acle.h>`). Some run-time libraries use `ISB` there instead: Rust's
  `core::hint::spin_loop` does. The duration of one `PAUSE` differs by an order of magnitude between
  processor generations (a table per core with sources in
  `.claude/skills/cpp-computer-architecture/references/reading-assembly.md` section 7), so never
  calibrate a spin by counting pauses; bound it by time or by a measured count on the target.
- **Backoff.** Doubling the number of pauses between looks spreads the waiters out, so that an
  unlock is not followed by all of them attempting the `exchange` at once.
- **Orders.** `acquire` on the successful `exchange` and `release` on `unlock` make everything the
  previous holder did in the critical section happen before the next holder's critical section,
  which is the whole job of a lock. The waiting load is `relaxed` because it is only a hint; the
  `exchange` decides.
- **It is a Lockable** (`lock`, `try_lock`, `unlock`), so `std::lock_guard`, `std::unique_lock` and
  `std::scoped_lock` manage it. Never call `lock` and `unlock` by hand.

### Why spinning with more threads than cores is harmful

A spinlock assumes the holder is running. When there are more runnable threads than cores, the
scheduler will sooner or later preempt a thread that holds the lock. Every waiter then burns its
whole time slice achieving nothing, and may even be the reason the holder is not running. The cost
is a scheduler quantum, not the few nanoseconds the critical section takes, and it lands in the
tail of the latency distribution. The same happens with a holder that takes a page fault or is
interrupted.

The lock above yields after its spin budget, which helps the holder get the core back, but
`std::this_thread::yield()` is only a hint to the scheduler and carries no information about whom
to run. Therefore:

- Spin only among threads pinned to dedicated cores, and keep the critical section free of system
  calls, allocation and anything that can fault.
- Everywhere else use a lock that sleeps (section 3, or `std::mutex`).
- A spinlock has no fairness: a thread can lose the `exchange` indefinitely. If that matters, the
  design needs a queue-based lock or, more simply, a mutex.
- Priority inversion with a spinlock is unbounded: a low-priority holder that is preempted by a
  medium-priority thread keeps a high-priority spinner spinning. A mutex with priority inheritance
  solves this (`mutexes-and-contention.md` section 4); a spinlock cannot.

## 3. Spin, then sleep (C++20)

Spin for about as long as a sleep and wake-up would cost, then sleep in the kernel. glibc's adaptive
mutex type does this (`mutexes-and-contention.md` section 1); its default type, which `std::mutex`
uses, does not spin. Write it yourself only to control the spin budget or the size of the lock (four
bytes here).

```cpp
// C++20: spin briefly, then sleep in the kernel with atomic wait/notify (futex on Linux)
#include <atomic>
#include <cstdint>
#include <cstdio>
#include <mutex>
#include <thread>
#include <vector>

class SpinThenWaitLock {
public:
    void lock() noexcept {
        for (int attempt = 0; attempt < spin_attempts; ++attempt) {
            std::uint32_t expected = unlocked;
            if (state_.load(std::memory_order_relaxed) == unlocked &&
                state_.compare_exchange_weak(expected, locked, std::memory_order_acquire,
                                             std::memory_order_relaxed)) {
                return;
            }
        }
        // Slow path: announce a waiter. exchange returns unlocked exactly when we took the lock.
        while (state_.exchange(contended, std::memory_order_acquire) != unlocked) {
            state_.wait(contended, std::memory_order_relaxed);  // sleeps only while the value is `contended`
        }
    }
    void unlock() noexcept {
        if (state_.exchange(unlocked, std::memory_order_release) == contended) {
            state_.notify_one();  // a system call only when some thread announced that it waits
        }
    }

private:
    static constexpr std::uint32_t unlocked = 0;
    static constexpr std::uint32_t locked = 1;     // held, nobody is waiting
    static constexpr std::uint32_t contended = 2;  // held, and a thread may be asleep
    static constexpr int spin_attempts = 100;
    std::atomic<std::uint32_t> state_{unlocked};
};

int main() {
    constexpr int threads_count = 4;
    constexpr int iterations = 50000;
    SpinThenWaitLock lock;
    long long counter = 0;
    std::vector<std::thread> threads;
    for (int t = 0; t < threads_count; ++t) {
        threads.emplace_back([&lock, &counter] {
            for (int i = 0; i < iterations; ++i) {
                const std::lock_guard guard(lock);
                ++counter;
            }
        });
    }
    for (std::thread& thread : threads) {
        thread.join();
    }
    std::printf("counter=%lld\n", counter);
    return counter == static_cast<long long>(threads_count) * iterations ? 0 : 1;
}
```

The state has three values so that an uncontended `unlock` makes no system call: `unlock` notifies
only if some thread stored `contended`. A thread that takes the lock on the slow path leaves the
state at `contended` even if it was the last waiter, which costs at most one unneeded notify later
and never loses a wake-up: a waiter sleeps only while the value is `contended`, and every `unlock`
that finds `contended` wakes one. This is the design described in Ulrich Drepper's "Futexes Are
Tricky", expressed with `std::atomic::wait`.

Before keeping such a lock, measure it against `std::mutex` on the target (`perf bench futex` and
the methods in `mutexes-and-contention.md` section 6).

## 4. RCU

Read-copy-update: readers run without writing any shared memory; a writer makes a new version of
the data, swaps a pointer to it, and frees the old version only after every reader that could still
hold the old pointer has finished. The waiting period is a *grace period*.

The pattern, in any implementation:

1. Reader: enter a read-side critical section, load the pointer, use the object, leave. Readers
   never block and never retry.
2. Writer: copy the current object, modify the copy, publish it with one atomic pointer store.
   Writers are serialized by an ordinary mutex.
3. Reclaimer: wait for a grace period (`synchronize`), or register the old object to be freed after
   one (`call`/`retire`), then free it.

It fits data that is read on every operation and changed rarely (routing tables, configuration,
subscriber lists). Costs: every update allocates and copies; old versions stay alive for a grace
period, so memory use is not bounded by the live data alone; a reader that never leaves its
critical section blocks reclamation for everyone.

### Linux kernel

The kernel API (kernel documentation, "What is RCU?"): `rcu_read_lock()` and `rcu_read_unlock()`
around the read side, `rcu_dereference()` to load the pointer, `rcu_assign_pointer()` to publish,
and `synchronize_rcu()` or `call_rcu()` to wait for or schedule reclamation.
`synchronize_rcu()` blocks "until all pre-existing RCU read-side critical sections on all CPUs have
completed".

### User space: liburcu

Userspace RCU (liburcu.org; LGPL-2.1-or-later; version 0.15.7, September 2026; needs C99 and, for
C++ callers, C++11) offers four flavours, each with its own header and library:

| Flavour | Header | Link | Read-side cost and requirement |
|---|---|---|---|
| memb (the default choice) | `<urcu/urcu-memb.h>` | `-lurcu-memb` | the README calls it the preferred flavour; it uses the `membarrier` system call when the kernel has it and falls back to the mb scheme otherwise |
| qsbr | `<urcu/urcu-qsbr.h>` | `-lurcu-qsbr` | the fastest read side, per the README; each reader thread must call `urcu_qsbr_quiescent_state()` regularly, or go offline with `urcu_qsbr_thread_offline()` before blocking |
| mb | `<urcu/urcu-mb.h>` | `-lurcu-mb` | memory barriers on the reader and writer sides: slower reads, per the README |
| bp | `<urcu/urcu-bp.h>` | `-lurcu-bp` | thread registration is optional |

The signal-based flavour was removed in 0.15.0. Functions carry the flavour in their name
(`urcu_memb_read_lock()`); `rcu_dereference()`, `rcu_assign_pointer()` and `rcu_xchg_pointer()` are
the same for all flavours. The library also ships RCU-aware containers (lists, a lock-free stack
and queue, a wait-free concurrent queue, a resizable lock-free hash table).

The shape of a reader and an updater with the memb flavour follows. It was not compiled here
(liburcu is not on Compiler Explorer); every call was checked against the library's README and its
`urcu/map/urcu-memb.h` on 2026-11-26.

```
#include <urcu/urcu-memb.h>   // link with -lurcu-memb

struct Config { int depth; };
static Config* shared_config;             // read with rcu_dereference, written with rcu_xchg_pointer

void reader_thread() {
    urcu_memb_register_thread();          // once per thread, before the first read-side section
    urcu_memb_read_lock();
    const Config* config = rcu_dereference(shared_config);
    use(config->depth);                   // valid until urcu_memb_read_unlock()
    urcu_memb_read_unlock();
    urcu_memb_unregister_thread();        // before the thread exits
}

void update(int depth) {                  // callers hold the writers' mutex
    Config* fresh = new Config{depth};
    Config* old = rcu_xchg_pointer(&shared_config, fresh);
    urcu_memb_synchronize_rcu();          // returns after a grace period: no reader still holds `old`
    delete old;
}
```

`urcu_memb_synchronize_rcu()` blocks the updater; `urcu_memb_call_rcu()` registers a callback
instead and returns at once. Never call `synchronize` inside a read-side critical section: it
waits for that section to end.

### C++26: `<rcu>` and `<hazard_pointer>`

The C++26 draft contains `<rcu>`: `std::rcu_domain` (a Lockable: `lock`, `try_lock`, `unlock` mark
the read-side section, so `std::scoped_lock lock(std::rcu_default_domain());` is a reader),
`std::rcu_default_domain()`, `std::rcu_obj_base<T, D>` with `retire()`, `std::rcu_retire()`,
`std::rcu_synchronize()` and `std::rcu_barrier()`. It also contains `<hazard_pointer>`
(`reclamation.md` section 4).

**Status on 2026-11-26:** neither header ships in any of the three standard libraries. Checked by
compiling a probe on Compiler Explorer in C++26 mode: GCC 16.2 (libstdc++ 16), Clang 23.1 with
libc++ 23 and MSVC 19.51 all leave `__cpp_lib_rcu` and `__cpp_lib_hazard_pointer` undefined and
have no `<rcu>` or `<hazard_pointer>` header. Folly has implementations of both
(`folly/synchronization/Rcu.h`, `folly/synchronization/Hazptr.h`) and is what to use today for this
interface; otherwise use liburcu.

## 5. Sources

- H.-J. Boehm, "Can seqlocks get along with programming language memory models?", MSPC 2012,
  pages 12-20 (also HP Labs report HPL-2012-68).
- C++ working draft [intro.races], [atomics.fences].
- Linux kernel documentation: "Sequence counters and sequential locks" (locking/seqlock), "What is
  RCU?" (RCU/whatisRCU); `include/linux/seqlock.h`; `tools/memory-model/README`.
- GCC manual, `-Wtsan`; GCC 11 release notes.
- Intel SDM, `PAUSE` instruction; Arm C Language Extensions, `__yield`; Rust `core/src/hint.rs`.
- U. Drepper, "Futexes Are Tricky", Red Hat, 2011 (akkadia.org/drepper/futex.pdf).
- T. E. Anderson, "The performance of spin lock alternatives for shared-memory multiprocessors",
  IEEE Transactions on Parallel and Distributed Systems 1(1), 1990, pages 6-16 (further reading).
- Userspace RCU: README, ChangeLog and `doc/` of github.com/urcu/userspace-rcu; liburcu.org.
- cppreference, headers `<rcu>` and `<hazard_pointer>` (C++26).
