---
name: cpp-lock-free-concurrency
description: Lock-free and low-contention concurrency in C++ (C++11 to C++23, C++26 additions marked as draft) - the memory model as it bears on lock-free code (data races, std::atomic, every memory_order, compare_exchange weak and strong, atomic_ref, atomic shared_ptr, wait and notify, is_always_lock_free, x86-64 TSO against Arm), exact progress guarantees (obstruction-free, lock-free, wait-free), complete and ThreadSanitizer-clean implementations with proof sketches of an SPSC ring with cached indices, Vyukov's MPSC and bounded MPMC queues, the Disruptor pattern, a data-race-free seqlock, spinlocks and spin-then-wait locks, RCU; the ABA problem and safe memory reclamation (tagged indices, hazard pointers, epochs, shared_ptr); false sharing and perf c2c; mutexes done well, priority inheritance and how to measure contention; maintained libraries to use instead; and verification with ThreadSanitizer, stress tests and model checkers. Use when writing or reviewing code that uses std::atomic or a memory_order, a lock-free queue, ring buffer, seqlock, spinlock, hazard pointers or RCU, when deciding between a mutex and a lock-free structure, when threads do not scale or tail latency suffers under contention, or when code that works on x86 fails on Arm.
---

# Lock-free and low-contention concurrency in C++

This skill is for the small part of a system where threads meet on a hot path. It states what the
C++ standard guarantees, gives complete implementations with the argument for their correctness,
and says how to measure and verify. Every program in the reference files was compiled without
warnings on GCC 16.2 and Clang 23.1 (`-Wall -Wextra -Wpedantic -Werror -pthread`), run, run again
under `-fsanitize=thread` on both, and compiled on MSVC 19.51 (`/W4 /WX /permissive-`) unless the
text next to it says otherwise; standard wording and tool facts were checked against primary
sources on 2026-11-26 and re-checked on 2026-11-30, listed at the end of each file.

Find the standard the target builds with first (`.claude/skills/cpp-standards/SKILL.md`). A tag
such as (C++20) means the feature does not exist below that standard. C++26 is a draft. Everyday
thread, lock and future idioms are in `.claude/skills/cpp-modern-idioms/SKILL.md`; machine-level
tuning (core isolation, NUMA, measurement method) is in
`.claude/skills/low-latency-hpc-engineering/SKILL.md` and `.claude/skills/cpp-os-kernel-tuning/SKILL.md`;
cache lines, the store buffer and thread placement from the hardware side are in
`.claude/skills/cpp-computer-architecture/SKILL.md`.

## Reference files

| File | Read it for |
|---|---|
| `references/memory-model.md` | data race definition, happens-before, each `memory_order`, `compare_exchange_weak` against `strong`, `is_always_lock_free`, `atomic_ref`, `wait`/`notify`, `atomic<shared_ptr>`, x86-64 TSO against Arm with the generated instructions |
| `references/progress-guarantees.md` | wait-free, lock-free, obstruction-free and blocking, defined with their sources, and what each structure here actually guarantees |
| `references/queues.md` | SPSC ring with cached indices, Vyukov's intrusive MPSC queue, Vyukov's bounded MPMC queue, the Disruptor pattern: full code and proofs |
| `references/seqlock-spinlock-rcu.md` | the seqlock data-race problem and the correct atomic formulation, what the Linux kernel does, test-and-test-and-set spinlocks, spin-then-wait with `atomic::wait`, RCU with liburcu, the status of C++26 `<rcu>` and `<hazard_pointer>` |
| `references/reclamation.md` | ABA, tagged indices and pointers, a hazard-pointer domain, epoch-based reclamation, when `atomic<shared_ptr>` is acceptable: full code and proofs |
| `references/false-sharing.md` | the mechanism, `alignas`, `hardware_destructive_interference_size` and GCC's ABI warning, `perf c2c` commands and how to read HITM |
| `references/mutexes-and-contention.md` | futex behaviour, `mutex`, `shared_mutex`, `scoped_lock`, lock hierarchies, priority inheritance, measuring contention with `perf trace`, `perf sched`, `perf lock`, off-CPU analysis |
| `references/libraries.md` | Folly, Boost.Lockfree, moodycamel, rigtorp, libcds, liburcu, Disruptor ports: version, maintenance, stated guarantees, a compiled example |
| `references/verification.md` | ThreadSanitizer and its limits, stress tests, GenMC, Relacy and the other model checkers, the checklist for every `memory_order_relaxed`, the review checklist |

## 1. Decide before you write anything

The order of preference, with the reason to move one step down:

1. **Do not share.** Per-thread data merged later, or data partitioned by key. No synchronization
   to get wrong, no cache line that moves.
