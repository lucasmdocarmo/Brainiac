# Tokio in depth: scheduler, budget, blocking, `select!`, back-pressure, shutdown, metrics

How the Tokio runtime decides what runs next, where a task can wait without anyone noticing,
and how to see it. Checked on 2026-11-27 against docs.rs for tokio 1.54.1 (released
2026-10-21, minimum Rust 1.85), tokio-util 0.7.20, tokio-metrics 0.5.2 and
console-subscriber 0.5.0, and against tokio.rs. Every example was built and run on the Rust
Playground (stable 1.100.0, tokio 1.54.1) and is clean under Clippy; on 2026-12-07 the
scheduler, builder, metrics and `select!` statements were re-read against docs.rs and every
example was run again on stable 1.100.1 with the same results.

Everyday use of Tokio (tasks, `JoinSet`, channels, streams) is in
`.claude/skills/rust-idioms/references/async.md`. This file is about behaviour under load.

## 1. Which runtime

| Runtime | Built with | Tasks | Use |
|---|---|---|---|
| Multi-thread | `Builder::new_multi_thread()`, `#[tokio::main]` | `Send`; may move between workers at any `.await` | General services; uneven load across connections |
| Current-thread | `Builder::new_current_thread()`, `flavor = "current_thread"` | `spawn` still requires `Send`; everything runs on the thread that calls `block_on` | One shard of a thread-per-core design; tests; small tools |
| `LocalRuntime` | `Builder::build_local(LocalOptions::default())`, `flavor = "local"` | `spawn_local` accepts tasks that are not `Send` | A current-thread runtime that is tied to its thread |
| `LocalSet` | `LocalSet::new().block_on(&runtime, ...)` or `run_until` | `spawn_local` inside the set | The older way to run tasks that are not `Send`, on either flavour |

`worker_threads` defaults to `std::thread::available_parallelism()`, or to the environment
variable `TOKIO_WORKER_THREADS` when it is set. In a container that number comes from the
CPU quota and affinity mask the process sees. Decide it in the program for a latency-critical
service.

## 2. The scheduler, as documented

The `tokio::runtime` module documents the behaviour "at the time of writing" and says it may
change. For tokio 1.54.1:

**Multi-thread**

- One global queue and one local queue per worker. A local queue holds at most 256 tasks;
  when it overflows, half of it moves to the global queue.
- A worker takes its next task from its local queue. It looks at the global queue when the
  local queue is empty or after `global_queue_interval` tasks from the local queue in a row.
  If the interval is not set, the runtime computes it, aiming at 10 ms between checks, from
  the mean poll time it measures.
- A worker with both queues empty steals half of another worker's local queue.
- **The LIFO slot.** A task that is woken by a running task goes into that worker's slot and
  runs next, ahead of the local queue. The slot cannot be stolen. The budget is not reset
  when the slot is used, and after three uses in a row the slot is disabled until a task from
  elsewhere has run.
- A task woken from a thread that is not a worker goes to the global queue.
- The worker checks the I/O driver and the timers when it has nothing to run, or after
  `event_interval` tasks in a row (61 by default).

**Current-thread**: a local queue and a global queue, both first-in first-out; the global
queue is checked after 31 local tasks in a row; I/O and timers after 61; no LIFO slot.

**What is guaranteed**: if the number of tasks is bounded and no poll blocks for unbounded
time, a woken task is polled within a bounded delay. Nothing else: no ordering, no equal
shares, and a task may be polled without having been woken.

What this means for latency:

- **The delay between "the kernel has the packet" and "the task runs" is the remaining poll
  time of up to `event_interval` tasks**, when the worker is busy. One slow poll is added to
  every event waiting behind it.
- **The LIFO slot helps request-reply between two tasks and hurts when the woken task is
  slow**: it runs before older tasks and cannot be stolen by an idle worker.
- **A task spawned or woken from outside the runtime waits for a worker to look at the global
  queue.** A hand-off from a non-runtime thread (a market-data thread, for example) into
  Tokio has that delay built in.
- **Work stealing moves a task, with its cache footprint, to another core.** It protects
  throughput under uneven load; it is the opposite of what a pinned, per-core design wants
  (`references/thread-per-core-and-io-uring.md`).

## 3. Building the runtime explicitly

