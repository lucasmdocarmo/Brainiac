# Caching: in-process caches, eviction, update patterns, stampedes

Checked on 2026-11-30 against the Abseil container guide, the Boost.Unordered documentation and
the Boost 1.83 release notes, folly's `ConcurrentHashMap.h` and `EvictingCacheMap.h` (main
branch), oneTBB 2023.2.0 headers, CacheLib's `MMTinyLFU.h` and `MMLru.h` (main branch), the
PostgreSQL buffer-manager README, the Caffeine wiki, the TinyLFU paper, the Redis documentation on
client-side caching, and the MurmurHash3 source. The example was compiled and run as stated next to
it. No hit-rate or latency figure is given: both depend on the workload, and the method to measure
them is in section 8.

The short architecture view (eviction choice, stampede control, invalidation as a design problem)
is in `.claude/skills/advanced-cpp-engineering/references/algorithms-for-architects.md`; an
index-linked LRU in one array is in `.claude/skills/principal-dsa-cpp/references/cpp-performance.md`.
This file goes into the mechanisms, the libraries and a concurrent implementation.

## 1. Tiers and what each costs

| Tier | Typical form | Cost of a hit | What can go wrong |
|---|---|---|---|
| thread-owned | a table only one thread touches | a hash lookup, no synchronisation | duplicated across threads; invalidation must reach every copy |
| shared in-process | sharded map with a lock per shard, or a concurrent map | a lookup plus a lock or atomic operations; contention when many threads hit one shard | cache-line traffic on hot shards; lock hold times; memory per entry |
| remote (Redis, Valkey, Memcached) | key-value server | a network round trip, serialisation, a system call or two | the server and network are now on the latency path; a remote outage becomes a stampede on the database |
| the source | database, service | the query itself | what the cache exists to avoid |

Measure each hop on the target; the order of magnitude between tiers is the reason the tiers
exist, but the numbers are the deployment's.

For a hot path, the strongest form is no sharing at all: data the hot thread owns, updated by
messages from the thread that loads it (`hot-path-hand-off.md`). Read-mostly reference data that
many threads read is a candidate for a published immutable snapshot swapped atomically (RCU-like),
covered in `.claude/skills/cpp-lock-free-concurrency/references/seqlock-spinlock-rcu.md`.

## 2. Update patterns

| Pattern | Read | Write | Failure semantics |
|---|---|---|---|
| cache-aside | the caller checks the cache, on a miss loads from the source and fills the cache | the caller writes the source, then invalidates (deletes) the cache entry | a reader that loaded the old value before the write can store it after the invalidation: stale until the TTL. Section 6 lists the fixes |
| read-through | the cache calls a loader on a miss (the example below) | as cache-aside | same race; the loader is in one place, so single flight is easy |
| write-through | as read-through | the cache writes the source and itself in the same call | the write is as slow as the source; a crash between the two leaves them different unless the source write comes first and the cache is only updated after it succeeds |
| write-behind (write-back) | from the cache | to the cache; the source is updated later, in batches | acknowledged writes are lost if the cache dies before the flush; needs a durable queue to be safe |
| refresh-ahead | from the cache | entries close to expiry are reloaded in the background | wasted loads for keys nobody reads again |

A cache in front of a database is a second copy. Every pattern above trades staleness against
latency; choose per data class and write down the staleness bound you accept (the TTL, or the
invalidation path and its delay).

## 3. Stampedes

When a popular entry expires, or the cache restarts empty, every concurrent reader misses at once
and each one queries the source. Remedies, cheapest first:

- **Single flight (request coalescing)**: one load per key at a time; other callers of the same key
  wait for its result (the example). Waiters receive the loader's exception as well, and a failed
  load is not cached.
- **TTL jitter**: give each entry a lifetime drawn from `[ttl·(1 − j), ttl·(1 + j))`, so that
  entries written together do not expire together.
- **Serve stale while revalidating**: past a soft expiry, return the old value and start one
  background reload; past a hard expiry, block. This bounds staleness and removes the miss latency
  from the caller.
- **Probabilistic early expiration**: each reader may refresh an entry before it expires, with a
  probability that rises as expiry approaches (A. Vattani, F. Chierichetti and K. Lowenstein,
  "Optimal Probabilistic Cache Stampede Prevention", PVLDB 8(8), 2015).
