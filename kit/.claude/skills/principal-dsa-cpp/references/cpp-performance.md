# C++ Performance Playbook: Memory, Cache, Concurrency, Lock-Free

Read this for hot-path, concurrent, or latency-budgeted problems. Discipline: name the hardware
mechanism before prescribing the software change; quantify with what can be counted or measured;
profile before optimizing anything the user already has running.

Checked on 2026-11-26 against cppreference, the Abseil and Boost.Unordered documentation and the
Linux perf man pages. Every C++ block was compiled with GCC 16.2, Clang 23.1 and MSVC 19.51 with
warnings as errors and run; the queue was also run under ThreadSanitizer on GCC and Clang.

## Cost model: mechanisms, not memorized numbers

This file gives no table of nanoseconds. Such figures depend on the processor, the memory, the
compiler and the year, and a number quoted without its machine is not evidence. What carries over
from machine to machine is the mechanism and the order of the costs:

- **Arithmetic on values already in registers or in the nearest cache** is the unit everything
  else is compared with.
- **A cache miss** means waiting for memory. Memory is fetched a cache line at a time (64 bytes on
  x86-64: `std::hardware_destructive_interference_size` is 64 there with GCC 16.2, Clang 23.1 and
  MSVC 19.51), so what matters is how many lines a loop touches and whether the next address is
  known before the current one has arrived.
- **A mispredicted branch** throws away the work the processor did past it.
- **An atomic read-modify-write** costs more than a plain one (on x86 it is a locked instruction:
  `lock add` with GCC 16.2 and `lock inc` with Clang 23.1 for a `fetch_add(1)`) and, when several cores
  write the same line, the line also travels between them.
- **A heap allocation** is a call into the allocator with no time bound in the standard; it may
  take a lock or ask the operating system for memory.
- **A contended mutex** can put the thread to sleep through a system call; when it runs again is
  the scheduler's decision.

To get the numbers for the machine in question (Linux; the user runs the commands):

| Question | Command | What it reports |
|---|---|---|
| How does the code use the processor? | `perf stat -d -- ./bench` | Cycles, instructions (and instructions per cycle), branches and branch misses, plus L1 data cache and last-level cache loads and misses; `-d -d` adds TLB events |
| Where is the time spent? | `perf record -g -- ./bench`, then `perf report` | Samples by function with call chains (build with frame pointers, or use `--call-graph dwarf`) |
| Which branches mispredict? | `perf stat -e branches,branch-misses -- ./bench` | The miss count and its percentage of all branches |
| How long does one operation take? | A Google Benchmark harness (`benchmark::DoNotOptimize`, `benchmark::ClobberMemory`), optimized build, compared with the naive version in the same harness | Time per iteration; see `.claude/skills/cpp-testing/SKILL.md` |
| What is the latency distribution? | Record every operation's latency and report p50, p99, p99.9, p99.99 and the maximum | A mean hides the slow cases a latency budget is about |

Consequence for algorithm choice: a traversal that follows a pointer per element (linked list,
`std::map`, any node-based container) can lose to an asymptotically worse pass over contiguous
memory for realistic n, because each step may wait for memory and the steps cannot overlap. Always
ask "where are the bytes and in what order are they touched" before trusting Big-O alone, then
measure.

## Cache-aware data-structure selection

### Contiguous or node-based

| Container | Layout | What the standard guarantees | What the layout costs or buys |
|---|---|---|---|
| `std::vector`, `std::array` | One contiguous block | Random access; `push_back` amortized constant; insertion in the middle linear | Several small elements per cache line, next address known in advance; growth reallocates and invalidates every iterator and reference |
| `std::deque` | Several blocks, not contiguous | Constant-time insertion and removal at both ends; random access | No reallocation of existing elements when growing at the ends; an extra indirection per access |
| `std::list`, `std::forward_list` | One node per element | Constant-time insertion and removal given an iterator; iterators and references stay valid | One allocation per element and one pointer to follow per step |
| `std::map`, `std::set` | One node per element (usually a red-black tree) | Logarithmic search, insertion and removal; sorted iteration; references stay valid | As for the list, on every level of the tree during a search |
| `std::unordered_map`, `std::unordered_set` | One node per element plus a bucket array | Average constant, worst case linear search; references and pointers to elements stay valid until the element is erased, even across a rehash | One allocation per element; a lookup goes bucket, then node |
| `std::flat_map`, `std::flat_set` (C++23) | Sorted keys in one sequence container, values in another (`std::vector` by default) | Logarithmic search; **linear** insertion and removal | Lookup over contiguous keys with no per-element allocation; do not keep iterators or references across an insertion or removal |