```rust
//! Building runtimes by hand: every knob stated, and the runtime metrics that are
//! stable API in Tokio 1.54.
#![forbid(unsafe_code)]

use std::rc::Rc;
use std::time::Duration;
use tokio::runtime::{Builder, Handle, LocalOptions};

fn report(label: &str, handle: &Handle) {
    let metrics = handle.metrics();
    println!(
        "{label}: workers {}, alive tasks {}, global queue {}",
        metrics.num_workers(),
        metrics.num_alive_tasks(),
        metrics.global_queue_depth(),
    );
    for worker in 0..metrics.num_workers() {
        println!(
            "  worker {worker}: busy {:?}, parks {}",
            metrics.worker_total_busy_duration(worker),
            metrics.worker_park_count(worker),
        );
    }
}

fn main() -> std::io::Result<()> {
    // A work-stealing runtime with its sizes decided here, not by the machine it runs on.
    let shared = Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("svc-worker")
        // The cap on `spawn_blocking` threads (default 512) and how long an idle one lives.
        .max_blocking_threads(8)
        .thread_keep_alive(Duration::from_secs(10))
        // Look at the I/O driver and timers after this many task polls (default 61):
        // lower favours new events over queued tasks.
        .event_interval(31)
        // Look at the global queue after this many polls from the local queue.
        .global_queue_interval(31)
        .enable_all()
        .build()?;

    let total = shared.block_on(async {
        let mut tasks = tokio::task::JoinSet::new();
        for value in 1..=8_u64 {
            tasks.spawn(async move {
                tokio::time::sleep(Duration::from_millis(2)).await;
                value * value
            });
        }
        report("while running", &Handle::current());
        let mut total = 0;
        while let Some(joined) = tasks.join_next().await {
            total += joined.expect("the task does not panic");
        }
        total
    });
    assert_eq!(total, 204);
    report("after the work", shared.handle());
    assert_eq!(shared.metrics().num_workers(), 2);

    // A runtime that is tied to this thread: tasks need not be `Send`.
    let local = Builder::new_current_thread()
        .enable_all()
        .build_local(LocalOptions::default())?;
    let seen = local.block_on(async {
        let not_send = Rc::new(41_u32);
        let task = tokio::task::spawn_local({
            let not_send = Rc::clone(&not_send);
            async move {
                tokio::task::yield_now().await;
                *not_send + 1
            }
        });
        task.await.expect("the task does not panic")
    });
    assert_eq!(seen, 42);
    Ok(())
}
```
| Builder method | Default | Effect |
|---|---|---|
| `worker_threads(n)` | available parallelism | Fixed at start-up; all workers are created then |
| `max_blocking_threads(n)` | 512 | Upper limit of the `spawn_blocking` pool; further calls queue |
| `thread_keep_alive(d)` | 10 s | How long an idle blocking-pool thread lives. It is not a time limit for a blocking call (one of the books says it is) |
| `thread_stack_size(bytes)` | 2 MiB | Stack of worker and blocking threads |
| `event_interval(n)` | 61 | Task polls between checks of I/O and timers. Smaller: events are seen sooner, more `epoll_wait` calls |
| `global_queue_interval(n)` | 31 on current-thread; computed on multi-thread | Task polls between checks of the global queue |
| `max_io_events_per_tick(n)`, `max_io_events_per_busy_tick(n)` | see the builder documentation | Readiness events taken from the kernel per driver poll, idle and busy |
| `on_thread_start(f)`, `on_thread_stop`, `on_thread_park`, `on_thread_unpark` | none | Hooks. `on_thread_start` runs on every runtime thread, the blocking pool included: it is not a place to pin "worker n" to "core n" |
| `enable_io()`, `enable_time()`, `enable_all()` | off with `Builder` | Without them, sockets and timers panic at first use |
| `disable_lifo_slot()` | LIFO slot on | `tokio_unstable` only |
| `enable_io_uring()` | off | Crate feature `io-uring`, which needs `tokio_unstable`; used for file operations on Linux |

`tokio_unstable` is a compiler flag, not a Cargo feature: the user sets
`rustflags = ["--cfg", "tokio_unstable"]` under `[build]` in `.cargo/config.toml`, or
`RUSTFLAGS`. APIs behind it may change in any 1.x release. Whether a production build uses
it is the repository's decision.

Tuning order: measure first (section 9). Change `event_interval` only when the poll-time
histogram shows short polls and the scheduling delay is still too long; change
`global_queue_interval` only when tasks from outside the runtime are the ones that wait.

## 4. The cooperative budget

Tokio cannot preempt a task. Instead every task gets a budget of operations on Tokio
resources per scheduling; each ready `recv`, socket read, timer check and so on spends one
unit, and at zero the resource returns `Pending` although it is ready, so the task goes back
to the queue. The Tokio blog post that introduced the mechanism gives the number as 128; the
measurement below agrees for 1.54.1 (10 000 messages, 78 forced yields). The number is not
documented API.

