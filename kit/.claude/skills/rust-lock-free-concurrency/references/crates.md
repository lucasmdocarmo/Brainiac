# Crates to use instead of writing your own

A lock-free structure of your own costs a proof, a model test, Miri runs and review time for
every later change. Use a published crate unless a measurement shows it does not meet the
requirement. This file lists what each crate documents about itself. Versions, dates and
minimum Rust versions are from the crates.io API on 2026-11-27, re-checked on 2026-12-07;
behaviour is from docs.rs for the version named. "Playground" says whether the Rust Playground carries the crate, which is
what decided whether an example here could be compiled.

A dependency is a proposal, with its licence, maintenance state and transitive dependencies
checked by the repository's own process (`.claude/brainiac/BRAINIAC.md`).

## Queues and ring buffers

| Crate | Version (released), MSRV | Shape | What its documentation states | Playground |
|---|---|---|---|---|
| `rtrb` | 0.4.1 (2026-10-25), 1.38 | Bounded SPSC ring | "Realtime-safe": one buffer allocated at construction, nothing after; reads and writes are lock-free and wait-free and return at once; full and empty are errors; no blocking operation exists; chunk operations for several items per call | No |
| `ringbuf` | 0.6.0 (2026-10-30) | Bounded SPSC ring | Lock-free SPSC with direct access to the inner data; `HeapRb` (heap), `StaticRb` (inline array), `LocalRb` (single thread); slice and iterator operations for batches; caching endpoints avoid re-reading the other side's index | No |
| `crossbeam-queue` | 0.3.14 (2026-09-05), 1.60 | `ArrayQueue`: bounded MPMC. `SegQueue`: unbounded MPMC | `ArrayQueue` allocates its buffer at construction; a push to a full queue fails, and `force_push` overwrites the oldest element. `SegQueue` is a linked list of segments allocated as elements are pushed, and "somewhat slower" for that reason | Yes |
| `disruptor` | 4.4.0 (2026-08-08) | Disruptor pattern | Single-producer or multi-producer; events preallocated by a factory; consumers on managed threads (optionally pinned to cores) or driven by an event-polling API; batch publication; `BusySpin` and `BusySpinWithSpinLoopHint` wait strategies; a Disruptor cannot be restarted | No |
| `heapless` | 0.9.4 (2026-11-18), 1.88 | Fixed-capacity collections without an allocator, with SPSC and MPMC queues | For `no_std` and static storage. Named here as a pointer only; its queue documentation was not reviewed for this skill | Yes |

For a bounded SPSC hand-off between two pinned threads, `rtrb` is the default choice: its
documented guarantees are the ones a real-time path needs.

```rust
// not compiled: rtrb is not on the Playground. Calls checked against rtrb 0.4.1 on docs.rs.
use rtrb::{PopError, PushError, RingBuffer};

fn main() {
    // The only allocation. `producer` and `consumer` each go to one thread.
    let (mut producer, mut consumer) = RingBuffer::<u64>::new(1024);

    let feed = std::thread::spawn(move || {
        for sequence in 0..10_000_u64 {
            let mut item = sequence;
            // `push` returns the value when the ring is full: decide what overload means.
            while let Err(PushError::Full(back)) = producer.push(item) {
                item = back;
                std::hint::spin_loop();
            }
        }
    });

    let mut expected = 0;
    while expected < 10_000 {
        match consumer.pop() {
            Ok(sequence) => {
                assert_eq!(sequence, expected);
                expected += 1;
            }
            // No blocking read exists: spin, or park with your own signal.
            Err(PopError::Empty) => std::hint::spin_loop(),
        }
    }
    feed.join().expect("the feed thread does not panic");
    assert!(consumer.is_abandoned());
}
```

## Channels

A channel is a queue plus blocking, disconnection and, in some crates, selection over several
channels. That is the right tool for control paths and for work hand-off between threads
that may sleep. On a thread that must not sleep, use only the `try_` operations, or a ring.