Measured on GCC 16.2 (libstdc++), Clang 23.1 (libc++) and MSVC 19.51 with a counting `operator
new`: 100 insertions cost 100 allocations with `std::map` and `std::list`, 102 to 107 with
`std::unordered_map`, and 1 with a `std::vector` that was reserved (the program is in
`.claude/skills/code-reviewer-cpp/references/hot-path-review.md`).

Library support for `<flat_map>`: libstdc++ 15, libc++ 20, MSVC 19.51 (cppreference compiler
support table for C++23). Below that, a sorted `std::vector` with `std::lower_bound` is the same
structure written by hand:

```cpp
// C++23
#include <algorithm>
#include <cstdint>
#include <flat_map>
#include <optional>
#include <utility>
#include <vector>

// A read-mostly map from instrument id to tick size, as a sorted vector. C++17 is enough for this part.
class TickTable {
public:
    explicit TickTable(std::vector<std::pair<std::uint32_t, std::int64_t>> entries)
        : entries_(std::move(entries)) {
        std::sort(entries_.begin(), entries_.end());
    }

    // At most log2(n) + O(1) comparisons, over one contiguous block.
    [[nodiscard]] std::optional<std::int64_t> find(std::uint32_t id) const {
        const auto it = std::lower_bound(
            entries_.begin(), entries_.end(), id,
            [](const std::pair<std::uint32_t, std::int64_t>& entry, std::uint32_t key) {
                return entry.first < key;
            });
        if (it == entries_.end() || it->first != id) {
            return std::nullopt;
        }
        return it->second;
    }

private:
    std::vector<std::pair<std::uint32_t, std::int64_t>> entries_;
};

int main() {
    const TickTable table({{42, 5}, {7, 1}, {19, 25}});

    // The same idea from the standard library (C++23): keys and values in two sorted vectors.
    std::flat_map<std::uint32_t, std::int64_t> flat;
    flat.emplace(42, 5);
    flat.emplace(7, 1);
    flat.emplace(19, 25);  // each insertion is linear: it shifts the elements after it

    const bool ok = table.find(19) == 25 && !table.find(8).has_value() && flat.at(19) == 25 &&
                    flat.begin()->first == 7;
    return ok ? 0 : 1;
}
```

When to keep the node-based container: the code holds references or iterators to elements across
insertions; elements are large or expensive to move; insertions and removals in the middle dominate
lookups; or the ordering must be maintained under heavy mutation. State which of these applies.

### Hash tables: chaining or open addressing

`std::unordered_map` is specified so that elements never move (the reference-stability guarantee
above), which in practice means a node per element. An open-addressing table stores the elements in
the slot array itself and resolves a collision by trying further slots:

- `absl::flat_hash_map`: keys and values are stored inline in the slot array; iterators,
  references and pointers to elements are invalidated on rehash; the documented maximum load factor
  is 87.5% (Abseil container guide). `absl::node_hash_map` is the variant with pointer stability.
- `boost::unordered_flat_map` (Boost 1.81 and later): open addressing with elements in the bucket
  array; `boost::unordered_node_map` (Boost 1.82 and later) is the open-addressing variant that
  keeps pointer stability (Boost.Unordered documentation; Boost 1.82 release notes).

The trade is stated in those documents: inline storage and no per-element allocation, against
losing reference stability and against copying or moving elements on rehash. Which is faster for a
given key type, table size and hit ratio is a measurement. Points an answer should make when asked
to build one: capacity a power of two so that the slot is `hash & (capacity - 1)`; a hash function
that mixes the high bits into the low ones, because the mask keeps only the low bits; a load-factor
limit that triggers growth; and what removal does to probe sequences (a tombstone, or backward
shifting).

A minimal fixed-capacity table with linear probing, to show the moving parts:

