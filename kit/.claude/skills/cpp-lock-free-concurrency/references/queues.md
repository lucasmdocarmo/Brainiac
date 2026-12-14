# Queues: SPSC ring, MPSC, bounded MPMC, the Disruptor pattern

Four structures, each as a complete program with the argument for why it is correct. All four were
compiled with `-Wall -Wextra -Wpedantic -Werror -pthread` as C++17 on GCC 16.2 and Clang 23.1, run,
run under `-fsanitize=thread` on both without a report, and compiled on MSVC 19.51 (`/W4 /WX
/permissive-`). The test in each `main` checks an invariant (order, sum) and returns non-zero if it
fails.

Before writing one of these for production, read `libraries.md`: a maintained implementation
exists for each. Write your own when you need to own the layout, the element type or the wait
policy, and then keep the proof next to the code.

## Contents

1. Which queue
2. SPSC ring buffer with cached indices
3. MPSC: Vyukov's intrusive node-based queue
4. Bounded MPMC: Vyukov's sequence-numbered cells
5. The Disruptor pattern
6. What the tests here do and do not show
7. Sources

## 1. Which queue

| Need | Structure | Progress (see `progress-guarantees.md`) | Allocation |
|---|---|---|---|
| One producer thread, one consumer thread | SPSC ring (section 2) | wait-free: a fixed number of steps per call | none after construction |
| Many producers, one consumer; unbounded; the message type can carry a link | intrusive MPSC (section 3) | push: wait-free. pop: can be held up by a producer that stopped in the middle of push | none in the queue; the caller owns the nodes |
| Many producers and consumers; bounded | sequence-numbered cells (section 4) | no mutex, but a thread that stops after claiming a cell holds up the others at that cell: not lock-free in the strict sense | none after construction |
| One producer, several consumers that each see every event, in order, in batches | Disruptor (section 5) | wait-free calls; a slow consumer stops the producer (back-pressure) | none after construction |

If several producers feed one consumer and the routing is natural, several SPSC rings (one per
producer) polled by the consumer are simpler and avoid contention between producers. Order between
producers is then whatever the polling gives.

Every `try_` function here returns `false` instead of waiting. What to do then (spin, yield, sleep,
drop, apply back-pressure) is a policy of the caller and it decides the tail latency: see
`seqlock-spinlock-rcu.md` section 2 on spinning and `mutexes-and-contention.md` on blocking.

## 2. SPSC ring buffer with cached indices