2. **One writer.** A single thread owns the data; others send it messages through a queue or read
   snapshots it publishes.
3. **A mutex**, held briefly. Uncontended, a Linux mutex is a few atomic instructions and no system
   call. It works with any data structure and every tool understands it.
4. **A lock-free structure from a maintained library** (`references/libraries.md`).
5. **Your own lock-free structure**, with a written proof, a stress test, a ThreadSanitizer run and
   a benchmark against the mutex version.

Go below step 3 only when a measurement shows the lock is the problem
(`references/mutexes-and-contention.md` section 6) and one of these holds: the critical section
cannot be made shorter or split; a preempted lock holder breaks a tail-latency bound; or one side
must never block (a real-time thread, a signal-like context). `.claude/rules/cpp/performance.md`
requires the measurement and the proof.

What lock-free buys is a bound on the damage a suspended thread can do. It does not make the
uncontended path cheaper than a mutex, and several well-known "lock-free" queues do not give even
that bound in the strict sense (`references/progress-guarantees.md`).

## 2. The rules that prevent most bugs

**Data races.**

- Two threads, same memory location, at least one write, not both atomic, no happens-before between
  them: undefined behaviour ([intro.races]). Not "a stale value": undefined.
- A racing *read* is undefined even if the value is discarded. The textbook seqlock is wrong for
  this reason; the correct one keeps its payload in atomics (`references/seqlock-spinlock-rcu.md`).
- `volatile` is not a synchronization tool.

**Orders.** Reason from the standard, never from what x86 does.

| Situation | Order |
|---|---|
| Publishing data another thread will read through this value (an index, a pointer, a flag) | store `release`, load `acquire` |
| A thread reading back a variable that only it writes | `relaxed` |
| Counters and statistics that guard nothing | `relaxed` |
| "Store my flag, then load yours" (Dekker, hazard pointers, epoch announcement) | `seq_cst` on all the operations involved; release/acquire is not enough, on x86 either |
| Not sure | `seq_cst` (the default). It is never less correct. Weaken with a proof. |

- Every `relaxed` carries a comment that answers the checklist in `references/verification.md`
  section 5.
- On x86-64, `relaxed`, `acquire` and `release` loads and stores compile to the same `mov`. Only a
  `seq_cst` store costs more there (`xchg`). On AArch64 each order is a different instruction.
  Too-weak orders therefore pass every test on x86 and fail on Arm
  (`references/memory-model.md` section 9).
- `memory_order_consume`: do not use; deprecated in the C++26 draft with the meaning of `acquire`.

**Compare-exchange.**

- `compare_exchange_weak` may fail spuriously: use it only in a loop. Use `strong` when a single
  failure is acted on.
- Equal bits do not mean "nothing happened". If the value can be recycled (a pointer, an index),
  that is ABA: use counters that only grow, a version tag, or a reclamation scheme
  (`references/reclamation.md`).

**Lock-free property.**

- `static_assert(std::atomic<T>::is_always_lock_free);` (C++17) for every atomic on a hot path. An
  atomic that is not lock-free has a hidden lock.
- A 16-byte `{pointer, counter}` atomic is not lock-free with GCC 16.2 on x86-64, even with
  `-mcx16`. `std::atomic<std::shared_ptr<T>>` (C++20) is not lock-free in libstdc++ 16 or the MSVC
  STL (19.51) and does not exist in libc++ 23.

**Layout.**

- Fields written by different threads go on different cache lines; fields written by the same
  thread go together. Use `alignas` with a constant the project defines, not
  `std::hardware_destructive_interference_size` in a header: its value can differ between builds,
  and GCC warns about exactly that (`references/false-sharing.md`).

**Waiting.**

- A `try_` call that fails needs a policy: spin, yield, sleep or drop. Spinning is only for threads
  that each have a core; with more runnable threads than cores a spinning waiter can burn a whole
  scheduler quantum while the holder is not running (`references/seqlock-spinlock-rcu.md`
  section 2).
- A spin loop uses a pause hint (`_mm_pause()` on x86, `YIELD` on Arm), waits with loads rather than
  with failing exchanges, and has a bound after which it yields or sleeps.

## 3. Which structure

