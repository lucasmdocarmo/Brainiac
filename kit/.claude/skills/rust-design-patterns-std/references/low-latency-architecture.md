# Architecture for low-latency services in Rust

How to lay out a latency-critical service so that ownership does the synchronisation: one
thread owns each piece of state, bounded queues carry small `Copy` messages between threads,
nothing on the critical path allocates, locks or enters the kernel, and the claim is proven by
a test. A complete feed handler and order book, compiled and measured, closes the file.

This file is about the shape of the program. The mechanisms it relies on are elsewhere in the
kit: queues and memory ordering in `.claude/skills/rust-lock-free-concurrency/SKILL.md`,
thread placement and timers on Linux in
`.claude/skills/rust-embedded-os-systems/references/linux-threads-and-timers.md`, async
thread-per-core runtimes and kernel bypass in
`.claude/skills/rust-async-io-networking/references/thread-per-core-and-io-uring.md`, wire
decoding in `.claude/skills/rust-async-io-networking/references/protocols-and-codecs.md`,
allocation in `.claude/skills/rust-memory-allocators/SKILL.md`, measurement in
`.claude/skills/rust-debugging-profiling-observability/references/latency-measurement.md`,
and the latency budget and tail discipline in
`.claude/skills/advanced-rust-engineering/references/low-latency-and-tail.md`.

## The shape

```text
 network ──► [feed thread] ──SPSC──► [book thread] ──SPSC──► [strategy thread] ──SPSC──► [gateway]
               decode, sequence       owns the book          owns positions
               check, gap recovery          │                       │
                                            └──── SPSC ───► [logging / persistence / metrics thread]
```

- **One owner per piece of state.** The book thread owns the order book; nothing else reads it
  directly. Other threads receive copies of what they need (best prices, fills) as messages.
  Ownership replaces locks: there is nothing to contend for and nothing to poison.
- **Partition, then replicate.** Split state by key (instrument, account, shard) so each
  partition has one owner, and run one pipeline per partition or per core.
- **Messages are small, `Copy`, fixed-size.** No heap pointers, so sending one is a memory copy
  of a few dozen bytes and the receiver owns it outright. Assert the size at compile time
  (`const _: () = assert!(size_of::<Event>() <= 32);` in the example).
- **Every queue is bounded and preallocated**, and what "full" means is decided in advance per
  queue: back-pressure (spin and count) where dropping would corrupt state, as between feed and
  book; drop and count where data is advisory, as for metrics and logs.
- **Slow work leaves the critical path**: logging, persistence, metrics, anything that formats
  text or calls the kernel runs on its own thread, fed by a queue
  (`.claude/skills/rust-data-messaging/references/off-the-hot-thread.md`).

## Why not `Arc<Mutex<State>>`

It works, and on a hot path it costs in ways ownership does not:

- every access is an atomic read-modify-write on the lock word, and the `Arc` clone and drop
  that often accompany it are two more on another shared line;
- under contention the waiter sleeps in the kernel (`futex` on Linux) and is woken by another
  thread's system call, which is where the tail comes from;
- a second lock brings lock ordering, and a panic while holding one poisons it;
- the critical section tends to grow over time, and with it every other thread's wait.

Use a lock where contention is rare and latency is not the requirement (configuration reload,
statistics read once a second); there, it is the simplest correct choice. For read-mostly data
on the hot path, publish immutable snapshots (`Arc` swapped at low rate, read through a
reference held for one message) instead.

## Thread placement and waiting

- **Thread-per-core**: pin each critical thread to its own core, keep other work off those
  cores, and size every structure per thread. Pinning, isolation and scheduling policy are host
  settings the user owns (`.claude/rules/rust/hot-path.md`); the embedded-OS skill has the code.
- **Poll or park.** A consumer that blocks (`recv`) sleeps in the kernel and pays a wake-up per
  burst; one that polls (`try_recv` with `std::hint::spin_loop`) never sleeps but burns its
  core. Poll on cores reserved for it; park everywhere else. A std channel also allocates on a
  thread's first blocking wait (measured in `references/time-threads-sync.md`), so a polling
  consumer, as in the example, avoids that too.