```cpp
// C++17: bounded single-producer single-consumer ring with cached indices
#include <atomic>
#include <cassert>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <memory>
#include <new>
#include <thread>
#include <utility>

#ifdef _MSC_VER
#pragma warning(disable : 4324)  // "structure was padded due to alignment specifier": the padding is intended
#endif

inline constexpr std::size_t cache_line = 64;  // x86-64; see false-sharing.md for other targets

template <class T>
class SpscRing {
public:
    explicit SpscRing(std::size_t capacity)  // capacity must be a power of two
        : capacity_(capacity), mask_(capacity - 1), slots_(std::make_unique<Slot[]>(capacity)) {
        assert(capacity >= 2 && (capacity & (capacity - 1)) == 0);
    }
    SpscRing(const SpscRing&) = delete;
    SpscRing& operator=(const SpscRing&) = delete;
    ~SpscRing() {  // no other thread may still use the ring
        std::size_t head = head_.load(std::memory_order_relaxed);
        const std::size_t tail = tail_.load(std::memory_order_relaxed);
        for (; head != tail; ++head) {
            item(head)->~T();
        }
    }

    template <class... Args>
    [[nodiscard]] bool try_emplace(Args&&... args) {  // producer thread only
        const std::size_t tail = tail_.load(std::memory_order_relaxed);  // only the producer writes tail_
        if (tail - head_cache_ == capacity_) {                           // full as far as we know: refresh
            head_cache_ = head_.load(std::memory_order_acquire);         // pairs with the release in try_pop
            if (tail - head_cache_ == capacity_) {
                return false;
            }
        }
        ::new (static_cast<void*>(slots_[tail & mask_].storage)) T(std::forward<Args>(args)...);
        tail_.store(tail + 1, std::memory_order_release);  // publishes the element constructed above
        return true;
    }

    [[nodiscard]] bool try_pop(T& out) {  // consumer thread only
        const std::size_t head = head_.load(std::memory_order_relaxed);  // only the consumer writes head_
        if (head == tail_cache_) {                                       // empty as far as we know: refresh
            tail_cache_ = tail_.load(std::memory_order_acquire);         // pairs with the release in try_emplace
            if (head == tail_cache_) {
                return false;
            }
        }
        T* const element = item(head);
        out = std::move(*element);
        element->~T();
        head_.store(head + 1, std::memory_order_release);  // hands the slot back to the producer
        return true;
    }

private:
    struct Slot {
        alignas(T) std::byte storage[sizeof(T)];
    };
    T* item(std::size_t position) { return std::launder(reinterpret_cast<T*>(slots_[position & mask_].storage)); }

    const std::size_t capacity_;
    const std::size_t mask_;
    const std::unique_ptr<Slot[]> slots_;
    alignas(cache_line) std::atomic<std::size_t> tail_{0};  // producer's line: tail_ and its view of head_
    std::size_t head_cache_{0};
    alignas(cache_line) std::atomic<std::size_t> head_{0};  // consumer's line: head_ and its view of tail_
    std::size_t tail_cache_{0};
};

int main() {
    constexpr std::uint64_t count = 200000;
    SpscRing<std::uint64_t> ring(1024);
    std::uint64_t sum = 0;
    bool in_order = true;
    std::thread consumer([&] {
        for (std::uint64_t expected = 1; expected <= count;) {
            std::uint64_t value = 0;
            if (ring.try_pop(value)) {
                in_order = in_order && value == expected;
                sum += value;
                ++expected;
            } else {
                std::this_thread::yield();
            }
        }
    });
    for (std::uint64_t value = 1; value <= count;) {
        if (ring.try_emplace(value)) {
            ++value;
        } else {
            std::this_thread::yield();
        }
    }
    consumer.join();
    std::printf("in_order=%d sum=%llu\n", in_order ? 1 : 0, static_cast<unsigned long long>(sum));
    return in_order && sum == count * (count + 1) / 2 ? 0 : 1;
}
```

**Design.**

- `head_` and `tail_` are counters that only grow; the slot is `counter & mask_`. With unsigned
  arithmetic `tail - head` is the number of elements even after the counters wrap, so full
  (`== capacity_`) and empty (`== 0`) are distinct and all `capacity` slots are usable. (The ring in
  `.claude/skills/advanced-cpp-engineering/references/concurrency-memory-model.md` stores wrapped
  indices and keeps one slot empty instead. Both are correct.)
- Each side keeps a private copy of the other side's counter (`head_cache_`, `tail_cache_`) and
  re-reads the shared one only when the copy says "full" or "empty". In steady state a push touches
  only the producer's cache line and the slot. Without the copies, every push reads the line the
  consumer keeps writing, and the line moves between the two cores on every operation. Measure the
  effect on the target with `perf c2c` (`false-sharing.md`); it depends on how full the ring runs.
- The producer's fields and the consumer's fields are on separate cache lines; `alignas` on the
  first member of each group does it, and makes the class itself 64-byte aligned (heap allocation
  of an over-aligned type needs C++17).
- Slots are raw storage, so `T` needs no default constructor and elements are constructed and
  destroyed exactly once.

**Why it is correct.**

1. *No data race on a slot.* The producer writes slot `t & mask_` only when `t - head < capacity_`
   for a value `head` it loaded from `head_`. The consumer reads slot `h & mask_` only when
   `h != tail` for a value `tail` it loaded from `tail_`. Take the producer's write of the element
   at position `t` and the consumer's read of it. The consumer loaded a `tail > t` with `acquire`;
   that value was stored with `release` by the producer after it constructed the element; so the
   construction happens before the read.
2. *No race on reuse.* The producer reuses the slot of position `t - capacity_` for position `t`
   only after loading (`acquire`) a `head > t - capacity_`, which the consumer stored (`release`)
   after it moved from and destroyed that element. So the consumer's last access happens before
   the producer's new construction.
3. *The cached copies are safe* because each is a lower bound: `head_` and `tail_` only grow, so a
   stale `head_cache_` can only make the ring look fuller than it is, and a stale `tail_cache_`
   emptier. Both errors lead to a refresh, never to touching a slot the other side owns.