- **Negative caching**: cache "not found" for a short time, so that requests for keys that do not
  exist do not reach the source every time.

## 4. Eviction

| Policy | Hit cost | Eviction | Weakness |
|---|---|---|---|
| LRU (hash table and doubly linked list) | O(1), but every hit moves a node: a write to shared metadata on every read, under the shard's lock | the list tail | one large scan evicts the working set |
| LRU with delayed promotion | a hit moves the item at most once per refresh window | the list tail | ordering is approximate; CacheLib's `MMLru` does this ("lru refresh time" in `MMLru.h`) |
| CLOCK (second chance) | set a reference bit or bump a small counter; no list movement | a hand sweeps the slots and evicts the first whose counter is zero, decrementing the others on the way | sweep length varies; PostgreSQL's buffer manager uses this "clock-sweep" (its `buffer/README`), with a usage counter capped at a small limit |
| segmented LRU, 2Q | as LRU within each segment | probation segment first | needs tuning of the segment sizes |
| W-TinyLFU | as its LRUs, plus incrementing a few counters of a frequency sketch | a small admission LRU window in front of a main region; a candidate leaving the window enters the main region only if the sketch estimates it was used more often than the main region's victim | more code; the sketch is approximate by design |

W-TinyLFU is defined in G. Einziger, R. Friedman and B. Manes, "TinyLFU: A Highly Efficient Cache
Admission Policy", ACM Transactions on Storage 13(4), 2017 (arXiv:1512.00727). Caffeine, the Java
library, implements it with a 4-bit Count-Min sketch and sizes the window by hill climbing (Caffeine
wiki, "Efficiency"); CacheLib's `MMTinyLFU` is a C++ implementation with a window of 1% of the cache
by default and counters halved periodically to favour recent frequency (`MMTinyLFU.h`).

Pick by measurement: record a trace of keys from production, replay it against each candidate at
the capacity you can afford, compare hit ratios. A policy chosen by name is a guess.

## 5. Building blocks in C++

| Library | What it is | Points that matter on a hot path |
|---|---|---|
| `std::unordered_map` + a mutex per shard | the portable baseline | node-based: an allocation per insert unless the allocator pools (the example uses `std::pmr::unsynchronized_pool_resource`); `std::hash` of an integer may be the identity, so mix the hash before choosing a shard |
| `absl::flat_hash_map` (Abseil Swiss tables) | open addressing, values stored inline in the slot array | "Iterators, references, and pointers to elements are invalidated on rehash"; iteration order is not deterministic; `absl::node_hash_map` when pointer stability is required. Not synchronised: one lock per shard |
| `boost::unordered_flat_map`, `boost::concurrent_flat_map` | open addressing; the concurrent one was added in Boost 1.83 | the concurrent map has no iterators, only visitation (`visit`, `cvisit`, `try_emplace_or_visit`, bulk `visit`); rehash, copy and `clear` block all threads; a visitation function must not call back into the same container |
| `folly::ConcurrentHashMap` | sharded writers, wait-free readers, hazard pointers | `operator[]` and `at` return copies; erased elements are destroyed later, when hazard-pointer reclamation runs; only const iterators |
| `folly::EvictingCacheMap` | LRU map with a prune hook | "NOT a thread-safe implementation": wrap it per shard |
| oneTBB `concurrent_hash_map` | accessor-based concurrent map | an `accessor` holds a writer lock and a `const_accessor` a reader lock on the element while it lives (a spinning reader-writer mutex by default): never hold one across slow work |
| oneTBB `concurrent_lru_cache` | LRU with a value function | a preview feature (`TBB_PREVIEW_CONCURRENT_LRU_CACHE`); node-based (`std::map`, `std::list`); the value function runs once per key while other callers of that key spin-wait; only entries no handle refers to are evicted |
| CacheLib (github.com/facebook/CacheLib) | a caching engine: slab allocator, DRAM and SSD tiers, LRU, 2Q and W-TinyLFU eviction | a large dependency built for cache services; worth it when the cache is the product |

Check each library's version and licence in the repository before adding it
(`.claude/rules/cpp/security.md`, "Dependencies").

## 6. Keeping two tiers coherent

- **Invalidate on write, then reload**, rather than writing the new value into the cache from the
  writer: the writer's view may be older than what the source committed.