| Crate | Version (released) | Shape | What its documentation states | Playground |
|---|---|---|---|---|
| `std::sync::mpsc` | Rust 1.100 | MPSC; `channel` (unbounded), `sync_channel(n)` (bounded, `0` is a rendezvous) | The implementation has been crossbeam-channel's since Rust 1.67 (release notes); `Sender` is `Sync` since 1.72. `std::sync::mpmc` is unstable | Yes |
| `crossbeam-channel` | 0.5.17 (2026-09-05), MSRV 1.60 | MPMC; `bounded(n)`, `unbounded()`, `bounded(0)` rendezvous | Senders and receivers can be cloned and shared; `select!` over several operations; time-outs and deadlines; `tick`, `after` and `never` channels | Yes |
| `flume` | 0.12.0 (2025-12-08) | MPMC; unbounded, bounded, rendezvous | "No `unsafe` code anywhere in the codebase"; sync and async on the same channel; a `Selector`; time-outs. The features `async`, `select` and `eventual-fairness` are on by default; `spin` is optional | No |
| `kanal` | 0.1.1 (2025-03-23) | MPMC and SPSC; sync and async | Its documentation attributes its speed to a channel-specific mutex and to copying directly between the stacks of sender and receiver, and publishes its own benchmark table. Pre-1.0, last release March 2025 | No |
| `tokio::sync::mpsc` | Tokio 1.x | Async MPSC | Belongs to the async skill material: `.claude/skills/advanced-rust-engineering/references/async-and-runtimes.md` | Yes |

Choosing:

- **No extra dependency and one consumer**: `std::sync::mpsc::sync_channel`.
- **Several consumers, `select!`, time-outs**: `crossbeam-channel`.
- **The same channel used from sync and async code**: `flume` or `kanal`; read their
  documentation on what blocks.
- **Always bounded.** An unbounded channel has no answer to a slow consumer except growing.
  Pick the bound from the burst the consumer must absorb, and decide what the sender does at
  the bound: block (back-pressure), `try_send` and count the drop, or replace the oldest.
- **None of these documents itself as lock-free or allocation-free in all operations.** A
  claim of "fast" in a README is not a tail-latency guarantee. `kanal` says it uses a
  mutex; `flume` documents no progress guarantee. For a hot thread, measure the `try_send` and `try_recv` paths under contention, or use a ring.
- **Benchmarks published by the crates compare throughput**, on the author's machine. They do
  not tell you the p99.99 on yours.

```rust
//! crossbeam-queue and crossbeam-channel on a pipeline with explicit overload handling.
//! Rust 1.100, edition 2024.
//! Cargo.toml: crossbeam-queue = "0.3", crossbeam-channel = "0.5"
#![forbid(unsafe_code)]

use crossbeam_channel::{RecvTimeoutError, TrySendError, bounded, select};
use crossbeam_queue::ArrayQueue;
use std::time::Duration;

fn main() {
    // ArrayQueue: bounded MPMC, one buffer allocated here, no blocking operations.
    let queue = ArrayQueue::new(2);
    assert_eq!(queue.push(1), Ok(()));
    assert_eq!(queue.push(2), Ok(()));
    // Full: the value comes back. The caller decides what overload means.
    assert_eq!(queue.push(3), Err(3));
    // Or keep the newest: `force_push` evicts and returns the oldest element.
    assert_eq!(queue.force_push(3), Some(1));
    assert_eq!(
        (queue.pop(), queue.pop(), queue.pop()),
        (Some(2), Some(3), None)
    );

    // Channels: the same bounded hand-off plus blocking, time-outs and `select!`.
    let (orders_tx, orders_rx) = bounded::<u64>(4);
    let (stop_tx, stop_rx) = bounded::<()>(0);

    let worker = std::thread::spawn(move || {
        let mut total = 0;
        loop {
            select! {
                recv(orders_rx) -> order => match order {
                    Ok(quantity) => total += quantity,
                    // Every sender is gone and the buffer is empty.
                    Err(_) => return total,
                },
                recv(stop_rx) -> _ => return total,
            }
        }
    });

    let mut shed = 0;
    for quantity in 1..=100 {
        // Never block the producing thread: count what does not fit.
        match orders_tx.try_send(quantity) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => shed += 1,
            Err(TrySendError::Disconnected(_)) => break,
        }
    }
    drop(orders_tx);
    let total = worker.join().expect("the worker does not panic");
    assert!(
        total + shed >= 100,
        "every order was either processed or counted as shed"
    );
    drop(stop_tx);

    // A receive with a deadline, for a thread that also has periodic work.
    let (_tx, rx) = bounded::<u8>(1);
    assert_eq!(
        rx.recv_timeout(Duration::from_millis(1)),
        Err(RecvTimeoutError::Timeout)
    );
}
```