4. *`relaxed` on a thread's own counter* is right because that thread is the only writer: it reads
   back its own last store.
5. *Wait-free:* each call is a bounded number of steps with no loop.

**Limits.** Exactly one producer thread and one consumer thread, for the lifetime of the ring (a
hand-over of the producer role to another thread needs a happens-before edge between the two, for
example a join or a mutex). If `T`'s move assignment throws in `try_pop`, the element stays in the
ring. A consumer that needs to look at the front element without copying it can be given a
`front()`/`pop()` pair instead of `try_pop(T&)`.

## 3. MPSC: Vyukov's intrusive node-based queue

The algorithm is Dmitry Vyukov's "intrusive MPSC node-based queue". The code below is written for
this skill from his description; orders are chosen and argued here.

```cpp
// C++17: intrusive multi-producer single-consumer queue (algorithm: Dmitry Vyukov)
#include <atomic>
#include <cstddef>
#include <cstdio>
#include <thread>
#include <vector>

#ifdef _MSC_VER
#pragma warning(disable : 4324)  // padding from alignas is intended
#endif

struct MpscNode {
    std::atomic<MpscNode*> next{nullptr};
};

class MpscQueue {
public:
    MpscQueue() = default;
    MpscQueue(const MpscQueue&) = delete;
    MpscQueue& operator=(const MpscQueue&) = delete;

    void push(MpscNode* node) noexcept {  // any thread
        node->next.store(nullptr, std::memory_order_relaxed);  // the node is still private to this thread
        MpscNode* const previous = back_.exchange(node, std::memory_order_acq_rel);  // (1) take a place in line;
                                                                                      // acq_rel orders resets before links
        previous->next.store(node, std::memory_order_release);  // (2) link: publishes the node and its payload
    }

    // Consumer thread only. Returns nullptr when the queue is empty, and also when the next node was
    // pushed by a producer that has done step (1) but not yet step (2).
    [[nodiscard]] MpscNode* pop() noexcept {
        MpscNode* front = front_;
        MpscNode* next = front->next.load(std::memory_order_acquire);
        if (front == &stub_) {  // the stub carries no payload: step over it
            if (next == nullptr) {
                return nullptr;
            }
            front_ = next;
            front = next;
            next = front->next.load(std::memory_order_acquire);
        }
        if (next != nullptr) {  // front has a successor, so no producer will touch front again
            front_ = next;
            return front;
        }
        if (front != back_.load(std::memory_order_acquire)) {
            return nullptr;  // a producer is between (1) and (2)
        }
        push(&stub_);  // front is the last node: give it a successor so that it can be handed out
        next = front->next.load(std::memory_order_acquire);
        if (next != nullptr) {
            front_ = next;
            return front;
        }
        return nullptr;  // another producer got in before the stub and has not linked yet
    }

private:
    MpscNode stub_;
    std::atomic<MpscNode*> back_{&stub_};  // producers exchange here
    alignas(64) MpscNode* front_{&stub_};  // consumer only
};

struct Message : MpscNode {  // intrusive: the payload type derives from the node
    int producer{0};
    int sequence{0};
};

int main() {
    constexpr std::size_t producers = 3;
    constexpr int per_producer = 30000;
    MpscQueue queue;
    std::vector<std::vector<Message>> storage;
    for (std::size_t p = 0; p < producers; ++p) {
        storage.emplace_back(static_cast<std::size_t>(per_producer));
    }
    std::vector<std::thread> threads;
    for (std::size_t p = 0; p < producers; ++p) {
        threads.emplace_back([&queue, &messages = storage[p], p] {
            int sequence = 0;
            for (Message& message : messages) {
                message.producer = static_cast<int>(p);
                message.sequence = sequence++;
                queue.push(&message);
            }
        });
    }
    std::vector<int> expected(producers, 0);
    bool fifo_per_producer = true;
    for (std::size_t received = 0; received < producers * static_cast<std::size_t>(per_producer);) {
        MpscNode* const node = queue.pop();
        if (node == nullptr) {
            std::this_thread::yield();
            continue;
        }
        const Message& message = *static_cast<Message*>(node);
        int& next_sequence = expected[static_cast<std::size_t>(message.producer)];
        fifo_per_producer = fifo_per_producer && message.sequence == next_sequence;
        ++next_sequence;
        ++received;
    }
    for (std::thread& thread : threads) {
        thread.join();
    }
    std::printf("fifo_per_producer=%d\n", fifo_per_producer ? 1 : 0);
    return fifo_per_producer && queue.pop() == nullptr ? 0 : 1;
}
```