```cpp
// C++20
#include <array>
#include <bit>
#include <cstddef>
#include <cstdint>
#include <optional>

// Open addressing with linear probing, fixed capacity, no removal.
// Key 0 is reserved as the "empty" marker.
template <std::size_t Capacity>
class FixedHashMap {
    static_assert(Capacity >= 2 && std::has_single_bit(Capacity), "capacity must be a power of two");

public:
    // Returns false when a new key does not fit or the key is the reserved value. A key that is
    // already stored is updated in place even when the table is at its limit.
    bool insert(std::uint64_t key, std::uint64_t value) {
        if (key == 0) {
            return false;
        }
        for (std::size_t slot = home(key);; slot = (slot + 1) & (Capacity - 1)) {
            if (keys_[slot] == key) {
                values_[slot] = value;
                return true;
            }
            if (keys_[slot] == 0) {
                if (size_ * 4 >= Capacity * 3) {  // keep the load factor at or below 3/4
                    return false;
                }
                keys_[slot] = key;
                values_[slot] = value;
                ++size_;
                return true;
            }
        }
    }

    [[nodiscard]] std::optional<std::uint64_t> find(std::uint64_t key) const {
        if (key == 0) {
            return std::nullopt;
        }
        // The load-factor limit guarantees an empty slot, so the probe always ends.
        for (std::size_t slot = home(key);; slot = (slot + 1) & (Capacity - 1)) {
            if (keys_[slot] == key) {
                return values_[slot];
            }
            if (keys_[slot] == 0) {
                return std::nullopt;
            }
        }
    }

private:
    // Multiplicative hashing: the high bits of the product depend on all bits of the key.
    [[nodiscard]] static std::size_t home(std::uint64_t key) {
        constexpr std::uint64_t multiplier = 0x9E3779B97F4A7C15ULL;  // odd, close to 2^64 / golden ratio
        const std::uint64_t mixed = key * multiplier;
        return static_cast<std::size_t>(mixed >> (64 - std::countr_zero(Capacity)));
    }

    // Keys and values in separate arrays: a probe reads only keys, eight to a 64-byte line.
    std::array<std::uint64_t, Capacity> keys_{};
    std::array<std::uint64_t, Capacity> values_{};
    std::size_t size_ = 0;
};

int main() {
    FixedHashMap<16> map;
    bool ok = true;
    for (std::uint64_t key = 1; key <= 12; ++key) {
        ok = ok && map.insert(key * 1'000'003, key);
    }
    ok = ok && !map.insert(999, 1);  // 12 of 16 slots used: the load-factor limit refuses a 13th key
    ok = ok && map.find(5 * 1'000'003) == 5 && !map.find(4).has_value();
    ok = ok && map.insert(5 * 1'000'003, 50) && map.find(5 * 1'000'003) == 50;  // update at the limit
    return ok ? 0 : 1;
}
```

### Array of structs or struct of arrays

When a loop reads one or two fields of many objects, storing each field in its own array means the
loop touches only the bytes it uses. The gain is a count, not a promise: with the layout below, a
sweep over prices reads 8 bytes per order instead of 40.

```cpp
// C++17
#include <cstddef>
#include <cstdint>
#include <vector>

// Array of structs: one order is 40 bytes, so a price sweep reads all of them.
struct Order {
    std::int64_t price;
    std::int64_t quantity;
    std::uint64_t order_id;
    std::uint64_t client_id;
    std::int64_t timestamp_ns;
};
static_assert(sizeof(Order) == 40);

// Struct of arrays: element i of every vector describes order i.
struct Orders {
    std::vector<std::int64_t> price;
    std::vector<std::int64_t> quantity;
    std::vector<std::uint64_t> order_id;
    std::vector<std::uint64_t> client_id;
    std::vector<std::int64_t> timestamp_ns;

    void push_back(const Order& order) {
        price.push_back(order.price);
        quantity.push_back(order.quantity);
        order_id.push_back(order.order_id);
        client_id.push_back(order.client_id);
        timestamp_ns.push_back(order.timestamp_ns);
    }
};

// Reads only the price array: eight prices per 64-byte cache line, in address order,
// with no data-dependent jump: GCC 16.2 and Clang 23.1 at -O2 compile the comparison to `setge`.
std::size_t count_at_or_above(const Orders& orders, std::int64_t limit) {
    std::size_t count = 0;
    for (const std::int64_t price : orders.price) {
        count += static_cast<std::size_t>(price >= limit);
    }
    return count;
}

int main() {
    Orders orders;
    orders.push_back({100, 5, 1, 9, 0});
    orders.push_back({105, 7, 2, 9, 0});
    orders.push_back({99, 1, 3, 8, 0});
    return count_at_or_above(orders, 100) == 2 ? 0 : 1;
}
```

