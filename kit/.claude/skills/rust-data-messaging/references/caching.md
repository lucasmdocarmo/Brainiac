# Caching: patterns, stampedes, eviction, crates, and a cache you can read

When a cache helps, how it fails (stampedes, stale data, unbounded growth), which crate to
use, and a complete sharded cache with a stampede guard. Checked on 2026-11-30 against:
docs.rs and READMEs for moka 0.12.16, mini-moka 0.10.3, quick_cache 0.7.0, foyer 0.22.6,
dashmap 6.2.1 and lru 0.19.2; docs.rs tokio 1.54.1 (`sync::OnceCell`); the std
`HashMap` documentation (Rust 1.100); the Caffeine wiki ("Efficiency", "Design"); the
papers' own pages: Einziger, Friedman and Manes, "TinyLFU: A Highly Efficient Cache
Admission Policy" (arXiv 1512.00727); Vattani, Chierichetti and Lowenstein, "Optimal
Probabilistic Cache Stampede Prevention" (PVLDB 8(8), 2015); "FIFO queues are all you need
for cache eviction" (SOSP 2023, s3fifo.com); Zhang, Yang, Yue, Vigfusson and Rashmi, "SIEVE
is Simpler than LRU" (NSDI 2024); the Go `singleflight` package documentation; the Redis
client-side caching page. The cache below was built and run on the Rust Playground (stable
1.100.1, tokio 1.54.1 with a paused clock) and is clean under Clippy and rustfmt; it has no
`unsafe`. Re-run on 2026-12-07 with the same assertions passing; crate versions re-checked
the same day (quick_cache 0.8.0 was released that day, with the same loading API).

## 1. Patterns

