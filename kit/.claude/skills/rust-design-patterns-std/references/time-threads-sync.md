# `std::time`, `std::thread` and `std::sync`: guarantees and costs

What the clocks promise, how threads are created, sized, scoped and joined, and what the
standard channels and locks do underneath, in Rust 1.100. Atomics, lock internals,
`parking_lot` and lock-free queues are in `.claude/skills/rust-lock-free-concurrency/SKILL.md`;
pinning, scheduling policy and timers on Linux are in
`.claude/skills/rust-embedded-os-systems/references/linux-threads-and-timers.md`; clocks for
measuring latency (`quanta`, the time-stamp counter) are in
`.claude/skills/rust-debugging-profiling-observability/references/latency-measurement.md`.

Sources: the pages of `Instant`, `SystemTime`, `Duration`, `thread::sleep`, `std::thread`,
`thread::scope`, `thread::spawn`, `thread::park`, `available_parallelism`, `std::sync::mpsc`,
`Sender`, `Receiver`, `std::sync`, `Mutex`, `RwLock`, `Condvar`, `Barrier`, `OnceLock`,
`LazyLock`; the release notes (`RELEASES.md`); the 1.100.1 source of `std/src/sync/mpmc/`;
the Linux man page `vdso(7)`.

## Time

- **`Instant` is monotonic and non-decreasing, not steady.** Its documentation: it never goes
  backwards, but a tick need not be the same length, and whether a suspended system counts as
  elapsed time is unspecified. On Linux and other Unix systems it reads
  `clock_gettime(CLOCK_MONOTONIC)`, on Darwin `CLOCK_UPTIME_RAW`, on Windows
  `QueryPerformanceCounter`. On Linux, `vdso(7)` lists `clock_gettime` among the functions the
  kernel maps into every process (x86-64 and AArch64 included), so reading the clock does not
  normally enter the kernel. Measure it on the target before reading the clock per message.
- **Subtracting instants saturates to zero** (`duration_since`, `elapsed`, `-`); older releases
  panicked. `checked_duration_since` (1.39) reports `None` when the order is wrong, which is the
  signal of a platform or virtualisation bug.
- **`SystemTime` is wall-clock time** and can go backwards (an operator or NTP sets the clock):
  `duration_since` returns `Err` then. Use it for timestamps people read, never for intervals.
- **`Duration`** has checked and saturating arithmetic (`checked_sub` 1.16, `saturating_sub`
  1.53, `abs_diff` 1.81). `Duration::from_secs_f64` panics on a negative, non-finite or too
  large value; `try_from_secs_f64` (1.66) returns an error instead, which is the form for input.