| Need | Use | Where |
|---|---|---|
| One producer thread, one consumer thread | SPSC ring with cached indices: wait-free, no compare-exchange | `references/queues.md` section 2 |
| Many producers, one consumer, unbounded | Vyukov intrusive MPSC queue; or one SPSC ring per producer | `references/queues.md` section 3 |
| Many producers and consumers, bounded | Vyukov bounded MPMC queue; first check that a mutex-protected ring is not enough | `references/queues.md` section 4 |
| One producer, several consumers that each see every event, batching | Disruptor pattern | `references/queues.md` section 5 |
| A small value read far more often than written | seqlock over atomic words | `references/seqlock-spinlock-rcu.md` section 1 |
| A larger read-mostly object | RCU (liburcu), or `atomic<shared_ptr>` to an immutable snapshot at moderate rates | `references/seqlock-spinlock-rcu.md` section 4, `references/reclamation.md` section 6 |
| A critical section of a few instructions among pinned threads | test-and-test-and-set spinlock | `references/seqlock-spinlock-rcu.md` section 2 |
| A short critical section anywhere else | `std::mutex`; a priority-inheritance mutex for real-time threads | `references/mutexes-and-contention.md` |
| Linked nodes that are removed concurrently | a reclamation scheme, chosen and named | `references/reclamation.md` section 7 |

State next to each structure, in a comment: its threading contract (who may call what), its
progress guarantee in exact terms, and what happens when a thread is suspended at the worst point.
For the structures here:

| Structure | When a thread is suspended mid-operation |
|---|---|
| SPSC ring | nothing: each call is wait-free; the other side sees full or empty |
| Vyukov MPSC | a producer stopped between its two steps hides all later elements from the consumer |
| Vyukov bounded MPMC | a thread stopped after claiming a cell stalls the other side at that cell |
| Disruptor | a stopped consumer stops the producer when the ring is full (back-pressure) |
| Seqlock | a stopped writer makes every reader spin |
| Spinlock | a stopped holder makes every waiter spin |
| Epoch reclamation | a thread stopped inside a critical section stops all reclamation: memory grows |
| Hazard pointers | bounded: only the nodes it has announced stay unreclaimed |

## 4. How to see the problem

Measure on the target hardware, with an optimised build, and report latency percentiles (p50, p99,
p99.9, p99.99, maximum) recorded without coordinated omission, not averages. The user runs these
commands; most need elevated privileges.

| Question | Command | Read |
|---|---|---|
| Are threads fighting over a cache line? | `perf c2c record --all-user -- -g ./app` then `perf c2c report --stdio` | lines with high HITM counts; different offsets written by different threads is false sharing, the same offset is true sharing (`references/false-sharing.md`) |
| Are threads sleeping on locks? | `perf trace -s -e futex -p <pid>` | many futex calls with long times means contended mutexes or condition variables |
| How long do woken threads wait for a core? | `perf sched record -- sleep 10`, then `perf sched latency` | maximum delay per task |
| Which code path blocks? | `offcputime -df -p <pid> 30` (bcc), as a flame graph | the stacks that end in a futex wait |
| Is it a kernel lock? | `perf lock contention -a -b -- sleep 10` | kernel locks only, for example `mmap_lock` |
| Is there a data race? | build with `-fsanitize=thread -g`, run the tests | every report is a bug or a named suppression |

Details and interpretation: `references/mutexes-and-contention.md` section 6.

## 5. Verify, in this order

1. **Write the proof** in the form used in the reference files: for each pair of conflicting
   accesses, name the release/acquire pair or the `seq_cst` argument that orders them.
2. **ThreadSanitizer** on GCC or Clang. It finds data races on non-atomic memory on executed paths.
   It does not find a wrong `memory_order` between atomics, and on x86 it runs with x86's ordering.
   A structure whose every access is atomic gives it nothing to check. (Checked: the SPSC ring with
   its publishing store weakened to `relaxed` is reported by TSan on both compilers, because the
   element itself is plain memory.)
3. **Stress test** with an invariant, threads released together, many short rounds, more threads
   than cores, and on AArch64 hardware if the code will ever run there.
4. **Model-check the core** with GenMC or Relacy when the orders are weaker than `seq_cst`.
5. **Benchmark against the mutex version** and keep that version as the reference implementation
   for tests.

`references/verification.md` has the method for each step and the two checklists.

## 6. Mistakes to reject in review

- `std::atomic` operations with a `memory_order` and no comment saying why it is enough.
- A plain struct copied inside a seqlock read section, or any "benign" race.
- `compare_exchange_weak` outside a loop; a compare-exchange on a pointer with no ABA argument.
- Deleting a node right after unlinking it from a structure other threads traverse.
- `std::atomic<T>` for a `T` that is not lock-free on the target, with no assertion.
- A hand-written spinlock: no pause, spinning on `exchange`, no bound, or used by more threads than
  cores.
- Padding with `std::hardware_destructive_interference_size` in a public header.
- `std::shared_mutex` on a hot path "because reads dominate", without a measurement.
- "Lock-free, therefore faster", with no benchmark against a mutex and no percentiles.
- A new hand-written queue where a maintained library fits, or a library adopted without reading
  what it says about order, allocation and progress.
- Tests that pass only on x86, only without sanitizers, or that use sleeps to "wait for" a thread.