- **Std channel or a dedicated ring.** `std::sync::mpsc::sync_channel` is preallocated and
  allocation-free in steady state, and is a sound baseline. A single-producer single-consumer
  ring with cached indices (`rtrb` 0.4, or the one built and proven in
  `.claude/skills/rust-lock-free-concurrency/references/queues.md`) does less work per message;
  measure both on the target before choosing.

## Hot and cold data

- **Keep what the hot loop touches together and small**: in the example a price level is a
  `u64` quantity and two `Option<u32>` links, stored in one array per side, and an order slot
  holds only what matching needs (side, price, quantity, links); check such sizes with
  `size_of` assertions, since the default representation promises no layout.
- **Move rarely used data out**: client ids, text, timestamps for audit go in a parallel `Vec`
  indexed by the same slot number, or to the logging thread, so they do not dilute the cache
  lines of the hot array.
- **Rare, large cases behind a `Box`**, so an `enum` stays small (Clippy's `large_enum_variant`).
- **Cold code out of line**: error and recovery paths in separate functions; `#[cold]` and
  `std::hint::cold_path` only after a measurement shows they help
  (`.claude/skills/rust-compiler-codegen-build/SKILL.md`).
- **Integers for prices and quantities**, in ticks and lots: exact, cheap to compare and hash,
  no rounding modes.

## Order book: choosing the structures

| Need | Choice in the example | Alternatives and their cost |
|---|---|---|
| Price levels | An array per side indexed by `price - base` over a fixed band | `BTreeMap<Price, Level>`: ordered, unbounded, but a node allocation and a pointer chase per level (`references/collections.md` measured its allocations); a sorted `Vec`: insertion shifts |
| Orders | A slab: a preallocated `Vec` of slots plus a free list of indices | `HashMap<OrderId, Order>`: one hash per access and churn behaviour to manage; `slab` 0.4 is the crate form of the same idea |
| External id to slot | `HashMap<u64, u32>` with capacity for twice the live orders | Capacity for exactly the live orders reallocated under churn (`references/collections.md`); an array when ids are dense |
| Time priority within a level | A doubly linked FIFO through slot indices (`prev`, `next`) | `VecDeque` per level: O(1) at the ends but O(n) removal from the middle (a cancel) |
| Best bid and ask | Kept up to date; on emptying the best level, scan to the next non-empty one | A scan over the band is bounded by the band, not by the number of orders |
| Full book | Reject the order and count it | Growing would allocate on the hot path |

The band and the slab size are configuration, sized from the venue's limits and checked at
start-up; an order outside them is rejected, never silently dropped.

## Feed handler: rules

- **Decode from the receive buffer with no index that can panic**: `split_first_chunk::<N>()`
  returns `None` on a short buffer; every field is read with `from_le_bytes` (or `be`, per the
  protocol) into a typed, `Copy` event.
- **Check the sequence number on every message.** A gap means lost state: stop applying, recover
  (snapshot, retransmission request, or the A/B feed), then resume. Never skip a gap silently.
- **Never drop an event that the book needs**; spin on a full queue and count the waits, and
  treat a rising count as an alarm that the book thread cannot keep up.

## The example: feed handler and order book on two threads

The feed thread generates wire messages (a deterministic stand-in for the network), decodes
them, checks sequence numbers and hands `Copy` events to the book thread through a preallocated
`sync_channel`. The book thread polls, owns the book outright and applies every event. A
per-thread counting allocator proves that the book thread allocates nothing after building its
structures. At the end, totals and best prices are compared with the feed's independent record
of live orders.

Built and run on the Rust Playground (stable 1.100.1) in debug and release with 400,000
messages: both runs printed `book thread, after start-up: 0 allocations`, and the totals and
best prices matched. Clean under Clippy and rustfmt; clean under Miri with Stacked Borrows and
Tree Borrows with the smaller sizes the program selects under `cfg(miri)`. How often the feed
waited on a full queue depends on scheduling (0 in one debug run, 6,947 in one release run).

```rust
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::collections::HashMap;
use std::hint;
use std::sync::mpsc::{self, Receiver, TryRecvError, TrySendError};
use std::thread;

// ---- Test scaffolding: count allocator calls per thread.

thread_local! {
    static CALLS: Cell<u64> = const { Cell::new(0) };
}

fn note_call() {
    // `try_with` fails only while this thread's locals are being destroyed; a call missed
    // then does not matter here, and a panic inside the allocator is undefined behaviour.
    let _ = CALLS.try_with(|calls| calls.set(calls.get() + 1));
}

fn calls_on_this_thread() -> u64 {
    CALLS.with(Cell::get)
}

struct Counting;

// SAFETY: every method forwards its arguments unchanged to `System`, which upholds the
// `GlobalAlloc` contract; the counter is a thread-local `Cell` and never allocates.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note_call();
        // SAFETY: the caller upholds the contract of `alloc` for `layout`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        note_call();
        // SAFETY: the caller upholds the contract of `alloc_zeroed` for `layout`.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        note_call();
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

// ---- Wire format: 26 bytes, little-endian: seq u64, kind u8, side u8, price u32,
// quantity u32, order id u64. Kinds: 1 add, 2 cancel, 3 execute.

const MESSAGE_LEN: usize = 26;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Bid,
    Ask,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Add { side: Side, price: u32, qty: u32 },
    Cancel,
    Execute { qty: u32 },
}

/// What crosses the thread boundary: small, `Copy`, no heap pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Event {
    seq: u64,
    order_id: u64,
    action: Action,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DecodeError {
    Short,
    Kind(u8),
    Side(u8),
}

/// Takes fixed-size fields from the front of a buffer, with no index that can panic.
struct Fields<'a>(&'a [u8]);

impl Fields<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], DecodeError> {
        let (field, rest) = self.0.split_first_chunk::<N>().ok_or(DecodeError::Short)?;
        self.0 = rest;
        Ok(*field)
    }
}

fn decode(bytes: &[u8]) -> Result<Event, DecodeError> {
    let mut fields = Fields(bytes);
    let seq = u64::from_le_bytes(fields.take()?);
    let [kind] = fields.take()?;
    let [side] = fields.take()?;
    let price = u32::from_le_bytes(fields.take()?);
    let qty = u32::from_le_bytes(fields.take()?);
    let order_id = u64::from_le_bytes(fields.take()?);
    let action = match kind {
        1 => {
            let side = match side {
                0 => Side::Bid,
                1 => Side::Ask,
                other => return Err(DecodeError::Side(other)),
            };
            Action::Add { side, price, qty }
        }
        2 => Action::Cancel,
        3 => Action::Execute { qty },
        other => return Err(DecodeError::Kind(other)),
    };
    Ok(Event {
        seq,
        order_id,
        action,
    })
}

fn encode(event: &Event, out: &mut [u8; MESSAGE_LEN]) {
    let (kind, side, price, qty) = match event.action {
        Action::Add { side, price, qty } => (1, u8::from(side == Side::Ask), price, qty),
        Action::Cancel => (2, 0, 0, 0),
        Action::Execute { qty } => (3, 0, 0, qty),
    };
    let mut parts = out.as_mut_slice();
    for field in [
        &event.seq.to_le_bytes()[..],
        &[kind, side],
        &price.to_le_bytes(),
        &qty.to_le_bytes(),
        &event.order_id.to_le_bytes(),
    ] {
        let (head, tail) = parts.split_at_mut(field.len());
        head.copy_from_slice(field);
        parts = tail;
    }
}

// ---- The book: price levels in an array over a fixed band, orders in a slab with a
// free list, a FIFO per level through slab indices. Sized at start-up; no growth after.

#[derive(Clone, Copy, Default)]
struct Level {
    qty: u64,
    head: Option<u32>,
    tail: Option<u32>,
}

#[derive(Clone, Copy)]
struct Slot {
    side: Side,
    price: u32,
    qty: u32,
    prev: Option<u32>,
    next: Option<u32>,
}

struct Book {
    base: u32,
    bids: Vec<Level>,
    asks: Vec<Level>,
    slots: Vec<Slot>,
    free: Vec<u32>,
    by_id: HashMap<u64, u32>,
    best_bid: Option<u32>,
    best_ask: Option<u32>,
    rejected: u64,
}

impl Book {
    fn new(base: u32, band: u32, max_orders: u32) -> Self {
        let levels = vec![Level::default(); band as usize];
        let empty = Slot {
            side: Side::Bid,
            price: 0,
            qty: 0,
            prev: None,
            next: None,
        };
        Self {
            base,
            bids: levels.clone(),
            asks: levels,
            slots: vec![empty; max_orders as usize],
            free: (0..max_orders).rev().collect(),
            // Twice the live orders: id churn then stays inside the table (see collections.md).
            by_id: HashMap::with_capacity(2 * max_orders as usize),
            best_bid: None,
            best_ask: None,
            rejected: 0,
        }
    }

    fn level_mut(&mut self, side: Side, price: u32) -> Option<&mut Level> {
        let index = usize::try_from(price.checked_sub(self.base)?).ok()?;
        match side {
            Side::Bid => self.bids.get_mut(index),
            Side::Ask => self.asks.get_mut(index),
        }
    }

    fn apply(&mut self, event: Event) {
        let applied = match event.action {
            Action::Add { side, price, qty } => self.add(event.order_id, side, price, qty),
            Action::Cancel => self.reduce(event.order_id, u32::MAX),
            Action::Execute { qty } => self.reduce(event.order_id, qty),
        };
        if applied.is_none() {
            self.rejected += 1;
        }
    }

    fn add(&mut self, order_id: u64, side: Side, price: u32, qty: u32) -> Option<()> {
        if qty == 0 || self.by_id.contains_key(&order_id) {
            return None;
        }
        self.level_mut(side, price)?; // inside the band
        let index = self.free.pop()?; // full: reject rather than grow
        let tail = self.level_mut(side, price)?.tail;
        *self.slots.get_mut(index as usize)? = Slot {
            side,
            price,
            qty,
            prev: tail,
            next: None,
        };
        if let Some(tail) = tail {
            self.slots.get_mut(tail as usize)?.next = Some(index);
        }
        let level = self.level_mut(side, price)?;
        level.head = level.head.or(Some(index));
        level.tail = Some(index);
        level.qty += u64::from(qty);
        self.by_id.insert(order_id, index);
        match side {
            Side::Bid => self.best_bid = self.best_bid.max(Some(price)),
            Side::Ask => self.best_ask = Some(self.best_ask.map_or(price, |best| best.min(price))),
        }
        Some(())
    }

    /// Takes up to `by` from an order and removes it when nothing is left.
    fn reduce(&mut self, order_id: u64, by: u32) -> Option<()> {
        let index = *self.by_id.get(&order_id)?;
        let slot = self.slots.get_mut(index as usize)?;
        let taken = slot.qty.min(by);
        slot.qty -= taken;
        let (side, price, left, prev, next) =
            (slot.side, slot.price, slot.qty, slot.prev, slot.next);
        let level = self.level_mut(side, price)?;
        level.qty -= u64::from(taken);
        if left > 0 {
            return Some(());
        }
        if level.head == Some(index) {
            level.head = next;
        }
        if level.tail == Some(index) {
            level.tail = prev;
        }
        let emptied = level.head.is_none();
        if let Some(prev) = prev {
            self.slots.get_mut(prev as usize)?.next = next;
        }
        if let Some(next) = next {
            self.slots.get_mut(next as usize)?.prev = prev;
        }
        self.by_id.remove(&order_id);
        self.free.push(index); // within the capacity reserved in `new`
        if emptied {
            self.refresh_best(side, price);
        }
        Some(())
    }

    /// After `price` emptied: if it was the best, walk to the next level that is not empty.
    fn refresh_best(&mut self, side: Side, price: u32) {
        let (levels, best) = match side {
            Side::Bid => (&self.bids, &mut self.best_bid),
            Side::Ask => (&self.asks, &mut self.best_ask),
        };
        if *best != Some(price) {
            return;
        }
        let start = (price - self.base) as usize;
        let found = match side {
            Side::Bid => levels
                .get(..start)
                .and_then(|below| below.iter().rposition(|l| l.qty > 0)),
            Side::Ask => levels
                .get(start + 1..)
                .and_then(|above| above.iter().position(|l| l.qty > 0))
                .map(|offset| start + 1 + offset),
        };
        *best = found
            .and_then(|index| u32::try_from(index).ok())
            .map(|index| self.base + index);
    }

    fn total(&self, side: Side) -> u64 {
        let levels = if side == Side::Bid {
            &self.bids
        } else {
            &self.asks
        };
        levels.iter().map(|level| level.qty).sum()
    }
}

// ---- The two threads.

/// A deterministic stand-in for the network: xorshift64.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

struct Expected {
    bid_total: u64,
    ask_total: u64,
    best_bid: Option<u32>,
    best_ask: Option<u32>,
}

const BASE: u32 = 10_000;
const BAND: u32 = 512;
const MAX_ORDERS: u32 = if cfg!(miri) { 256 } else { 4_096 };
/// Live orders the feed keeps before it starts cancelling; fewer under Miri.
const TARGET_LIVE: usize = if cfg!(miri) { 10 } else { 1_000 };

/// Feed side: builds wire messages, decodes them as a feed handler would, checks
/// sequence numbers and hands `Copy` events to the book thread.
fn feed(messages: u64, out: &mpsc::SyncSender<Event>) -> (Expected, u64) {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut live: HashMap<u64, (Side, u32, u32)> = HashMap::new();
    let mut ids: Vec<u64> = Vec::new();
    let mut wire = [0_u8; MESSAGE_LEN];
    let (mut next_seq, mut next_id, mut waits) = (1_u64, 1_u64, 0_u64);
    for _ in 0..messages {
        let roll = rng.next();
        let action = if ids.len() < TARGET_LIVE || roll.is_multiple_of(3) {
            let side = if roll & 4 == 0 { Side::Bid } else { Side::Ask };
            let offset = u32::try_from((roll >> 8) % 40).unwrap_or(0);
            let price = match side {
                Side::Bid => BASE + BAND / 2 - 1 - offset,
                Side::Ask => BASE + BAND / 2 + offset,
            };
            let qty = u32::try_from((roll >> 16) % 100 + 1).unwrap_or(1);
            (next_id, Action::Add { side, price, qty })
        } else {
            let pick = usize::try_from(roll >> 20).unwrap_or(0) % ids.len();
            let id = ids[pick];
            if roll & 8 == 0 {
                (id, Action::Cancel)
            } else {
                (id, Action::Execute { qty: 30 })
            }
        };
        let (order_id, action) = action;
        match action {
            Action::Add { side, price, qty } => {
                live.insert(order_id, (side, price, qty));
                ids.push(order_id);
                next_id += 1;
            }
            Action::Cancel | Action::Execute { .. } => {
                let remaining = match action {
                    Action::Execute { qty } => {
                        live.get(&order_id).map_or(0, |o| o.2.saturating_sub(qty))
                    }
                    _ => 0,
                };
                if remaining == 0 {
                    live.remove(&order_id);
                    if let Some(at) = ids.iter().position(|&id| id == order_id) {
                        ids.swap_remove(at);
                    }
                } else if let Some(order) = live.get_mut(&order_id) {
                    order.2 = remaining;
                }
            }
        }
        encode(
            &Event {
                seq: next_seq,
                order_id,
                action,
            },
            &mut wire,
        );
        next_seq += 1;

        // The feed handler proper: decode, check the sequence, hand off.
        let Ok(event) = decode(&wire) else { continue };
        if event.seq != next_seq - 1 {
            continue; // a gap would trigger recovery in a real handler
        }
        // Dropping an event would corrupt the book, so a full queue is waited out by
        // spinning (no system call) and counted: a real handler alarms on it.
        let mut pending = event;
        loop {
            match out.try_send(pending) {
                Ok(()) => break,
                Err(TrySendError::Full(back)) => {
                    waits += 1;
                    pending = back;
                    hint::spin_loop();
                }
                Err(TrySendError::Disconnected(_)) => return (expected_from(&live), waits),
            }
        }
    }
    (expected_from(&live), waits)
}

/// What the book should hold, computed from the feed's own record of live orders.
fn expected_from(live: &HashMap<u64, (Side, u32, u32)>) -> Expected {
    let mut expected = Expected {
        bid_total: 0,
        ask_total: 0,
        best_bid: None,
        best_ask: None,
    };
    for &(side, price, qty) in live.values() {
        match side {
            Side::Bid => {
                expected.bid_total += u64::from(qty);
                expected.best_bid = expected.best_bid.max(Some(price));
            }
            Side::Ask => {
                expected.ask_total += u64::from(qty);
                expected.best_ask = Some(expected.best_ask.map_or(price, |best| best.min(price)));
            }
        }
    }
    expected
}

/// Book side: owns the book outright; no lock, no shared state. It polls instead of
/// blocking, so it never sleeps in the kernel (and never takes the allocation a std
/// channel makes on a thread's first blocking wait). Returns the book and the allocator
/// calls made after it was built.
fn run_book(events: &Receiver<Event>) -> (Book, u64) {
    let mut book = Book::new(BASE, BAND, MAX_ORDERS);
    let built = calls_on_this_thread();
    loop {
        match events.try_recv() {
            Ok(event) => book.apply(event),
            Err(TryRecvError::Empty) => hint::spin_loop(),
            Err(TryRecvError::Disconnected) => break,
        }
    }
    (book, calls_on_this_thread() - built)
}

/// The size the hand-off copies per event; a layout change that grows it fails the build.
const _: () = assert!(size_of::<Event>() <= 32);

fn main() {
    let messages = if cfg!(miri) { 50 } else { 400_000 };
    // The queue's slots are allocated here, before either thread starts.
    let (sender, receiver) = mpsc::sync_channel::<Event>(1_024);
    let (book, steady_allocations) = thread::scope(|scope| {
        let book_thread = scope.spawn(move || run_book(&receiver));
        let (expected, waits) = feed(messages, &sender);
        drop(sender);
        let (book, allocations) = book_thread.join().expect("book thread panicked");
        assert_eq!(book.total(Side::Bid), expected.bid_total);
        assert_eq!(book.total(Side::Ask), expected.ask_total);
        assert_eq!(
            (book.best_bid, book.best_ask),
            (expected.best_bid, expected.best_ask)
        );
        println!("waits on a full queue: {waits}");
        (book, allocations)
    });
    assert_eq!(book.rejected, 0);
    assert_eq!(steady_allocations, 0);
    println!("book thread, after start-up: {steady_allocations} allocations");
}
```

What it demonstrates, and what it leaves out:

- **Zero allocations on the book thread after start-up**, including `HashMap` churn (capacity
  for twice the live orders), the slab's free list (reserved in `new`) and the channel (polled,
  never waited on).