**How it works.** The queue is a singly linked list from `front_` (oldest) to `back_` (newest) that
always contains at least one node; initially that node is the stub. A producer swaps its node into
`back_` (step 1) and then links the previous back node to it (step 2). The consumer follows `next`
pointers from `front_`.

**Why it is correct.**

1. *Producers are ordered by step 1.* `exchange` is atomic, so each producer receives a distinct
   `previous`, and exactly one producer ever writes `previous->next` (plus the constructor or the
   reset at the top of `push`, both done while the node is private). The reset and that link are
   two writes to the same `next` by different threads; the link must come later in its
   modification order, or the reset would erase it. The release half of the exchange that made the
   node public and the acquire half of the exchange that returned it as `previous` make the reset
   happen before the link, which settles that order (write-write coherence, [intro.races]).
2. *The payload is published by step 2.* The consumer reaches a node only through an `acquire` load
   of `next` that returns it; that value was stored with `release` in step 2 by the producer, after
   the producer filled in the payload. So the payload writes happen before the consumer's reads.
3. *A node handed out by `pop` is never touched by the queue again.* `pop` returns `front` only
   after it has seen `front->next != nullptr`. The only thread that could still write to `front` is
   the producer that received `front` as `previous` in step 1, and its one write (step 2) is the
   one that made `next` non-null. So the consumer may free or reuse the node at once: no hazard
   pointers, no epochs, no ABA.
4. *The stub.* The last real node cannot be returned while it has no successor (rule 3), so `pop`
   pushes the stub behind it and then returns it once the link is visible. The stub can be in the
   list at most once: it is pushed only by the consumer, and only when `front` is a real node and
   equal to `back_`, which means the stub is not in the list.

**Progress.** `push` is wait-free: one exchange and one store, no loop. `pop` is not lock-free in
the strict sense: a producer suspended between step 1 and step 2 leaves the list cut at its
predecessor, and the consumer cannot get past that point until the producer runs again, although
later producers have completed. `pop` returns `nullptr` in that state, so the consumer is never
stuck inside the call, but it cannot tell "empty" from "cut" without also looking at `back_`.
Vyukov states this trade-off himself (the push "is blocking wrt consumer"). If a producer can be
descheduled for long (no core isolation, low priority), that is the tail-latency risk of this queue.

**Orders.** The exchange must be `acq_rel` (rule 1). Payloads do not travel through `back_`, but
the reset of `node->next` does: with a `relaxed` exchange nothing orders one producer's reset of
`next` against the next producer's link to it, and the reset may land last and cut the list. On
x86-64 every exchange is the same `xchg`, so a too-weak order there passes every test; on AArch64 a
`relaxed` exchange lets the earlier reset store be reordered after it. The loads of `next` must be
`acquire` and step 2 must be `release`.

**Limits.** Intrusive: the caller allocates and owns nodes, and a node can be in one queue at a
time. FIFO holds per producer and in step-1 order across producers. One consumer thread only.

## 4. Bounded MPMC: Vyukov's sequence-numbered cells

The algorithm is Dmitry Vyukov's "bounded MPMC queue". The code is written for this skill from his
description.

