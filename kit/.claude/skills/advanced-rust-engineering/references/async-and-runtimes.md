# Domain 5 — Async, Futures, and Runtime Internals

Read this for anything involving `async`, `.await`, tokio, executors, or a latency
problem in an async service.

## The mechanism

`async fn` compiles to a state machine implementing `Future`:

```rust
// std::future::Future, as the standard library declares it
use std::pin::Pin;
use std::task::{Context, Poll};

pub trait Future {
    type Output;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output>;
}
```

The executor calls `poll`. The future either returns `Ready(v)`, or returns `Pending`
**after arranging for the waker in `cx` to be called** when progress becomes possible.
That contract is the entire protocol: a future that returns `Pending` without
registering a waker hangs forever; a future that wakes spuriously burns CPU.

Each `.await` is a suspension point, and the compiler generates a variant of the state
enum holding exactly the locals live across it:

```
async fn handle(req) { let buf = read(&mut sock).await; parse(&buf).await; }

state machine:
 +----------------+   poll   +---------------------+   poll   +---------------+
 | Start          |--------->| AwaitingRead        |--------->| AwaitingParse |---> Ready
 | holds: req     |          | holds: req, sock    |          | holds: buf    |
 +----------------+          +---------------------+          +---------------+
 size = at least the largest variant: this is why a big future is a big allocation
```

Two consequences to teach every time: the future must be large enough for the largest
set of locals live across any one await point, and it contains the futures it awaits
(large futures cause stack and memory surprises — measure with `size_of_val` and
`Box::pin` the outliers), and locals held across an `await` are held in the state
machine, which is why holding a `std::sync::MutexGuard` across `.await` makes the
future `!Send` (a compile error as soon as it is passed to `tokio::spawn`, which
requires `Send` on both runtime flavors) and is a design error even where it compiles
(Clippy `await_holding_lock`).

## `Pin`

The state machine can hold references into itself (a `&buf` created before an `await`
and used after), so it must not move after polling begins. `Pin<P>` is the type-level
promise it will not. `Unpin` marks types for which moving is harmless. It is an auto
trait implemented for almost every type; the exceptions are `PhantomPinned`, the
futures the compiler generates for `async fn` and `async` blocks, and types that
contain either. Practically:

- `tokio::spawn` takes `Future + Send + 'static` (with a `Send + 'static` output) and
  stores and pins the future in the task it allocates.
- Holding a future in a struct means `Pin<Box<dyn Future>>`, or a generic field that
  the struct pins structurally.
- `std::pin::pin!` (Rust 1.68) pins a future to the current stack frame without
  allocating — the right tool for a future polled across iterations of a `select!`
  loop.

## Cooperative scheduling and the budget

Tokio gives each task a budget of operations on Tokio resources per poll (128 in the
source of tokio 1.54; the number is an implementation detail, not documented API).
When exhausted, a resource returns `Pending` and reschedules, so one busy task cannot
starve the worker. This is why:

- **CPU-bound work in async blocks everything on that worker.** The budget only covers
  tokio resources; a compute loop between awaits blocks the thread for as long as it
  runs and every task queued behind it inherits that delay. Move it to
  `tokio::task::spawn_blocking` (for blocking calls; such a task cannot be aborted
  once it has started) or `rayon` (for CPU parallelism), or insert
  `tokio::task::yield_now().await`.
- **A blocking syscall in async is worse than in sync code**, because it holds a
  worker that is meant to serve many tasks (`.claude/rules/rust/performance.md`).

Diagnostic: `tokio-console` shows per-task poll durations and busy time. Any task with
a long poll duration is the culprit. It needs tokio's `tracing` feature, the
`tokio_unstable` cfg flag (`RUSTFLAGS="--cfg tokio_unstable"`) and the
`console-subscriber` crate (0.5.0) in the program.

## The multi-thread scheduler

```
 worker 0                       worker 1
+-------------+                +-------------+
| LIFO slot   |                | LIFO slot   |  last woken task, runs next
+-------------+                +-------------+
| local queue |<---- steal ----| local queue |  a hungry worker takes half the victim's queue
| (bounded)   |                | (bounded)   |
+-------------+                +-------------+
        \                            /
         +---- global injection queue ----+     spawns from outside the runtime, and
                                                 overflow when a local queue is full
```

This is the multi-thread scheduler as the tokio 1.54 `runtime` documentation describes
it ("behavior at the time of writing"): a local queue holds at most 256 tasks, and a
steal moves half of the victim's local queue. The LIFO slot optimizes message-passing
ping-pong (a task woken by another task on the same worker runs next). Work stealing
keeps workers busy at the cost of occasionally moving a task to another core — which
is exactly the trade-off thread-per-core runtimes reject.

`current_thread` vs `multi_thread`: the single-threaded flavor has no work stealing
and no LIFO slot, and is the right choice when you shard by core yourself.
`tokio::spawn` requires `Send` on both flavors; tasks that are not `Send` go through
`tokio::task::LocalSet` and `spawn_local`, or a `tokio::runtime::LocalRuntime` (stable in
tokio 1.54.1). Thread-per-core runtimes, io_uring and the scheduler's tuning knobs are covered in
`.claude/skills/rust-async-io-networking/SKILL.md`.

## Thread-per-core and io_uring

