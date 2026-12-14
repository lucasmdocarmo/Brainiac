# Progress guarantees, defined exactly

"Lock-free" is used loosely for "has no mutex". The terms have exact meanings, and the difference
decides what happens to the tail latency when a thread is preempted.

## The definitions

All three are about what is guaranteed *whatever the scheduler does*, including when other threads
are suspended at the worst possible point.

| Term | Guarantee | Source |
|---|---|---|
| **Wait-free** | Every thread completes its operation in a finite number of its own steps, regardless of the speed of the others. | Herlihy 1991: "any process can complete any operation in a finite number of steps, regardless of the execution speeds" of the other processes |
| **Lock-free** | Whenever threads are executing operations, some operation completes in a finite number of steps. The system as a whole always makes progress; an individual thread may retry forever. | The C++ draft's wording for its own lock-free operations: "When one or more lock-free executions run concurrently, at least one should complete", with the note that this property is sometimes termed lock-free ([intro.progress]). Herlihy and Shavit's book gives the general definition. |
| **Obstruction-free** | A thread completes its operation in a finite number of steps if it eventually runs without interference from the others. | Herlihy, Luchangco and Moir 2003: "guarantees progress for any thread that eventually executes in isolation" |
| **Blocking** | None of the above: a thread that stops (while holding a lock, or between two steps others depend on) can stop all the others. | - |

Wait-free implies lock-free implies obstruction-free.

Two more exact terms that come up in review:

- **Linearizable**: every operation appears to take effect at one instant between its call and its
  return. Several fast queues are not (moodycamel's `ConcurrentQueue` says so in its README), which
  matters when the code relies on a global FIFO order or on "empty means empty".
- **Starvation-free / fair**: a property of locks. Lock-freedom alone does not give it: an
  individual thread may retry forever. Wait-freedom does rule that out.

## What this means in practice

- **A compare-exchange retry loop is lock-free, not wait-free.** A thread's compare-exchange fails
  only because another thread's succeeded, so somebody progresses; but one thread can lose every
  round.
- **One `fetch_add` or one `exchange` is wait-free** on hardware where it is a single instruction
  (x86-64 `lock xadd`, AArch64 LSE `ldadd`). Where it is compiled to a load-linked,
  store-conditional retry loop (AArch64 without LSE), it is lock-free.
- **"No mutex" is not "lock-free".** In this skill: the SPSC ring is wait-free. Vyukov's MPSC push
  is wait-free but the consumer can be held up by a suspended producer. The bounded MPMC queue has
  no lock, yet a thread suspended between claiming a cell and publishing it holds up the other
  side at that cell; its author says it is not lock-free "in the official meaning". A seqlock
  reader is not even obstruction-free with respect to a writer suspended mid-write. Each of these
  is stated in the structure's section, because it is the case that produces the latency outlier.
- **An atomic that is not lock-free in the C++ sense** (`is_always_lock_free == false`) is
  implemented with a hidden lock, so anything built on it is blocking.
- **Memory allocation is not lock-free** in general. A queue that allocates per node inherits the
  allocator's progress guarantee.
- **Progress is not speed.** A wait-free algorithm usually does more work per operation than a
  lock-free one, and a lock-free one more than an uncontended mutex. The guarantee buys a bound on
  the worst case under preemption, not a better average. Whether it is worth it is decided by the
  tail of a measured latency distribution (p99.9 and beyond, and the maximum), not by the mean.
- **A guarantee about steps is not a guarantee about time** unless the thread gets to run. Without
  dedicated cores and a real-time scheduling policy the operating system can suspend any thread for
  a scheduling quantum; a wait-free algorithm then still finishes in bounded *steps*.

## The theory behind the practice

Herlihy's 1991 paper also shows why compare-and-swap is the primitive lock-free code is built
from: it has an infinite consensus number, meaning it can implement any concurrent object for any
number of threads in a wait-free way, while weaker primitives such as test-and-set or a FIFO queue
cannot.

## Sources

- M. Herlihy, "Wait-free synchronization", ACM Transactions on Programming Languages and Systems
  13(1), 1991, pages 124-149.
- M. Herlihy, V. Luchangco, M. Moir, "Obstruction-Free Synchronization: Double-Ended Queues as an
  Example", 23rd International Conference on Distributed Computing Systems (ICDCS), 2003, pages
  522-529.
- M. Herlihy, N. Shavit, V. Luchangco, M. Spear, "The Art of Multiprocessor Programming", second
  edition, Morgan Kaufmann, 2020, chapter 3 "Concurrent objects" (progress conditions,
  linearizability).
- M. Herlihy, N. Shavit, "On the Nature of Progress", OPODIS 2011, LNCS, pages 313-328.
- C++ working draft [intro.progress], [atomics.lockfree].