```rust
//! The cooperative budget: what forces a busy task to yield, and what does not.
#![forbid(unsafe_code)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use tokio::sync::mpsc;
use tokio::task;

const MESSAGES: u64 = 10_000;

/// Counts how often it gets to run. On a current-thread runtime it runs only when
/// the other task returns `Pending`.
async fn heartbeat(beats: Arc<AtomicU64>, stop: Arc<AtomicBool>) {
    while !stop.load(Ordering::Relaxed) {
        beats.fetch_add(1, Ordering::Relaxed);
        task::yield_now().await;
    }
}

/// Runs `drain` next to a heartbeat task and returns how many times the heartbeat ran.
async fn beats_during<F: Future<Output = ()>>(drain: F) -> u64 {
    let beats = Arc::new(AtomicU64::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let monitor = tokio::spawn(heartbeat(Arc::clone(&beats), Arc::clone(&stop)));
    let before = beats.load(Ordering::Relaxed);
    drain.await;
    let during = beats.load(Ordering::Relaxed) - before;
    stop.store(true, Ordering::Relaxed);
    monitor.await.expect("the heartbeat does not panic");
    during
}

fn full_channel() -> mpsc::UnboundedReceiver<u64> {
    let (sender, receiver) = mpsc::unbounded_channel();
    for message in 0..MESSAGES {
        sender.send(message).expect("the receiver is alive");
    }
    receiver
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    // 1. A Tokio channel that is always ready: every `recv` spends budget, and when the
    //    budget is gone `recv` returns `Pending` although a message is waiting.
    let mut receiver = full_channel();
    let with_budget = beats_during(async { while receiver.recv().await.is_some() {} }).await;

    // 2. The same loop opted out of the budget: it never yields.
    let mut receiver = full_channel();
    let unconstrained = beats_during(task::coop::unconstrained(async {
        while receiver.recv().await.is_some() {}
    }))
    .await;

    // 3. Plain computation uses no Tokio resource, so the budget never sees it.
    let compute_only = beats_during(async {
        let mut sum = 0_u64;
        for value in 0..MESSAGES {
            sum = sum.wrapping_add(std::hint::black_box(value));
        }
        std::hint::black_box(sum);
    })
    .await;

    // 4. The same computation with an explicit budget check in the loop.
    let compute_cooperative = beats_during(async {
        let mut sum = 0_u64;
        for value in 0..MESSAGES {
            sum = sum.wrapping_add(std::hint::black_box(value));
            task::coop::consume_budget().await;
        }
        std::hint::black_box(sum);
    })
    .await;

    println!("heartbeat runs while draining {MESSAGES} messages");
    println!("  channel, default budget : {with_budget}");
    println!("  channel, unconstrained  : {unconstrained}");
    println!("  computation only        : {compute_only}");
    println!("  computation + budget    : {compute_cooperative}");
    assert!(with_budget >= MESSAGES / 256);
    assert_eq!(unconstrained, 0);
    assert_eq!(compute_only, 0);
    assert!(compute_cooperative >= MESSAGES / 256);
}
```
```text
heartbeat runs while draining 10000 messages
  channel, default budget : 78
  channel, unconstrained  : 0
  computation only        : 0
  computation + budget    : 78
```

- **The budget only sees Tokio resources.** A parser loop, a sort, a compression call or a
  `std` channel spends nothing and is never interrupted. Put `task::coop::consume_budget()`
  (or `task::yield_now()`) in long loops, or move the work off the runtime.
- **`task::coop::unconstrained` removes the budget for one future.** That is right for a
  latency-critical consumer that must drain its queue without being parked, on a thread where
  nothing else important runs. It is wrong anywhere else.
- **The budget belongs to the task.** The branches of a `select!` or a `join!` spend the same
  budget.
- The metric `budget_forced_yield_count` (unstable) counts how often the budget ran out.

## 5. Blocking calls

