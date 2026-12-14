# Domain 4 — C++ Concurrency and the Memory Model

Everyday thread, lock and future idioms are in `.claude/skills/cpp-modern-idioms/SKILL.md`; this
file is the memory model and lock-free layer. Figures name their source next to them; the full table with hardware, year and
measuring commands is in `cpp-hot-path-semantics.md`.

## The C++ abstract machine

- SC-DRF guarantee: a program with no data races, whose atomic operations all use
  the default `memory_order_seq_cst`, behaves as some sequentially consistent
  interleaving of its threads. Weaker orderings give up that guarantee on purpose.
- Data race = two threads access the same memory location, at least one writes,
  the accesses are not both atomic and neither happens before the other — this
  is unconditional UB, not a hardware-visibility issue.
- An atomic is a hot-path tool only if it is lock-free on the target: assert it,
  `static_assert(std::atomic<T>::is_always_lock_free)` (C++17). For a thread
  that should sleep until a value changes without a mutex, C++20 has
  `std::atomic<T>::wait`, `notify_one` and `notify_all`.
- `volatile` does not prevent data races and does not add memory barriers — it is
  for memory-mapped I/O only.

## `std::atomic` and `memory_order`

- `memory_order_relaxed`: only atomicity, no ordering guarantee — safe for
  independent counters and statistics.
- `memory_order_release` on store paired with `memory_order_acquire` on the load
  that reads the stored value: everything the storing thread did before the store
  happens before everything the loading thread does after the load. That pairing
  is the guarantee; a release store with no acquire load of that value (or the
  reverse) orders nothing.
- Informally, for the compiler and CPU: reads and writes after an acquire load may
  not move before it, and reads and writes before a release store may not move
  after it.
- `memory_order_acq_rel`: combine acquire and release on a single RMW operation
  (e.g. `fetch_add` on a seqlock sequence counter).
- `memory_order_seq_cst`: total order across all SC operations — required when
  multiple variables must be observed in the same order by all threads.
- TSO (x86): load-load and store-store are always ordered; only store-load can
  reorder. A `seq_cst` store therefore needs a full barrier: GCC 16.2 and Clang
  23.1 at `-O2` emit `xchg` (implicitly locked); `mov` + `mfence` is the other
  valid encoding. Release stores and all loads, `seq_cst` loads included,
  compile to a plain `mov`.
- ARM: weakly ordered — on AArch64, GCC 16.2 at `-O2` compiles acquire and
  `seq_cst` loads to `ldar`, release and `seq_cst` stores to `stlr`, and relaxed
  ones to plain `ldr`/`str`; 32-bit ARMv7 uses `dmb` barriers instead. Always
  verify the generated assembly with `-S` when targeting ARM.

## Lock-free data structures

### SPSC ring buffer (single producer, single consumer)

```cpp
// C++17. Bounded single-producer/single-consumer ring. Holds at most N - 1 elements.
#include <atomic>
#include <cstddef>
#include <type_traits>

template <typename T, std::size_t N>
class SPSCQueue {
    static_assert(N >= 2 && (N & (N - 1)) == 0, "N must be a power of two");
    // Each index on its own cache line: the producer writes tail_, the consumer head_,
    // and neither write may invalidate the line the other thread is using.
    alignas(64) std::atomic<std::size_t> head_{0};  // written by the consumer only
    alignas(64) std::atomic<std::size_t> tail_{0};  // written by the producer only
    alignas(64) T buf_[N];                          // T must be default-constructible
public:
    bool push(const T& v) noexcept(std::is_nothrow_copy_assignable_v<T>) {
        const auto t = tail_.load(std::memory_order_relaxed);  // only this thread writes tail
        const auto next = (t + 1) & (N - 1);                    // mask, not %: N is a power of two
        if (next == head_.load(std::memory_order_acquire))      // acquire pairs with consumer release
            return false;                                       // full
        buf_[t] = v;                                            // must precede the store that publishes it
        tail_.store(next, std::memory_order_release);           // release: the consumer's acquire sees buf_[t]
        return true;
    }
    bool pop(T& v) noexcept(std::is_nothrow_copy_assignable_v<T>) {
        const auto h = head_.load(std::memory_order_relaxed);   // only this thread writes head
        if (h == tail_.load(std::memory_order_acquire))         // acquire pairs with producer release
            return false;                                       // empty
        v = buf_[h];
        head_.store((h + 1) & (N - 1), std::memory_order_release);  // release: the slot is free only after the copy
        return true;
    }
};
```

`N` is a power of two so the wrap is a bitmask `& (N - 1)` instead of a division.
One slot stays empty to tell full from empty, so the capacity is `N - 1`. The
`alignas(64)` on `head_` and `tail_` puts them on separate cache lines, which
removes false sharing between producer and consumer. Compiled and run on GCC
16.2 and Clang 23.1 (also under `-fsanitize=thread`) and compiled on MSVC 19.51,
as C++17.

### Other structures

- Michael-Scott queue (MPMC lock-free): CAS-based enqueue/dequeue; the ABA
  problem requires hazard pointers or tagged pointers (a pointer plus a counter
  in one 16-byte compare-exchange).
- Treiber stack: push/pop via CAS on the head pointer; ABA-vulnerable without
  epoch reclamation or hazard pointers.