```cpp
// C++17: bounded multi-producer multi-consumer queue (algorithm: Dmitry Vyukov)
#include <atomic>
#include <cassert>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <memory>
#include <new>
#include <thread>
#include <utility>
#include <vector>

#ifdef _MSC_VER
#pragma warning(disable : 4324)  // padding from alignas is intended
#endif

template <class T>
class MpmcQueue {
public:
    explicit MpmcQueue(std::size_t capacity)  // capacity must be a power of two, at least 2
        : mask_(capacity - 1), cells_(std::make_unique<Cell[]>(capacity)) {
        assert(capacity >= 2 && (capacity & (capacity - 1)) == 0);
        for (std::size_t i = 0; i < capacity; ++i) {
            cells_[i].sequence.store(i, std::memory_order_relaxed);  // cell i is writable at position i
        }
    }
    MpmcQueue(const MpmcQueue&) = delete;
    MpmcQueue& operator=(const MpmcQueue&) = delete;
    ~MpmcQueue() {  // no other thread may still use the queue
        std::size_t position = dequeue_position_.load(std::memory_order_relaxed);
        const std::size_t end = enqueue_position_.load(std::memory_order_relaxed);
        for (; position != end; ++position) {
            std::launder(reinterpret_cast<T*>(cells_[position & mask_].storage))->~T();
        }
    }

    template <class... Args>
    [[nodiscard]] bool try_emplace(Args&&... args) {
        std::size_t position = enqueue_position_.load(std::memory_order_relaxed);
        Cell* cell = nullptr;
        for (;;) {
            cell = &cells_[position & mask_];
            const std::size_t sequence = cell->sequence.load(std::memory_order_acquire);
            // Unsigned difference read as signed. Modular since C++20; implementation-defined in C++17,
            // where GCC (documented), Clang and MSVC give the same modular result.
            const auto difference = static_cast<std::ptrdiff_t>(sequence - position);
            if (difference == 0) {  // the cell is free for this position: try to claim the position
                if (enqueue_position_.compare_exchange_weak(position, position + 1, std::memory_order_relaxed)) {
                    break;
                }  // on failure, position holds the current value: go round again with it
            } else if (difference < 0) {
                return false;  // the element written one lap ago has not been consumed: full
            } else {
                position = enqueue_position_.load(std::memory_order_relaxed);  // another producer took it
            }
        }
        ::new (static_cast<void*>(cell->storage)) T(std::forward<Args>(args)...);
        cell->sequence.store(position + 1, std::memory_order_release);  // publishes the element to consumers
        return true;
    }

    [[nodiscard]] bool try_pop(T& out) {
        std::size_t position = dequeue_position_.load(std::memory_order_relaxed);
        Cell* cell = nullptr;
        for (;;) {
            cell = &cells_[position & mask_];
            const std::size_t sequence = cell->sequence.load(std::memory_order_acquire);
            const auto difference = static_cast<std::ptrdiff_t>(sequence - (position + 1));
            if (difference == 0) {  // the cell holds the element for this position: try to claim it
                if (dequeue_position_.compare_exchange_weak(position, position + 1, std::memory_order_relaxed)) {
                    break;
                }
            } else if (difference < 0) {
                return false;  // nothing published at this position yet: empty
            } else {
                position = dequeue_position_.load(std::memory_order_relaxed);  // another consumer took it
            }
        }
        T* const element = std::launder(reinterpret_cast<T*>(cell->storage));
        out = std::move(*element);
        element->~T();
        cell->sequence.store(position + mask_ + 1, std::memory_order_release);  // writable one lap later
        return true;
    }

private:
    struct Cell {
        std::atomic<std::size_t> sequence{0};
        alignas(T) std::byte storage[sizeof(T)];
    };
    const std::size_t mask_;
    const std::unique_ptr<Cell[]> cells_;
    alignas(64) std::atomic<std::size_t> enqueue_position_{0};
    alignas(64) std::atomic<std::size_t> dequeue_position_{0};
};

int main() {
    constexpr std::uint64_t producers = 2;
    constexpr int consumers = 2;
    constexpr std::uint64_t per_producer = 50000;
    MpmcQueue<std::uint64_t> queue(256);
    std::atomic<std::uint64_t> total{0};
    std::atomic<std::uint64_t> popped{0};
    std::vector<std::thread> threads;
    for (std::uint64_t p = 0; p < producers; ++p) {
        threads.emplace_back([&queue] {
            for (std::uint64_t value = 1; value <= per_producer;) {
                if (queue.try_emplace(value)) {
                    ++value;
                } else {
                    std::this_thread::yield();
                }
            }
        });
    }
    for (int c = 0; c < consumers; ++c) {
        threads.emplace_back([&queue, &total, &popped] {
            std::uint64_t local_sum = 0;
            while (popped.load(std::memory_order_relaxed) < producers * per_producer) {
                std::uint64_t value = 0;
                if (queue.try_pop(value)) {
                    local_sum += value;
                    popped.fetch_add(1, std::memory_order_relaxed);
                } else {
                    std::this_thread::yield();
                }
            }
            total.fetch_add(local_sum, std::memory_order_relaxed);
        });
    }
    for (std::thread& thread : threads) {
        thread.join();
    }
    const std::uint64_t expected = producers * (per_producer * (per_producer + 1) / 2);
    std::printf("total=%llu expected=%llu\n", static_cast<unsigned long long>(total.load()),
                static_cast<unsigned long long>(expected));
    return total.load() == expected ? 0 : 1;
}
```