| Pattern | Read | Write | Risk |
|---|---|---|---|
| Cache-aside | The application reads the cache; on a miss it loads from the store and fills the cache | The application writes the store, then deletes (or updates) the cache entry | A reader that loaded old data can fill the cache after the delete: stale until the TTL |
| Read-through | The cache loads on a miss through a loader it was given (moka's `get_with`, the example below) | As cache-aside | Same, but the single-flight logic lives in one place |
| Write-through | As read-through | Every write goes to the cache and the store before it is acknowledged | Write latency is the store's plus the cache's |
| Write-behind (write-back) | As read-through | Writes are acknowledged from the cache and flushed to the store later, in batches | Acknowledged writes are lost if the process dies before the flush; ordering and failures need explicit handling |
| Refresh-ahead | Popular entries are reloaded before they expire | | Load spent on entries nobody reads again |

The cache is a copy: decide per data type how stale it may be (the TTL), how a write
invalidates it, and what happens when the store is down (serve stale, or fail).

## 2. Stampedes and how to prevent them

When a popular entry expires, every request that misses at once goes to the store: a
stampede (also called a thundering herd or dog-pile).

- **Single-flight.** One load per key; concurrent callers wait for it. Go's
  `x/sync/singleflight` calls this "duplicate suppression". moka's `get_with` guarantees that
  "concurrent calls on the same not-existing key are coalesced into one evaluation of the
  init future"; quick_cache's `get_value_or_guard` and `get_or_insert_with` coordinate loads
  for the same key; tokio's `OnceCell::get_or_try_init` makes other callers wait and, if the
  load "returns an error, is cancelled or panics", lets one of the waiters try again.
- **TTL jitter.** Entries loaded together (at start-up, after a deploy, after a store
  outage) otherwise expire together. Add a random amount to each TTL.
- **Probabilistic early refresh.** Vattani, Chierichetti and Lowenstein's XFetch recomputes
  an entry before it expires with a probability that grows as expiry approaches: store the
  time the last recomputation took (delta) with the value, and recompute when
  `now - delta * beta * ln(rand()) >= expiry`, with `rand()` a uniform random number
  between 0 and 1 and `beta` 1 by default (larger values refresh earlier). They show that
  an exponential gap of this form is optimal among such schemes.
- **Serve stale while one caller refreshes**, where the data allows it: the old value is
  returned until the new one is ready.
- **Cache failures briefly** (negative caching) so a missing or failing key does not send
  every request to the store.

## 3. Eviction policies

| Policy | Idea | Notes from its sources |
|---|---|---|
| LRU | Evict the least recently used | Caffeine's "Efficiency" page: simple, "not optimal", poor under scans |
| CLOCK (second chance) | A ring of entries with a reference bit; the hand clears set bits and evicts entries whose bit is clear | An approximation of LRU without moving entries on every hit; the example below uses it |
| TinyLFU / W-TinyLFU | An admission filter: a new entry replaces the eviction candidate only if it was accessed more often recently, estimated with a compact frequency sketch | Einziger, Friedman and Manes (arXiv 1512.00727) also present W-TinyLFU, which adds a small admission window. Caffeine uses W-TinyLFU with a "4-bit CountMinSketch, growing at 8 bytes per cache entry"; moka's admission is TinyLFU-based |
| S3-FIFO | Three FIFO queues: new objects wait in a small queue and most leave quickly; reused ones move to the main queue | SOSP 2023. quick_cache's README lists its policy as S3-FIFO; its crate documentation describes it as "a modified version of the Clock-PRO algorithm, very similar to the later published S3-FIFO algorithm" |
| SIEVE | A FIFO-based eviction algorithm | NSDI 2024; its authors describe it as "simpler than LRU" with better efficiency on their web-cache traces |

Hit ratios depend on the access pattern. The papers report results on their traces; run a
replay of your own access log before choosing on hit ratio.

## 4. Crates

| Crate | Version (date) | What its documentation says | Use it for |
|---|---|---|---|
| `moka` | 0.12.16 (2026-08-09), MSRV 1.71.1 | Thread-safe sync (`moka::sync`) and async (`moka::future`) caches "inspired by" Caffeine: LFU admission, LRU eviction; TTL, TTI and per-entry expiry; eviction listener; `get_with` coalescing. `get` returns a clone of the value ("wrap them by `std::sync::Arc`" when clones are expensive). Since 0.12 no background threads: maintenance runs during cache calls or `run_pending_tasks`, and `entry_count` is approximate | The general-purpose choice, especially async with expiry |
| `mini-moka` | 0.10.3 (2024-01-08) | "A light edition of Moka": sync and non-thread-safe caches, TinyLFU, TTL and TTI; no async cache, no per-key atomic insertion | Small dependency tree; last release 2024 |
| `quick_cache` | 0.8.0 (2026-12-07), MSRV 1.95 | "Lightweight and high performance concurrent cache optimized for low cache overhead" (README): a CLOCK-Pro variant close to S3-FIFO (row above), weights, `get_or_insert_with` and `get_value_or_guard` (sync and async) for coordinated loads, try methods that "avoid waiting for shard locks", lifecycle hooks, no background threads. Time to live and event listeners are "partially or not implemented" | Low per-entry overhead and load coordination without TTL |
| `foyer` | 0.22.6 (2026-09-09), MSRV 1.91 | A hybrid in-memory and disk cache inspired by CacheLib and Caffeine, with replaceable algorithms | Caches larger than memory, backed by local SSD |
| `dashmap` | 6.2.1 (2026-05-17) | A sharded concurrent map, not a cache: no eviction, no expiry. Holding a reference across another call on the same shard can deadlock | A building block; see `.claude/skills/rust-lock-free-concurrency/references/crates.md` |
| `lru` | 0.19.2 (2026-11-23) | A single-threaded LRU map | Per-thread caches, or inside your own lock |

## 5. A sharded cache with a stampede guard, written out

Use moka or quick_cache unless you need to control every allocation and lock. This shows
the mechanism they implement, so that a review knows what to look for: shards to spread
lock contention, a lock never held across `.await`, one load in flight per key, a random
TTL, and a bounded size.

```rust
//! A sharded, bounded, async read-through cache: one load in flight per key (the
//! stampede guard), a randomised TTL (jitter) so keys loaded together do not expire
//! together, and second-chance (CLOCK) eviction per shard. Tokio 1.x; std otherwise.
#![forbid(unsafe_code)]

use std::collections::{HashMap, VecDeque};
use std::hash::{BuildHasher, Hash, RandomState};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use tokio::sync::OnceCell;
use tokio::time::Instant;

/// A loaded value and the instant it stops being served.
struct Loaded<V> {
    value: Arc<V>,
    expires: Instant,
}

/// A map slot. An empty cell means a load is in flight or the last one failed.
struct Slot<V> {
    cell: Arc<OnceCell<Loaded<V>>>,
    referenced: bool,
}

struct Shard<K, V> {
    map: HashMap<K, Slot<V>>,
    /// Every key in `map` exactly once, in CLOCK order.
    clock: VecDeque<K>,
    capacity: usize,
    rng: u64,
}

impl<K: Hash + Eq + Clone, V> Shard<K, V> {
    /// Evicts until one more key fits: a referenced key gets a second chance.
    fn make_room(&mut self) {
        while self.map.len() >= self.capacity {
            let key = self.clock.pop_front().expect("clock holds every key");
            let slot = self.map.get_mut(&key).expect("clock and map agree");
            if slot.referenced {
                slot.referenced = false;
                self.clock.push_back(key);
            } else {
                // Tasks still waiting on this slot keep their `Arc` and get their value;
                // it is just not cached.
                self.map.remove(&key);
            }
        }
    }

    /// xorshift64: cheap, good enough to spread expiries, not for anything secret.
    fn next_random(&mut self) -> u64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        self.rng
    }
}

pub struct Cache<K, V> {
    shards: Box<[Mutex<Shard<K, V>>]>,
    hasher: RandomState,
    ttl: Duration,
    max_jitter: Duration,
}

impl<K: Hash + Eq + Clone, V> Cache<K, V> {
    /// `shards` must be a power of two; `capacity` is per shard.
    pub fn new(shards: usize, capacity: usize, ttl: Duration, max_jitter: Duration) -> Self {
        assert!(shards.is_power_of_two() && capacity > 0);
        let hasher = RandomState::new();
        let shards = (0..shards)
            .map(|i| {
                Mutex::new(Shard {
                    map: HashMap::with_capacity(capacity),
                    clock: VecDeque::with_capacity(capacity),
                    capacity,
                    rng: hasher.hash_one(i) | 1, // xorshift needs a non-zero seed
                })
            })
            .collect();
        Self {
            shards,
            hasher,
            ttl,
            max_jitter,
        }
    }

    fn shard(&self, key: &K) -> MutexGuard<'_, Shard<K, V>> {
        // Only the low bits select a shard, so truncating the hash is intended.
        let index = self.hasher.hash_one(key) as usize & (self.shards.len() - 1);
        // A panic while the lock was held cannot leave the map half-updated (every
        // update is a single insert, remove or field store), so poisoning is ignored.
        self.shards[index].lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Returns the cached value, or runs `load` once for all concurrent callers of the
    /// same key. The shard lock is never held across an `.await`.
    pub async fn get_or_load<F, Fut, E>(&self, key: &K, load: F) -> Result<Arc<V>, E>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<V, E>>,
    {
        let (cell, ttl) = {
            let mut shard = self.shard(key);
            let now = Instant::now();
            let cell = match shard.map.get_mut(key) {
                Some(slot) => {
                    slot.referenced = true;
                    match slot.cell.get() {
                        Some(hit) if hit.expires > now => return Ok(Arc::clone(&hit.value)),
                        // Expired: the first caller to see it starts a fresh load.
                        Some(_) => slot.cell = Arc::new(OnceCell::new()),
                        // In flight (or failed): join it.
                        None => {}
                    }
                    Arc::clone(&slot.cell)
                }
                None => {
                    shard.make_room();
                    let cell = Arc::new(OnceCell::new());
                    let slot = Slot {
                        cell: Arc::clone(&cell),
                        referenced: false,
                    };
                    shard.map.insert(key.clone(), slot);
                    shard.clock.push_back(key.clone());
                    cell
                }
            };
            let jitter_nanos = u64::try_from(self.max_jitter.as_nanos()).unwrap_or(u64::MAX);
            let jitter = match jitter_nanos {
                0 => Duration::ZERO,
                n => Duration::from_nanos(shard.next_random() % n),
            };
            (cell, self.ttl + jitter)
        }; // the shard lock is released here

        // Only one caller runs its `load`; the others wait for its result. If that
        // load fails or its task is cancelled, the next waiter runs its own `load`.
        let loaded = cell
            .get_or_try_init(|| async move {
                let value = load().await?;
                Ok(Loaded {
                    value: Arc::new(value),
                    expires: Instant::now() + ttl,
                })
            })
            .await?;
        Ok(Arc::clone(&loaded.value))
    }

    pub fn cached_entries(&self) -> usize {
        self.shards
            .iter()
            .map(|s| s.lock().unwrap_or_else(|p| p.into_inner()).map.len())
            .sum()
    }

    /// The expiry of a cached key, if it is loaded.
    pub fn expires_at(&self, key: &K) -> Option<Instant> {
        let shard = self.shard(key);
        shard.map.get(key)?.cell.get().map(|l| l.expires)
    }
}

/// A backing store that counts how often it is called.
async fn slow_load(calls: &AtomicU32, key: u64) -> Result<String, &'static str> {
    calls.fetch_add(1, Ordering::Relaxed);
    tokio::time::sleep(Duration::from_millis(50)).await;
    Ok(format!("value-{key}"))
}

#[tokio::main(flavor = "current_thread", start_paused = true)]
async fn main() {
    let ttl = Duration::from_secs(60);
    let jitter = Duration::from_secs(6);
    let cache = Arc::new(Cache::<u64, String>::new(8, 64, ttl, jitter));
    let calls = Arc::new(AtomicU32::new(0));

    // 1. Stampede: 1 000 concurrent misses on one key cause one load.
    let mut tasks = tokio::task::JoinSet::new();
    for _ in 0..1_000 {
        let (cache, calls) = (Arc::clone(&cache), Arc::clone(&calls));
        tasks.spawn(async move { cache.get_or_load(&7, || slow_load(&calls, 7)).await });
    }
    while let Some(result) = tasks.join_next().await {
        assert_eq!(*result.unwrap().unwrap(), "value-7");
    }
    println!(
        "1000 concurrent misses: {} load(s)",
        calls.load(Ordering::Relaxed)
    );
    assert_eq!(calls.load(Ordering::Relaxed), 1);

    // 2. Expiry: past TTL plus the largest jitter, the next caller reloads, once.
    tokio::time::advance(ttl + jitter).await;
    cache
        .get_or_load(&7, || slow_load(&calls, 7))
        .await
        .unwrap();
    cache
        .get_or_load(&7, || slow_load(&calls, 7))
        .await
        .unwrap();
    assert_eq!(calls.load(Ordering::Relaxed), 2);

    // 3. Jitter: keys loaded at the same instant get different expiries.
    let loaded_at = Instant::now();
    let mut joins = tokio::task::JoinSet::new();
    for key in 100..140_u64 {
        let (cache, calls) = (Arc::clone(&cache), Arc::clone(&calls));
        joins.spawn(async move { cache.get_or_load(&key, || slow_load(&calls, key)).await });
    }
    while let Some(result) = joins.join_next().await {
        result.unwrap().unwrap();
    }
    let offsets: Vec<Duration> = (100..140_u64)
        .filter_map(|k| cache.expires_at(&k))
        .map(|e| e - loaded_at)
        .collect();
    let (min, max) = (offsets.iter().min().unwrap(), offsets.iter().max().unwrap());
    println!("40 keys loaded together expire between {min:?} and {max:?} after the load began");
    assert!(*min >= ttl && *max < ttl + jitter + Duration::from_millis(50) && min < max);

    // 4. A failed load is not cached and does not block the next caller.
    let failed = cache
        .get_or_load(&9, || async { Err::<String, _>("backend down") })
        .await;
    assert!(failed.is_err());
    let retried = cache
        .get_or_load(&9, || slow_load(&calls, 9))
        .await
        .unwrap();
    assert_eq!(*retried, "value-9");

    // 5. Bounded: 8 shards x 64 entries at most, whatever is inserted. Key 7 is read
    //    between inserts, so CLOCK gives it a second chance each time the hand passes.
    let loads_before = calls.load(Ordering::Relaxed);
    for key in 1_000..3_000_u64 {
        cache
            .get_or_load(&key, || async move { Ok::<_, &str>(key.to_string()) })
            .await
            .unwrap();
        cache
            .get_or_load(&7, || slow_load(&calls, 7))
            .await
            .unwrap();
    }
    assert_eq!(
        calls.load(Ordering::Relaxed),
        loads_before,
        "key 7 was never evicted"
    );
    println!(
        "after 2000 more keys: {} entries cached (bound 512)",
        cache.cached_entries()
    );
    assert!(cache.cached_entries() <= 8 * 64);
}
```

One run printed:

```
1000 concurrent misses: 1 load(s)
40 keys loaded together expire between 60.140986922s and 65.873796371s after the load began
after 2000 more keys: 512 entries cached (bound 512)
```

The expiry spread differs per run (the seed comes from `RandomState`). What the program
asserts is fixed: one load for a thousand concurrent misses, one reload after expiry, every
expiry within the TTL plus the jitter bound, a failed load not cached, the bound respected,
and a frequently read key never evicted.

Design notes:

- **`std::sync::Mutex` per shard, never held across an `.await`.** The critical sections are
  a hash lookup and a few stores. Tokio's `sync::Mutex` documentation: "it is ok and often
  preferred to use the ordinary Mutex from the standard library in asynchronous code"; the
  async mutex is for holding a lock across `.await`, which this cache never does.
- **Values are `Arc<V>`**: a hit clones a pointer, not the value.
- **An expired entry is replaced in place by a new, empty cell.** The first caller that sees
  the expiry starts the reload; later callers join it. Callers that already hold the old cell
  still get the old value.
- **Failure is not cached.** The cell stays empty and the next caller loads. Add negative
  caching if the store must be protected from repeated failing loads.
- **Evicting an entry with a load in flight** does not break anyone: waiters hold the cell
  and receive the value; it is simply not cached.
- **The hasher is std's `RandomState`.** The standard library documents SipHash 1-3 as the
  current default, "randomly seeded" for resistance to HashDoS. Keep it for keys an attacker
  can choose; a faster hasher is an option for trusted keys, measured.

## 6. On a hot path

- **An in-process cache read is still a lock and a hash.** For data read on every message
  (instrument reference data, limits), give the hot thread its own copy or an immutable
  snapshot swapped atomically on update (`arc-swap`, in
  `.claude/skills/rust-lock-free-concurrency/references/reclamation.md`), and keep the shared
  cache for everything else.
- **Look up without allocating.** A `HashMap<String, V>` can be queried with a `&str`
  (`Borrow`); building a `String` key per lookup allocates. moka and quick_cache take a
  `&Q` where `Q: Equivalent<K>` for the same reason.
- **Two tiers.** An in-process L1 in front of Redis (L2) needs an invalidation path: a
  shorter L1 TTL, delete messages, or Redis client-side caching, where the server "remembers
  what keys a given client accessed, and sends invalidation messages when the same keys are
  modified" at a memory cost on the server (Redis documentation; the `redis` crate's
  `cache-aio` support is experimental, `redis-valkey.md`).
- **Measure hit ratio, load latency, load count per key and evictions.** A cache whose hit
  ratio is low adds a lookup to every miss.

## Sources

- docs.rs: moka 0.12.16 (`sync::Cache`, `future::Cache`: `get_with`, "Avoiding to clone the
  value at get", `run_pending_tasks`, `entry_count`) and the moka README (feature
  comparison table); mini-moka README; quick_cache 0.7.0 README and `sync::Cache`, and the
  0.8.0 crate page and `sync::Cache` (2026-12-07); foyer README; dashmap 6.2.1; lru 0.19.2;
  tokio 1.54.1 `sync::OnceCell::get_or_try_init` and `sync::Mutex` ("Which kind of mutex
  should you use?"); std `HashMap` (hasher).
- Caffeine wiki: "Efficiency" (LRU, W-TinyLFU, CountMinSketch), "Design".
- arXiv 1512.00727 (TinyLFU); PVLDB vol. 8 no. 8, p. 886 (XFetch); s3fifo.com (S3-FIFO,
  SOSP 2023); usenix.org NSDI 2024 presentation page (SIEVE); pkg.go.dev
  `golang.org/x/sync/singleflight`.
- redis.io "Client-side caching in Redis".