Built and run on the Playground with crossbeam-queue 0.3.14 and crossbeam-channel 0.5.17;
Clippy clean; no `unsafe`; also run under Miri.

## Concurrent maps

| Crate | Version (released), MSRV | Design, as documented | Watch for |
|---|---|---|---|
| `dashmap` | 6.2.1 (2026-05-17), 1.65; 7.0.0-rc2 is a pre-release | A replacement for `RwLock<HashMap>` built from shards, each behind a lock; the number of shards is configurable (`with_shard_amount`, a power of two) | Method documentation carries "may deadlock if called when holding any sort of reference into the map": a guard from `get` held across an `insert` on the same shard deadlocks. Never hold a reference across another map call or an `await` |
| `scc` | 3.9.3 (2026-11-23), 1.85 | `HashMap` with a reader-writer lock per bucket and no container-level lock; resizing is lock-free and incremental; `HashIndex` and `TreeIndex` are read-optimised variants; sync and async methods (`insert_sync`, `insert_async`); memory is reclaimed through its companion crate `sdd` | Entry access takes a bucket lock: "lock-free" applies to resizing, not to every operation |
| `papaya` | 0.2.5 (2026-08-21), 1.72 | A lock-free hash map for read-heavy workloads; operations go through a pin (`map.pin()`), references are tied to the guard; reclamation by `seize` | A held guard prevents reclamation; `update` closures may run more than once; iteration is a weak snapshot |

Before a concurrent map, check whether the data can be owned by one thread (a plain
`HashMap`, with requests arriving through a queue), or published as an immutable snapshot
(`arc-swap` of a `HashMap`), or sharded by key across threads. All three have simpler
failure modes.

## Reclamation, snapshots, waiting

Described in the files that use them:

| Crate | Version (released) | Role | File |
|---|---|---|---|
| `crossbeam-epoch` | 0.9.21 (2026-09-05) | Epoch-based reclamation | `references/reclamation.md` |
| `haphazard` | 0.1.8 (2023-12-17) | Hazard pointers | `references/reclamation.md` |
| `seize` | 0.5.1 (2025-09-13) | Hyaline-based reclamation | `references/reclamation.md` |
| `arc-swap` | 1.9.5 (2026-11-09) | Atomically replaceable `Arc` | `references/reclamation.md` |
| `left-right` | 0.11.8 (2026-07-18) | Two copies, single writer, wait-free reads | `references/reclamation.md` |
| `crossbeam-utils` | 0.8.23 (2026-09-05) | `CachePadded`, `Backoff`, `AtomicCell` | `references/false-sharing.md`, `references/seqlock-and-spinlock.md` |
| `parking_lot` | 0.13.0 (2026-10-21) | Locks | `references/locks.md` |
| `atomic-wait` | 1.1.0 (2023-01-02) | Futex wait and wake on `AtomicU32` | `references/locks.md` |
| `portable-atomic` | 1.15.0 (2026-08-09) | Atomics for targets without them; `AtomicU128` | `references/reclamation.md` |
| `spin` | 0.12.3 (2026-08-17) | Spin-based locks, for `no_std` | `references/seqlock-and-spinlock.md` |
| `loom` | 0.7.3 (2026-11-08) | Model checking | `references/verification.md` |
| `shuttle` | 0.9.11 (2026-12-02) | Randomised schedule testing | `references/verification.md` |

`crossbeam_utils::atomic::AtomicCell<T>` deserves a caution: it uses atomic instructions when
`T` fits one and "global locks otherwise" (its documentation), and that fallback is the racy
sequence-lock read discussed in `references/seqlock-and-spinlock.md`. Check
`AtomicCell::<T>::is_lock_free()` in a test for every `T` used on a hot path.

## What to check before adopting any of these

- The version, its release date and the open issues about soundness.
- What the documentation promises: lock-free, wait-free, allocation-free, or only "fast".
- Whether it has `unsafe`, and whether its CI runs Miri or loom (crossbeam's repository has a
  Miri script; `scc` documents loom support).
- The behaviour when full, when the other side is dropped, and when a thread panics while
  inside the structure.
- Its default features: `flume` enables `async` and `eventual-fairness` by default.
- A benchmark of your message size and thread layout on the target machine, reported as a
  latency distribution.