```rust
//! What one blocking call does to every other task on the same worker, measured.
#![forbid(unsafe_code)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tokio::task;

const BLOCK: Duration = Duration::from_millis(200);

/// Stands for a blocking call: a synchronous file read, a DNS lookup, a lock that sleeps.
fn blocking_call() -> u64 {
    std::thread::sleep(BLOCK);
    42
}

/// Wakes every millisecond and records the longest time between two wake-ups.
async fn watchdog(longest_gap_micros: Arc<AtomicU64>, stop: Arc<AtomicBool>) {
    let mut last = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        tokio::time::sleep(Duration::from_millis(1)).await;
        let now = Instant::now();
        let gap = u64::try_from((now - last).as_micros()).unwrap_or(u64::MAX);
        longest_gap_micros.fetch_max(gap, Ordering::Relaxed);
        last = now;
    }
}

async fn longest_gap_during<F: Future<Output = u64>>(work: F) -> Duration {
    let gap = Arc::new(AtomicU64::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let monitor = tokio::spawn(watchdog(Arc::clone(&gap), Arc::clone(&stop)));
    // Let the watchdog take a few samples before and after the work.
    tokio::time::sleep(Duration::from_millis(5)).await;
    assert_eq!(work.await, 42);
    tokio::time::sleep(Duration::from_millis(5)).await;
    stop.store(true, Ordering::Relaxed);
    monitor.await.expect("the watchdog does not panic");
    Duration::from_micros(gap.load(Ordering::Relaxed))
}

fn main() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .max_blocking_threads(4)
        .build()
        .expect("the runtime starts");

    runtime.block_on(async {
        // The call runs inside a task: the only worker thread is stuck in it.
        let inline = longest_gap_during(async { blocking_call() }).await;

        // The call runs on the blocking pool: the worker keeps polling other tasks.
        let offloaded = longest_gap_during(async {
            task::spawn_blocking(blocking_call)
                .await
                .expect("the closure does not panic")
        })
        .await;

        println!("longest watchdog gap, blocking call inside a task : {inline:?}");
        println!("longest watchdog gap, spawn_blocking              : {offloaded:?}");
        assert!(inline >= BLOCK);
        assert!(offloaded < BLOCK);
    });
}
```
```text
longest watchdog gap, blocking call inside a task : 202.201ms
longest watchdog gap, spawn_blocking              : 2.191ms
```

(One run on the Playground's shared machine: the first number is the blocking time, the
second is scheduling noise of that machine.)

| Tool | What it does | Limits (tokio documentation) |
|---|---|---|
| `spawn_blocking(f)` | Runs a closure on the blocking pool | Cannot be aborted once it has started; runtime shutdown waits for started closures without limit; the pool has 512 threads by default, so it is not a CPU-work pool: bound CPU work with a semaphore or use a dedicated pool such as rayon |
| `block_in_place(f)` | Tells the runtime this worker will block, so its other tasks are handed to another worker | Panics on a current-thread runtime; anything else in the same task (the other arms of a `join!`) is suspended too |
| A dedicated thread and a channel | The blocking component owns a thread | The hand-off is a queue with its own delay; make it bounded |

What blocks, beyond the obvious: `std::fs` and `std::net` calls, DNS resolution through
`ToSocketAddrs`, `std::sync::Mutex::lock` when it is contended, `std::thread::sleep`, a
synchronous database or HTTP client, logging to a file or to a locked `stdout`, and a
long computation. `tokio::fs` is not asynchronous underneath: it "uses `spawn_blocking` on all
platforms", plus io_uring for file operations on Linux only under `tokio_unstable`.

## 6. The I/O driver and timers

- **Readiness, not completion.** Tokio's sockets sit on mio, which is epoll on Linux, kqueue
  on the BSDs and macOS, and I/O completion ports on Windows. A read is "wait until readable,
  then call `read`". On a socket that was not ready that is at least two system calls
  (`epoll_wait`, `read`), and the task is rescheduled in between.
- **Registration is edge-triggered** on platforms that support it. `AsyncFd`, the type for
  wrapping your own descriptor, documents the consequence: try the operation first, and wait
  for readiness only after it returned `WouldBlock`; clear the readiness flag when it does.
- **`try_read`, `try_write`, `try_recv_from`** perform the system call without awaiting. In a
  loop after `readable().await` they drain a socket in one scheduling of the task.
- **Batch writes.** With `TCP_NODELAY` each `write` call is a packet. Build the message in
  one buffer, or use `write_vectored`, or wrap the stream in `BufWriter` and flush once per
  message (`references/sockets.md`).
- **Timers have millisecond granularity.** `sleep` "operates at millisecond granularity and
  should not be used for tasks that require high-resolution timers", and may be coarser on
  some platforms. A pacing loop with sub-millisecond steps does not belong on a Tokio timer.
- **`Interval` and overload.** The default `MissedTickBehavior::Burst` fires missed ticks
  back to back, which piles work onto a task that is already late. `Delay` or `Skip` are the
  usual choices for periodic work on a latency-sensitive runtime.
- **`timeout(d, future)`** is a `select!` between the future and a sleep: when it fires, the
  future is dropped at its current `.await`. The inner future must be cancel-safe or its
  loss acceptable.

## 7. `select!`

`select!` polls its branches in one task and, when one completes, **drops the other
futures**. In a loop that means: every branch future is created again on each iteration, and
whatever progress a dropped one had made is gone.

