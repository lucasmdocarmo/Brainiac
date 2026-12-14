# Async Rust with Tokio

What `async` code is and how to run it: futures and `.await`, the Tokio runtime, tasks, `select!` and
cancellation, timeouts, channels, shared state, blocking work, streams, shutdown, `Pin`, async
closures and async methods in traits. A version in brackets, such as (1.85), is the Rust release that
stabilised the item; no tag means it predates Rust 1.56 (edition 2021).

The standard library defines `Future` but ships no executor. This file uses Tokio, current major
version 1. Every example is a complete program. Each one was compiled and run on the Rust Playground
with stable Rust 1.100.1, edition 2024, passed Clippy 0.1.100 with its default lints and is left
unchanged by rustfmt, on 2026-12-07. Crate versions there: `tokio` 1.54.1, `tokio-util` 0.7.20,
`tokio-stream` 0.1.19, `futures` 0.3.34.

Several examples start the runtime with `start_paused = true`. Tokio's clock is then virtual: it jumps
forward whenever every task is waiting, so `sleep` costs no real time and the timings are exact. The
option needs Tokio's `test-util` feature and the current-thread runtime. It is for examples and tests.

The repo's runtime wins: do not add Tokio to a code base built on another executor
(`.claude/brainiac/BRAINIAC.md`, "Working on an existing repo").

## Which tool for which job

| You need | Use | Notes |
|---|---|---|
| Run two futures concurrently on the current task and wait for both | `tokio::join!`, `tokio::try_join!` | no `Send` or `'static` needed; `try_join!` stops at the first `Err` |
| Run work independently of the current task | `tokio::spawn` | the future must be `Send + 'static`; keep the `JoinHandle` |
| A changing set of tasks to wait for | `tokio::task::JoinSet` | dropping the set aborts its tasks |
| The first of several events | `tokio::select!` | the losing branches are dropped: check cancellation safety |
| A limit on how long something may take | `tokio::time::timeout` | on expiry the inner future is dropped |
| A queue of work with backpressure | `mpsc::channel(capacity)` | many senders, one receiver |
| One answer to one request | `oneshot::channel` | `send` is not async |
| Every subscriber sees every event | `broadcast::channel` | a slow receiver gets `Lagged` |
| Everyone sees the latest value only | `watch::channel` | configuration, state, shutdown flags |
| Blocking I/O or long computation | `tokio::task::spawn_blocking` | cannot be aborted once it runs |
| Tell many tasks to stop | `tokio_util::sync::CancellationToken` | with `TaskTracker` to wait for them |

## Futures, `.await` and the runtime

An `async fn` returning `T` is a function that returns an anonymous type implementing
`Future<Output = T>`. Calling it runs none of its body. The body runs when the future is polled, which
`.await` does from inside another future, and which an executor does at the top level. A future that
is never awaited or spawned does nothing; the compiler warns about it (`unused_must_use`).

`.await` is a point where the task may be suspended so the thread can run other tasks. Between two
`.await`s a task runs without interruption: Tokio's scheduling is cooperative.

`#[tokio::main]` builds a runtime and blocks the thread on the `async fn main`. The default is the
multi-thread runtime with one worker per CPU the process may use
(`std::thread::available_parallelism()`, or the `TOKIO_WORKER_THREADS` environment variable when it
is set); `#[tokio::main(flavor = "current_thread")]` runs everything on the calling thread. The program below builds the runtime by hand to show what the
attribute does.

```rust
use std::time::Duration;
use tokio::time::{Instant, sleep};

async fn measure(name: &str, delay_ms: u64) -> usize {
    sleep(Duration::from_millis(delay_ms)).await;
    name.len()
}

fn main() -> std::io::Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all() // the timer and the I/O driver
        .start_paused(true) // virtual time, for a deterministic example
        .build()?;

    runtime.block_on(async {
        let started = Instant::now();
        let pending = measure("alpha", 20); // nothing has run yet
        assert_eq!(started.elapsed(), Duration::ZERO);

        // One after the other: 20 ms, then 30 ms.
        let first = pending.await;
        let second = measure("beta", 30).await;
        assert_eq!((first, second), (5, 4));
        assert_eq!(started.elapsed(), Duration::from_millis(50));

        // Concurrently on this task: both wait at the same time, so 30 ms in total.
        let started = Instant::now();
        let (third, fourth) = tokio::join!(measure("gamma", 20), measure("delta", 30));
        assert_eq!((third, fourth), (5, 5));
        assert_eq!(started.elapsed(), Duration::from_millis(30));
    });
    Ok(())
}
```