- **No lock, no `Arc`, no shared mutable state**: the book thread owns `Book`; the only shared
  object is the channel.
- **No system call on the book thread in steady state** follows from the design (no blocking
  wait, no I/O, no allocation). The feed thread here also runs the message generator, whose
  bookkeeping (`live`, `ids`) allocates, so it is not a model of a production feed thread.
  Confirm it on the target with `strace -c -f` or `perf trace -s` around a run (Linux, run by
  the user).
- **Left out**: matching, a recovery path for gaps, thread pinning, and latency measurement. Add
  timestamps at receive and after apply, record them in an HDR histogram on a third thread, and
  report p50 to p99.99 and the maximum under an open-loop load
  (`.claude/skills/rust-debugging-profiling-observability/references/latency-measurement.md`).

## Proving it

| Claim | Evidence |
|---|---|
| No allocation on the hot thread after warm-up | A per-thread counting allocator in a test, as in the example (`.claude/skills/rust-memory-allocators/references/hidden-allocations.md`) |
| No system call in steady state | `strace -c -f`, `perf trace -s` |
| No contention or false sharing | `perf c2c` on the shared queue and counters; queue indices on separate cache lines |
| Correct state | Compare with an independent model (as the example does), property tests over generated event streams, Miri for any `unsafe` |
| Latency | HDR histograms per stage at production rate, open-loop, p99.99 and maximum, before and after each change |

## What this design costs

- **Cores**: a polling thread uses a whole core even when idle; on shared or power-limited
  machines, park instead and accept the wake-up latency.
- **Fixed limits**: preallocated bands, slabs and queues need sizes chosen up front, rejection
  paths, and monitoring of how close they run to full.
- **More threads, more queues**: each hand-off needs a bound, a full-queue policy and metrics.
- **Copies instead of sharing**: each consumer gets its own copy of the data it needs; with
  small `Copy` messages that is the point, with large ones it is a cost to measure.
