# Collections: what each one costs, holds in memory and promises

The standard collections in Rust 1.100, read for latency-critical code: the complexity the
documentation states, what the memory looks like, which behaviour is a guarantee and which is
today's implementation, and what each one allocates. Capacity rules for `Vec` and `String`
(`reserve` against `reserve_exact`, `shrink_to`, `clone_from`) are in
`.claude/skills/rust-memory-allocators/references/preallocation.md`; this file does not repeat them.

Sources: the `std::collections` module page and the page of each type (stable 1.100.1), the
standard library source at tag 1.100.1, and hashbrown 0.17.1 (the version std's `Cargo.toml`
names) for the hash table. "Implementation detail" below means the source does it today and
the documentation does not promise it.

## The cost table

From the `std::collections` page. `*` marks an amortised cost, `~` an expected cost; `n` is
the length, `i` an index, `m` the length of a second collection.

| | get(i) | insert(i) | remove(i) | append | split_off(i) | range |
|---|---|---|---|---|---|---|
| `Vec` | O(1) | O(n-i)* | O(n-i) | O(m)* | O(n-i) | n/a |
| `VecDeque` | O(1) | O(min(i, n-i))* | O(min(i, n-i)) | O(m)* | O(min(i, n-i)) | n/a |
| `LinkedList` | O(min(i, n-i)) | O(min(i, n-i)) | O(min(i, n-i)) | O(1) | O(min(i, n-i)) | n/a |
| `HashMap` | O(1)~ | O(1)~* | O(1)~ | n/a | n/a | n/a |
| `BTreeMap` | O(log n) | O(log n) | O(log n) | O(n+m) | n/a | O(log n) |

The same page says three things that matter more than the table on a hot path: the
collections never shrink by themselves (so removals are not amortised), a hash map's cost is
expected, not worst-case, and where costs tie, `Vec` is generally faster than `VecDeque`, which
is generally faster than `LinkedList`. Big-O hides the constant that decides latency: one cache
miss per element for a node-based structure, none for a contiguous one walked in order.

## What each one is in memory

- **`Vec<T>`**: a pointer, a length and a capacity on the stack (24 bytes on a 64-bit target
  today; the documentation makes no promise about the layout or field order), and one
  contiguous heap block. Guaranteed: no small-vector optimisation, no automatic shrinking,
  `push` and `insert` never reallocate while `len < capacity`, `with_capacity(n)` and `vec![x; n]`
  request exactly `n` elements. Not guaranteed: the growth factor (the first allocation is 8, 4
  or 1 elements by element size in 1.100, then doubling: implementation detail) and the order
  in which elements are dropped. `remove(i)` shifts the tail; `swap_remove(i)` is O(1) and
  moves the last element into the hole.
- **`VecDeque<T>`**: a ring buffer: one heap block, a head index and a length (source). Its
  elements are not contiguous in general: `as_slices` returns the two halves and
  `make_contiguous` (1.48) rotates them into one slice. Converting a `Vec` into a `VecDeque` is
  guaranteed O(1) with no reallocation; the other direction never reallocates but may move
  every element.
- **`LinkedList<T>`**: one heap allocation per element. Its own documentation says a `Vec` or
  `VecDeque` is almost always better: faster, smaller, kinder to the cache. Splicing two lists
  in O(1) is the one thing it does that the others cannot.
