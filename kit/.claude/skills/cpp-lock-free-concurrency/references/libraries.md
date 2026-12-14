# Libraries to use instead of writing your own

A lock-free structure in production should come from a library that other people test, unless there
is a specific reason to own it. Every project below was checked on 2026-11-26 against its own
repository or documentation: that it exists, its latest release, the date of the latest commit, its
licence and its stated properties; releases and last commits were checked again on 2026-11-30.
"Last commit" is the default branch. Re-check before adopting: this table ages.

## Contents

1. Queues
2. Reclamation, RCU and broader collections
3. Disruptor ports
4. What the libraries say about themselves that matters in review
5. An example that was compiled and run
6. Adopting one

## 1. Queues

| Library and type | Kind | Version, last commit | Standard, licence | Properties stated by the project |
|---|---|---|---|---|
| Folly `folly::ProducerConsumerQueue` (`folly/ProducerConsumerQueue.h`) | bounded SPSC ring | tags `vYYYY.MM.DD.00`, latest `v2026.11.30.00`; commit 2026-11-30 | C++20; Apache-2.0 | "A wait-free single-producer single-consumer fixed-size queue." Capacity is rounded up to a power of two and all of it is usable in the current header (older versions kept one slot empty). Each side caches the other side's index. API: `write`, `read`, `frontPtr`, `popFront`, `isEmpty`, `isFull`, `sizeGuess`, `capacity`. |
| Folly `folly::MPMCQueue` (`folly/MPMCQueue.h`) | bounded MPMC, optional blocking | as above | as above | Fixed capacity, memory allocated up front; "MPMCQueue is linearizable"; and, in its own comments, "MPMCQueue isn't lock-free". Built on a ticket dispenser and per-slot turn sequencers, with a futex fallback when spinning fails. `blockingWrite`/`blockingRead`, `write`/`read`, `writeIfNotFull`/`readIfNotEmpty`. The dynamic (growing) variant is deprecated in favour of `folly/concurrency/UnboundedQueue.h` (`USPSCQueue`, `UMPSCQueue`, `USPMCQueue`, `UMPMCQueue`). |
| Boost.Lockfree `boost::lockfree::spsc_queue` | bounded SPSC ring | Boost 1.92.0 (August 2026); commit 2026-10-25 | C++14 (1.92 is the last release to support it; later ones need C++17); BSL-1.0 | "a wait-free single-producer/single-consumer queue". `T` needs a default constructor and must be copyable or movable. Capacity at compile time (`capacity<N>`) or run time. |
| Boost.Lockfree `boost::lockfree::queue`, `stack` | MPMC queue (Michael and Scott), MPMC stack (Treiber) | as above | as above | Lock-free only with a fixed-size or pre-reserved node pool: "If internal memory pool is exhausted and the memory pool is not fixed-sized, a new node will be allocated from the OS. This may not be lock-free." `queue` requires `T` to have a copy constructor, a trivial copy assignment operator and a trivial destructor. Nodes go to a free list and are not returned to the system before the queue is destroyed; ABA is handled with tagged pointers (a 16-bit tag in the upper bits on x86-64) or tagged indices. |
| Boost.Lockfree `spsc_value`, `mpsc_weak_queue`, `bounded_ticket_queue` | triple buffer (1.88 and later); Vyukov MPSC and Vyukov bounded MPMC (1.92) | as above | as above | The 1.92 release notes say of `mpsc_weak_queue` that it is not linearizable and that a stalled producer can break it, "so it is not strictly lock-free", and of `bounded_ticket_queue` that outside the single-producer single-consumer configuration it is "not strictly lock-free". |
| moodycamel `ConcurrentQueue`, `BlockingConcurrentQueue` (github.com/cameron314/concurrentqueue) | unbounded MPMC | v1.0.5 (April 2026); commit 2026-11-28 | C++11; simplified BSD or Boost licence | "not linearizable": a set of sub-queues, one per producer. Elements of one producer come out in order; there is no order between producers. `enqueue` allocates when needed; `try_enqueue` "will never allocate memory" and can therefore fail. Producer and consumer tokens, bulk operations. |
| moodycamel `ReaderWriterQueue`, `BlockingReaderWriterQueue`, `BlockingReaderWriterCircularBuffer` (github.com/cameron314/readerwriterqueue) | SPSC, growing or fixed | v1.0.7 (April 2025); commit 2026-11-28 | C++11; simplified BSD | "Completely wait-free (no compare-and-swap loop)". `enqueue` allocates if full, `try_enqueue` never allocates. |
| `rigtorp::SPSCQueue` (github.com/rigtorp/SPSCQueue) | bounded SPSC ring | v2.0.1 (November 2026); commit 2026-11-17 | C++20 (v1.1 and earlier: C++11); MIT | "wait-free"; padded and cached indices; any capacity (one extra slot marks full); custom allocator, with a huge-page example in the README. The README lists bounded model checking under RC11 with GenMC among its tests. API: `emplace`, `push` (these wait while full), `try_emplace`, `try_push`, `front`, `pop`, `try_pop`, `try_consume`, `size`, `empty`, `capacity`. |
| `rigtorp::MPMCQueue` (github.com/rigtorp/MPMCQueue) | bounded MPMC | v1.0 (2020); commit 2026-11-18 | C++20; MIT | Ticket and per-slot turn design. `emplace`, `push` and `pop` block until they can proceed; `try_emplace`, `try_push`, `try_pop` do not. |

