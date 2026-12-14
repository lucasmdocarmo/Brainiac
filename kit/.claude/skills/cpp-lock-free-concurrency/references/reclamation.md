# ABA and safe memory reclamation

A lock-free structure built from linked nodes has two problems that an array-based one does not:
a compare-exchange can succeed on a pointer that was removed and put back (ABA), and a node cannot
simply be deleted when it is removed, because another thread may be about to read it. This file
shows four answers, each as a complete program: a version tag, hazard pointers, epochs, and
`std::atomic<std::shared_ptr>`.

Programs were compiled with `-Wall -Wextra -Wpedantic -Werror -pthread` on GCC 16.2 and Clang 23.1,
run, run under `-fsanitize=thread` on both without a report, and compiled on MSVC 19.51, at the
standard on their first line.

## Contents

1. The two problems, on a Treiber stack
2. First choice: do not have the problem
3. Tagged indices and tagged pointers
4. Hazard pointers
5. Epoch-based reclamation
6. When `shared_ptr` is acceptable
7. Choosing
8. Sources

## 1. The two problems, on a Treiber stack

A Treiber stack is a linked list with an atomic head. `pop` reads `head` (say node A), reads
`A->next` (node B), and compare-exchanges `head` from A to B.

**Use after free.** Between reading `head` and reading `A->next`, another thread can pop A and
delete it. The read of `A->next` is then a read of freed memory.

**ABA.** Between reading `A->next` and the compare-exchange, other threads can pop A, pop B, and
push A back (the same address, either the same node or a new one the allocator placed there).
`head` is A again, so the compare-exchange succeeds and installs B, which is no longer in the stack.
The structure is now corrupt. The compare-exchange checked that the *bits* are the same; the
algorithm needed "nothing changed".

Both come from the same root: a thread holds a pointer to a node whose lifetime it does not
control. A scheme that guarantees "a node a thread can still reach is neither freed nor reused"
removes both at once, because an address that is not reused cannot come back. Hazard pointers,
epochs and reference counts are such schemes. A version tag removes ABA only, and is enough when
memory is never returned to the allocator.

## 2. First choice: do not have the problem

- **Arrays with counters that only grow** (every queue in `queues.md`): nothing is freed, and the
  compared values never repeat.