- **`HashMap<K, V>`** and `HashSet<K>` (a map with `()` values): open addressing in one heap
  block. The documentation describes "quadratic probing and SIMD lookup" and calls it a port of
  Google's SwissTable. In hashbrown 0.17.1 the block holds the buckets and one control byte per
  bucket (plus one group's width more): 7 bits of the hash for a full slot, or a marker for
  empty or deleted. A lookup compares a group of control bytes at once: 16 with SSE2 on x86 and
  x86-64, 8 with NEON on AArch64, a machine word otherwise. Bucket counts are powers of two;
  tables of 16 buckets or more keep one eighth of them empty, smaller ones one bucket. All of
  this is implementation detail. Iteration order is arbitrary and differs between two maps with
  the same keys, because each `RandomState` gets different keys.
- **`BTreeMap<K, V>`** and `BTreeSet<K>`: a B-tree. In the 1.100.1 source a node holds up to
  11 keys and 11 values in arrays, a parent pointer, its index in the parent and a length
  (`B = 6`); an internal node adds 12 child pointers. Each node is its own allocation, so the
  map allocates and frees as it grows and shrinks, and there is no `with_capacity`. Iteration
  is in key order, worst-case logarithmic and amortised constant per item (documented).
- **`BinaryHeap<T>`**: a max-heap stored in a `Vec`. `peek` is O(1); `pop` is O(log n) worst
  case; `push` is O(1) expected over random orders and O(log n) amortised for ascending input;
  `From<Vec<T>>` heapifies in place in O(n). Iteration order is arbitrary; `into_sorted_vec`
  gives sorted order. `drain_sorted`, `into_iter_sorted` and `pop_if` are nightly-only in 1.100.

## What they allocate: measured

The program counts allocator calls around each operation. It ran on the Rust Playground
(stable 1.100.1, debug and release builds give the same counts), clean under Clippy, and under
Miri with Stacked Borrows and Tree Borrows with the smaller sizes it selects under `cfg(miri)`.

```rust
use std::alloc::{GlobalAlloc, Layout, System};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Counts the calls that obtain memory: `alloc`, `alloc_zeroed` and `realloc`.
struct Counting;

static CALLS: AtomicUsize = AtomicUsize::new(0);

// SAFETY: every method forwards its arguments unchanged to `System`, which upholds the
// `GlobalAlloc` contract; the counter never touches the memory handed out.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        CALLS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: the caller upholds the contract of `alloc` for `layout`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        CALLS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: the caller upholds the contract of `alloc_zeroed` for `layout`.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        CALLS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: the caller upholds the contract of `realloc`.
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` was returned by `System` for `layout` (the caller's contract).
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

/// Runs `work` and returns its result with the number of allocator calls it made.
fn counted<R>(work: impl FnOnce() -> R) -> (R, usize) {
    let before = CALLS.load(Ordering::Relaxed);
    let result = work();
    (result, CALLS.load(Ordering::Relaxed) - before)
}

/// Removes the oldest key and inserts a new one, `rounds` times, keeping `live` keys.
fn churn(map: &mut HashMap<u64, u64>, live: u64, rounds: u64) {
    for key in 0..live {
        map.insert(key, key);
    }
    for key in live..live + rounds {
        map.remove(&(key - live));
        map.insert(key, key);
    }
}

/// Counts words without allocating for a word already present.
fn count_words(text: &str, counts: &mut HashMap<String, u32>) {
    for word in text.split_whitespace() {
        // `entry` takes an owned key, so `entry(word.to_owned())` would allocate on
        // every call. `get_mut` looks up with `&str` (through `Borrow<str>`).
        if let Some(count) = counts.get_mut(word) {
            *count += 1;
        } else {
            counts.insert(word.to_owned(), 1);
        }
    }
}

fn main() {
    let (rounds, peak) = if cfg!(miri) {
        (500, 50)
    } else {
        (200_000, 1_000)
    };

    // A capacity is a promise of room: no allocation while the length stays within it.
    let (mut ids, reserved) = counted(|| Vec::<u64>::with_capacity(peak));
    let ((), filled) = counted(|| ids.extend(0..peak as u64));
    assert_eq!((reserved, filled), (1, 0));

    // A bounded queue on a `VecDeque`: pop before push once it is full.
    let mut window = VecDeque::<u64>::with_capacity(64);
    let ((), cycled) = counted(|| {
        for tick in 0..rounds {
            if window.len() == 64 {
                window.pop_front();
            }
            window.push_back(tick);
        }
    });
    println!("VecDeque: {rounds} pushes at capacity 64: {cycled} allocations");

    // Key churn in a HashMap: removals leave tombstones, and the table cleans them up
    // either in place or by growing. Room for twice the live keys kept it in place here.
    let live = peak as u64;
    let mut exact = HashMap::with_capacity(peak);
    let ((), exact_calls) = counted(|| churn(&mut exact, live, rounds));
    let mut doubled = HashMap::with_capacity(2 * peak);
    let ((), doubled_calls) = counted(|| churn(&mut doubled, live, rounds));
    println!("HashMap churn, {live} live keys: with_capacity({peak}) -> {exact_calls} allocations");
    println!(
        "HashMap churn, {live} live keys: with_capacity({}) -> {doubled_calls}",
        2 * peak
    );

    // `clear` keeps the table for reuse.
    let ((), refilled) = counted(|| {
        doubled.clear();
        churn(&mut doubled, live, 0);
    });
    assert_eq!(refilled, 0);

    // BTreeMap has no capacity: nodes are allocated and freed as keys come and go.
    let (mut book, built) = counted(|| (0..live).map(|key| (key, key)).collect::<BTreeMap<_, _>>());
    let ((), moved) = counted(|| {
        for key in 0..live {
            book.remove(&key);
            book.insert(key + live, key);
        }
    });
    println!("BTreeMap: {live} inserts -> {built} allocations, {live} moves -> {moved}");

    // An ordered query a hash map cannot answer: the best price at or below a limit.
    let levels = BTreeMap::from([(9_950, "a"), (10_000, "b"), (10_025, "c")]);
    assert_eq!(levels.range(..=10_010).next_back(), Some((&10_000, &"b")));
    assert_eq!(levels.first_key_value(), Some((&9_950, &"a")));

    // A min-heap of deadlines: `Reverse` flips the order of the max-heap.
    let mut timers = BinaryHeap::with_capacity(8);
    for (deadline, id) in [(30_u64, 'c'), (10, 'a'), (20, 'b')] {
        timers.push(Reverse((deadline, id)));
    }
    assert_eq!(timers.peek(), Some(&Reverse((10, 'a'))));
    let fired: Vec<char> = std::iter::from_fn(|| timers.pop().map(|Reverse((_, id))| id)).collect();
    assert_eq!(fired, ['a', 'b', 'c']);

    // A lookup by `&str` in a map of `String` keys allocates nothing for a known word.
    let mut counts = HashMap::with_capacity(16);
    count_words("buy sell buy", &mut counts);
    let ((), repeat) = counted(|| count_words("buy sell buy sell", &mut counts));
    assert_eq!((counts["buy"], counts["sell"], repeat), (4, 3, 0));

    // Two values of one map borrowed mutably at once (Rust 1.86); panics if keys repeat.
    let mut balances = HashMap::from([("alice", 100_i64), ("bob", 5)]);
    if let [Some(from), Some(to)] = balances.get_disjoint_mut(["alice", "bob"]) {
        *from -= 40;
        *to += 40;
    }
    assert_eq!((balances["alice"], balances["bob"]), (60, 45));
}
```

Output on stable 1.100.1, debug and release alike:

```text
VecDeque: 200000 pushes at capacity 64: 0 allocations
HashMap churn, 1000 live keys: with_capacity(1000) -> 1 allocations
HashMap churn, 1000 live keys: with_capacity(2000) -> 0
BTreeMap: 1000 inserts -> 94 allocations, 1000 moves -> 166
```

What it shows:

- **`with_capacity` covers growth, not churn, in a `HashMap`.** The documentation promises room
  for `capacity` elements. Removing a key can leave a "deleted" marker that still uses up the
  table's room; when the room runs out, hashbrown 0.17.1 rehashes in place if the live keys fit
  in half of the table's usable slots, and otherwise allocates a larger table (`reserve_rehash`
  in its `raw.rs`). A map asked for 1,000 slots holds 1,792 (2,048 buckets, seven eighths
  usable), so 1,000 live keys are more than half and the churn reallocated once. Reserving twice
  the peak live count kept it at zero. This is implementation behaviour: prove it for your key
  pattern with a counting allocator, and expect `capacity()` to move during churn without any
  allocation (it reports the room left plus the live keys).
- **A `VecDeque` used as a bounded ring does not allocate** once it has the capacity
  (measured; the documentation states no such promise for `VecDeque`).
- **`BTreeMap` allocates nodes as keys come and go**: 166 allocator calls for 1,000
  remove-and-insert pairs here. A sorted `collect` builds full nodes in bulk, which is why it
  needed fewer calls than the same keys inserted in churn.

## Hashing: the default and when to change it

- **The default.** `HashMap::new` uses `RandomState`, whose hasher is "currently SipHash 1-3"
  and "subject to change"; keys are random per thread at first use, and each new `RandomState`
  on that thread gets the next key (source 1.100.1). The documentation's own words: competitive
  for medium keys, outperformed by other algorithms for small keys such as integers and for
  large keys, which in turn do not protect against HashDoS. `DefaultHasher`'s output "should
  not be relied upon over releases": never persist it or send it over the wire.
- **When to change it.** Only when the keys cannot be chosen by an attacker (internal ids,
  instrument indexes assigned at start-up) and a profile shows hashing cost. Then pick a
  `BuildHasher` per map: `HashMap::with_hasher` or `with_capacity_and_hasher`, or a type alias.
- **The candidates, with what their own documentation says** (versions as of 2026-12-07):
  - `rustc-hash` 2.1: `FxHasher`, "a speedy, non-cryptographic hashing algorithm used by
    rustc"; its docs say the compiler is "not really worried about DOS attempts".
  - `foldhash` 0.2: "fast, non-cryptographic, minimally DoS-resistant"; not for persistent
    formats or anything security-related. hashbrown 0.17 uses it by default.
  - `ahash` 0.8: uses AES instructions when available; its output differs between machines and
    versions.
- **A weak hasher fails by getting slow, not by breaking memory safety**: chosen collisions
  turn constant-time lookups into long probe sequences. Even a broken `Hash`/`Eq` pair or a key
  mutated in place is, per the `HashMap` documentation, a logic error whose effects stay inside
  the map (wrong results, panics, non-termination), never undefined behaviour.
- **Integer identifiers that are dense** do not need hashing at all: index a `Vec` with them.

## Looking up without allocating

- **`Borrow` lets an owned key be found by its borrowed form**: `HashMap<String, V>` answers
  `get(&str)`, `HashMap<Vec<u8>, V>` answers `get(&[u8])`. The `Borrow` documentation requires
  `Eq`, `Ord` and `Hash` to give the same results on both forms; a key type that hashes
  differently from its borrowed form breaks every lookup.
- **`entry` takes the key by value.** With `String` keys, `entry(word.to_owned())` allocates on
  every call, hit or miss. On a hot path use `get_mut` first and `insert` only on a miss (two
  hashes on a miss, no allocation on a hit), or intern the strings to integer ids at start-up.
  `hashbrown`'s `entry_ref` avoids the problem; std has no equivalent in 1.100.
- **`get_disjoint_mut`** (1.86, on slices and `HashMap`) returns several `&mut` at once. The
  slice version returns an `Err` for an out-of-range or repeated index; the `HashMap` version
  panics if two requested keys are equal. Both check for duplicates in O(n²) in the number of
  indices or keys.
- **A composite key** such as `(String, u32)` cannot be looked up by `(&str, u32)` through
  `Borrow`. Interning, or `indexmap`'s and `hashbrown`'s `Equivalent` trait, solves it.

## Ordered maps and priority queues

- `BTreeMap::range` (with any `RangeBounds`), `first_key_value` and `last_key_value` (1.66),
  `pop_first` and `pop_last` (1.66), `split_off` and `append` answer "best price at or below",
  "oldest timestamp", "everything between": queries a hash map cannot answer without a scan.
- `BinaryHeap<Reverse<T>>` is a min-heap. It has no decrease-key: push the new priority and
  skip stale entries when they surface (lazy deletion), or keep a generation number per item.
  `peek_mut` (1.12) changes the top in place and restores the heap when the guard drops.
- For a price ladder on a hot path, an array indexed by `price - base` over a bounded band is
  O(1) per level and contiguous; `references/low-latency-architecture.md` builds one.

## Bulk operations that avoid a second pass

- `retain` and `retain_mut` (1.61) filter in place; `extract_if` returns the removed items
  lazily (`Vec` 1.87, `HashMap` 1.88, `BTreeMap` 1.91); `drain(range)` moves a range out;
  `dedup` removes only adjacent duplicates (sort first).
- `sort_unstable` is in place and does not allocate; `sort` (stable) allocates auxiliary
  memory for medium and long slices (up to `len`, then clamped to `len / 2`, as documented for
  1.100). `select_nth_unstable` finds the k-th element in O(n) without allocating, which is
  what a median or a percentile over a window needs. Floating-point keys sort with
  `f64::total_cmp`.
- `binary_search` and `partition_point` (1.52) search sorted slices in O(log n) without a tree.

## Crates beyond std

| Need | Crate (version on 2026-12-07) | What its documentation says |
|---|---|---|
| A map that iterates in insertion order | `indexmap` 2.14 | Order "independent of the hash values"; `swap_remove` O(1) average, `shift_remove` O(n); plain `remove` is deprecated because it disturbs the order |
| Pre-allocated storage with reusable keys | `slab` 0.4 | Returns a key on insert; keys are reused after removal |
| A faster hasher for trusted keys | `rustc-hash` 2, `foldhash` 0.2, `ahash` 0.8 | See above |
| The table behind std's map, with extra API | `hashbrown` 0.17 | foldhash by default; `entry_ref` |
| Inline storage for small collections | `smallvec`, `arrayvec` | The trade is in `.claude/skills/rust-memory-allocators/references/preallocation.md` |

Concurrent maps and queues are in `.claude/skills/rust-lock-free-concurrency/SKILL.md`.

## On a hot path

1. Size every collection at start-up for the peak, and a `HashMap` with churn for twice the
   live keys; prove the steady state allocation-free with a counting allocator in a test.
2. Prefer contiguous storage: `Vec` and slices, a `VecDeque` ring, an array over a bounded key
   range. A `BTreeMap` or `LinkedList` costs an allocation per node and a pointer chase per step.
3. Look up with borrowed keys; never build a `String` to ask a question.
4. Do not iterate a `HashMap` where order or time per element matters: hashbrown's iterator
   steps through the control bytes of every bucket, empty or not, so the walk's time follows
   the capacity rather than the length, and its order changes between maps.
5. Measure with the workload's key distribution: `perf stat -e cache-misses,branch-misses` and
   a Criterion benchmark (`.claude/skills/rust-debugging-profiling-observability/references/benchmarking.md`).
   No hasher or collection is faster in general; the documentation's statements above are the
   only general claims available.