```rust
//! `select!` in a loop: a branch that loses is dropped, and its progress with it.
#![forbid(unsafe_code)]

use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::{self, MissedTickBehavior};

/// A frame arrives as two channel messages: a header, then a body.
#[derive(Debug, PartialEq, Eq)]
struct Frame {
    header: u32,
    body: u32,
}

/// Not cancel-safe: after the first `recv` the header lives only in this future.
async fn read_frame(parts: &mut mpsc::Receiver<u32>) -> Option<Frame> {
    let header = parts.recv().await?;
    let body = parts.recv().await?;
    Some(Frame { header, body })
}

/// Cancel-safe: the progress lives in the struct, and the only await is `recv`,
/// which is documented as cancel-safe.
struct FrameReader {
    parts: mpsc::Receiver<u32>,
    header: Option<u32>,
}

impl FrameReader {
    async fn next(&mut self) -> Option<Frame> {
        loop {
            let part = self.parts.recv().await?;
            match self.header.take() {
                None => self.header = Some(part),
                Some(header) => return Some(Frame { header, body: part }),
            }
        }
    }
}

/// Sends frames (100, 101), (200, 201), (300, 301) with 3 ms between the parts.
fn start_sender() -> mpsc::Receiver<u32> {
    let (sender, receiver) = mpsc::channel(8);
    tokio::spawn(async move {
        for part in [100, 101, 200, 201, 300, 301] {
            time::sleep(Duration::from_millis(3)).await;
            if sender.send(part).await.is_err() {
                return;
            }
        }
    });
    receiver
}

fn ticker() -> time::Interval {
    let mut ticker = time::interval(Duration::from_millis(2));
    ticker.set_missed_tick_behavior(MissedTickBehavior::Skip);
    ticker
}

// Paused time makes the interleaving of timer and channel deterministic.
#[tokio::main(flavor = "current_thread", start_paused = true)]
async fn main() {
    // 1. A new `read_frame` future per iteration: each tick that wins drops a
    //    future that may already hold a header.
    let mut parts = start_sender();
    let mut ticker_a = ticker();
    let mut broken = Vec::new();
    loop {
        tokio::select! {
            frame = read_frame(&mut parts) => match frame {
                Some(frame) => broken.push(frame),
                None => break,
            },
            _ = ticker_a.tick() => {}
        }
    }

    // 2. The same loop over a reader that keeps its progress outside the future.
    let mut reader = FrameReader {
        parts: start_sender(),
        header: None,
    };
    let mut ticker_b = ticker();
    let mut ticks = 0_u32;
    let mut correct = Vec::new();
    loop {
        tokio::select! {
            // `biased` polls in source order: no random number per iteration, and the
            // order is yours to get right. A shutdown branch would go first.
            biased;
            frame = reader.next() => match frame {
                Some(frame) => correct.push(frame),
                None => break,
            },
            _ = ticker_b.tick() => ticks += 1,
        }
    }

    println!("recreated future : {broken:?}");
    println!("state in struct  : {correct:?} ({ticks} ticks)");
    let expected =
        [(100, 101), (200, 201), (300, 301)].map(|(header, body)| Frame { header, body });
    assert_ne!(broken, expected);
    assert_eq!(correct, expected);
    assert!(ticks > 0);
}
```
```text
recreated future : []
state in struct  : [Frame { header: 100, body: 101 }, ...] (10 ticks)
```

Every header was lost: the timer always won between header and body.

| Pitfall | What happens | What to do |
|---|---|---|
| A branch future that is not cancel-safe | Lost data, as above | Keep progress in a struct and await only cancel-safe operations; or create the future once, `pin!` it outside the loop and select on `&mut future`; or spawn the work and select on the `JoinHandle` |
| Polling a completed future again (`&mut future` in a loop after it finished) | `async fn` futures panic when polled after completion | A branch precondition: `result = &mut future, if !done => ...` |
| All branches disabled and no `else` | Panic | Add `else => break` |
| A precondition that depends on state another branch changes during an `.await` | The condition is evaluated once, before the branches are polled | Compute the condition from state that is stable for the whole `select!` |
| Default (random) branch order under load | A cost per iteration for the random number, and no priority | `biased;` with the important branch first. Then fairness is yours: a branch that is always ready starves those below it |
| A long handler | The other branches are not polled while a handler runs | Keep handlers short; hand work to another task through a bounded channel |
| Expecting parallelism | All branches run on one thread, one at a time | `spawn` for parallelism |

Cancel safety as tokio 1.54 documents it:

- **Cancel-safe**: `mpsc::Receiver::recv`, `mpsc::UnboundedReceiver::recv`,
  `broadcast::Receiver::recv`, `watch::Receiver::changed`, `TcpListener::accept`,
  `AsyncReadExt::read`, `read_buf`, `AsyncWriteExt::write`, `write_buf`,
  `StreamExt::next`, `Signal::recv`.
- **Not cancel-safe, data can be lost**: `read_exact`, `read_to_end`, `read_to_string`,
  `write_all`.
- **Not cancel-safe, the place in a fair queue is lost**: `Mutex::lock`, `RwLock::read`,
  `RwLock::write`, `Semaphore::acquire`, `Notify::notified`.

For a protocol reader this means: do not put `read_exact` in a `select!` branch. Read with
`read` into a buffer the connection owns and frame from the buffer
(`references/protocols-and-codecs.md`).

## 8. Back-pressure

A queue between two tasks must be bounded, and "full" must have an answer chosen in advance.

```rust
//! A bounded queue between a fast producer and a slow consumer, with the two
//! possible answers to "full": make the producer wait, or drop and count.
#![forbid(unsafe_code)]

use std::time::Duration;
use tokio::sync::mpsc::{self, error::TrySendError};
use tokio::time::{self, Instant};

const MESSAGES: u32 = 100;
const CAPACITY: usize = 8;
const PRODUCE_EVERY: Duration = Duration::from_millis(1);
const CONSUME_TAKES: Duration = Duration::from_millis(5);

#[derive(Debug, Default, PartialEq, Eq)]
struct Outcome {
    delivered: u32,
    dropped: u32,
    deepest_queue: usize,
    producer_millis: u128,
}

async fn consume(mut receiver: mpsc::Receiver<u32>) -> u32 {
    let mut delivered = 0;
    while receiver.recv().await.is_some() {
        time::sleep(CONSUME_TAKES).await;
        delivered += 1;
    }
    delivered
}

/// `send().await` waits for a free slot: the delay moves upstream to the producer.
async fn push_back() -> Outcome {
    let (sender, receiver) = mpsc::channel(CAPACITY);
    let consumer = tokio::spawn(consume(receiver));
    let started = Instant::now();
    let mut outcome = Outcome::default();
    for message in 0..MESSAGES {
        time::sleep(PRODUCE_EVERY).await;
        sender.send(message).await.expect("the consumer is alive");
        let depth = sender.max_capacity() - sender.capacity();
        outcome.deepest_queue = outcome.deepest_queue.max(depth);
    }
    outcome.producer_millis = started.elapsed().as_millis();
    drop(sender);
    outcome.delivered = consumer.await.expect("the consumer does not panic");
    outcome
}

/// `try_send` never waits: the producer keeps its pace and the overload is counted.
async fn drop_newest() -> Outcome {
    let (sender, receiver) = mpsc::channel(CAPACITY);
    let consumer = tokio::spawn(consume(receiver));
    let started = Instant::now();
    let mut outcome = Outcome::default();
    for message in 0..MESSAGES {
        time::sleep(PRODUCE_EVERY).await;
        match sender.try_send(message) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => outcome.dropped += 1,
            Err(TrySendError::Closed(_)) => break,
        }
        let depth = sender.max_capacity() - sender.capacity();
        outcome.deepest_queue = outcome.deepest_queue.max(depth);
    }
    outcome.producer_millis = started.elapsed().as_millis();
    drop(sender);
    outcome.delivered = consumer.await.expect("the consumer does not panic");
    outcome
}

// Paused time: the runtime advances the clock when every task is waiting, so the
// numbers are repeatable and the program finishes at once.
#[tokio::main(flavor = "current_thread", start_paused = true)]
async fn main() {
    let waited = push_back().await;
    let dropped = drop_newest().await;
    println!("push back   : {waited:?}");
    println!("drop newest : {dropped:?}");

    // Nothing is lost, the queue never exceeds its bound, and the producer runs at
    // the pace of the consumer: about 5 ms per message instead of 1 ms.
    assert_eq!((waited.delivered, waited.dropped), (MESSAGES, 0));
    assert!(waited.deepest_queue <= CAPACITY);
    assert!(waited.producer_millis >= 450);

    // The producer keeps its 1 ms pace and most messages are dropped.
    assert_eq!(dropped.delivered + dropped.dropped, MESSAGES);
    assert!(dropped.dropped > MESSAGES / 2);
    assert!(dropped.deepest_queue <= CAPACITY);
    assert!(dropped.producer_millis <= 110);
}
```
```text
push back   : Outcome { delivered: 100, dropped: 0, deepest_queue: 8, producer_millis: 456 }
drop newest : Outcome { delivered: 28, dropped: 72, deepest_queue: 8, producer_millis: 100 }
```