- **`join!` is concurrency, not parallelism.** Its futures take turns on one task. For work on
  several threads, spawn tasks.
- **Never call `Runtime::block_on` from async code.** It panics when called inside a runtime.
- **`Drop` is synchronous.** Clean-up that must `.await` (flushing a connection, sending a goodbye)
  cannot live in `drop`; give the type an explicit `async fn shutdown` and call it.

## Tasks: `spawn`, `JoinHandle`, `JoinSet`

`tokio::spawn` hands a future to the runtime and returns at once. Its signature requires
`F: Future + Send + 'static` and `F::Output: Send + 'static`:

- **`'static`** because the task may outlive the function that spawned it. Move owned values in
  (`async move`, `Arc::clone`); a task cannot borrow from its spawner.
- **`Send`** because the multi-thread runtime may move a task between worker threads at any `.await`.
  A future is `Send` only if everything it holds across an `.await` is `Send`. An `Rc`, a `RefCell`
  borrow or a `std::sync::MutexGuard` alive across an `.await` makes the future not `Send`, and the
  error appears at the `spawn` call.

What a `JoinHandle` does:

- `handle.await` gives `Result<T, JoinError>`. The error means the task panicked (`is_panic()`) or was
  aborted (`is_cancelled()`). Tokio catches a panic in a task; the runtime keeps going.
- **Dropping the handle detaches the task.** It keeps running, and nobody sees its result or its panic.
- `handle.abort()` cancels the task. Awaiting the handle then gives a `JoinError` whose
  `is_cancelled()` is true, unless the task had already finished.
- When the runtime shuts down, tasks that are still pending are dropped. A spawned task is not
  guaranteed to run to completion.

`JoinSet` owns a group of tasks: `join_next().await` yields results in completion order, and dropping
the set aborts every task left in it. `join_all()` collects all results but panics if a task failed;
use the `join_next` loop when failures must be handled.

```rust
use std::time::Duration;
use tokio::task::JoinSet;

async fn checksum(id: u32, data: Vec<u8>) -> (u32, u32) {
    (id, data.iter().map(|byte| u32::from(*byte)).sum())
}

async fn reciprocal_percent(parts: u32) -> u32 {
    assert!(parts != 0, "parts must not be zero"); // a bug in the caller: a panic
    100 / parts
}

#[tokio::main]
async fn main() {
    // The Vec is moved into the task: the future owns everything it uses.
    let handle = tokio::spawn(checksum(1, vec![1, 2, 3]));
    assert_eq!(handle.await.ok(), Some((1, 6)));

    // A panic in a task stays in that task and is reported through the handle.
    let failed = tokio::spawn(reciprocal_percent(0)).await;
    assert!(failed.is_err_and(|error| error.is_panic()));

    // Aborting a task that is waiting at an `.await`.
    let sleeper = tokio::spawn(tokio::time::sleep(Duration::from_secs(3600)));
    sleeper.abort();
    assert!(sleeper.await.is_err_and(|error| error.is_cancelled()));

    // A group of tasks, collected as they finish.
    let mut set = JoinSet::new();
    for id in 0..4_u8 {
        set.spawn(checksum(u32::from(id), vec![id; 3]));
    }
    let mut results = Vec::new();
    while let Some(joined) = set.join_next().await {
        match joined {
            Ok(result) => results.push(result),
            Err(error) => eprintln!("a task failed: {error}"),
        }
    }
    results.sort_unstable(); // completion order is not spawn order
    assert_eq!(results, [(0, 0), (1, 3), (2, 6), (3, 9)]);
}
```

Bound the number of tasks. A loop that spawns one task for each incoming item without a limit grows
without bound under load: use a bounded channel, a `Semaphore`, or `buffered` on a stream (below).