- **The race in section 2** (a slow reader stores an old value after an invalidation) is closed by
  a version check (store only if the entry's version is not older than the one being stored), by
  a placeholder that the invalidation removes, or by a short TTL that bounds it. The example uses
  the placeholder form: an invalidation cancels the load in flight, and its result is returned to
  its waiters but not cached.
- **Redis client-side caching** (Redis 6 and later, "tracking") tells a client when keys it read
  were modified: in the default mode the server remembers the keys each client read; in
  broadcasting mode (`BCAST` with `PREFIX`) it remembers nothing and notifies by key prefix.
  Redis documents the same race when invalidations arrive on a separate connection, and the same
  fix (a "caching-in-progress" placeholder), and requires the client to flush its local cache when
  the invalidation connection is lost (`redis-valkey.md`).
- **Bound the damage**: a maximum TTL on every entry, even those invalidated by events, protects
  against a lost invalidation.

## 7. Example: sharded LRU with single flight, TTL jitter and invalidation

<!-- test: run, asan, tsan-gcc -->
```cpp
// C++20
// A sharded LRU cache with a per-key load guard (single flight), TTL with jitter, and
// invalidation that wins over a load already in flight. The hit path takes one shard lock and
// does not allocate; a miss allocates for the load guard (it is about to call the loader anyway).
#include <atomic>
#include <bit>
#include <chrono>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <functional>
#include <future>
#include <latch>
#include <limits>
#include <memory>
#include <memory_resource>
#include <mutex>
#include <new>
#include <optional>
#include <random>
#include <stdexcept>
#include <thread>
#include <unordered_map>
#include <utility>
#include <vector>

#ifdef _MSC_VER
#pragma warning(disable : 4324)  // padding added by alignas is intended
#endif

namespace demo {

// MurmurHash3's 64-bit finalizer (fmix64, public domain, github.com/aappleby/smhasher).
// std::hash of an integer may be the identity, so the shard index is taken from mixed bits.
constexpr std::uint64_t mix64(std::uint64_t k) noexcept {
    k ^= k >> 33;
    k *= 0xff51afd7ed558ccdULL;
    k ^= k >> 33;
    k *= 0xc4ceb9fe1a85ec53ULL;
    k ^= k >> 33;
    return k;
}

struct CacheStats {
    std::uint64_t hits = 0;
    std::uint64_t misses = 0;
    std::uint64_t loads = 0;          // loader calls started
    std::uint64_t coalesced = 0;      // misses that waited for another caller's load
    std::uint64_t evictions = 0;
    std::uint64_t expirations = 0;
    std::uint64_t load_failures = 0;
    std::uint64_t discarded_loads = 0;  // loads invalidated while in flight, not cached
};

template <class Key, class Value, class Clock = std::chrono::steady_clock,
          class Hash = std::hash<Key>>
class ShardedLruCache {
public:
    struct Options {
        std::size_t shard_count = 16;           // rounded up to a power of two
        std::size_t capacity_per_shard = 1024;  // entries
        typename Clock::duration ttl = std::chrono::seconds(30);
        double ttl_jitter = 0.1;  // each entry lives ttl * [1 - jitter, 1 + jitter)
        std::uint32_t seed = 1;
    };

    explicit ShardedLruCache(const Options& options)
        : options_(options),
          shard_bits_(static_cast<unsigned>(std::countr_zero(std::bit_ceil(options.shard_count)))),
          shards_(std::size_t{1} << shard_bits_) {
        if (options.capacity_per_shard == 0 ||
            options.capacity_per_shard >= std::numeric_limits<std::uint32_t>::max() ||
            !(options.ttl_jitter >= 0.0 && options.ttl_jitter < 1.0)) {
            throw std::invalid_argument("bad cache options");
        }
        std::uint32_t seed = options.seed;
        for (Shard& s : shards_) {
            s.nodes.reserve(options.capacity_per_shard);  // never reallocates afterwards
            s.free.reserve(options.capacity_per_shard);
            s.index.reserve(options.capacity_per_shard);
            s.rng.seed(seed++);
        }
    }

    // Returns a copy of the cached value, or nothing on a miss or an expired entry.
    std::optional<Value> get(const Key& key) {
        const auto now = Clock::now();
        Shard& s = shard_for(key);
        std::lock_guard lock(s.mutex);
        const auto it = s.index.find(key);
        if (it == s.index.end()) {
            ++s.stats.misses;
            return std::nullopt;
        }
        const std::uint32_t slot = it->second;
        if (now >= s.nodes[slot].expires) {
            remove(s, it);
            ++s.stats.expirations;
            ++s.stats.misses;
            return std::nullopt;
        }
        touch(s, slot);
        ++s.stats.hits;
        return s.nodes[slot].value;
    }

    // Stores a value. A load of the same key that is in flight will not overwrite it.
    void put(const Key& key, Value value) {
        const auto now = Clock::now();
        Shard& s = shard_for(key);
        std::lock_guard lock(s.mutex);
        cancel_flight(s, key);
        store(s, key, std::move(value), now);
    }

    // Removes a key. A load of the same key that is in flight is not cached when it completes,
    // and later callers start a new load instead of joining the old one.
    void erase(const Key& key) {
        Shard& s = shard_for(key);
        std::lock_guard lock(s.mutex);
        cancel_flight(s, key);
        if (const auto it = s.index.find(key); it != s.index.end()) remove(s, it);
    }

    // Returns the cached value, or calls load(key) once for all concurrent callers of the same
    // key and shares its result or its exception. The loader runs without any lock held. It must
    // not call get_or_load for the same key (it would wait for itself).
    template <class Loader>
    Value get_or_load(const Key& key, Loader&& load) {
        const auto now = Clock::now();
        Shard& s = shard_for(key);
        std::shared_ptr<Flight> flight;
        bool leader = false;
        {
            std::lock_guard lock(s.mutex);
            if (const auto it = s.index.find(key); it != s.index.end()) {
                const std::uint32_t slot = it->second;
                if (now < s.nodes[slot].expires) {
                    touch(s, slot);
                    ++s.stats.hits;
                    return s.nodes[slot].value;
                }
                remove(s, it);
                ++s.stats.expirations;
            }
            ++s.stats.misses;
            if (const auto f = s.flights.find(key); f != s.flights.end()) {
                flight = f->second;
                ++s.stats.coalesced;
            } else {
                flight = std::make_shared<Flight>();
                flight->result = flight->promise.get_future().share();
                s.flights.emplace(key, flight);
                ++s.stats.loads;
                leader = true;
            }
        }
        if (!leader) return flight->result.get();  // rethrows the leader's exception

        try {
            Value value = std::invoke(std::forward<Loader>(load), key);
            {
                std::lock_guard lock(s.mutex);
                if (flight->cancelled) {
                    ++s.stats.discarded_loads;
                } else {
                    store(s, key, value, Clock::now());
                }
                forget_flight(s, key, flight);
            }
            flight->promise.set_value(value);
            return value;
        } catch (...) {
            {
                std::lock_guard lock(s.mutex);
                ++s.stats.load_failures;
                forget_flight(s, key, flight);
            }
            flight->promise.set_exception(std::current_exception());
            throw;
        }
    }

    CacheStats stats() const {
        CacheStats total;
        for (const Shard& s : shards_) {
            std::lock_guard lock(s.mutex);
            total.hits += s.stats.hits;
            total.misses += s.stats.misses;
            total.loads += s.stats.loads;
            total.coalesced += s.stats.coalesced;
            total.evictions += s.stats.evictions;
            total.expirations += s.stats.expirations;
            total.load_failures += s.stats.load_failures;
            total.discarded_loads += s.stats.discarded_loads;
        }
        return total;
    }

private:
    static constexpr std::uint32_t npos = std::numeric_limits<std::uint32_t>::max();

    struct Node {
        Key key;
        Value value;
        typename Clock::time_point expires;
        std::uint32_t prev = npos;
        std::uint32_t next = npos;
    };

    struct Flight {
        std::promise<Value> promise;
        std::shared_future<Value> result;
        bool cancelled = false;  // guarded by the shard mutex
    };

    // 64 bytes: the cache-line size of current x86-64 parts. Keeps one shard's mutex and
    // counters off the line of the next shard.
    struct alignas(64) Shard {
        mutable std::mutex mutex;
        std::vector<Node> nodes;          // slots; reserved up front
        std::vector<std::uint32_t> free;  // slots released by erase or expiry
        std::uint32_t head = npos;        // most recently used
        std::uint32_t tail = npos;        // least recently used
        // Map nodes come from a pool that keeps freed blocks for reuse, so once the map has
        // held capacity entries, inserts stop reaching the global allocator.
        std::pmr::unsynchronized_pool_resource pool;
        std::pmr::unordered_map<Key, std::uint32_t, Hash> index{&pool};
        std::unordered_map<Key, std::shared_ptr<Flight>, Hash> flights;
        std::minstd_rand rng;  // TTL jitter only; not for anything security-related
        CacheStats stats;
    };

    Shard& shard_for(const Key& key) {
        if (shard_bits_ == 0) return shards_[0];
        const std::uint64_t h = mix64(static_cast<std::uint64_t>(Hash{}(key)));
        return shards_[static_cast<std::size_t>(h >> (64 - shard_bits_))];
    }

    typename Clock::duration jittered_ttl(Shard& s) const {
        if (options_.ttl_jitter == 0.0) return options_.ttl;
        std::uniform_real_distribution<double> factor(1.0 - options_.ttl_jitter,
                                                      1.0 + options_.ttl_jitter);
        using Fractional = std::chrono::duration<double, typename Clock::period>;
        return std::chrono::duration_cast<typename Clock::duration>(
            Fractional(static_cast<double>(options_.ttl.count()) * factor(s.rng)));
    }

    static void unlink(Shard& s, std::uint32_t i) {
        Node& n = s.nodes[i];
        if (n.prev != npos) s.nodes[n.prev].next = n.next; else s.head = n.next;
        if (n.next != npos) s.nodes[n.next].prev = n.prev; else s.tail = n.prev;
        n.prev = n.next = npos;
    }

    static void push_front(Shard& s, std::uint32_t i) {
        Node& n = s.nodes[i];
        n.prev = npos;
        n.next = s.head;
        if (s.head != npos) s.nodes[s.head].prev = i;
        s.head = i;
        if (s.tail == npos) s.tail = i;
    }

    static void touch(Shard& s, std::uint32_t i) {
        if (s.head == i) return;
        unlink(s, i);
        push_front(s, i);
    }

    template <class It>
    static void remove(Shard& s, It it) {
        const std::uint32_t slot = it->second;
        unlink(s, slot);
        s.index.erase(it);
        s.free.push_back(slot);  // reserved in the constructor: never reallocates
    }

    void store(Shard& s, const Key& key, Value value, typename Clock::time_point now) {
        const auto expires = now + jittered_ttl(s);
        if (const auto it = s.index.find(key); it != s.index.end()) {
            Node& n = s.nodes[it->second];
            n.value = std::move(value);
            n.expires = expires;
            touch(s, it->second);
            return;
        }
        std::uint32_t slot;
        if (!s.free.empty()) {
            slot = s.free.back();
            s.free.pop_back();
            s.nodes[slot].key = key;
            s.nodes[slot].value = std::move(value);
            s.nodes[slot].expires = expires;
        } else if (s.nodes.size() < options_.capacity_per_shard) {
            slot = static_cast<std::uint32_t>(s.nodes.size());
            s.nodes.push_back(Node{key, std::move(value), expires});
        } else {
            slot = s.tail;  // evict the least recently used entry and reuse its slot
            unlink(s, slot);
            s.index.erase(s.nodes[slot].key);
            ++s.stats.evictions;
            s.nodes[slot].key = key;
            s.nodes[slot].value = std::move(value);
            s.nodes[slot].expires = expires;
        }
        s.index.emplace(key, slot);
        push_front(s, slot);
    }

    static void cancel_flight(Shard& s, const Key& key) {
        if (const auto f = s.flights.find(key); f != s.flights.end()) {
            f->second->cancelled = true;
            s.flights.erase(f);
        }
    }

    static void forget_flight(Shard& s, const Key& key, const std::shared_ptr<Flight>& mine) {
        if (const auto f = s.flights.find(key); f != s.flights.end() && f->second == mine) {
            s.flights.erase(f);
        }
    }

    Options options_;
    unsigned shard_bits_;
    std::vector<Shard> shards_;
};

}  // namespace demo

// A clock the test controls, so that expiry is deterministic.
struct TestClock {
    using rep = std::int64_t;
    using period = std::nano;
    using duration = std::chrono::nanoseconds;
    using time_point = std::chrono::time_point<TestClock>;
    static constexpr bool is_steady = true;
    static inline std::atomic<std::int64_t> ticks{0};
    static time_point now() noexcept { return time_point(duration(ticks.load(std::memory_order_relaxed))); }
};

struct Quote {
    std::int64_t price = 0;
    std::int64_t size = 0;
};

using Cache = demo::ShardedLruCache<std::uint64_t, Quote, TestClock>;

// Counts calls to the global operator new, to prove which paths allocate. The replacements are
// kept out of line: GCC otherwise inlines new and delete into one function and reports the
// malloc and free pair as mismatched (-Wmismatched-new-delete).
#if defined(__GNUC__)
#define OUT_OF_LINE [[gnu::noinline]]
#else
#define OUT_OF_LINE
#endif
static std::atomic<std::size_t> g_allocations{0};
OUT_OF_LINE void* operator new(std::size_t n) {
    g_allocations.fetch_add(1, std::memory_order_relaxed);
    if (void* p = std::malloc(n == 0 ? 1 : n)) return p;
    throw std::bad_alloc();
}
OUT_OF_LINE void operator delete(void* p) noexcept { std::free(p); }
OUT_OF_LINE void operator delete(void* p, std::size_t) noexcept { std::free(p); }

#define CHECK(cond)                                                          \
    do {                                                                     \
        if (!(cond)) {                                                       \
            std::fprintf(stderr, "check failed line %d: %s\n", __LINE__, #cond); \
            return 1;                                                        \
        }                                                                    \
    } while (false)

int main() {
    using namespace std::chrono_literals;

    {  // LRU order within one shard
        Cache cache({.shard_count = 1, .capacity_per_shard = 2, .ttl = 1s, .ttl_jitter = 0.0});
        cache.put(1, {100, 1});
        cache.put(2, {200, 2});
        CHECK(cache.get(1).has_value());  // 1 becomes most recently used
        cache.put(3, {300, 3});           // evicts 2
        CHECK(!cache.get(2).has_value());
        CHECK(cache.get(1).has_value() && cache.get(3).has_value());
        CHECK(cache.stats().evictions == 1);
    }

    {  // after warm-up, hits and steady-state replacement do not call operator new
        Cache cache({.shard_count = 4, .capacity_per_shard = 256, .ttl = 1s, .ttl_jitter = 0.1});
        for (std::uint64_t k = 0; k < 4096; ++k) cache.put(k, {1, 1});  // fill, evict, reuse
        const std::size_t before = g_allocations.load();
        std::uint64_t found = 0;
        for (std::uint64_t k = 0; k < 4096; ++k) found += cache.get(k).has_value() ? 1 : 0;
        for (std::uint64_t k = 4096; k < 8192; ++k) cache.put(k, {2, 2});
        CHECK(g_allocations.load() == before);
        CHECK(found > 0);
    }

    {  // TTL with jitter: every entry lives between 800 and 1200 ns here
        TestClock::ticks = 0;
        Cache cache({.shard_count = 4, .capacity_per_shard = 64, .ttl = 1000ns, .ttl_jitter = 0.2});
        for (std::uint64_t k = 0; k < 100; ++k) cache.put(k, {static_cast<std::int64_t>(k), 1});
        TestClock::ticks = 799;
        int alive = 0;
        for (std::uint64_t k = 0; k < 100; ++k) alive += cache.get(k).has_value() ? 1 : 0;
        CHECK(alive == 100);
        TestClock::ticks = 1200;
        for (std::uint64_t k = 0; k < 100; ++k) CHECK(!cache.get(k).has_value());
        CHECK(cache.stats().expirations == 100);
    }

    {  // stampede: 8 concurrent misses on one key cause one load
        TestClock::ticks = 0;
        Cache cache({.shard_count = 8, .capacity_per_shard = 64, .ttl = 1s, .ttl_jitter = 0.1});
        constexpr int threads = 8;
        std::atomic<int> entered{0};
        std::atomic<int> loader_calls{0};
        std::latch start(threads);
        std::vector<std::int64_t> seen(threads);
        std::vector<std::thread> pool;
        for (int t = 0; t < threads; ++t) {
            pool.emplace_back([&, t] {
                start.arrive_and_wait();
                entered.fetch_add(1);
                const Quote q = cache.get_or_load(7, [&](std::uint64_t) {
                    loader_calls.fetch_add(1);
                    while (entered.load() < threads) std::this_thread::yield();
                    return Quote{4242, 10};
                });
                seen[static_cast<std::size_t>(t)] = q.price;
            });
        }
        for (auto& th : pool) th.join();
        CHECK(loader_calls.load() == 1);
        for (const std::int64_t p : seen) CHECK(p == 4242);
        const demo::CacheStats st = cache.stats();
        CHECK(st.loads == 1 && st.hits + st.coalesced == threads - 1);
    }

    {  // a failed load is shared with its waiters but not cached
        Cache cache({.shard_count = 2, .capacity_per_shard = 8, .ttl = 1s, .ttl_jitter = 0.0});
        bool threw = false;
        try {
            cache.get_or_load(42, [](std::uint64_t) -> Quote { throw std::runtime_error("db down"); });
        } catch (const std::runtime_error&) {
            threw = true;
        }
        CHECK(threw);
        const Quote q = cache.get_or_load(42, [](std::uint64_t) { return Quote{1, 1}; });
        CHECK(q.price == 1 && cache.stats().loads == 2 && cache.stats().load_failures == 1);
    }

    {  // invalidation while a load is in flight: the old value is returned, not cached
        Cache cache({.shard_count = 2, .capacity_per_shard = 8, .ttl = 1s, .ttl_jitter = 0.0});
        std::latch loading(1);
        std::latch proceed(1);
        std::int64_t result = 0;
        std::thread reader([&] {
            result = cache.get_or_load(5, [&](std::uint64_t) {
                loading.count_down();
                proceed.wait();
                return Quote{50, 1};
            }).price;
        });
        loading.wait();
        cache.erase(5);  // the row changed in the database
        proceed.count_down();
        reader.join();
        CHECK(result == 50);
        CHECK(!cache.get(5).has_value());
        CHECK(cache.stats().discarded_loads == 1);
    }

    {  // mixed concurrent use, for the thread sanitizer
        Cache cache({.shard_count = 8, .capacity_per_shard = 32, .ttl = 1s, .ttl_jitter = 0.1});
        std::vector<std::thread> pool;
        for (int t = 0; t < 4; ++t) {
            pool.emplace_back([&cache, t] {
                std::uint64_t x = static_cast<std::uint64_t>(t) + 1;
                for (int i = 0; i < 20000; ++i) {
                    x = demo::mix64(x);
                    const std::uint64_t key = x % 512;
                    switch (x % 8) {
                        case 0: cache.erase(key); break;
                        case 1: cache.put(key, {static_cast<std::int64_t>(key), 2}); break;
                        default:
                            (void)cache.get_or_load(key, [](std::uint64_t k) {
                                return Quote{static_cast<std::int64_t>(k), 1};
                            });
                    }
                }
            });
        }
        for (auto& th : pool) th.join();
        const demo::CacheStats st = cache.stats();
        std::printf("mixed: hits=%llu misses=%llu loads=%llu coalesced=%llu evictions=%llu\n",
                    static_cast<unsigned long long>(st.hits), static_cast<unsigned long long>(st.misses),
                    static_cast<unsigned long long>(st.loads), static_cast<unsigned long long>(st.coalesced),
                    static_cast<unsigned long long>(st.evictions));
        CHECK(st.loads + st.coalesced == st.misses);
    }

    std::puts("all cache checks passed");
    return 0;
}
```

Compiled without warnings and run on GCC 16.2, Clang 23.1 (`-std=c++20 -O2`) and MSVC 19.51, and
under ASan with UBSan on GCC and Clang. Under ThreadSanitizer it ran on GCC 16.2; with
Clang 23.1 the program does not link under `-fsanitize=thread`, because Clang's ThreadSanitizer
runtime defines the global `operator new` that this test replaces ("multiple definition"), so the
same program without the counting replacement was run there instead, and passed. The allocation
check confirms the design claim on libstdc++ and on the Microsoft STL: after warm-up, hits and
steady-state replacement make no call to `operator new`.

Design notes:

- **The loader runs with no lock held** (C++ Core Guidelines CP.22: never call unknown code while
  holding a lock). The shard lock covers only the table and the list.
- **The shard index comes from the high bits of a mixed hash** (MurmurHash3's finalizer), because
  the low bits of an identity hash of sequential integers would all land in a few shards.
- **Each shard is aligned to 64 bytes**, the line size of current x86-64 parts, so that two shards'
  mutexes and counters do not share a cache line; check with `perf c2c` if shards are hot.
- **A hit returns a copy.** For large values store `std::shared_ptr<const V>`, at the cost of an
  atomic reference count per hit.
- **A miss allocates** (the load guard). That is acceptable because a miss is about to call the
  loader, which costs far more; if misses are on the hot path, the load must move off it.

## 8. What to measure

- **Hit ratio per key class**, not overall: one cold class hides behind a hot one.
- **Miss latency as a histogram** (p50 to p99.99, maximum) and **loader concurrency** (how many
  loads are in flight; single flight should keep it at one per key).
- **Lock contention per shard**: a contended `std::mutex` shows as `futex` waits (`perf trace -s`,
  off-CPU profiles; `perf lock` covers kernel lock types, not user-space mutexes) and the shard's
  cache lines moving between cores as `perf c2c` reports
  (`.claude/skills/cpp-profiling-observability/references/linux-perf.md`); more shards or a
  read-mostly design if one shard dominates.
- **Memory per entry**, including the node, the key and the value's own allocations.
- **Allocation on the hit path**: a counting `operator new` test, as in the example.
- **Coherence**: the age of served entries (now minus load time) as a histogram; its maximum is
  the staleness you actually deliver.

## 9. Mistakes

| Mistake | Consequence | Instead |
|---|---|---|
| calling the loader while holding the shard lock | every reader of that shard waits for the database | single flight, loader outside the lock |
| no single flight | one expiry turns into N identical queries | a load guard per key |
| one TTL for everything written at start-up | synchronised expiry, a stampede every TTL | jitter |
| caching exceptions or timeouts as values | a transient failure becomes a long outage for that key | let failures through; cache "not found" only, and briefly |
| shard index from `hash % shards` with an identity hash | a few shards take all the load | mix the hash, take the high bits |
| a global lock around an LRU on a many-reader path | every hit is a write under one lock | shard it, delay promotion, or use CLOCK |
| writing the new value into the cache from the writer | a lost race leaves the cache older than the database | invalidate, reload from the source |
| an L1 cache without a maximum TTL | a missed invalidation is permanent | a maximum TTL on every entry |
| holding a oneTBB `accessor` or a reference from a visitation across slow work | other threads spin on that element | copy out, release, then work |

## Sources

- Abseil: "Swiss Tables and `absl::Hash`", container guide (abseil.io/docs/cpp/guides/container).
- Boost.Unordered documentation, "Concurrent Containers"; Boost 1.83.0 release notes (Unordered:
  "Added `boost::concurrent_flat_map`").
- folly (github.com/meta/folly, formerly facebook/folly): `folly/concurrency/ConcurrentHashMap.h`,
  `folly/container/EvictingCacheMap.h`.
- oneTBB v2023.2.0: `include/oneapi/tbb/concurrent_hash_map.h`,
  `include/oneapi/tbb/concurrent_lru_cache.h`.
- CacheLib: `README.md`, `cachelib/allocator/MMTinyLFU.h`, `cachelib/allocator/MMLru.h`.
- PostgreSQL source, `src/backend/storage/buffer/README` (clock-sweep).
- G. Einziger, R. Friedman, B. Manes, "TinyLFU: A Highly Efficient Cache Admission Policy", ACM
  Transactions on Storage 13(4), 2017; arXiv:1512.00727. Caffeine wiki, "Efficiency".
- A. Vattani, F. Chierichetti, K. Lowenstein, "Optimal Probabilistic Cache Stampede Prevention",
  PVLDB 8(8):886-897, 2015.
- Redis documentation, "Client-side caching reference".
- MurmurHash3 (`src/MurmurHash3.cpp`, github.com/aappleby/smhasher), `fmix64`, public domain.
- C++ Core Guidelines CP.22; cppreference, `std::pmr::unsynchronized_pool_resource`, `std::hash`.