What it costs: the object is no longer one thing that can be passed around; five vectors must be
kept the same length; and an access that needs every field of one order now touches five lines
instead of one. Use it where the profile shows a field-wise loop.

### Indices instead of pointers

Linked structures do not have to be node-per-allocation. Put the nodes in one `std::vector` and
link them with 32-bit indices: there is one allocation, the links are half the size of 64-bit
pointers, the nodes are contiguous, and the whole structure is released by one deallocation (with
no per-node destructor work when the node type is trivially destructible). The classic interview
structure done this way:

```cpp
// C++17
#include <cstddef>
#include <cstdint>
#include <optional>
#include <unordered_map>
#include <vector>

// LRU cache with all nodes in one vector and a doubly-linked recency list made of indices.
// get and put are O(1) on average (the hash lookup is constant on average, linear in the worst case).
class LruCache {
public:
    explicit LruCache(std::uint32_t capacity) : capacity_(capacity) {
        nodes_.reserve(capacity);
        index_.reserve(capacity);
    }

    [[nodiscard]] std::optional<int> get(int key) {
        const auto found = index_.find(key);
        if (found == index_.end()) {
            return std::nullopt;
        }
        move_to_front(found->second);
        return nodes_[found->second].value;
    }

    void put(int key, int value) {
        if (capacity_ == 0) {
            return;
        }
        if (const auto found = index_.find(key); found != index_.end()) {
            nodes_[found->second].value = value;
            move_to_front(found->second);
            return;
        }
        std::uint32_t slot = 0;
        if (nodes_.size() < capacity_) {
            slot = static_cast<std::uint32_t>(nodes_.size());
            nodes_.push_back(Node{});  // never reallocates: capacity was reserved
        } else {
            slot = tail_;  // evict the least recently used entry and reuse its node
            index_.erase(nodes_[slot].key);
            unlink(slot);
        }
        nodes_[slot].key = key;
        nodes_[slot].value = value;
        link_front(slot);
        index_.emplace(key, slot);
    }

private:
    static constexpr std::uint32_t none = 0xFFFFFFFFU;

    struct Node {
        int key = 0;
        int value = 0;
        std::uint32_t prev = none;
        std::uint32_t next = none;
    };

    void unlink(std::uint32_t slot) {
        const Node& node = nodes_[slot];
        if (node.prev != none) { nodes_[node.prev].next = node.next; } else { head_ = node.next; }
        if (node.next != none) { nodes_[node.next].prev = node.prev; } else { tail_ = node.prev; }
    }

    void link_front(std::uint32_t slot) {
        nodes_[slot].prev = none;
        nodes_[slot].next = head_;
        if (head_ != none) { nodes_[head_].prev = slot; } else { tail_ = slot; }
        head_ = slot;
    }

    void move_to_front(std::uint32_t slot) {
        if (slot != head_) {
            unlink(slot);
            link_front(slot);
        }
    }

    std::uint32_t capacity_;
    std::uint32_t head_ = none;
    std::uint32_t tail_ = none;
    std::vector<Node> nodes_;
    std::unordered_map<int, std::uint32_t> index_;  // key -> slot; an open-addressing table removes its nodes too
};

int main() {
    LruCache cache(2);
    cache.put(1, 10);
    cache.put(2, 20);
    const bool hit = cache.get(1) == 10;  // 1 becomes the most recent
    cache.put(3, 30);                     // evicts 2
    const bool ok = hit && !cache.get(2).has_value() && cache.get(1) == 10 && cache.get(3) == 30;
    return ok ? 0 : 1;
}
```

### Other layout rules