- **`send().await` pushes back.** The producer waits for a slot, so the delay travels
  upstream until something outside the process slows down or times out. Right for work that
  must not be lost.
- **`try_send` sheds.** Right for data that is worthless when late (a quote that the next one
  replaces). Count every drop and export the count. For "latest value wins" use
  `tokio::sync::watch` instead of a queue.
- **`reserve().await` then `Permit::send`** separates waiting for capacity from producing the
  message, so that nothing is taken from an upstream source until there is room for it.
- **An unbounded channel has no back-pressure.** Under overload it turns a latency problem
  into a memory problem that shows up later, somewhere else.
- **Queue depth is a metric**: `max_capacity() - capacity()` on the sender. A queue that is
  never empty is latency you added on purpose.
- **Bound concurrency too**, with `Semaphore`: the number of in-flight requests to a
  downstream is a queue even when no channel is visible.
- **Allocation.** Tokio's bounded `mpsc` allocates blocks as it fills; it does not allocate
  its capacity up front (measured for tokio 1.54.1 in
  `.claude/skills/rust-memory-allocators/references/hidden-allocations.md`). A hand-off that
  must not allocate uses a preallocated ring
  (`.claude/skills/rust-lock-free-concurrency/references/queues.md`).
- **Every `send` to a task on another worker is a wake-up across threads.** Batch: drain with
  `recv_many`, and send one message per burst, not one per item, where the protocol allows.

## 9. Seeing what the runtime does

**Runtime metrics** (`Handle::metrics()`, `RuntimeMetrics`). Stable in 1.54:
`num_workers`, `num_alive_tasks`, `global_queue_depth`, `worker_total_busy_duration`,
`worker_park_count`, `worker_park_unpark_count` (the last three only on targets with 64-bit
atomics, `target_has_atomic = "64"`). Behind `tokio_unstable`: local queue depth,
steal, overflow and poll counts per worker, `worker_mean_poll_time`,
`budget_forced_yield_count`, blocking-pool depth, the poll-time histogram
(`Builder::enable_metrics_poll_time_histogram`, 10 linear buckets of 100 microseconds by
default, or a logarithmic configuration), and, with the feature `schedule-latency`, a
histogram of the time between wake-up and poll.

| Reading | Meaning |
|---|---|
| Busy duration close to wall time on every worker | The runtime is saturated; scheduling delay is growing |
| Global queue depth above zero for long | Workers are not getting to work from outside; or too few workers |
| Poll-time histogram with a tail in milliseconds | Some task blocks or computes in `poll` |
| Many forced yields | Tasks that would otherwise monopolise a worker |
| High park and unpark counts at low load | Wake-ups, each a system call; candidates for batching |

**tokio-metrics** (0.5.2) turns these into rates per interval (`RuntimeMonitor`) and adds
per-task instrumentation (`TaskMonitor::instrument`): poll count, total and slow poll time,
time spent scheduled and idle. Its documentation notes that some runtime metrics need
`tokio_unstable`.

**tokio-console** (CLI 0.1.14, `console-subscriber` 0.5.0) shows live tasks with their poll
times and wake counts. It needs: tokio's `tracing` feature, the `tokio_unstable` flag, and
`console_subscriber::init()` in the program. The subscriber collects trace events for every
task and serves them over gRPC, so it is a diagnostic build, not something to leave on in a
latency-critical service. The skill pack consulted for this file pins `console-subscriber`
0.3; the current release is 0.5.0.

**Without any of them**: wrap a suspect future in a poll timer (`Timed` in
`references/async-internals.md`) and run a watchdog task as in section 5. The longest gap
the watchdog sees is the longest time any task waited for that worker.

## 10. Graceful shutdown