- ABA problem: a pointer address is reused; CAS succeeds incorrectly — solutions:
  version tags (`std::atomic<Tagged>` with `struct Tagged { T* ptr; std::uint64_t tag; };`),
  hazard pointers, EBR. Do not use `std::pair` for this: it is not trivially
  copyable in libstdc++ and libc++, so `std::atomic<std::pair<...>>` does not
  compile there. A 16-byte atomic is not necessarily lock-free: GCC 16.2 on
  x86-64 reports `is_lock_free() == false` for it even with `-mcx16`. Check
  `is_always_lock_free` before building on it.

## Hazard pointers and epoch-based reclamation

- Hazard pointers: each thread publishes the pointer it is currently reading; the
  freeing thread scans all hazard-pointer slots before reclaiming; one scan is
  O(P) where P = number of hazard-pointer slots, usually amortized over a batch
  of retired objects. `std::hazard_pointer` (`<hazard_pointer>`) is in the C++26
  draft; as of 2026-11 neither libstdc++ 16, libc++ 23 nor the MSVC library ships
  it (`.claude/skills/cpp-standards/references/cpp26.md`). `<rcu>` has the same
  status.
- Epoch-Based Reclamation (EBR): a global epoch counter; a thread enters a
  read-side critical section by recording the epoch; retired objects go to
  epoch-specific bins; a bin is safe to free once all threads have passed through
  a subsequent epoch.
- `liburcu` (userspace RCU): `rcu_read_lock()` / `rcu_read_unlock()` /
  `synchronize_rcu()`; flavors qsbr (quiescent-state based), memb, mb and bp —
  choose based on quiescent-state definition and latency requirements. The
  signal flavor was removed in liburcu 0.15.0 (December 2024).

## Seqlock

- Write: increment sequence (odd), write data, increment sequence (even).
- Read: read sequence (must be even), read data, read sequence again (must
  match).
- One writer at a time (a single writer thread, or writers serialized by a lock);
  the writer never waits for readers; readers retry on a torn read; no mutual
  exclusion for readers.
- In C++ the protected data must itself be `std::atomic` (relaxed loads and
  stores are enough): a reader that copies plain data while the writer stores to
  it is a data race, and UB, even though the copy is thrown away on retry.
- Orderings (Boehm, "Can Seqlocks Get Along with Programming Language Memory
  Models?", MSPC 2012): reader loads seq with `memory_order_acquire`, loads the
  data relaxed, then `std::atomic_thread_fence(std::memory_order_acquire)` and a
  relaxed load of seq. An acquire load of seq alone does not keep the relaxed
  data loads before it. The writer's final seq store is `memory_order_release`.
  Start from `seq_cst` everywhere and weaken only with that paper open.
- ThreadSanitizer does not model `std::atomic_thread_fence`: GCC 16.2 warns
  that the fence "is not supported with '-fsanitize=thread'" (`-Wtsan`, so a
  `-Werror` TSan build of the fence-based reader fails), and Clang 23.1 accepts
  it without a warning. Either way a clean TSan run says nothing about the
  ordering the fence provides; that part rests on the paper's argument.
- Ideal for infrequently-written shared state read by many threads (market-data
  snapshot, configuration, timestamp).

## Mutexes and spinlocks

- `pthread_mutex_t` / `std::mutex`: on Linux the uncontended lock and unlock are
  atomic operations in user space (25 ns for the pair in J. Dean's 2009 "Numbers
  Everyone Should Know", machine not named; futex(7) for the mechanism); the
  futex system call is made only to sleep or to wake a waiter under contention.
- Spinlock: user-space spin with `std::atomic_flag` or `atomic<bool>`; add a
  pause instruction `_mm_pause()` / `asm volatile("yield")` (ARM) to reduce power
  and bus traffic. Under contention, double the number of pauses between
  attempts up to a cap (Intel's optimization manual, example "Contended Locks
  with Increasing Back-off"), and bound the spin by time rather than by a count:
  one `PAUSE` is 9 cycles on Haswell, 141 on Skylake and 65 on Zen 4 (uops.info).
- Reader-writer lock: `std::shared_mutex` (C++17). The standard does not specify
  whether readers or writers are preferred, so writer starvation under
  continuous readers depends on the implementation — where it matters, use a
  lock with a documented fairness policy.
- Condition variable: the standard permits spurious wakeups (`wait` may return
  without a notification) — always wait with a predicate or in a loop;
  `wait_for` / `wait_until` for bounded waits.

## Thread pools and work stealing

- Fixed-size thread pool: producer enqueues tasks; threads dequeue from a shared
  queue; `std::condition_variable` for sleep; `std::function` overhead in hot
  paths — use a type-erased task with in-place storage (SBO) to avoid the heap
  (`std::move_only_function`, C++23, also accepts move-only callables).
- Work-stealing: each thread owns a deque and pushes and pops work at its bottom;
  a thread with nothing to do steals from the top of a randomly chosen victim's
  deque (Blumofe and Leiserson, JACM 1999; the lock-free deque is Chase and Lev,
  SPAA 2005). The owner's end is uncontended, so there is no shared queue to
  fight over. oneTBB's scheduler works this way (`tbb::task_arena`,
  `tbb::parallel_for`, `tbb::flow::graph`).
- Executor model (`std::execution`, senders and receivers, P2300, in the C++26
  draft): `std::execution::schedule`, `std::execution::then`,
  `std::execution::when_all`. No standard library ships it as of 2026-11
  (`.claude/skills/cpp-standards/references/cpp26.md`); `stdexec` is the
  reference implementation and `libunifex` an earlier prototype of the model.