## `select!`, cancellation safety and timeouts

`tokio::select!` polls several futures on the current task and runs the handler of the first one that
completes. **The other futures are dropped.** Dropping a future is how async Rust cancels: the future
simply never continues past the `.await` it was waiting at.

A future is **cancellation safe** if dropping it and creating it again loses nothing. That matters in
a loop around `select!`, where a losing branch is recreated on the next iteration. From Tokio's
documentation of `select!`:

| Cancellation safe | Not cancellation safe |
|---|---|
| `mpsc::Receiver::recv`, `broadcast::Receiver::recv`, `watch::Receiver::changed` | `AsyncReadExt::read_exact`, `read_to_end`, `read_to_string` (bytes already read are lost) |
| `TcpListener::accept` | `AsyncWriteExt::write_all` (part of the buffer may already be written) |
| `AsyncReadExt::read`, `AsyncWriteExt::write` | `Mutex::lock`, `Semaphore::acquire`, `Notify::notified` (the place in the queue is lost) |
| `StreamExt::next` on a stream | |

For your own `async fn`: it is cancellation safe if it behaves correctly when abandoned at any of its
`.await`s. A function that takes an item from a queue and then awaits before storing it is not.

Other rules of `select!`:

- **Branches are checked in random order** by default, for fairness. Start the block with `biased;`
  to check them top to bottom.
- **To keep a future's progress across iterations, create it once, pin it, and select on `&mut`.**
  A `sleep(...)` written inside the `select!` is a new timer on every iteration and may never fire.
- A branch is disabled when its `if` precondition is false or its result does not match its pattern.
  When every branch is disabled the `else` branch runs; without one, `select!` panics.

`tokio::time::timeout(duration, future)` returns `Result<T, Elapsed>`. On `Err` the inner future has
been dropped, so the same cancellation-safety question applies to it.

```rust
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::{self, timeout};

#[tokio::main(flavor = "current_thread", start_paused = true)]
async fn main() {
    let quick = timeout(Duration::from_millis(50), async { 7 }).await;
    assert_eq!(quick.ok(), Some(7));
    let slow = timeout(
        Duration::from_millis(50),
        time::sleep(Duration::from_secs(5)),
    )
    .await;
    assert!(slow.is_err()); // Elapsed: the sleep was dropped after 50 ms

    let (sender, mut receiver) = mpsc::channel::<u32>(8);
    tokio::spawn(async move {
        for n in 1..=3 {
            if sender.send(n).await.is_err() {
                break; // the receiver is gone
            }
            time::sleep(Duration::from_millis(10)).await;
        }
    }); // the sender is dropped when this task ends, which closes the channel

    // One deadline for the whole loop: created once, pinned, polled through `&mut`.
    let deadline = time::sleep(Duration::from_millis(500));
    tokio::pin!(deadline);

    let mut received = Vec::new();
    loop {
        tokio::select! {
            message = receiver.recv() => match message { // `recv` is cancellation safe
                Some(n) => received.push(n),
                None => break, // every sender has been dropped
            },
            () = &mut deadline => break,
        }
    }
    assert_eq!(received, [1, 2, 3]);
    assert!(!deadline.is_elapsed());
}
```

Put a timeout on every operation that waits on something outside the process. The right place is
usually the outermost operation (the whole request), not each read.

## Channels

| Channel | Senders, receivers | Keeps | When the buffer is full |
|---|---|---|---|
| `mpsc::channel(n)` | many, one | up to `n` messages | `send().await` waits: backpressure |
| `mpsc::unbounded_channel()` | many, one | everything | never waits: memory grows if the receiver is slow |
| `oneshot::channel()` | one, one | one value | not applicable |
| `broadcast::channel(n)` | many, many | the last `n` messages (rounded up to a power of two) | the oldest message is dropped; a receiver that missed some gets `RecvError::Lagged(count)` |
| `watch::channel(initial)` | many, many | the latest value only | not applicable: a new value replaces the old one |

- `mpsc`: `recv()` returns `None` once every sender is dropped and the buffer is empty. `send()`
  returns `Err` once the receiver is dropped. Ending a worker by dropping its sender is the usual
  shutdown signal.
