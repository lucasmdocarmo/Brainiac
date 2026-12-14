# Keeping messaging and storage clients off the hot thread

Every client in this skill does, on the calling thread, some of the things a latency-critical
thread must not do. This file is the pattern that keeps them away from it: fixed-size records
through a preallocated bounded queue, a decided answer for "full", and an I/O thread that
batches. Checked on 2026-11-30 against the standard library source at tag 1.100.1
(`library/std/src/sync/mpmc/array.rs`, `waker.rs`, `context.rs`,
`sys/sync/thread_parking/`), docs.rs tokio 1.54.1 (`sync::mpsc`, "Allocation behavior"),
and the client documentation cited in each row. The program was built and run on the Rust
Playground (stable 1.100.1, tokio 1.54.1), is clean under Clippy and rustfmt, and is clean
under Miri with Stacked Borrows and with Tree Borrows (with the smaller sizes it selects
under `cfg(miri)`).

Lock-free rings and their crates are in
`.claude/skills/rust-lock-free-concurrency/SKILL.md`; async channels and back-pressure in
Tokio are in `.claude/skills/rust-async-io-networking/references/tokio-runtime.md`.

## 1. What the clients do on the calling thread

| Client call | What happens on the caller | Source |
|---|---|---|
| `rdkafka` `BaseProducer::send` | Builds a `CString` of the topic name (an allocation per call), then `rd_kafka_producev` with `RD_KAFKA_MSG_F_COPY`, so librdkafka copies key and payload into its own buffer. Returns `QueueFull` when the producer queue is full | rust-rdkafka 0.40.0 `src/producer/base_producer.rs`; module docs |
| `rdkafka` `FutureProducer::send` | The same, plus a future per message; while the queue is full it retries until `queue_timeout` | docs.rs rdkafka 0.40.0 |
| `redis` `MultiplexedConnection` command | Encodes the command, hands it to the connection's driver task, awaits the reply (a network round trip) | docs.rs redis 1.8.3 |
| `tokio-postgres` query | Encodes, sends, awaits rows; three round trips when given a `&str` instead of a prepared `Statement` | docs.rs tokio-postgres 0.7.18 |
| RocksDB `put` | May sleep (about 1 ms per write during a slowdown) or block indefinitely during a write stall, unless `no_slowdown` is set | RocksDB wiki "Write Stalls"; docs.rs rocksdb 0.25.0 |
| ZeroMQ `PUSH` send at the high-water mark | Blocks ("messages are not discarded") | `zmq_socket(3)` |
| Any serde encoder | Allocates for owned output (`String`, `Vec`, `encode_to_vec`) | `serde-and-json.md` |

None of that belongs on a thread whose job is to react to a market data packet in
microseconds. The thread that owns the decision writes a record and moves on.

## 2. The pattern

```
hot thread                    bounded, preallocated              I/O thread or task
decide -> write Copy record --> queue of fixed-size records --> batch by size or linger
          on full: drop+count                                    encode, call the client
```

- **Fixed-size `Copy` records.** No `String`, no `Vec`, no `Box` in the record: symbols as
  `[u8; N]` or an interned id, prices as integers. Moving a record through the queue then
  copies bytes and allocates nothing. Encoding to the wire format happens on the I/O side.