**How it works.** Positions are counters that only grow; position `p` lives in cell `p & mask_`.
Each cell carries a `sequence` that says what the cell is waiting for:

| `sequence` of cell `p & mask_` | Meaning |
|---|---|
| `p` | free, and it is the turn of the producer that claims position `p` |
| `p + 1` | holds the element of position `p`; the turn of the consumer that claims position `p` |
| `p + capacity` | consumed; free for the producer of position `p + capacity`, one lap later |

A producer reads `enqueue_position_` and the cell's sequence, and only if they match tries to move
`enqueue_position_` forward by compare-exchange. Winning that compare-exchange is what gives it the
cell. A consumer does the same with `dequeue_position_` and `sequence == position + 1`.

**Why it is correct.**

1. *One owner per position.* Position `p` is claimed by the single thread whose compare-exchange
   moved `enqueue_position_` from `p` to `p + 1`; likewise for consumers. So at most one producer
   and at most one consumer ever work on position `p`.
2. *A claimed cell is in the right state and stays there.* The producer claims `p` only after
   reading `sequence == p`. The only thread that can change that sequence is the owner of position
   `p` itself (rule 1: the previous user of the cell, the consumer of `p - capacity`, has already
   stored `p`, and no other producer can own `p`). So between the check and the write nobody else
   touches the cell. The same holds for the consumer after reading `p + 1`.
3. *Publication.* The producer constructs the element and then stores `sequence = p + 1` with
   `release`. The consumer acts only after an `acquire` load that returns `p + 1`, so the
   construction happens before its read. Symmetrically, the consumer destroys the element and then
   stores `p + capacity` with `release`; the producer of the next lap acts only after an `acquire`
   load of that value.
4. *The position counters can be `relaxed`.* They carry no data: a stale position only leads to a
   sequence check that fails, or to a compare-exchange that fails and returns the fresh value. The
   happens-before edges that protect the element all go through the cell's `sequence`.
5. *No ABA.* The compared values are `std::size_t` counters that only grow (64 bits on a 64-bit
   target). For the compare-exchange to succeed wrongly the counter would have to wrap all the way
   round while one thread is suspended.
6. *Full and empty.* `difference < 0` in `try_emplace` means the cell still has the sequence of an
   earlier stage: the element written one lap ago has not been consumed. In `try_pop` it means no
   producer has published this position yet.

**Progress.** No thread ever waits inside a call for another, but the queue is not lock-free in the
strict sense. A producer suspended after claiming position `p` and before publishing leaves cell
`p` at sequence `p`: consumers see "empty" at `p` although producers have published `p + 1`,
`p + 2` and so on. A suspended consumer blocks the producers one lap later in the same way. Vyukov
says so on the algorithm's page ("It's not lockfree in the official meaning"). It also means
`try_pop` returning `false` is not proof that the queue was empty at some instant, and
`try_emplace` returning `false` is not proof that it was full.

**Limits.** Capacity is a power of two, at least 2. The order across producers is the order of the
position claims. Under contention, every producer writes `enqueue_position_` and every consumer
writes `dequeue_position_`: each is one contended cache line, and that contention, not the
algorithm, limits throughput as threads are added. Measure it (`mutexes-and-contention.md` section
6) against a mutex-protected ring before choosing this.

## 5. The Disruptor pattern

From the LMAX technical paper (Thompson, Farley, Barker, Gee, Stewart, 2011). The paper's criticism
of queues: every producer and consumer writes the same few variables (head, tail, size), which sit
on shared cache lines; a queue is usually nearly empty or nearly full, so both ends also contend
for the same slots; and linked queues allocate. Its design answers:

- **A pre-allocated ring of entries**, created once and overwritten in place. Nothing is allocated
  or freed per event.