- `oneshot`: put the `Sender` inside a request message to get a reply (the actor pattern below).
- `watch`: `changed().await` completes when there is a value the receiver has not seen;
  `borrow_and_update()` reads it and marks it seen. A receiver may skip intermediate values. Do not
  keep the borrowed `Ref` alive across an `.await`: it holds a read lock.
- **On a hot path, a bounded `mpsc` still allocates.** It stores messages in linked blocks of 32
  (on a 64-bit target) and frees a block once it is emptied (tokio's "Allocation behavior"
  documentation); the blocks are allocated as the queue fills, not up front: filling 4 096 slots
  made 127 allocations with tokio 1.54.1. The standard library's
  `std::sync::mpsc::sync_channel(n)` with `n > 0` preallocates its buffer. Measurements and the
  alternatives are in `.claude/skills/rust-data-messaging/references/off-the-hot-thread.md`.

```rust
use tokio::sync::{broadcast, mpsc, oneshot, watch};

enum Command {
    Add(u64),
    Total { reply: oneshot::Sender<u64> },
}

/// An actor: one task owns the state, everyone else sends it messages. No lock.
async fn counter(mut inbox: mpsc::Receiver<Command>) {
    let mut total = 0_u64;
    while let Some(command) = inbox.recv().await {
        match command {
            Command::Add(amount) => total = total.saturating_add(amount),
            Command::Total { reply } => {
                // An Err means the asker stopped waiting; there is nothing to do about it.
                let _ = reply.send(total);
            }
        }
    }
}

type BoxError = Box<dyn std::error::Error + Send + Sync>;

#[tokio::main]
async fn main() -> Result<(), BoxError> {
    let (commands, inbox) = mpsc::channel(16);
    let actor = tokio::spawn(counter(inbox));
    for amount in [5, 10, 20] {
        commands.send(Command::Add(amount)).await?;
    }
    let (reply, answer) = oneshot::channel();
    commands.send(Command::Total { reply }).await?;
    assert_eq!(answer.await?, 35);
    drop(commands); // closes the channel: the actor's loop ends
    actor.await?;

    // broadcast: every receiver gets every message sent after it subscribed.
    let (events, mut first) = broadcast::channel::<&'static str>(4);
    let mut second = events.subscribe();
    events.send("deployed")?;
    assert_eq!(
        (first.recv().await?, second.recv().await?),
        ("deployed", "deployed")
    );
    for _ in 0..6 {
        events.send("tick")?; // six messages into a buffer of four
    }
    assert!(matches!(
        first.recv().await,
        Err(broadcast::error::RecvError::Lagged(2))
    ));
    assert_eq!(first.recv().await?, "tick"); // then it continues with the oldest one kept

    // watch: only the latest value is kept.
    let (limit, mut seen) = watch::channel(10_u32);
    limit.send(20)?;
    limit.send(30)?;
    seen.changed().await?;
    assert_eq!(*seen.borrow_and_update(), 30); // 20 was never observed
    Ok(())
}
```

## Shared state: which mutex

Tokio's own documentation says that using `std::sync::Mutex` from async code is fine and often
preferable. The rule is about the guard, not about the mutex:

- **The guard is never held across an `.await`: use `std::sync::Mutex`.** Lock, read or update, and
  let the guard go in the same synchronous stretch of code. Wrap it in a type whose methods are not
  `async`, so no `.await` can get between lock and unlock.
- **The guard must be held across an `.await`: use `tokio::sync::Mutex`.** Its `lock()` is async and
  its guard is `Send`. It is the more expensive of the two, and its typical use is serialising access
  to an I/O resource such as a connection.
- **A `std::sync::MutexGuard` held across an `.await`** makes the future not `Send`, so `tokio::spawn`
  rejects it on either runtime flavor (its signature requires `Send`). Where it does compile
  (`block_on`, `spawn_local` on a `LocalSet`, a `LocalRuntime`) it can deadlock: the suspended task
  holds the lock while another task on the same thread blocks on it.
  Clippy reports it as `await_holding_lock` (group `suspicious`, on by default).
- Often no mutex is needed: give the state to one task and talk to it over a channel (the actor
  above), or use an atomic for a counter or flag.