- **Size the elements**: order members by alignment, use fixed-width ids instead of pointers,
  `std::bitset` or a bitmap for dense sets. Report bytes per element in trade-off tables, checked
  with `static_assert(sizeof(T) == ...)`.
- **Hot and cold fields apart**: fields the inner loop reads go in one struct; rarely used fields
  go in a parallel array under the same index.
- **Intrusive containers** (the element carries its own links) when an object must be in several
  structures without extra allocations, as an order is in a price level and in an id index.

## Allocation strategy

- RAII always; ownership expressed in types (`unique_ptr`, containers), raw pointers as non-owning views.
- Hot paths: pre-reserve (`vector::reserve`), reuse buffers across iterations, pool fixed-size objects (free-list over a slab), monotonic/bump arenas for phase-lifetime data (`std::pmr::monotonic_buffer_resource`, C++17, is the standard library's version; `<memory_resource>` needs libstdc++ 9, libc++ 16 or MSVC 19.13).
- Real-time/embedded: zero heap allocation after initialization; fixed-capacity containers with a compile-time bound (`boost::container::static_vector`; `std::inplace_vector` is in the C++26 draft and, among released libraries, in libstdc++ 16 only); exceeding the capacity is an explicit, handled outcome, never a hidden `malloc`.
- Zero-copy: `std::string_view`/`std::span` for parsing and slicing; move semantics through pipelines; scatter/gather-style designs that pass indices instead of copying payloads.
- Know what allocates behind the interface: a `std::string` longer than the small-string buffer (15 characters in libstdc++ and the Microsoft STL, 22 in libc++), a `std::function` whose callable exceeds its in-place buffer, every element of a node-based container. The measurements are in `.claude/skills/code-reviewer-cpp/references/hot-path-review.md`.
- Prove it: a test that counts calls to a replaced global `operator new` around the operation and asserts the count.

## Branches & SIMD

- Sort or partition data to make branches predictable when order is free. A correctly predicted branch costs little; a mispredicted one discards the speculatively executed work. Count them with `perf stat -e branches,branch-misses`.
- Branchless idioms for tight loops: arithmetic selects (`min = a < b ? a : b` is often compiled to a conditional move, but the compiler decides), masks, adding a comparison result as in the struct-of-arrays example above. Verify with the compiler output rather than assuming - checking the generated code on Compiler Explorer is the professional habit.
- Vectorization: write auto-vectorizable loops first (no cross-iteration dependencies, contiguous access, `__restrict` where it is true: a compiler extension accepted by GCC, Clang and MSVC, not standard C++); reach for intrinsics or a SIMD library (`std::simd` is in the C++26 draft) only when the profiler shows the loop matters and auto-vectorization failed. A 256-bit AVX register holds 8 `float` values; that width is the upper bound on the gain per instruction, not a promise.

## Concurrency ladder (escalate only when the previous rung measurably fails)

1. **No sharing**: partition the data; each thread owns a shard; merge at the end. Fastest synchronization is none.
2. **Coarse mutex** (`std::mutex` + `std::scoped_lock`): correct-first baseline.
3. **Finer granularity**: per-shard locks (a sharded hash map is N maps with N mutexes - straightforward and often sufficient), reader-writer locks only with proven read domination.
4. **Atomics for simple state**: counters, flags, sequence numbers.
5. **Lock-free structures**: only with a latency budget that demands them and a test plan (ThreadSanitizer + stress +, ideally, model checking).

## Lock-free construction rules

- **Annotate every atomic operation with its memory ordering and the reason.** `memory_order_relaxed` for counters with no dependent reads; `acquire/release` pairs to publish data (release-store the index/pointer after writing the payload; acquire-load before reading it); `seq_cst` only when a total order across multiple atomics is genuinely required. An atomic operation written without an ordering uses `seq_cst`, the strongest and the default; in a hot loop that is a point to raise in review: either the code needs the total order, and should say why, or it should name the weaker ordering it needs.
- **Do not argue from the test machine.** On x86 a release store and an acquire load need no extra instruction, so wrongly relaxed code often passes there; ARM and PowerPC are weakly ordered (cppreference, `std::memory_order`). The orderings are a contract with the language.
- **False sharing**: two variables written by different threads on one cache line make the cores pass that line back and forth although no data is shared. `alignas(std::hardware_destructive_interference_size)` (C++17, `<new>`; 64 on x86-64 with GCC 16.2, Clang 23.1 and MSVC 19.51; in the library since libstdc++ 12, libc++ 19, MSVC 19.11) on per-thread slots and between head and tail. The gain depends on the contention: measure it (`perf c2c record`, `perf c2c report`) and show the numbers. MSVC `/W4` reports the intended padding as warning C4324.
- **MPMC honesty**: correct MPMC lock-free queues are hard (ABA, memory reclamation - epochs/hazard pointers). Professional answer: a bounded MPMC ring with a sequence number per slot, or a maintained library (hazard pointers and RCU are in the C++26 draft, and no standard library ships them as of November 2026); hand-rolling unbounded lock-free MPMC under time pressure is poor judgment unless the question is about reclamation itself.
- **Name the UB category** whenever raw memory or concurrency is in play: a data race (two threads access the same memory location, at least one access is a write, at least one is not atomic, and neither happens before the other) is undefined behaviour - "it works on my machine" is not a counterargument.

The single-producer single-consumer ring is the canonical deliverable: power-of-two capacity, mask
instead of modulo, the two indices on separate cache lines, each side keeping its own cached copy
of the other side's index so that it reloads the shared one only when the queue looks full or
empty, release on publish and acquire on observe.

```cpp
// C++17
// ThreadSanitizer: also built with -fsanitize=thread and run without a report.
#include <array>
#include <atomic>
#include <cstddef>
#include <cstdint>
#include <thread>

#ifdef _MSC_VER
#pragma warning(disable : 4324)  // "structure was padded due to alignment specifier": intended
#endif

// Bounded queue for exactly one producer thread and one consumer thread.
template <class T, std::size_t Capacity>
class SpscRing {
    static_assert(Capacity >= 2 && (Capacity & (Capacity - 1)) == 0, "capacity must be a power of two");

public:
    // Producer thread only.
    bool try_push(const T& value) {
        const std::size_t tail = tail_.load(std::memory_order_relaxed);  // only this thread writes tail_
        if (tail - cached_head_ == Capacity) {
            cached_head_ = head_.load(std::memory_order_acquire);  // refresh only when it looks full
            if (tail - cached_head_ == Capacity) {
                return false;
            }
        }
        slots_[tail & (Capacity - 1)] = value;
        tail_.store(tail + 1, std::memory_order_release);  // publishes the slot written above
        return true;
    }

    // Consumer thread only.
    bool try_pop(T& out) {
        const std::size_t head = head_.load(std::memory_order_relaxed);  // only this thread writes head_
        if (head == cached_tail_) {
            cached_tail_ = tail_.load(std::memory_order_acquire);  // refresh only when it looks empty
            if (head == cached_tail_) {
                return false;
            }
        }
        out = slots_[head & (Capacity - 1)];
        head_.store(head + 1, std::memory_order_release);  // hands the slot back to the producer
        return true;
    }

private:
    static constexpr std::size_t line = 64;  // fixed by this class; see the note on the standard constant

    // Written by the consumer.
    alignas(line) std::atomic<std::size_t> head_{0};
    std::size_t cached_tail_ = 0;
    // Written by the producer.
    alignas(line) std::atomic<std::size_t> tail_{0};
    std::size_t cached_head_ = 0;

    alignas(line) std::array<T, Capacity> slots_{};
};

int main() {
    SpscRing<std::uint64_t, 1024> ring;
    constexpr std::uint64_t count = 100'000;

    std::thread producer([&] {
        for (std::uint64_t i = 1; i <= count; ++i) {
            while (!ring.try_push(i)) {
                std::this_thread::yield();
            }
        }
    });

    std::uint64_t sum = 0;
    std::uint64_t expected_next = 1;
    bool in_order = true;
    for (std::uint64_t received = 0; received < count;) {
        std::uint64_t value = 0;
        if (ring.try_pop(value)) {
            in_order = in_order && value == expected_next;
            ++expected_next;
            sum += value;
            ++received;
        } else {
            std::this_thread::yield();
        }
    }
    producer.join();
    return in_order && sum == count * (count + 1) / 2 ? 0 : 1;
}
```

Why the orderings are right: `tail_` is written only by the producer and `head_` only by the
consumer, so each side may read its own index relaxed. The release store of `tail_` happens after
the slot is written, and the consumer's acquire load of `tail_` therefore sees the slot's contents;
the same pair on `head_` tells the producer that the consumer has finished reading a slot before it
is overwritten. The indices are never reduced modulo the capacity; unsigned wrap-around is defined,
and `tail - head` stays correct because the capacity is a power of two. The class fixes the line
size at 64 instead of using `std::hardware_destructive_interference_size` because GCC warns
(`-Winterference-size`) when that constant shapes a type in a header: its value follows `-mtune`,
so two translation units could disagree on the layout. A passing ThreadSanitizer run and a stress
test are evidence, not a proof; the argument above is the proof obligation.

## Caching & eviction (key-value caches)

- LRU: hash map + doubly-linked list, O(1) on average for every operation (the hash lookup is constant on average, linear in the worst case) - the interview classic; implement with nodes in one array and indices as links, as in the example above.
- LFU: O(1) via frequency-bucket lists; know why naive heap-based LFU is O(log n) and when that is fine.
- W-TinyLFU: a small admission-window LRU in front of a segmented LRU; an entry leaving the window enters the main region only if the TinyLFU admission policy accepts it, and that policy estimates how often an entry was used from a frequency sketch (a 4-bit Count-Min sketch in Caffeine). It is the policy of the Java cache library Caffeine, whose documentation gives the hit-rate comparisons; a good answer to "what would you ship" when hit rate matters more than simplicity.
- Tiered/distributed: consistent hashing for shard assignment, request coalescing (single-flight) against stampedes, TTL jitter against synchronized expiry.

## Verification & measurement

- Every deliverable compiles with `-Wall -Wextra` (GCC, Clang; `/W4` on MSVC); correctness runs under `-fsanitize=address,undefined`, concurrent code under `-fsanitize=thread` in a separate build (the two cannot be combined; MSVC has AddressSanitizer only).
- Micro-benchmarks: Google Benchmark idiom (`benchmark::DoNotOptimize`, `benchmark::ClobberMemory`), an optimized build, CPU frequency scaling noted or disabled, report time per operation and allocations, compare against the naive baseline in the same harness. See `.claude/skills/cpp-testing/SKILL.md` for the benchmark setup.
- Latency: percentiles (p50, p99, p99.9, p99.99) and the maximum, with the sample count and the load model. A generator that waits for each reply before sending the next request under-reports stalls (coordinated omission); measure each latency from the time the request was due. `.claude/skills/code-reviewer-cpp/references/hot-path-review.md`, part C1, has a worked example.
- Profile first on existing systems: `perf stat` (Linux) for instructions per cycle, branch misses and cache misses before proposing rewrites; the mechanism named in the diagnosis must appear in the counters.

## Sources

- cppreference: `std::vector`, `std::deque`, `std::list`, `std::map`, `std::unordered_map`
  (reference stability), `std::flat_map` (C++23; logarithmic search, linear insertion and
  erasure), `std::lower_bound`, `std::memory_order`,
  `std::hardware_destructive_interference_size`, compiler support tables for C++17, C++23 and
  C++26; https://en.cppreference.com
- Abseil container guide, https://abseil.io/docs/cpp/guides/container
- Boost.Unordered documentation, https://www.boost.org/doc/libs/latest/libs/unordered/doc/html/unordered/intro.html ;
  Boost 1.81 release notes, https://www.boost.org/users/history/version_1_81_0.html ; Boost 1.82
  release notes, https://www.boost.org/users/history/version_1_82_0.html
- perf-stat(1), perf-record(1), perf-c2c(1), https://man7.org/linux/man-pages/
- GCC manual, Warning Options (`-Winterference-size`), https://gcc.gnu.org/onlinedocs/gcc/Warning-Options.html
- Caffeine wiki, "Efficiency", https://github.com/ben-manes/caffeine/wiki/Efficiency
- Google Benchmark user guide, https://github.com/google/benchmark/blob/main/docs/user_guide.md