## 2. Reclamation, RCU and broader collections

| Library | What it provides | Version, last commit | Standard, licence |
|---|---|---|---|
| Folly `folly/synchronization/Hazptr.h`, `Rcu.h` | hazard pointers and RCU in the shape of the C++26 interfaces | as Folly above | C++20; Apache-2.0 |
| Userspace RCU, liburcu (liburcu.org) | RCU in four flavours (memb, qsbr, mb, bp) and RCU-aware containers: lists, lock-free stack and queue, wait-free concurrent queue, resizable lock-free hash table | 0.15.7 (September 2026); commit 2026-11-17 | C99, C++11 for C++ callers; LGPL-2.1-or-later |
| libcds (github.com/khizmax/libcds) | a large collection of lock-free containers with hazard pointer, dynamic hazard pointer and user-space RCU reclamation | v2.3.3 (December 2018); last commit on `master` March 2022 | C++11; BSL-1.0 |

libcds has had no release since 2018 and no commit to its main branch since March 2022. Treat it as
unmaintained: usable as a reference, a risk as a new dependency on current compilers.

## 3. Disruptor ports

The original is Java: LMAX-Exchange/disruptor, version 4.0.0 (September 2023), Apache-2.0.

| Port | Last commit | Notes |
|---|---|---|
| Abc-Arbitrage/Disruptor-cpp | 2026-07-14 | Apache-2.0; port of the Java Disruptor 3.3.7; needs Boost; built as C++14; the only release is 1.0.0 (2020) |
| lewissbaker/disruptorplus | 2023-01-27 | MIT; header-only C++11; no tagged release |
| fsaintjacques/disruptor-- | 2015-08-18 | header-only; no licence file in the repository root; unmaintained |

Only the first shows activity in 2026. The pattern itself is small (`queues.md` section 5); many
teams implement the single-producer case themselves and take a library for the rest.

## 4. What the libraries say about themselves that matters in review

- **"Lock-free" in a name is not a progress guarantee.** Folly's `MPMCQueue` states it is not
  lock-free; Boost's `queue` is lock-free only while it does not allocate; Boost says of its two
  Vyukov-based queues that they are not strictly lock-free. Read the documentation for the exact
  claim and compare with `progress-guarantees.md`.
- **Order.** moodycamel's `ConcurrentQueue` gives per-producer order only. If the code needs a
  global order, it is the wrong queue or the wrong requirement.
- **Allocation.** `enqueue` on the moodycamel queues and `push` on a non-fixed Boost queue can
  allocate. On a hot path use the non-allocating calls and size the queue up front.
- **Element requirements.** Boost's `queue` needs a trivially assignable and trivially destructible
  `T`: store pointers or indices, not `std::string`.
- **Blocking calls.** `rigtorp::MPMCQueue::push`/`pop` and the `blocking*` calls of Folly and
  moodycamel wait. Decide deliberately between those and the `try_` forms.
- **ThreadSanitizer.** Libraries that reuse nodes or use fences can produce reports or warnings
  that are properties of the library, not of your code; see the next section.

## 5. An example that was compiled and run

Of the libraries above, Compiler Explorer carries Boost (1.92.0) and moodycamel's `concurrentqueue`
(1.0.5). Folly, the rigtorp queues, `readerwriterqueue`, liburcu, libcds and the Disruptor ports
are not there, so no example for them was compiled; their APIs above are quoted from their
headers and READMEs.