```rust
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Short critical sections, never across an `.await`: the std mutex, hidden behind sync methods.
#[derive(Clone, Default)]
struct HitCounter {
    hits: Arc<Mutex<HashMap<String, u64>>>,
}

impl HitCounter {
    fn record(&self, path: &str) -> u64 {
        let mut hits = self
            .hits
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let count = hits.entry(path.to_owned()).or_insert(0);
        *count += 1;
        *count
    } // the guard is dropped here
}

static LOGINS: AtomicU32 = AtomicU32::new(0);

async fn log_in() -> String {
    tokio::time::sleep(Duration::from_millis(20)).await;
    let attempt = LOGINS.fetch_add(1, Ordering::Relaxed) + 1;
    format!("token-{attempt}")
}

/// The lock stays held while awaiting the login, so concurrent callers wait instead of
/// logging in a second time: this needs the async mutex.
#[derive(Default)]
struct Session {
    token: tokio::sync::Mutex<Option<String>>,
}

impl Session {
    async fn token(&self) -> String {
        let mut slot = self.token.lock().await;
        if let Some(token) = slot.as_ref() {
            return token.clone();
        }
        let fresh = log_in().await; // the guard lives across this `.await`
        *slot = Some(fresh.clone());
        fresh
    }
}

#[tokio::main]
async fn main() {
    let counter = HitCounter::default();
    let mut tasks = tokio::task::JoinSet::new();
    for _ in 0..8 {
        let counter = counter.clone();
        tasks.spawn(async move { counter.record("/health") });
    }
    let mut highest = 0;
    while let Some(Ok(count)) = tasks.join_next().await {
        highest = highest.max(count);
    }
    assert_eq!(highest, 8);

    let session = Session::default();
    let (a, b, c) = tokio::join!(session.token(), session.token(), session.token());
    assert_eq!(
        (a.as_str(), b.as_str(), c.as_str()),
        ("token-1", "token-1", "token-1")
    );
    assert_eq!(LOGINS.load(Ordering::Relaxed), 1);
}
```

## Blocking and CPU-heavy work

Tokio switches tasks only at `.await` points. Code that runs for a long time without reaching one
(blocking I/O, `std::thread::sleep`, a synchronous lock that is contended, a long computation) stops
its worker thread from running any other task, and on the current-thread runtime it stops everything.

- **Blocking calls go to `tokio::task::spawn_blocking`**, which runs a closure on a separate pool of
  threads and returns a `JoinHandle`. `tokio::fs` already does this for file operations.
- **Use the async equivalents**: `tokio::time::sleep`, not `std::thread::sleep`; `tokio::net`, not
  `std::net`.
- **A `spawn_blocking` closure cannot be aborted once it has started**, and runtime shutdown waits
  for it (indefinitely, unless `Runtime::shutdown_timeout` is used). It is for work that ends on its own.
- **The blocking pool's limit is high by default** because it is meant for I/O. For many CPU-bound
  jobs, Tokio's documentation suggests limiting them with a semaphore or using a dedicated pool such
  as `rayon`.
- `tokio::spawn` is not the tool for CPU-bound work: a spawned task still runs on the async workers.

```rust
/// A stand-in for CPU-heavy synchronous work.
fn digest(data: &[u8]) -> u64 {
    data.iter().fold(17_u64, |hash, byte| {
        hash.wrapping_mul(31).wrapping_add(u64::from(*byte))
    })
}

#[tokio::main]
async fn main() -> Result<(), tokio::task::JoinError> {
    let data = vec![7_u8; 2 * 1024 * 1024];
    let expected = digest(&data[..1024]);

    // The closure owns its input and runs on the blocking pool; this task just awaits the handle.
    let whole = tokio::task::spawn_blocking(move || (digest(&data[..1024]), digest(&data)));
    let (prefix, all) = whole.await?;

    assert_eq!(prefix, expected);
    assert_ne!(all, prefix);
    Ok(())
}
```

## Streams