- **Sequence numbers** that only grow; the entry of sequence `s` is `ring[s & (size - 1)]`.
- **One writer per variable.** With a single producer the cursor has one writer and needs no
  compare-exchange; each consumer's sequence has one writer. (With several producers the claim
  becomes a compare-exchange on the claim sequence; that variant is not shown here.)
- **Consumers do not remove.** Each consumer keeps its own sequence and reads every entry; the
  producer may overwrite an entry only when the slowest consumer has passed it. Consumers can also
  be chained (one may read only what another has finished) by making one consumer wait on another's
  sequence instead of on the cursor.
- **Batching.** A consumer that falls behind reads everything up to the cursor in one pass, with
  one load of the cursor and one store of its own sequence for the whole batch. The slower it gets,
  the larger the batches, so it catches up instead of falling further behind.
- **Padding** so that sequences written by different threads do not share a cache line.
- **A wait strategy** chosen per deployment. The current Java library names them
  `BlockingWaitStrategy` (the default: a lock and a condition variable), `SleepingWaitStrategy`,
  `YieldingWaitStrategy` and `BusySpinWaitStrategy`: from least processor use and worst latency to
  the reverse.

```cpp
// C++17: the Disruptor pattern, single producer, every consumer sees every event
#include <array>
#include <atomic>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <thread>
#include <vector>

#ifdef _MSC_VER
#pragma warning(disable : 4324)  // padding from alignas is intended
#endif

struct alignas(64) Sequence {  // one cache line per sequence: each has exactly one writer
    std::atomic<std::int64_t> value{-1};  // -1: nothing published or consumed yet
};

template <class Event, std::size_t Size, std::size_t Consumers>
class Disruptor {
    static_assert(Size >= 2 && (Size & (Size - 1)) == 0, "Size must be a power of two");

public:
    // Producer thread only. fill(Event&) overwrites the pre-allocated entry in place.
    template <class Fill>
    [[nodiscard]] bool try_publish(Fill&& fill) {
        const std::int64_t next = next_;
        const std::int64_t wrap_point = next - static_cast<std::int64_t>(Size);  // entry that `next` overwrites
        if (wrap_point > gate_cache_) {  // the slowest consumer may still need that entry: look again
            std::int64_t slowest = consumed_[0].value.load(std::memory_order_acquire);
            for (std::size_t i = 1; i < Consumers; ++i) {
                const std::int64_t sequence = consumed_[i].value.load(std::memory_order_acquire);
                slowest = sequence < slowest ? sequence : slowest;
            }
            gate_cache_ = slowest;
            if (wrap_point > slowest) {
                return false;  // ring full: the caller decides whether to spin, yield or drop
            }
        }
        fill(entries_[static_cast<std::size_t>(next) & (Size - 1)]);
        cursor_.value.store(next, std::memory_order_release);  // publishes entry `next` to every consumer
        next_ = next + 1;
        return true;
    }

    // The thread that owns consumer `id` only. Calls handle(const Event&, sequence, end_of_batch) for
    // every event published since the last call, and returns how many there were.
    template <class Handle>
    std::size_t poll(std::size_t id, Handle&& handle) {
        const std::int64_t first = consumed_[id].value.load(std::memory_order_relaxed) + 1;  // own sequence
        const std::int64_t available = cursor_.value.load(std::memory_order_acquire);
        if (available < first) {
            return 0;
        }
        for (std::int64_t sequence = first; sequence <= available; ++sequence) {  // the whole batch at once
            handle(entries_[static_cast<std::size_t>(sequence) & (Size - 1)], sequence, sequence == available);
        }
        consumed_[id].value.store(available, std::memory_order_release);  // lets the producer reuse them
        return static_cast<std::size_t>(available - first + 1);
    }

private:
    std::array<Event, Size> entries_{};  // allocated once, never freed while the ring lives
    Sequence cursor_;                    // last published sequence; written by the producer only
    std::array<Sequence, Consumers> consumed_{};  // last sequence each consumer finished; one writer each
    alignas(64) std::int64_t next_{0};   // producer-private: next sequence to claim
    std::int64_t gate_cache_{-1};        // producer-private: slowest consumer seen at the last check
};

struct Trade {
    std::int64_t id{0};
    std::int64_t quantity{0};
};

int main() {
    constexpr std::int64_t events = 100000;
    constexpr std::size_t consumers = 2;
    static Disruptor<Trade, 1024, consumers> disruptor;  // static: the consumer lambdas use it without a capture
    std::array<std::int64_t, consumers> sums{};
    std::array<bool, consumers> in_order{true, true};
    std::vector<std::thread> threads;
    for (std::size_t id = 0; id < consumers; ++id) {
        threads.emplace_back([&sum = sums[id], &ordered = in_order[id], id] {
            std::int64_t seen = 0;
            while (seen < events) {
                const std::size_t handled =
                    disruptor.poll(id, [&](const Trade& trade, std::int64_t sequence, bool /*end_of_batch*/) {
                        ordered = ordered && trade.id == sequence;
                        sum += trade.quantity;
                    });
                seen += static_cast<std::int64_t>(handled);
                if (handled == 0) {
                    std::this_thread::yield();  // the "wait strategy": here, yield
                }
            }
        });
    }
    for (std::int64_t i = 0; i < events;) {
        if (disruptor.try_publish([i](Trade& trade) { trade = Trade{i, i % 7}; })) {
            ++i;
        } else {
            std::this_thread::yield();
        }
    }
    for (std::thread& thread : threads) {
        thread.join();
    }
    std::int64_t expected = 0;
    for (std::int64_t i = 0; i < events; ++i) {
        expected += i % 7;
    }
    std::printf("sums=%lld,%lld expected=%lld\n", static_cast<long long>(sums[0]), static_cast<long long>(sums[1]),
                static_cast<long long>(expected));
    return sums[0] == expected && sums[1] == expected && in_order[0] && in_order[1] ? 0 : 1;
}
```