```rust
//! Graceful shutdown: stop accepting, let connections finish within a deadline,
//! abort what is left, and report which of the two happened.
#![forbid(unsafe_code)]

use std::io;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinSet;
use tokio::time;
use tokio_util::sync::CancellationToken;

const DRAIN_DEADLINE: Duration = Duration::from_millis(500);

/// Echoes until the peer closes or shutdown is requested. On shutdown it stops
/// reading and closes its sending side.
async fn serve(mut stream: TcpStream, shutdown: CancellationToken) -> io::Result<u64> {
    let mut buffer = [0_u8; 1024];
    let mut echoed = 0;
    loop {
        tokio::select! {
            biased;
            () = shutdown.cancelled() => break,
            read = stream.read(&mut buffer) => {
                let count = read?;
                if count == 0 {
                    break;
                }
                // In the handler, not in a branch: a write that has started is not cancelled.
                stream.write_all(&buffer[..count]).await?;
                echoed += count as u64;
            }
        }
    }
    stream.shutdown().await?;
    Ok(echoed)
}

/// Accepts until shutdown is requested, then drains the connection tasks.
async fn run(listener: TcpListener, shutdown: CancellationToken) -> (u64, usize) {
    let mut connections = JoinSet::new();
    loop {
        tokio::select! {
            biased;
            () = shutdown.cancelled() => break,
            accepted = listener.accept() => match accepted {
                Ok((stream, _peer)) => {
                    connections.spawn(serve(stream, shutdown.child_token()));
                }
                // For example the descriptor limit: wait instead of spinning.
                Err(_) => time::sleep(Duration::from_millis(10)).await,
            },
        }
    }
    // Closing the listener makes new connection attempts fail at once.
    drop(listener);

    let mut echoed = 0;
    let drain = async {
        while let Some(joined) = connections.join_next().await {
            if let Ok(Ok(bytes)) = joined {
                echoed += bytes;
            }
        }
    };
    let drained = time::timeout(DRAIN_DEADLINE, drain).await.is_ok();
    let aborted = connections.len();
    if !drained {
        // Aborts every task that is left and waits until they are gone.
        connections.shutdown().await;
    }
    (echoed, aborted)
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> io::Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let shutdown = CancellationToken::new();
    let server = tokio::spawn(run(listener, shutdown.clone()));

    let mut clients = Vec::new();
    for id in 0..3_u8 {
        let mut client = TcpStream::connect(address).await?;
        client.write_all(&[id; 100]).await?;
        let mut reply = [0_u8; 100];
        client.read_exact(&mut reply).await?;
        assert_eq!(reply, [id; 100]);
        clients.push(client);
    }

    // In a service this line is the SIGTERM handler (`tokio::signal::unix::signal`).
    shutdown.cancel();

    for mut client in clients {
        // Each client sees a clean end of stream, not a reset.
        let mut rest = Vec::new();
        assert_eq!(client.read_to_end(&mut rest).await?, 0);
    }
    let (echoed, aborted) = server.await.expect("the server task does not panic");
    assert_eq!((echoed, aborted), (300, 0));
    println!("echoed {echoed} bytes, aborted {aborted} connections");
    Ok(())
}
```
The parts, in order:

1. **A signal becomes a token.** `tokio::signal::unix::signal(SignalKind::terminate())` in a
   service; `CancellationToken` (tokio-util) to fan the request out. `child_token()` gives a
   token that is cancelled with its parent and can also be cancelled alone.
2. **Stop taking new work.** Leave the accept loop and drop the listener.
3. **Let work in flight finish, with a deadline.** `JoinSet` here; `TaskTracker`
   (`close()`, then `wait().await`) when the results are not needed.
4. **Abort what is left** and report it. `JoinSet::shutdown` aborts and waits.
5. **Shut the runtime down with a limit**: `Runtime::shutdown_timeout(d)`. Dropping a runtime
   waits without limit for `spawn_blocking` closures that have started.

Put the token branch first in a `biased` `select!`, and do work that must not be cut (a
write, a commit) in the handler of a branch, not as a branch.

## 11. Shared state

- **`std::sync::Mutex` (or `parking_lot`) for short critical sections with no `.await`
  inside.** Tokio's own documentation recommends it over the async mutex for data.
- **`tokio::sync::Mutex` when the guard must live across an `.await`**: it is fair
  (first-in first-out) and more expensive, and a lock held across I/O is a queue with no
  bound. Prefer giving the resource to one task and sending it requests.
- Locks, contention and how to measure them:
  `.claude/skills/rust-lock-free-concurrency/references/locks.md`.

## Sources

- docs.rs/tokio/1.54.1: `runtime` (module: fairness guarantee, current-thread and
  multi-thread behaviour), `runtime::Builder`, `Runtime`, `RuntimeMetrics`, `LocalRuntime`,
  `task::coop`, `task::spawn_blocking`, `task::block_in_place`, `task::LocalSet`, `select!`,
  `sync::mpsc`, `sync::Mutex`, `time::sleep`, `time::MissedTickBehavior`,
  `io::unix::AsyncFd`, `fs` (module), `#[tokio::main]`, crate page (unstable features).
- tokio.rs: "Making the Tokio scheduler 10x faster" (2019-10), "Reducing tail latencies with
  automatic cooperative task yielding" (2020-04), topics "Graceful Shutdown" and "Bridging
  with sync code", tutorial "Select".
- docs.rs: tokio-util 0.7.20 (`CancellationToken`, `TaskTracker`), tokio-metrics 0.5.2,
  console-subscriber 0.5.0. crates.io for versions and dates.