A stream is the async form of an iterator: a sequence of values where getting the next one may wait.
The trait is `futures::Stream` (from the `futures-core` crate); the standard library's
`AsyncIterator` is still unstable in 1.100.
The combinators come from an extension trait: `futures::StreamExt` or `tokio_stream::StreamExt`.
Import one of them, not both, since many method names are the same.

- `stream.next().await` yields `Option<Item>`. A `for` loop does not work on a stream; use
  `while let Some(item) = stream.next().await`.
- `buffered(n)` runs up to `n` futures of a stream of futures at once and keeps their order;
  `buffer_unordered(n)` yields results as they complete. Both bound concurrency.
- `tokio_stream::wrappers` turns Tokio types into streams: `ReceiverStream`, `BroadcastStream`,
  `WatchStream`, `IntervalStream`.

```rust
use futures::stream::{self, StreamExt};
use tokio_stream::wrappers::ReceiverStream;

async fn square(n: u32) -> u32 {
    tokio::task::yield_now().await; // stands for real asynchronous work
    n * n
}

#[tokio::main]
async fn main() {
    // An async step for each item, at most three in flight, results in input order.
    let squares: Vec<u32> = stream::iter(1..=6_u32)
        .map(square)
        .buffered(3)
        .collect()
        .await;
    assert_eq!(squares, [1, 4, 9, 16, 25, 36]);

    // The closures of `filter` and `fold` return futures.
    let even_total = stream::iter(squares)
        .filter(|n| std::future::ready(n % 2 == 0))
        .fold(0, |total, n| async move { total + n })
        .await;
    assert_eq!(even_total, 4 + 16 + 36);

    // A channel receiver as a stream.
    let (sender, receiver) = tokio::sync::mpsc::channel(4);
    tokio::spawn(async move {
        for n in 1..=3_u32 {
            if sender.send(n).await.is_err() {
                break;
            }
        }
    });
    let mut incoming = ReceiverStream::new(receiver);
    let mut total = 0;
    while let Some(n) = incoming.next().await {
        total += n;
    }
    assert_eq!(total, 6);
}
```

## Structured shutdown

Tokio's shutdown guide names three parts: decide when to stop, tell every task, wait for them.

1. **When**: `tokio::signal::ctrl_c().await`, a failed health check, an admin request.
2. **Tell**: a `CancellationToken` (crate `tokio-util` 0.7). Clones share one state: `cancel()` on any
   of them completes `cancelled().await` on all. `child_token()` makes a token that is cancelled with
   its parent but can also be cancelled alone. Each task selects on `cancelled()` next to its normal
   work, then runs its own clean-up.
3. **Wait**: a `TaskTracker` (also `tokio-util`). Spawn through it, `close()` it, then `wait().await`
   completes when every tracked task has finished. Put a timeout on the wait, so one stuck task
   cannot keep the process alive for ever.

```rust
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

async fn worker(id: u32, shutdown: CancellationToken, report: mpsc::UnboundedSender<String>) {
    let mut ticks = 0_u32;
    let mut interval = tokio::time::interval(Duration::from_millis(10));
    loop {
        tokio::select! {
            () = shutdown.cancelled() => break,
            _ = interval.tick() => ticks += 1,
        }
    }
    // Clean-up runs here, after the loop: flush, close, say goodbye.
    // An Err means the main task has already stopped listening.
    let _ = report.send(format!("worker {id} stopped after {ticks} ticks"));
}

#[tokio::main(flavor = "current_thread", start_paused = true)]
async fn main() {
    let shutdown = CancellationToken::new();
    let tracker = TaskTracker::new();
    let (report, mut reports) = mpsc::unbounded_channel();

    for id in 0..3 {
        tracker.spawn(worker(id, shutdown.clone(), report.clone()));
    }
    drop(report); // only the workers hold senders now

    // A real program waits here for `tokio::signal::ctrl_c()` or another stop condition.
    tokio::time::sleep(Duration::from_millis(35)).await;

    shutdown.cancel(); // tell every worker
    tracker.close(); // no more tasks will be added
    let drained = tokio::time::timeout(Duration::from_secs(5), tracker.wait()).await;
    assert!(drained.is_ok(), "a worker did not stop in time");

    let mut stopped = 0;
    while let Some(line) = reports.recv().await {
        assert!(line.contains("stopped after 4 ticks"), "{line}");
        stopped += 1;
    }
    assert_eq!(stopped, 3);
}
```