- **A queue that allocates once.** The standard library's bounded channel
  (`std::sync::mpsc::sync_channel(n)` with `n > 0`) is "based on a preallocated array"
  (`mpmc/array.rs`): measured below, 0 allocations while filling 4 096 slots. Tokio's
  bounded `mpsc` stores messages in linked blocks of 32 (its documentation, "Allocation
  behavior"): measured below, 127 allocations while filling 4 096 slots. A lock-free ring
  (`rtrb` for one producer and one consumer) allocates once and never takes a lock.
- **A decided answer for "full".** On the hot thread: drop and count (shown), overwrite the
  oldest (a ring that keeps the latest), or keep only the latest value per key (conflation).
  Blocking belongs only to threads that may wait.
- **Batching on the I/O side.** Wait for the first record, then collect until the batch is
  full or a linger deadline passes. That is the model librdkafka exposes as `linger.ms` and
  `batch.size` (`kafka.md`), and the shape of a Redis pipeline, a PostgreSQL pipeline or
  COPY, and a ClickHouse insert.
- **The wake-up is a cost too.** When the consumer is blocked in `recv`, a successful send
  on the standard channel notifies it: `SyncWaker::notify` takes a mutex and unparks the
  thread (`mpmc/waker.rs`, `context.rs`), and on Linux unparking a parked thread is a
  `futex` wake system call (`thread_parking/futex.rs`). The sending thread pays it. If the
  hot thread must not make system calls, let the consumer poll instead (a spinning or
  timer-driven drain of a ring) so that sends never wake anyone.

## 3. A measured hand-off

```rust
//! Keeping a messaging client off the hot thread. The hot thread writes fixed-size
//! records into a bounded queue and counts what it had to drop; an I/O thread batches
//! by size or by a linger deadline, as a Kafka producer does, and hands each batch to
//! the client. A thread-local allocation counter shows what each queue costs the
//! sending thread.
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::mpsc::{self, RecvTimeoutError, TrySendError};
use std::thread;
use std::time::{Duration, Instant};

struct Counting;

thread_local! {
    static THREAD_ALLOCATIONS: Cell<u64> = const { Cell::new(0) };
}

// SAFETY: every method forwards to `System` with the arguments it received. The
// thread-local counter is const-initialised and has no destructor, so touching it
// cannot allocate or re-enter the allocator.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // `try_with` fails only while the thread is tearing down its locals; an
        // allocation made then is not counted, which a counter may accept.
        let _ = THREAD_ALLOCATIONS.try_with(|c| c.set(c.get() + 1));
        // SAFETY: the caller upholds `alloc`'s contract; it is passed on unchanged.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` was returned by `System` for this `layout`.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // Not counted during thread teardown, as in `alloc`.
        let _ = THREAD_ALLOCATIONS.try_with(|c| c.set(c.get() + 1));
        // SAFETY: the caller upholds `realloc`'s contract; it is passed on unchanged.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

fn thread_allocations() -> u64 {
    THREAD_ALLOCATIONS.with(Cell::get)
}

/// A fixed-size record: `Copy`, no heap data, so moving it through a queue moves bytes.
#[derive(Clone, Copy)]
struct Tick {
    seq: u64,
    price: i64,
    qty: u32,
    symbol: [u8; 8],
}

// Miri interprets every instruction: smaller sizes there, the same code paths.
const CAPACITY: usize = if cfg!(miri) { 64 } else { 4096 };

/// Allocations made by the sending thread while it fills each queue to capacity.
fn allocations_while_filling() {
    let (tx, rx) = mpsc::sync_channel::<Tick>(CAPACITY);
    let tick = Tick {
        seq: 0,
        price: 0,
        qty: 0,
        symbol: *b"EURUSD\0\0",
    };
    let before = thread_allocations();
    for seq in 0..CAPACITY as u64 {
        tx.try_send(Tick { seq, ..tick })
            .expect("capacity not reached");
    }
    let std_allocs = thread_allocations() - before;
    assert!(matches!(tx.try_send(tick), Err(TrySendError::Full(_))));
    drop(rx);

    let (tx, rx) = tokio::sync::mpsc::channel::<Tick>(CAPACITY);
    let before = thread_allocations();
    for seq in 0..CAPACITY as u64 {
        tx.try_send(Tick { seq, ..tick })
            .expect("capacity not reached");
    }
    let tokio_allocs = thread_allocations() - before;
    drop(rx);

    println!(
        "filling {CAPACITY} slots: std sync_channel {std_allocs} allocations, tokio mpsc {tokio_allocs}"
    );
}

/// Stand-in for a client call that sends one batch (a produce request, a pipeline).
struct Client {
    batches: u64,
    records: u64,
    largest: usize,
    checksum: u64,
}

/// What the client would encode, reduced to a number so the test can compare.
fn digest(t: &Tick) -> u64 {
    t.seq ^ t.price.cast_unsigned() ^ u64::from(t.qty) ^ u64::from(t.symbol[0])
}

impl Client {
    fn send_batch(&mut self, batch: &[Tick]) {
        self.batches += 1;
        self.records += batch.len() as u64;
        self.largest = self.largest.max(batch.len());
        for t in batch {
            self.checksum = self.checksum.wrapping_add(digest(t));
        }
    }
}

/// The I/O thread: wait for the first record, then collect until the batch is full
/// or the linger time since that first record has passed.
fn io_thread(rx: mpsc::Receiver<Tick>, max_batch: usize, linger: Duration) -> Client {
    let mut client = Client {
        batches: 0,
        records: 0,
        largest: 0,
        checksum: 0,
    };
    let mut batch: Vec<Tick> = Vec::with_capacity(max_batch);
    while let Ok(first) = rx.recv() {
        batch.push(first);
        let deadline = Instant::now() + linger;
        while batch.len() < max_batch {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            match rx.recv_timeout(deadline - now) {
                Ok(t) => batch.push(t),
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        client.send_batch(&batch);
        batch.clear(); // keeps the capacity: no allocation per batch
    }
    client
}

fn main() {
    allocations_while_filling();

    let (tx, rx) = mpsc::sync_channel::<Tick>(CAPACITY);
    let io = thread::spawn(move || io_thread(rx, 512, Duration::from_millis(2)));

    // The hot thread: produce in bursts, never block, count what does not fit.
    let produced: u64 = if cfg!(miri) { 600 } else { 120_000 };
    let mut dropped = 0_u64;
    let mut expected = 0_u64;
    let before = thread_allocations();
    for seq in 0..produced {
        let tick = Tick {
            seq,
            price: 108_512 + (seq % 7).cast_signed(),
            qty: 1,
            symbol: *b"EURUSD\0\0",
        };
        match tx.try_send(tick) {
            Ok(()) => expected = expected.wrapping_add(digest(&tick)),
            Err(TrySendError::Full(_)) => dropped += 1,
            Err(TrySendError::Disconnected(_)) => {
                unreachable!("the I/O thread outlives the sender")
            }
        }
        if seq % 6_000 == 5_999 {
            thread::sleep(Duration::from_millis(2)); // a quiet period between bursts
        }
    }
    let hot_allocs = thread_allocations() - before;
    drop(tx);
    let client = io.join().expect("I/O thread panicked");

    assert_eq!(client.records + dropped, produced);
    assert_eq!(client.checksum, expected);
    println!(
        "produced {produced}, delivered {} in {} batches (largest {}), dropped {dropped}; hot-thread allocations {hot_allocs}",
        client.records, client.batches, client.largest
    );
}
```

One run on the Playground (a shared virtual machine; the drop count depends on scheduling):

```
filling 4096 slots: std sync_channel 0 allocations, tokio mpsc 127
produced 120000, delivered 120000 in 235 batches (largest 512), dropped 0; hot-thread allocations 0
```

A release build of the same program produced faster than the consumer drained in some
bursts and reported about 19 000 drops in one run: the queue bound and the drop counter
did their job, and the hot thread still allocated nothing. Size the queue for the largest
burst the consumer cannot absorb, and alert on the drop counter.

## 4. Rules

1. **The hot thread never calls a client.** Not a producer, not a cache, not a database,
   not a logger that writes. It writes a record into a preallocated queue.
2. **Every queue is bounded and every drop is counted** and exported as a metric.
3. **Records are fixed size and `Copy`.** Encoding, compression and allocation happen on the
   I/O side.
4. **Batch on the I/O side** by size and by time; record the batch-size distribution.
5. **Timestamp the record when it is created** and record enqueue-to-send latency at the I/O
   side, as a histogram (`measuring-and-review.md`).
6. **Know what the send does to the consumer**: a wake-up system call, a lock, an
   allocation. Measure it with the allocation counter above and with `perf trace` or
   `strace -f` on the hot thread (the user runs these;
   `.claude/skills/rust-async-io-networking/references/measuring-and-review.md`).
7. **If the I/O side is async**, the hot thread can still use a std or lock-free queue; a
   task drains it on a short interval or after a notification. Tokio's `try_send` works from
   any thread, but allocates per 32 messages as shown and wakes the receiving task.

## Sources

- Rust standard library source, tag 1.100.1: `library/std/src/sync/mpmc/array.rs` ("Bounded
  channel based on a preallocated array"), `mpmc/waker.rs` (`SyncWaker::notify`),
  `mpmc/context.rs` (`Context::unpark`), `sys/sync/thread_parking/mod.rs` and `futex.rs`.
- docs.rs tokio 1.54.1, `tokio::sync::mpsc` ("Allocation behavior").
- rust-rdkafka 0.40.0 source and docs.rs (`producer` module, `BaseProducer`,
  `FutureProducer`); docs.rs redis 1.8.3 (`aio::MultiplexedConnection`); docs.rs
  tokio-postgres 0.7.19 (`Client::query_typed`); RocksDB wiki "Write Stalls" and docs.rs
  rocksdb 0.25.0 (`WriteOptions`); api.zeromq.org `zmq_socket`.