```cpp
// C++17: Boost.Lockfree 1.92 and moodycamel::ConcurrentQueue 1.0.5 in use
#include <boost/lockfree/queue.hpp>
#include <boost/lockfree/spsc_queue.hpp>
#include <concurrentqueue.h>  // moodycamel; some packages install it as <concurrentqueue/concurrentqueue.h>

#include <atomic>
#include <cstdio>
#include <thread>
#include <vector>

int main() {
    constexpr int count = 20000;

    // boost::lockfree::spsc_queue: one producer thread, one consumer thread, fixed capacity.
    boost::lockfree::spsc_queue<int, boost::lockfree::capacity<1024>> ring;
    long long ring_sum = 0;
    std::thread ring_consumer([&] {
        for (int received = 0; received < count;) {
            int value = 0;
            if (ring.pop(value)) {
                ring_sum += value;
                ++received;
            } else {
                std::this_thread::yield();
            }
        }
    });
    for (int i = 1; i <= count;) {
        if (ring.push(i)) {  // false when full: nothing was stored
            ++i;
        } else {
            std::this_thread::yield();
        }
    }
    ring_consumer.join();

    // boost::lockfree::queue: many producers and consumers. 1024 nodes are allocated up front;
    // bounded_push uses only those and returns false when none is free, push would allocate more.
    boost::lockfree::queue<int> shared_queue(1024);
    // moodycamel::ConcurrentQueue: try_enqueue never allocates, so it can fail when the block is full.
    moodycamel::ConcurrentQueue<int> camel(1024);
    std::atomic<long long> queue_sum{0};
    std::atomic<long long> camel_sum{0};
    std::atomic<int> taken{0};
    std::vector<std::thread> threads;
    for (int t = 0; t < 2; ++t) {
        threads.emplace_back([&] {
            for (int i = 1; i <= count;) {
                if (shared_queue.bounded_push(i)) {
                    camel.enqueue(i);  // enqueue may allocate; it fails only if allocation fails
                    ++i;
                } else {
                    std::this_thread::yield();
                }
            }
        });
        threads.emplace_back([&] {
            long long local_queue = 0;
            long long local_camel = 0;
            while (taken.load(std::memory_order_relaxed) < 4 * count) {
                int value = 0;
                bool progressed = false;
                if (shared_queue.pop(value)) {
                    local_queue += value;
                    taken.fetch_add(1, std::memory_order_relaxed);
                    progressed = true;
                }
                if (camel.try_dequeue(value)) {
                    local_camel += value;
                    taken.fetch_add(1, std::memory_order_relaxed);
                    progressed = true;
                }
                if (!progressed) {
                    std::this_thread::yield();
                }
            }
            queue_sum.fetch_add(local_queue, std::memory_order_relaxed);
            camel_sum.fetch_add(local_camel, std::memory_order_relaxed);
        });
    }
    for (std::thread& thread : threads) {
        thread.join();
    }
    const long long one = static_cast<long long>(count) * (count + 1) / 2;
    std::printf("ring=%lld queue=%lld camel=%lld expected=%lld,%lld\n", ring_sum, queue_sum.load(), camel_sum.load(),
                one, 2 * one);
    return ring_sum == one && queue_sum.load() == 2 * one && camel_sum.load() == 2 * one ? 0 : 1;
}
```

Results on Compiler Explorer (C++17, `-O2 -Wall -Wextra -Wpedantic -Werror -pthread`):

- GCC 16.2 and Clang 23.1: compiles without warnings, runs, sums correct.
- Under `-fsanitize=thread`, **ThreadSanitizer reports a data race inside `boost::lockfree::queue`**
  (Boost 1.92, GCC and Clang): a pushing thread constructs a node taken from the free list while
  another thread still reads that node's link through a stale pointer. That read is the one the
  tagged compare-exchange afterwards rejects; the design tolerates it, and the language still calls
  it a data race. `spsc_queue` and `moodycamel::ConcurrentQueue` ran clean (a variant of the program
  without the Boost MPMC queue was run for that).
- GCC additionally needs `-Wno-tsan` for moodycamel under `-fsanitize=thread`, because the library
  calls `std::atomic_thread_fence` (`seqlock-spinlock-rcu.md` section 1).
- Not compiled with MSVC.

## 6. Adopting one

1. Read the library's own statement of progress, order, allocation and element requirements, and
   write the ones you depend on next to the declaration.
2. Pin the version in the repo's dependency manifest (`.claude/rules/cpp/security.md`, "Dependencies").
3. Run the project's tests under ThreadSanitizer with the library in. For reports that originate
   inside the library, add a suppression that names the library's function or file
   (`TSAN_OPTIONS=suppressions=<file>`, lines of the form `race:<pattern>`), never a blanket one,
   and record why.
4. Benchmark it against a mutex-protected `std::deque` or ring on the target with the real element
   type and thread counts, and compare latency percentiles, not only throughput.
5. Check the licence against the project's policy: liburcu is LGPL; the others listed are
   permissive.

## Sources

Each project's repository and documentation on 2026-11-26: github.com/meta/folly (formerly github.com/facebook/folly) (headers named
above); boost.org/doc/libs/release/doc/html/lockfree.html and the Boost 1.92 release notes;
github.com/cameron314/concurrentqueue and /readerwriterqueue; github.com/rigtorp/SPSCQueue and
/MPMCQueue; github.com/khizmax/libcds; github.com/urcu/userspace-rcu and liburcu.org;
github.com/LMAX-Exchange/disruptor; github.com/Abc-Arbitrage/Disruptor-cpp;
github.com/lewissbaker/disruptorplus; github.com/fsaintjacques/disruptor--. Clang's ThreadSanitizer
documentation for suppressions.