## `Pin`, in one paragraph

`Future::poll` takes `self: Pin<&mut Self>`. The reason: the state machine the compiler builds for an
`async` block may store references to its own local variables across an `.await`, so once it has been
polled it must not be moved to another address. `Pin<P>` is a pointer wrapper that promises the
pointed-to value will not move again, unless its type is `Unpin` (most ordinary types are, and for
them `Pin` changes nothing). In everyday code this shows up in three places. `.await` pins for you.
To poll one future several times through `&mut` (a `select!` loop), pin it first with `tokio::pin!` or
`std::pin::pin!` (1.68) on the stack, or `Box::pin` on the heap. And a boxed trait-object future is
written `Pin<Box<dyn Future<Output = T> + Send>>`. Writing `poll` by hand for a type with pinned
fields needs pin projection; the `pin-project-lite` crate generates it, so no `unsafe` is written by hand.

## Async closures (1.85)

`async |args| { ... }` is an async closure. Unlike a closure that returns an `async` block
(`|args| async move { ... }`), its future may borrow from the closure's captures, so it can use a
captured `&mut` without cloning or `Arc`. The matching bounds are `AsyncFn`, `AsyncFnMut` and
`AsyncFnOnce`, in the prelude of every edition. Those three traits are not dyn compatible.

```rust
/// Calls `operation` until it succeeds or the attempts run out.
async fn retry<F>(attempts: u32, mut operation: F) -> Result<u32, String>
where
    F: AsyncFnMut(u32) -> Result<u32, String>,
{
    let mut last_error = String::from("no attempts were made");
    for attempt in 1..=attempts {
        match operation(attempt).await {
            Ok(value) => return Ok(value),
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}

#[tokio::main]
async fn main() {
    let mut log = Vec::new();

    // The closure's future borrows `log` mutably on each call.
    let result = retry(3, async |attempt| {
        log.push(attempt);
        if attempt < 3 {
            Err(format!("attempt {attempt} failed"))
        } else {
            Ok(attempt * 10)
        }
    })
    .await;

    assert_eq!(result, Ok(30));
    assert_eq!(log, [1, 2, 3]);
    assert_eq!(
        retry(2, async |n| Err(format!("attempt {n} failed"))).await,
        Err(String::from("attempt 2 failed"))
    );
}
```

## Async methods in traits (1.75)

`async fn` is allowed in traits, with three limits in Rust 1.100. The detail and a longer example are
in `references/traits.md`, section "`async fn` in traits".

- The trait cannot say that the returned future is `Send` unless the method is declared as
  `fn name(&self) -> impl Future<Output = T> + Send`. Code that spawns such futures needs that form.
- `async fn` in a public trait gets the `async_fn_in_trait` warning for that reason.
- A trait with an `async fn` is not dyn compatible. For `dyn Trait`, return
  `Pin<Box<dyn Future<Output = T> + Send + '_>>`, by hand or with the `async-trait` crate.

```rust
use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

trait Notifier: Send + Sync {
    /// Declared with `impl Future + Send` so that callers may spawn it.
    fn notify(&self, message: &str) -> impl Future<Output = bool> + Send;
}

#[derive(Default)]
struct CountingNotifier {
    sent: AtomicUsize,
}

impl Notifier for CountingNotifier {
    async fn notify(&self, message: &str) -> bool {
        tokio::task::yield_now().await;
        self.sent.fetch_add(1, Ordering::Relaxed);
        !message.is_empty()
    }
}

fn notify_in_background<N: Notifier + 'static>(
    notifier: Arc<N>,
    message: String,
) -> tokio::task::JoinHandle<bool> {
    tokio::spawn(async move { notifier.notify(&message).await })
}

#[tokio::main]
async fn main() {
    let notifier = Arc::new(CountingNotifier::default());
    let delivered =
        notify_in_background(Arc::clone(&notifier), String::from("build finished")).await;
    assert_eq!(delivered.ok(), Some(true));
    assert_eq!(notifier.sent.load(Ordering::Relaxed), 1);
}
```