- **`thread::sleep` sleeps "at least" the duration and "will never sleep less"**; it may sleep
  longer because of scheduling. It is not a timer: periodic work keeps an absolute deadline and
  sleeps until it (the embedded-OS skill's timer file shows how on Linux).

## Threads

- **`thread::spawn` panics if the operating system cannot create the thread**;
  `thread::Builder::spawn` returns an `io::Result` and also sets the name and stack size. A
  thread pool that starts at load time should use the `Builder`.
- **The default stack is "currently 2 MiB on all Tier-1 platforms"** for spawned threads;
  `RUST_MIN_STACK` or `Builder::stack_size` change it. The main thread's stack "is not
  determined by Rust" (the `std::thread` page). Deep recursion or a large array on the stack can
  therefore overflow on a spawned thread and not on the main thread, or the other way round:
  size the stack of any thread that runs such code.
- **When `main` returns, the process ends**, and destructors on other threads' stacks may not
  run. Join every thread that holds a resource needing clean-up.
- **`JoinHandle::join` returns `Err` with the panic payload** when the thread panicked. Re-raise
  it with `panic::resume_unwind`, or handle it; ignoring it hides the failure.
- **Scoped threads (`thread::scope`, 1.63)** may borrow from the enclosing stack frame, so no
  `Arc` is needed to share read-only data; every thread is joined before `scope` returns, and
  `scope` panics if one of the automatically joined threads panicked. `Builder::spawn_scoped`
  combines both.
- **`thread::park` may return spuriously** (its documentation): call it in a loop that
  re-checks the condition. `unpark` before `park` is not lost: it leaves a token.
- **`available_parallelism` (1.59) is an estimate.** Its page lists cases where it over- or
  under-counts: process-wide affinity masks and cgroup quotas it cannot read, a thread whose
  affinity is narrower than the process's, more than 64 CPUs on Windows, and no account of
  thread limits. Size pools from configuration, with this as a default.

## Channels: `std::sync::mpsc`

- **Since 1.67 the implementation is crossbeam-channel merged into std** (release notes). It
  stays multi-producer, single-consumer: `Sender` and `SyncSender` clone; `Receiver` does not,
  and is `Send` but not `Sync`. `Sender` has been `Sync` since 1.72. `std::sync::mpmc` and
  `oneshot` are experimental (nightly-only) in 1.100.
- **`channel()` is unbounded**: sends never wait for space. In the 1.100.1 source its queue is
  a linked list of blocks of 31 messages, so it allocates as it grows and can grow without limit
  under overload.
- **`sync_channel(n)` is bounded, with its storage "pre-allocated"** (the module
  documentation): `send` blocks when full, `try_send` returns `TrySendError::Full` and never
  blocks. `sync_channel(0)` is a rendezvous: each send waits for a receive.
- **The first time a thread blocks on a std channel, it allocates.** In the 1.100.1 source a
  waiting thread uses a thread-local `Context` created on first use (an `Arc`) and registers
  itself in the channel's list of waiters, a `Vec` (`mpmc/waker.rs`) that allocates when it first
  grows. A probe with a counting allocator on the Playground
  (1.100.1, debug and release) counted two allocator calls at a thread's first blocking
  `recv_timeout`, none at the next ones, and one at the same thread's first wait on a second
  channel. `try_recv` made none. Warm a blocking consumer up before the latency-critical phase,
  or poll, as `references/low-latency-architecture.md` does.
- **A blocked receiver is woken by the sender**: a futex wake-up on Linux, which is a system
  call on the sending thread. A producer that must never enter the kernel should not hand off
  through a blocking channel; the lock-free skill's single-producer rings with a polling
  consumer are the alternative.

## Locks and one-time initialisation

| Type | What its documentation promises | Notes |
|---|---|---|
| `Mutex<T>` | Poisoned when a holder panics; locking it again on the thread that holds it "will not return" (it may panic or deadlock); `Mutex::new` is `const` since 1.63 | `clear_poison` (1.77); `into_inner` and `get_mut` need no locking |
| `RwLock<T>` | The priority policy depends on the operating system; a waiting writer "might or might not" block new readers, so a thread that takes a read lock twice can deadlock | Poisoned only by a panicking writer |
| `Condvar` | Spurious wake-ups happen | Wait with `wait_while` (1.42), which re-checks the condition |
| `Barrier` | Reusable; one thread per round gets `is_leader() == true` | `Barrier::new` is `const` since 1.78 |
| `OnceLock<T>` (1.70) | Initialised once; other callers of `get_or_init` wait | `wait` (1.86) blocks until set; `get_or_try_init` is nightly-only |
| `LazyLock<T>` (1.80) | Runs its function on first access | A panic in the function poisons it for good: every later access panics. `LazyLock::get` (1.94) peeks without initialising |

`std::sync::Mutex` uses futexes on Linux since 1.62; what an uncontended and a contended lock
cost, and `parking_lot` 0.13, are in
`.claude/skills/rust-lock-free-concurrency/references/locks.md`.

## The example

Built and run on the Rust Playground (stable 1.100.1, debug and release), clean under Clippy
and rustfmt; it has no `unsafe`.

```rust
#![forbid(unsafe_code)]

use std::io;
use std::panic;
use std::sync::mpsc::{self, RecvTimeoutError, TrySendError};
use std::sync::{Barrier, Mutex, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// Settings fixed at start-up and read without a lock afterwards.
#[derive(Debug)]
struct Settings {
    queue_slots: usize,
}

static SETTINGS: OnceLock<Settings> = OnceLock::new();

#[derive(Clone, Copy, Debug)]
struct Tick {
    price: u64,
}

#[derive(Debug, Default)]
struct Stats {
    received: u64,
    dropped: u64,
}

fn main() -> io::Result<()> {
    let settings = SETTINGS.get_or_init(|| Settings { queue_slots: 64 });
    let stats = Mutex::new(Stats::default());

    // Scoped threads may borrow from this stack frame and are joined before `scope` returns.
    let prices: Vec<u64> = (1..=8_000).collect();
    let workers = thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(4);
    let total: u64 = thread::scope(|scope| {
        let handles: Vec<_> = prices
            .chunks(prices.len().div_ceil(workers))
            .map(|chunk| scope.spawn(move || chunk.iter().sum::<u64>()))
            .collect();
        handles
            .into_iter()
            .map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|payload| panic::resume_unwind(payload))
            })
            .sum()
    });
    assert_eq!(total, 8_000 * 8_001 / 2);

    // A bounded hand-off: `sync_channel(n)` allocates its n slots up front, and `try_send`
    // never blocks the producer. A full queue is counted, not waited on.
    let (sender, receiver) = mpsc::sync_channel::<Tick>(settings.queue_slots);
    let start = Barrier::new(2);
    let start = &start;
    let received_sum = thread::scope(|scope| -> io::Result<u64> {
        let consumer = thread::Builder::new()
            .name("consumer".into())
            .spawn_scoped(scope, move || {
                start.wait();
                let mut sum = 0;
                loop {
                    match receiver.recv_timeout(Duration::from_secs(5)) {
                        Ok(tick) => sum += tick.price,
                        Err(RecvTimeoutError::Disconnected) => return sum,
                        Err(RecvTimeoutError::Timeout) => {} // time for housekeeping
                    }
                }
            })?;

        start.wait();
        let began = Instant::now();
        let mut dropped = 0;
        for _ in 0..10_000 {
            match sender.try_send(Tick { price: 1 }) {
                Ok(()) => {}
                Err(TrySendError::Full(_)) => dropped += 1,
                Err(TrySendError::Disconnected(_)) => break,
            }
        }
        drop(sender); // the consumer sees `Disconnected` once the queue is drained
        let sum = consumer
            .join()
            .unwrap_or_else(|payload| panic::resume_unwind(payload));

        let elapsed = began.elapsed();
        {
            // Lock for the update only; recover the data if a thread panicked holding it.
            let mut shared = stats.lock().unwrap_or_else(PoisonError::into_inner);
            shared.received = sum;
            shared.dropped = dropped;
        }
        println!("hand-off took {elapsed:?}, {dropped} dropped");
        Ok(sum)
    })?;

    let stats = stats.into_inner().unwrap_or_else(PoisonError::into_inner);
    assert_eq!(stats.received + stats.dropped, 10_000);
    assert_eq!(received_sum, stats.received);
    Ok(())
}
```

How many ticks are dropped depends on scheduling (2,964 of 10,000 in one Playground run); the
assertions hold for any value, which is what a test of a lossy hand-off should check.

## On a hot path

- **Read the clock once per event, not once per step**, and keep timestamps as `Instant` or
  integer nanoseconds; format them off the hot thread.
- **No `thread::sleep`, no blocking `recv` or `send`, no lock that can be contended** on a
  latency-critical thread (`.claude/rules/rust/hot-path.md`). A consumer that must not sleep polls
  (`try_recv`, or a lock-free ring), and a producer counts what it could not hand off.
- **Warm up what allocates on first use** (a channel's first wait, `thread_local!` values,
  `OnceLock` and `LazyLock` statics) before the latency-critical phase starts.
- **Scoped threads and owned data beat shared locks**: each thread owns its state and receives
  messages; nothing to contend for (`references/low-latency-architecture.md`).
- **See waiting with the right tool**: off-CPU profiles and futex tracing on Linux, not
  `perf lock`, which covers kernel locks
  (`.claude/skills/rust-lock-free-concurrency/references/locks.md`).