- **Single consumer** (Vyukov's MPSC queue): only one thread removes nodes, and it can prove when a
  node is no longer touched.
- **Nodes that are never returned to the allocator**: a fixed pool plus a version tag (section 3).
- **Free at a quiet point**: if every thread passes a point where it holds no pointers into the
  structure (the top of an event loop), collect removed nodes in a list and free them when all
  threads have passed that point. This is epoch reclamation with the epochs supplied by the
  application.

## 3. Tagged indices and tagged pointers

Put a counter next to the pointer and change both in one compare-exchange. The pointer can come
back; the pair cannot until the counter wraps.

The portable way to get both into one lock-free atomic is to store an *index* into a fixed array
instead of a pointer: 32 bits of index and 32 bits of tag fit `std::atomic<std::uint64_t>`.

```cpp
// C++17: ABA-safe free list: an index and a version tag packed into one 64-bit atomic
#include <array>
#include <atomic>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <thread>
#include <vector>

template <std::size_t Capacity>
class IndexFreeList {
public:
    static constexpr std::uint32_t none = 0xFFFFFFFFU;

    IndexFreeList() noexcept {
        for (std::uint32_t i = 0; i < Capacity; ++i) {
            next_[i].store(i + 1 < Capacity ? i + 1 : none, std::memory_order_relaxed);
        }
        head_.store(pack(Capacity != 0 ? 0 : none, 0), std::memory_order_relaxed);
    }

    [[nodiscard]] std::uint32_t pop() noexcept {  // returns an index, or none when the list is empty
        std::uint64_t head = head_.load(std::memory_order_acquire);
        for (;;) {
            const std::uint32_t index = index_of(head);
            if (index == none) {
                return none;
            }
            // This load may read a slot that another thread popped and pushed again in the meantime.
            // That is why next_ is atomic (no data race) and why the tag exists (the CAS then fails).
            const std::uint32_t next = next_[index].load(std::memory_order_relaxed);
            if (head_.compare_exchange_weak(head, pack(next, tag_of(head) + 1), std::memory_order_acquire,
                                            std::memory_order_acquire)) {
                return index;
            }
        }
    }

    void push(std::uint32_t index) noexcept {
        std::uint64_t head = head_.load(std::memory_order_relaxed);
        for (;;) {
            next_[index].store(index_of(head), std::memory_order_relaxed);
            if (head_.compare_exchange_weak(head, pack(index, tag_of(head) + 1), std::memory_order_release,
                                            std::memory_order_relaxed)) {
                return;
            }
        }
    }

private:
    static constexpr std::uint64_t pack(std::uint32_t index, std::uint32_t tag) noexcept {
        return (static_cast<std::uint64_t>(tag) << 32U) | index;
    }
    static constexpr std::uint32_t index_of(std::uint64_t head) noexcept { return static_cast<std::uint32_t>(head); }
    static constexpr std::uint32_t tag_of(std::uint64_t head) noexcept {
        return static_cast<std::uint32_t>(head >> 32U);
    }

    std::atomic<std::uint64_t> head_{0};
    std::array<std::atomic<std::uint32_t>, Capacity> next_{};
};

static_assert(std::atomic<std::uint64_t>::is_always_lock_free);

int main() {
    constexpr std::size_t capacity = 8;
    constexpr int rounds = 100000;
    IndexFreeList<capacity> free_list;
    std::array<std::atomic<int>, capacity> owners{};  // how many threads hold each index: must stay 0 or 1
    std::atomic<bool> exclusive{true};
    std::vector<std::thread> threads;
    for (int t = 0; t < 4; ++t) {
        threads.emplace_back([&] {
            for (int i = 0; i < rounds; ++i) {
                const std::uint32_t a = free_list.pop();
                const std::uint32_t b = free_list.pop();
                for (const std::uint32_t index : {a, b}) {
                    if (index != free_list.none && owners[index].fetch_add(1, std::memory_order_relaxed) != 0) {
                        exclusive.store(false, std::memory_order_relaxed);  // two threads got the same index
                    }
                }
                for (const std::uint32_t index : {a, b}) {  // give them back in the order taken: A-B-A food
                    if (index != free_list.none) {
                        owners[index].fetch_sub(1, std::memory_order_relaxed);
                        free_list.push(index);
                    }
                }
            }
        });
    }
    for (std::thread& thread : threads) {
        thread.join();
    }
    std::size_t remaining = 0;
    while (free_list.pop() != free_list.none) {
        ++remaining;
    }
    std::printf("exclusive=%d remaining=%zu\n", exclusive.load() ? 1 : 0, remaining);
    return exclusive.load() && remaining == capacity ? 0 : 1;
}
```

**Why it is correct.**

1. Every successful compare-exchange on `head_` increases the tag, so `head_` never holds the same
   64-bit value twice until the 32-bit tag wraps. A `pop` that read `head_`, was delayed, and finds
   the same index on top again fails its compare-exchange, because the tag differs.
2. `pop` may read `next_[index]` after another thread popped that index and pushed it again; the
   value read is then stale. `next_` is atomic so this is not a data race, and by rule 1 the stale
   value is never installed.
3. Slots are never freed, so there is no use after free.
4. `push` publishes its write to `next_[index]` with `release` on the compare-exchange; `pop` loads
   `head_` with `acquire` (on the initial load and on failure), so a `pop` that sees the new head
   sees the link stored for it. That also holds when the value it reads was written later by a
   `pop`, whose compare-exchange is only `acquire`: every write to `head_` after construction is a
   read-modify-write, so it continues the release sequence that the `push` heads ([intro.races]).

**Limits.**

- *The tag can wrap.* With 32 bits, ABA needs a thread to be delayed across exactly a multiple of
  2^32 successful operations on that head. State the width and why it is enough in a comment; use a
  wider tag if the head is updated at a high rate for a long time.
- *A real pointer needs 16 bytes with a full-width tag*, and a 16-byte atomic is not reliably
  lock-free: GCC 16.2 on x86-64 reports `is_always_lock_free == false` for it even with `-mcx16`
  (`memory-model.md` section 5). Libraries get around this by packing a 16-bit tag into the upper
  bits of a 48-bit x86-64 address (Boost.Lockfree documents this). That depends on the address-space
  layout of the platform: where user-space addresses are wider, or the upper bits are used for
  something else, those bits are not free. Do not write it by hand without a `static_assert` or start-up check on the address width, and
  prefer indices.
- *Memory is never returned.* A tag makes reuse safe only inside the structure. If nodes went back
  to `operator delete`, the stale read in rule 2 would be a use after free.

## 4. Hazard pointers

Maged Michael's scheme (IEEE TPDS, 2004). Each thread owns a few *hazard pointer* slots that all
threads can read.

- To use a node, a thread stores its address in a slot, then re-reads the source pointer. If the
  source still holds that address, the node was reachable *after* the announcement, and it is now
  protected until the slot is cleared or overwritten.
- To free a node, a thread first unlinks it, then puts it on its private *retired* list. From time
  to time it reads all hazard slots and frees every retired node that no slot contains.

The number of retired nodes that are not yet freed has an upper bound that does not depend on what
other threads do, even if one stops forever: this is the property that distinguishes hazard
pointers from epochs. In the code below a thread scans when it holds `2 * max_threads` retired
nodes, and a scan keeps at most one node per slot.

```cpp
// C++17: a minimal hazard-pointer domain and a Treiber stack that reclaims nodes through it
#include <algorithm>
#include <array>
#include <atomic>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <functional>
#include <mutex>
#include <optional>
#include <thread>
#include <utility>
#include <vector>

#ifdef _MSC_VER
#pragma warning(disable : 4324)  // padding from alignas is intended
#endif

class HazardDomain {
    struct Retired {
        void* object;
        void (*destroy)(void*);
    };
    struct alignas(64) Slot {
        std::atomic<bool> claimed{false};
        std::atomic<const void*> hazard{nullptr};
    };

public:
    static constexpr std::size_t max_threads = 64;

    // One per thread and per domain: owns one hazard slot and the thread's list of retired objects.
    class Thread {
    public:
        explicit Thread(HazardDomain& domain) : domain_(domain), slot_(domain.claim_slot()) {}
        Thread(const Thread&) = delete;
        Thread& operator=(const Thread&) = delete;
        ~Thread() {
            clear();
            scan();
            if (!retired_.empty()) {  // still protected by someone: hand over to the domain
                const std::lock_guard<std::mutex> guard(domain_.orphans_mutex_);
                domain_.orphans_.insert(domain_.orphans_.end(), retired_.begin(), retired_.end());
            }
            slot_.claimed.store(false, std::memory_order_release);
        }

        // Returns a pointer read from `source` that stays valid until clear() or the next protect().
        template <class T>
        [[nodiscard]] T* protect(const std::atomic<T*>& source) noexcept {
            T* pointer = source.load(std::memory_order_seq_cst);
            for (;;) {
                slot_.hazard.store(pointer, std::memory_order_seq_cst);     // (1) announce
                T* const again = source.load(std::memory_order_seq_cst);    // (2) check it is still reachable
                if (again == pointer) {
                    return pointer;
                }
                pointer = again;
            }
        }
        void clear() noexcept { slot_.hazard.store(nullptr, std::memory_order_release); }

        // The caller has already removed `object` from the structure; no new reader can find it.
        template <class T>
        void retire(T* object) {
            retired_.push_back(Retired{object, [](void* p) { delete static_cast<T*>(p); }});
            if (retired_.size() >= scan_threshold) {
                scan();
            }
        }

    private:
        void scan() {
            std::array<const void*, max_threads> hazards{};
            std::size_t count = 0;
            for (const Slot& slot : domain_.slots_) {
                const void* const hazard = slot.hazard.load(std::memory_order_seq_cst);  // (4) after the unlink (3)
                if (hazard != nullptr) {
                    hazards[count++] = hazard;
                }
            }
            const auto hazards_end = hazards.begin() + static_cast<std::ptrdiff_t>(count);
            std::sort(hazards.begin(), hazards_end, std::less<const void*>());
            std::vector<Retired> kept;
            for (const Retired& retired : retired_) {
                if (std::binary_search(hazards.begin(), hazards_end, static_cast<const void*>(retired.object),
                                       std::less<const void*>())) {
                    kept.push_back(retired);  // a reader announced it: try again at the next scan
                } else {
                    retired.destroy(retired.object);
                }
            }
            retired_.swap(kept);
        }

        static constexpr std::size_t scan_threshold = 2 * max_threads;
        HazardDomain& domain_;
        Slot& slot_;
        std::vector<Retired> retired_;
    };

    HazardDomain() = default;
    HazardDomain(const HazardDomain&) = delete;
    HazardDomain& operator=(const HazardDomain&) = delete;
    ~HazardDomain() {  // no Thread object may still exist
        for (const Retired& retired : orphans_) {
            retired.destroy(retired.object);
        }
    }

private:
    Slot& claim_slot() {
        for (Slot& slot : slots_) {
            bool expected = false;
            if (slot.claimed.compare_exchange_strong(expected, true, std::memory_order_acq_rel)) {
                return slot;
            }
        }
        std::fputs("HazardDomain: more than max_threads threads\n", stderr);
        std::abort();
    }

    std::array<Slot, max_threads> slots_{};
    std::mutex orphans_mutex_;
    std::vector<Retired> orphans_;
};

template <class T>
class HazardStack {
public:
    HazardStack() = default;
    HazardStack(const HazardStack&) = delete;
    HazardStack& operator=(const HazardStack&) = delete;
    ~HazardStack() {  // no other thread may still use the stack
        Node* node = head_.load(std::memory_order_relaxed);
        while (node != nullptr) {
            delete std::exchange(node, node->next);
        }
    }

    void push(T value) {
        Node* const node = new Node{std::move(value), head_.load(std::memory_order_relaxed)};
        while (!head_.compare_exchange_weak(node->next, node, std::memory_order_seq_cst, std::memory_order_relaxed)) {
        }
    }

    [[nodiscard]] std::optional<T> pop(HazardDomain::Thread& thread) {
        for (;;) {
            Node* const node = thread.protect(head_);
            if (node == nullptr) {
                thread.clear();
                return std::nullopt;
            }
            // node cannot be freed while it is announced, so reading node->next is safe, and its
            // address cannot be reused, so a successful CAS means head_ never changed: no ABA.
            Node* expected = node;
            if (head_.compare_exchange_strong(expected, node->next, std::memory_order_seq_cst)) {  // (3) unlink
                std::optional<T> value(std::move(node->value));  // only the thread that unlinked gets here
                thread.clear();
                thread.retire(node);
                return value;
            }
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
    constexpr int threads_count = 4;
    constexpr long long per_thread = 20000;
    HazardDomain domain;
    std::atomic<long long> popped_sum{0};
    {
        HazardStack<long long> stack;
        std::vector<std::thread> threads;
        for (int t = 0; t < threads_count; ++t) {
            threads.emplace_back([&domain, &stack, &popped_sum] {
                HazardDomain::Thread hazard_thread(domain);
                long long local = 0;
                for (long long i = 1; i <= per_thread; ++i) {
                    stack.push(i);
                    if (const std::optional<long long> value = stack.pop(hazard_thread)) {
                        local += *value;
                    }
                }
                popped_sum.fetch_add(local, std::memory_order_relaxed);
            });
        }
        for (std::thread& thread : threads) {
            thread.join();
        }
        HazardDomain::Thread hazard_thread(domain);
        while (const std::optional<long long> value = stack.pop(hazard_thread)) {
            popped_sum.fetch_add(*value, std::memory_order_relaxed);
        }
    }
    const long long expected = threads_count * (per_thread * (per_thread + 1) / 2);
    std::printf("popped_sum=%lld expected=%lld\n", popped_sum.load(), expected);
    return popped_sum.load() == expected ? 0 : 1;
}
```

**Why it is correct.** Numbers refer to the comments in the code: (1) the reader announces, (2) the
reader re-checks the source, (3) the remover unlinks, (4) the remover scans the slots. All four are
`seq_cst`, so they are placed in the single total order S.

1. Suppose the reader's check (2) returns `p`, and a remover later frees `p`. The remover unlinked
   `p` at (3), which changed the source away from `p`. Since (2) still read `p`, (2) precedes (3)
   in S. (1) is sequenced before (2), and (3) before the remover's scan (4). So (1) precedes (4) in
   S, and the scan reads the slot value stored at (1), or a later one. The reader overwrites its
   slot only when it is done with `p`. So the scan finds `p` and does not free it. Contradiction.
2. Therefore a protected node is not freed, reading `node->next` in `pop` is safe, and the address
   of `node` cannot be handed out again by the allocator while it is protected. A successful
   compare-exchange from `node` at (3) then means `head_` held this same node all along: no ABA.
   (This relies on a popped node never being pushed again; `pop` retires it.)
3. `node->next` is written only before the node is published (`push` writes it into a private
   node), and `head_` is loaded with `seq_cst`, which includes `acquire`; so the read of
   `node->next` is ordered after that write.
4. Why not `release`/`acquire`: step 1 is the store-then-load pattern of `memory-model.md` section
   3. With weaker orders the reader's announcement and the remover's unlink can both be missed by
   the other side, and the node is freed while in use. On x86-64 this is not theoretical: the
   announcement can sit in the store buffer while the re-check completes.

**Costs.** One `seq_cst` store per protected pointer on the read path (an `xchg` on x86-64), plus a
reload. A scan is linear in the number of slots. Readers never wait. Each thread needs as many
slots as it holds protected pointers at once: one for this stack, more for a queue or a list
traversal.

**What this example leaves out:** more than one slot per thread, a dynamic number of threads (it
aborts beyond 64), and batching of retired nodes across threads. Use a library for those: Folly's
`hazptr`, libcds, or the standard interface below when it ships.

### C++26 `<hazard_pointer>`

The C++26 draft adds `std::hazard_pointer` (with `protect`, `try_protect`, `reset_protection`),
`std::make_hazard_pointer()` and the base class `std::hazard_pointer_obj_base<T, D>`, whose
`retire()` hands the object to the library. Feature-test macro `__cpp_lib_hazard_pointer`. **No
standard library ships it as of 2026-11-26** (probe compiled on GCC 16.2, Clang 23.1 with libc++
23, MSVC 19.51: macro undefined, header absent). The intended use, from the draft synopsis, not
compiled:

```
struct Node : std::hazard_pointer_obj_base<Node> { int value; Node* next; };
std::atomic<Node*> head;

std::hazard_pointer hp = std::make_hazard_pointer();
Node* node = hp.protect(head);      // loads, announces and re-checks
// ... use *node ...
// after unlinking it:  node->retire();
```

## 5. Epoch-based reclamation

Described in Keir Fraser's thesis "Practical lock-freedom" (2004, section 5.2.3). There is one
global epoch counter. A thread announces the epoch it saw when it enters a critical section and
clears the announcement when it leaves. Removed nodes are stamped with the epoch at removal. The
global epoch may advance only when every thread inside a critical section has announced the current
epoch. A node removed in epoch `e` is freed once the global epoch has reached `e + 2`.

```cpp
// C++17: minimal epoch-based reclamation (three-epoch scheme) and a Treiber stack that uses it
#include <array>
#include <atomic>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <mutex>
#include <optional>
#include <thread>
#include <utility>
#include <vector>

#ifdef _MSC_VER
#pragma warning(disable : 4324)  // padding from alignas is intended
#endif

class EpochDomain {
    static constexpr std::uint64_t active_bit = 1;
    static constexpr std::uint64_t epoch_step = 2;  // the epoch lives in the bits above active_bit

    struct Retired {
        void* object;
        void (*destroy)(void*);
        std::uint64_t epoch;
    };
    struct alignas(64) Slot {
        std::atomic<bool> claimed{false};
        std::atomic<std::uint64_t> state{0};  // 0: not in a critical section; else epoch | active_bit
    };

public:
    static constexpr std::size_t max_threads = 64;

    // One per thread and per domain.
    class Thread {
    public:
        explicit Thread(EpochDomain& domain) : domain_(domain), slot_(domain.claim_slot()) {}
        Thread(const Thread&) = delete;
        Thread& operator=(const Thread&) = delete;
        ~Thread() {
            if (!retired_.empty()) {  // not yet two epochs old: hand over to the domain
                const std::lock_guard<std::mutex> guard(domain_.orphans_mutex_);
                domain_.orphans_.insert(domain_.orphans_.end(), retired_.begin(), retired_.end());
            }
            slot_.claimed.store(false, std::memory_order_release);
        }

        // Critical section: between pin() and unpin() nothing this thread can reach is freed.
        void pin() noexcept {
            std::uint64_t epoch = domain_.global_epoch_.load(std::memory_order_seq_cst);
            for (;;) {
                slot_.state.store(epoch | active_bit, std::memory_order_seq_cst);                // (1) announce
                const std::uint64_t now = domain_.global_epoch_.load(std::memory_order_seq_cst);  // (2) confirm
                if (now == epoch) {
                    return;
                }
                epoch = now;
            }
        }
        void unpin() noexcept { slot_.state.store(0, std::memory_order_release); }

        // The caller has already removed `object` from the structure; no new reader can find it.
        template <class T>
        void retire(T* object) {
            retired_.push_back(Retired{object, [](void* p) { delete static_cast<T*>(p); },
                                       domain_.global_epoch_.load(std::memory_order_seq_cst)});
            if (++since_collect_ >= collect_interval) {
                since_collect_ = 0;
                domain_.try_advance();
                collect();
            }
        }

    private:
        void collect() {
            const std::uint64_t epoch = domain_.global_epoch_.load(std::memory_order_seq_cst);
            std::vector<Retired> kept;
            for (const Retired& retired : retired_) {
                if (epoch - retired.epoch >= 2 * epoch_step) {  // two advances since it was retired
                    retired.destroy(retired.object);
                } else {
                    kept.push_back(retired);
                }
            }
            retired_.swap(kept);
        }

        static constexpr std::size_t collect_interval = 64;
        EpochDomain& domain_;
        Slot& slot_;
        std::vector<Retired> retired_;
        std::size_t since_collect_{0};
    };

    EpochDomain() = default;
    EpochDomain(const EpochDomain&) = delete;
    EpochDomain& operator=(const EpochDomain&) = delete;
    ~EpochDomain() {  // no Thread object may still exist
        for (const Retired& retired : orphans_) {
            retired.destroy(retired.object);
        }
    }

private:
    Slot& claim_slot() {
        for (Slot& slot : slots_) {
            bool expected = false;
            if (slot.claimed.compare_exchange_strong(expected, true, std::memory_order_acq_rel)) {
                return slot;
            }
        }
        std::fputs("EpochDomain: more than max_threads threads\n", stderr);
        std::abort();
    }

    // The epoch moves on only when every thread inside a critical section has announced the current one.
    void try_advance() noexcept {
        std::uint64_t epoch = global_epoch_.load(std::memory_order_seq_cst);
        for (const Slot& slot : slots_) {
            const std::uint64_t state = slot.state.load(std::memory_order_seq_cst);
            if ((state & active_bit) != 0 && state != (epoch | active_bit)) {
                return;  // a thread is still in an older epoch
            }
        }
        // A failure means another thread advanced the epoch first: either way it has moved on.
        global_epoch_.compare_exchange_strong(epoch, epoch + epoch_step, std::memory_order_seq_cst);
    }

    std::atomic<std::uint64_t> global_epoch_{epoch_step};
    std::array<Slot, max_threads> slots_{};
    std::mutex orphans_mutex_;
    std::vector<Retired> orphans_;
};

template <class T>
class EpochStack {
public:
    EpochStack() = default;
    EpochStack(const EpochStack&) = delete;
    EpochStack& operator=(const EpochStack&) = delete;
    ~EpochStack() {  // no other thread may still use the stack
        Node* node = head_.load(std::memory_order_relaxed);
        while (node != nullptr) {
            delete std::exchange(node, node->next);
        }
    }

    void push(T value) {
        Node* const node = new Node{std::move(value), head_.load(std::memory_order_relaxed)};
        while (!head_.compare_exchange_weak(node->next, node, std::memory_order_seq_cst, std::memory_order_relaxed)) {
        }
    }

    [[nodiscard]] std::optional<T> pop(EpochDomain::Thread& thread) {
        thread.pin();
        std::optional<T> value;
        Node* node = head_.load(std::memory_order_seq_cst);
        // While pinned, no node read from head_ is freed, so node->next is safe to read and the
        // address cannot be reused: a successful CAS means head_ never changed.
        while (node != nullptr && !head_.compare_exchange_weak(node, node->next, std::memory_order_seq_cst)) {
        }
        if (node != nullptr) {
            value.emplace(std::move(node->value));  // only the thread that unlinked gets here
            thread.retire(node);
        }
        thread.unpin();
        return value;
    }

private:
    struct Node {
        T value;
        Node* next;
    };
    std::atomic<Node*> head_{nullptr};
};

int main() {
    constexpr int threads_count = 4;
    constexpr long long per_thread = 20000;
    EpochDomain domain;
    std::atomic<long long> popped_sum{0};
    {
        EpochStack<long long> stack;
        std::vector<std::thread> threads;
        for (int t = 0; t < threads_count; ++t) {
            threads.emplace_back([&domain, &stack, &popped_sum] {
                EpochDomain::Thread epoch_thread(domain);
                long long local = 0;
                for (long long i = 1; i <= per_thread; ++i) {
                    stack.push(i);
                    if (const std::optional<long long> value = stack.pop(epoch_thread)) {
                        local += *value;
                    }
                }
                popped_sum.fetch_add(local, std::memory_order_relaxed);
            });
        }
        for (std::thread& thread : threads) {
            thread.join();
        }
        EpochDomain::Thread epoch_thread(domain);
        while (const std::optional<long long> value = stack.pop(epoch_thread)) {
            popped_sum.fetch_add(*value, std::memory_order_relaxed);
        }
    }
    const long long expected = threads_count * (per_thread * (per_thread + 1) / 2);
    std::printf("popped_sum=%lld expected=%lld\n", popped_sum.load(), expected);
    return popped_sum.load() == expected ? 0 : 1;
}
```

**Why it is correct.** Let a reader R be pinned with announced epoch `a`: it stored `a` at (1) and
then confirmed at (2) that the global epoch was still `a`. All epoch and head operations are
`seq_cst`.

1. *While R stays pinned, the global epoch is at most `a + 1`.* To advance from `a + 1` to `a + 2`
   a thread must first load the global epoch as `a + 1` and then find every active slot at `a + 1`.
   That load comes after R's check (2) in S (R still saw `a`), hence after R's announcement (1).
   So it reads R's slot as active with epoch `a`, and gives up.
2. *A node R can reach was retired in epoch `a` or later.* R read the node from `head_` after (2).
   The remover's unlink changed `head_` away from it, so it comes after R's read in S, and the
   remover reads the global epoch for the stamp after that: the stamp is at least `a`.
3. From 1 and 2: the node is freed only when the global epoch is at least `a + 2`, which cannot
   happen while R is pinned. So nothing R can reach is freed or reused, and as with hazard pointers
   that also removes ABA.
4. As in section 4, (1) then (2) is the store-then-load pattern, which is why `seq_cst` is used.

**Costs, and the difference from hazard pointers.** The read side is one announcement per critical
section, however many nodes are visited, so traversals are cheaper than with a hazard pointer per
node. The price: **a thread that stays pinned stops reclamation for every thread.** If it is
preempted, blocks on I/O or deadlocks inside a critical section, retired memory grows without
bound. Keep critical sections short and free of blocking calls, and monitor the length of the
retired lists.

RCU (`seqlock-spinlock-rcu.md` section 4) rests on the same idea, with grace periods in place of
the epoch counter; the QSBR flavour of liburcu corresponds to "free at a quiet point". Hart,
McKenney, Brown and Walpole (2007) compare the schemes.

**What this example leaves out:** a dynamic number of threads, nested pinning, and a shared list so
that a thread that stops retiring still has its garbage collected by others.

## 6. When `shared_ptr` is acceptable

`std::atomic<std::shared_ptr<T>>` (C++20) solves both problems with reference counts: a thread that
loaded the pointer holds a reference, so the node stays alive and its address is not reused.

```cpp
// C++20: a stack whose nodes are reclaimed by std::atomic<std::shared_ptr>; correct, not lock-free
#include <atomic>
#include <cstdio>
#include <memory>
#include <optional>
#include <thread>
#include <utility>
#include <vector>

template <class T>
class SharedPtrStack {
public:
    void push(T value) {
        auto node = std::make_shared<Node>(std::move(value));
        node->next = head_.load(std::memory_order_relaxed);
        while (!head_.compare_exchange_weak(node->next, node, std::memory_order_release,
                                            std::memory_order_relaxed)) {
        }
    }

    [[nodiscard]] std::optional<T> pop() {
        std::shared_ptr<Node> node = head_.load(std::memory_order_acquire);
        // `node` keeps the object alive, so node->next is safe to read, and the address cannot be
        // reused while we hold it: no ABA.
        while (node != nullptr &&
               !head_.compare_exchange_weak(node, node->next, std::memory_order_acquire, std::memory_order_acquire)) {
        }
        if (node == nullptr) {
            return std::nullopt;
        }
        return std::optional<T>(std::move(node->value));  // only the thread that unlinked gets here
    }

    ~SharedPtrStack() {  // unlink one node at a time: the default would recurse once per node
        std::shared_ptr<Node> node = head_.exchange(nullptr, std::memory_order_relaxed);
        while (node != nullptr) {
            node = std::exchange(node->next, nullptr);
        }
    }
    SharedPtrStack() = default;
    SharedPtrStack(const SharedPtrStack&) = delete;
    SharedPtrStack& operator=(const SharedPtrStack&) = delete;

private:
    struct Node {
        explicit Node(T v) : value(std::move(v)) {}
        T value;
        std::shared_ptr<Node> next;
    };
    std::atomic<std::shared_ptr<Node>> head_;
};

int main() {
    constexpr int threads_count = 4;
    constexpr long long per_thread = 20000;
    SharedPtrStack<long long> stack;
    std::atomic<long long> popped_sum{0};
    std::vector<std::thread> threads;
    for (int t = 0; t < threads_count; ++t) {
        threads.emplace_back([&stack, &popped_sum] {
            long long local = 0;
            for (long long i = 1; i <= per_thread; ++i) {
                stack.push(i);
                if (const std::optional<long long> value = stack.pop()) {
                    local += *value;
                }
            }
            popped_sum.fetch_add(local, std::memory_order_relaxed);
        });
    }
    for (std::thread& thread : threads) {
        thread.join();
    }
    while (const std::optional<long long> value = stack.pop()) {
        popped_sum.fetch_add(*value, std::memory_order_relaxed);
    }
    const long long expected = threads_count * (per_thread * (per_thread + 1) / 2);
    std::printf("lock_free=%d popped_sum=%lld expected=%lld\n",
                std::atomic<std::shared_ptr<int>>::is_always_lock_free ? 1 : 0, popped_sum.load(), expected);
    return popped_sum.load() == expected ? 0 : 1;
}
```

This program compiles and runs on GCC 16.2 and on Clang 23.1 with libstdc++, and compiles on MSVC
19.51. It does not compile with libc++ 23, which has no `atomic<shared_ptr>`. It prints
`lock_free=0` on libstdc++: the type is implemented with an internal lock there.
`is_always_lock_free` is `false` on MSVC 19.51 as well (`memory-model.md` section 8).

It is acceptable when all of these hold:

- The pointer is read at a modest rate, or contention on it is low. The operations are not lock-free on
  libstdc++ or the MSVC STL, and every `load` updates a shared reference count, so readers contend with each other
  on the same cache line, which is exactly what RCU and hazard pointers avoid.
- No hard latency bound: where the implementation uses an internal lock, a thread preempted while holding it
  delays every other user, and the thread that drops the last reference pays for the destructor wherever that happens.
- The standard library in use has it (not libc++ 23).
- Chains are short or are unlinked iteratively as in the destructor above. A linked structure of
  `shared_ptr` destroys recursively by default, one stack frame per node.

The best-fitting use is the simplest one: a single shared pointer to an immutable snapshot
(configuration, routing table) that readers `load()` once per request and writers replace with
`store()`. That is copy-on-write with reference-counted reclamation; it needs no node structure at
all. Do not confuse it with `shared_ptr` itself: copying one `shared_ptr` *object* from several
threads without `atomic<>` is a data race, even though the control block's counts are atomic.

## 7. Choosing

| Situation | Use |
|---|---|
| Bounded structure, nodes from a fixed pool | indices with a version tag (section 3) |
| Reads dominate, updates are rare, short read sections | RCU or epochs; liburcu or Folly |
| Memory must stay bounded even if a thread stalls | hazard pointers; Folly `hazptr` or libcds |
| One pointer to an immutable snapshot, moderate rates | `std::atomic<std::shared_ptr<T>>` |
| The structure can be an array, or have one consumer | no reclamation scheme at all (`queues.md`) |

State the scheme, and its worst case for memory, in a comment at the top of the structure.

## 8. Sources

- R. K. Treiber, "Systems Programming: Coping with Parallelism", IBM Research report RJ 5118, 1986.
- M. M. Michael, "Hazard Pointers: Safe Memory Reclamation for Lock-Free Objects", IEEE Transactions
  on Parallel and Distributed Systems 15(6), June 2004, pages 491-504.
- M. M. Michael, M. L. Scott, "Simple, Fast, and Practical Non-Blocking and Blocking Concurrent
  Queue Algorithms", PODC 1996, pages 267-275.
- K. Fraser, "Practical lock-freedom", University of Cambridge technical report UCAM-CL-TR-579,
  2004.
- T. E. Hart, P. E. McKenney, A. D. Brown, J. Walpole, "Performance of memory reclamation for
  lockless synchronization", Journal of Parallel and Distributed Computing 67(12), 2007, pages
  1270-1285.
- C++ working draft [atomics.order] (the order S); cppreference `<hazard_pointer>`,
  `std::atomic<std::shared_ptr>`.
- Boost.Lockfree documentation (tagged pointers and the 48-bit address assumption).