| Runtime | Model | When |
| --- | --- | --- |
| `tokio` multi-thread | Work-stealing, epoll on Linux | Default; largest ecosystem |
| `tokio` current-thread × N, pinned | Manual sharding, epoll on Linux | No cross-core task migration |
| `glommio` | Thread-per-core, io_uring; Linux only | Last release 0.9.0 (March 2024): not a foundation for new work |
| `monoio` | Thread-per-core, io_uring (epoll and kqueue as fallback drivers), no `Send` bound on tasks | Last release 0.2.4 (August 2024) although the repository is active: evaluate from the repository |
| `compio` | Thread-per-core, completion-based: io_uring, IOCP on Windows, polling elsewhere | The actively released option (0.19.2, August 2026); pre-1.0, so expect breaking releases |

Release dates are from crates.io on 2026-12-07; the state of each project is tracked in
`.claude/skills/rust-async-io-networking/references/thread-per-core-and-io-uring.md`.

io_uring's win is batching: submit many operations and reap many completions with one
(or zero) syscalls, versus at least one syscall per operation with epoll + read. For
a service doing very many small I/Os, the syscall count per operation is what
changes; measure whether it is the bottleneck first. The cost is Linux-only,
kernel-version sensitivity, and a smaller ecosystem.

Thread-per-core's win is that a connection's data, task, and cache lines all stay on
one core — no stealing, no cross-core wakeups. The cost is that you must shard the
work evenly yourself; one hot shard has no relief. Whether the tail latency improves
for a given service is a measurement, not a given.

## Cancellation

Dropping a future cancels it at its last suspension point. This makes `select!` sharp:

```rust
// fragment: inside an async fn; `do_work`, `handle`, `timeout_path` and `dur` are the caller's
tokio::select! {
    // If the timeout wins, the `do_work` future is dropped at the `.await` it had reached.
    res = do_work() => handle(res),
    _ = tokio::time::sleep(dur) => timeout_path(),
}
```

If `do_work` had already consumed an item from a channel and was about to process it,
that item is lost. A future is **cancel-safe** when dropping it between polls loses no
observable work. `tokio::sync::mpsc::Receiver::recv` is cancel-safe; a manually written
read-then-process loop usually is not. The remedies:

1. Use only cancel-safe futures directly in `select!` branches.
2. Otherwise `pin!` the future outside the loop and poll the same instance across
   iterations, so it resumes rather than restarts.
3. For work that must complete, `tokio::spawn` it and select on `&mut handle` —
   awaiting `&mut JoinHandle` is cancel safe, and dropping a `JoinHandle` detaches the
   task instead of cancelling it.

Structured cancellation across a subsystem: `tokio_util::sync::CancellationToken` (or
a `watch` channel) for shutdown fan-out, and `tokio_util::task::TaskTracker` or
`tokio::task::JoinSet` to await completion.

## Graceful shutdown pattern

```
SIGTERM ──> cancel token fires ──> listeners stop accepting
                                └─> in-flight requests get `drain_timeout` to finish
                                └─> JoinSet awaited, or force-abort at the deadline
                                └─> flush telemetry, then exit 0
```

Kubernetes sends SIGTERM, waits up to `terminationGracePeriodSeconds`, then sends
SIGKILL. Match the drain
timeout to it with margin, and remove the pod from the load balancer before draining
(fail the readiness probe first, sleep past the endpoint propagation delay, then
drain) — otherwise a correct drain still drops in-flight requests.

## Async traits

Stable since Rust 1.75: `async fn` in traits, desugaring to a method that returns
`impl Future` (return-position `impl Trait` in traits). Three limits to know:

- A caller that is generic over the trait cannot require the returned future to be
  `Send` (the syntax for that, return type notation, is still unstable in Rust 1.100),
  so `tokio::spawn(async move { t.fetch().await })` with `T: Fetch` does not
  compile. The trait author decides: declare the method as
  `fn fetch(&self) -> impl Future<Output = T> + Send`, or generate a `Send` variant of
  the trait with `#[trait_variant::make(Send)]` (crate `trait-variant`). This is why
  the compiler warns about a bare `async fn` in a public trait (lint
  `async_fn_in_trait`).
- A trait with an `async fn` (or any `-> impl Trait` method) is not dyn compatible.
  `trait_variant` does not change that. For `dyn Trait`, use the `async-trait` macro,
  which rewrites each method to return `Pin<Box<dyn Future + Send + 'async_trait>>`, or write
  that return type by hand.
- `async-trait` boxes every call: one allocation and one indirect call per invocation.
  Fine at request granularity, wrong in a hot loop. Prefer native `async fn` in traits
  with generic (not `dyn`) call sites where the cost matters.

## Async performance checklist

1. Is any task's poll duration long? (`tokio-console`) → move CPU work off the runtime.
2. Are channels unbounded? → replace with bounded, decide the overflow policy.
3. Is a lock held across `.await`? → restructure; compute outside the guard.
4. Is `spawn` called per small item? → batch; each spawn is an allocation plus queue
   traffic.
5. How large are the futures? → `size_of_val`; box the outliers.
6. Is the work uniform across cores? → if yes, thread-per-core with pinning is worth
   measuring against work stealing; if no, keep work stealing.
7. Is the syscall count per request above a handful? → consider io_uring or batching.