**Why it is correct.**

1. *Producer writes against consumer reads.* The producer fills entry `s` and then stores
   `cursor_ = s` with `release`. A consumer reads entry `s` only after an `acquire` load of the
   cursor that returned a value `>= s`. So the fill happens before every read of that entry.
2. *Overwrites.* Entry `s` is the same memory as entry `s - Size`. The producer writes entry `s`
   only after loading (`acquire`) from every consumer a sequence `>= s - Size`; each consumer stores
   its sequence with `release` after its handler returned for all entries up to that value. So
   every consumer's reads of the old entry happen before the overwrite. `gate_cache_` is a lower
   bound of the slowest consumer (sequences only grow), so skipping the re-read is safe.
3. *Consumers against each other.* They only read entries and each writes only its own sequence:
   no conflict.
4. *Sequences start at -1* ("nothing yet") so that entry 0 is delivered like any other.
5. *Wait-free calls:* `try_publish` is bounded by the number of consumers, `poll` by the batch size.

**Costs and limits.** A consumer that stops, or is slow, stops the producer once the ring is full:
that is back-pressure by design, and the ring size is the amount of burst it absorbs. Handlers get
`const Event&` and must copy anything they keep, because the entry is overwritten one lap later.
Every consumer sees every event; for "each event to exactly one worker" use an MPMC queue or shard
by key into several rings. Entries should be plain data of fixed size.

## 6. What the tests here do and do not show

Each `main` is a smoke test: it ran clean under ThreadSanitizer on a two-core x86-64 machine. That
shows there is no data race on the paths executed and no order violation the test can see on TSO
hardware. It does not show that the chosen orders are sufficient on Arm, and it does not explore
rare interleavings. The proofs above are the primary evidence; `verification.md` describes the
stress testing and model checking that back them.

## 7. Sources

- D. Vyukov, "Intrusive MPSC node-based queue" and "Bounded MPMC queue", 1024cores. The original
  host name no longer serves the site (on 2026-11-26 it redirected to an unrelated site); the pages
  are at sites.google.com/site/1024cores/home/lock-free-algorithms/queues/. The site states that its
  source code is under the Simplified BSD License and the Apache License 2.0. No code was copied.
- M. Thompson, D. Farley, M. Barker, P. Gee, A. Stewart, "Disruptor: High performance alternative to
  bounded queues for exchanging data between concurrent threads", LMAX, May 2011
  (lmax-exchange.github.io/disruptor/disruptor.html), and the LMAX Disruptor user guide for the
  wait-strategy names.
- C++ working draft [atomics.order] for release and acquire.
