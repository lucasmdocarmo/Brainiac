# Async internals: `Future`, `Waker`, `Pin`, state machines, cancellation, `Send`

What the compiler and the standard library give you before any runtime is involved, and what
each part costs on a hot path. Checked on 2026-11-27 against the standard library
documentation, the Reference and the release notes for Rust 1.100.0. Every example is a
complete program, built and run on the Rust Playground (stable 1.100.0, edition 2024) and
clean under Clippy; the one with `unsafe` also ran clean under Miri. Run again on
2026-12-07 with stable 1.100.1 (same output and sizes), with Miri under both Stacked and
Tree Borrows.

The shorter treatment of the same subject is in
`.claude/skills/rust-idioms/references/async.md` (how to use async with Tokio) and
`.claude/skills/advanced-rust-engineering/references/async-and-runtimes.md` (the mechanism in
two pages). This file goes one level down: it builds the pieces.

## 1. The contract

A future is a value with one method. The whole protocol between a future and whatever runs it
is in the documentation of `Future::poll`:

| Rule (std documentation) | What it means for your code |
|---|---|
| `poll` returns `Ready(value)`, or `Pending` after arranging for the current task to be woken | A `Pending` with no waker stored anywhere is a task that never runs again |
| "only the `Waker` from the `Context` passed to the most recent call should be scheduled to receive a wakeup" | A future that is polled again must replace the waker it stored. `Waker::clone_from` skips the clone when both would wake the same task (`will_wake`, which may answer `false` for equal wakers) |
| `poll` "should strive to return quickly, and should not block" | Time inside `poll` is time every other task on that thread waits |
| "Once a future has finished, clients should not poll it again"; doing so "may panic, block forever, or cause other kinds of problems" but never undefined behaviour | A future written by hand must tolerate nothing after `Ready`, and a caller must stop |
| `Waker` is `Send + Sync`; `wake` may be called from any thread, any number of times | The executor's wake path is a cross-thread hand-off: an atomic, a queue push, sometimes a system call to unpark a thread |
| A future does nothing until it is polled | `async fn` returns at once; the work starts at the first `.await` or `spawn` |

`Waker` is built from the safe `Wake` trait (`impl Wake for T`, then `Waker::from(Arc<T>)`,
Rust 1.51) or from a raw vtable (`RawWaker`, `Waker::new`, 1.83). `Waker::noop()` (1.85) is a
waker that does nothing: enough to poll a future by hand in a test.

What an `.await` is: a loop that polls the inner future and, on `Pending`, returns `Pending`
from the enclosing future. There is no hidden thread and no allocation in `.await` itself.
Allocation enters through `spawn` (the task), `Box::pin` and `dyn Future`.

## 2. An executor and two futures by hand

The program below is a complete single-threaded executor with a spawner, a timer future backed
by one timer thread, and a yield future. It uses only the standard library and no `unsafe`.

```rust
//! A single-threaded executor, a timer future and a yield future, with the standard library only.
#![forbid(unsafe_code)]

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::task::{Context, Poll, Wake, Waker};
use std::thread;
use std::time::{Duration, Instant};

type BoxFuture = Pin<Box<dyn Future<Output = ()> + Send>>;

/// One spawned future plus what a waker needs to put it back on the run queue.
struct Task {
    /// `None` once the future has completed, so a late wake-up polls nothing.
    future: Mutex<Option<BoxFuture>>,
    run_queue: Sender<Arc<Task>>,
    /// True while the task is in the run queue: many wake-ups enqueue it once.
    queued: AtomicBool,
}

impl Wake for Task {
    fn wake(self: Arc<Self>) {
        if !self.queued.swap(true, Ordering::AcqRel) {
            // The receiver lives as long as the executor. If it is gone, the task is dropped here.
            let _ = self.run_queue.send(Arc::clone(&self));
        }
    }
}

struct Executor {
    run_queue: Receiver<Arc<Task>>,
    spawner: Sender<Arc<Task>>,
    live: Arc<AtomicUsize>,
}

#[derive(Clone)]
struct Spawner {
    run_queue: Sender<Arc<Task>>,
    live: Arc<AtomicUsize>,
}

impl Spawner {
    fn spawn(&self, future: impl Future<Output = ()> + Send + 'static) {
        self.live.fetch_add(1, Ordering::AcqRel);
        let task = Arc::new(Task {
            future: Mutex::new(Some(Box::pin(future))),
            run_queue: self.run_queue.clone(),
            queued: AtomicBool::new(true),
        });
        // `send` fails only when the executor is gone; the task is then dropped unrun.
        let _ = self.run_queue.send(task);
    }
}

impl Executor {
    fn new() -> Self {
        let (spawner, run_queue) = channel();
        Self {
            run_queue,
            spawner,
            live: Arc::new(AtomicUsize::new(0)),
        }
    }

    fn spawner(&self) -> Spawner {
        Spawner {
            run_queue: self.spawner.clone(),
            live: Arc::clone(&self.live),
        }
    }

    /// Polls tasks until every spawned task has completed. Returns the number of polls.
    fn run(&self) -> u64 {
        let mut polls = 0;
        while self.live.load(Ordering::Acquire) > 0 {
            // Blocks while no task is runnable: the thread sleeps until a waker sends one.
            let Ok(task) = self.run_queue.recv() else {
                break;
            };
            // Clear the flag before polling: a wake-up during the poll must enqueue the task again.
            task.queued.store(false, Ordering::Release);
            let waker = Waker::from(Arc::clone(&task));
            let mut cx = Context::from_waker(&waker);
            let mut slot = task
                .future
                .lock()
                .expect("a task does not panic while polled");
            if let Some(future) = slot.as_mut() {
                polls += 1;
                if future.as_mut().poll(&mut cx).is_ready() {
                    *slot = None;
                    self.live.fetch_sub(1, Ordering::AcqRel);
                }
            }
        }
        polls
    }
}

/// What the timer thread and one `Sleep` future share.
#[derive(Default)]
struct SleepState {
    fired: bool,
    waker: Option<Waker>,
}

/// One thread serves every sleeping future: a min-heap of deadlines and a condition variable.
struct Timer {
    queue: Mutex<BinaryHeap<Reverse<(Instant, u64)>>>,
    entries: Mutex<Vec<(u64, Arc<Mutex<SleepState>>)>>,
    changed: Condvar,
    next_id: AtomicUsize,
}

impl Timer {
    fn start() -> Arc<Self> {
        let timer = Arc::new(Self {
            queue: Mutex::new(BinaryHeap::new()),
            entries: Mutex::new(Vec::new()),
            changed: Condvar::new(),
            next_id: AtomicUsize::new(0),
        });
        let worker = Arc::clone(&timer);
        thread::spawn(move || worker.serve());
        timer
    }

    fn sleep(&self, duration: Duration) -> Sleep {
        let state = Arc::new(Mutex::new(SleepState::default()));
        let id = self.next_id.fetch_add(1, Ordering::Relaxed) as u64;
        self.entries
            .lock()
            .expect("timer lock")
            .push((id, Arc::clone(&state)));
        self.queue
            .lock()
            .expect("timer lock")
            .push(Reverse((Instant::now() + duration, id)));
        self.changed.notify_one();
        Sleep { state }
    }

    fn serve(&self) {
        let mut queue = self.queue.lock().expect("timer lock");
        loop {
            let now = Instant::now();
            match queue.peek().copied() {
                Some(Reverse((deadline, id))) if deadline <= now => {
                    queue.pop();
                    let state = {
                        let mut entries = self.entries.lock().expect("timer lock");
                        let at = entries
                            .iter()
                            .position(|(entry, _)| *entry == id)
                            .expect("every queued id has an entry");
                        entries.swap_remove(at).1
                    };
                    // Set the flag and take the waker under the lock; call it after unlocking.
                    let waker = {
                        let mut state = state.lock().expect("sleep lock");
                        state.fired = true;
                        state.waker.take()
                    };
                    if let Some(waker) = waker {
                        waker.wake();
                    }
                }
                Some(Reverse((deadline, _))) => {
                    queue = self
                        .changed
                        .wait_timeout(queue, deadline - now)
                        .expect("timer lock")
                        .0;
                }
                None => queue = self.changed.wait(queue).expect("timer lock"),
            }
        }
    }
}

/// A hand-written leaf future: completes when the timer thread sets `fired`.
struct Sleep {
    state: Arc<Mutex<SleepState>>,
}

impl Future for Sleep {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        // The flag is checked and the waker stored under one lock, so the timer thread either
        // sees the waker or has already set the flag. That closes the lost wake-up window.
        let mut state = self.state.lock().expect("sleep lock");
        if state.fired {
            return Poll::Ready(());
        }
        // Only the waker of the most recent poll may be woken: replace an older one.
        match state.waker.as_mut() {
            Some(stored) => stored.clone_from(cx.waker()),
            None => state.waker = Some(cx.waker().clone()),
        }
        Poll::Pending
    }
}

/// Returns `Pending` once, after asking to be polled again: a cooperative yield.
struct YieldNow {
    yielded: bool,
}

impl Future for YieldNow {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.yielded {
            return Poll::Ready(());
        }
        self.yielded = true;
        cx.waker().wake_by_ref();
        Poll::Pending
    }
}

fn main() {
    let executor = Executor::new();
    let spawner = executor.spawner();
    let timer = Timer::start();
    let order = Arc::new(Mutex::new(Vec::new()));

    for (name, millis) in [("slow", 30_u64), ("fast", 10), ("medium", 20)] {
        let timer = Arc::clone(&timer);
        let order = Arc::clone(&order);
        spawner.spawn(async move {
            timer.sleep(Duration::from_millis(millis)).await;
            order.lock().expect("order lock").push(name);
        });
    }
    let counter = Arc::new(AtomicUsize::new(0));
    for _ in 0..2 {
        let counter = Arc::clone(&counter);
        spawner.spawn(async move {
            for _ in 0..3 {
                counter.fetch_add(1, Ordering::Relaxed);
                YieldNow { yielded: false }.await;
            }
        });
    }

    let started = Instant::now();
    let polls = executor.run();
    let order = order.lock().expect("order lock");
    assert_eq!(*order, ["fast", "medium", "slow"]);
    assert_eq!(counter.load(Ordering::Relaxed), 6);
    // Three sleepers: two polls each. Two yielders: four polls each.
    assert_eq!(polls, 14);
    assert!(started.elapsed() >= Duration::from_millis(30));
    println!("order {order:?}, {polls} polls");
}
```
What to take from it:

- **A task is the future plus the means to reschedule it.** `Wake::wake` pushes the task onto
  the run queue. The `queued` flag makes ten wake-ups one queue entry; clearing it before the
  poll makes a wake-up that arrives during the poll count.
- **The leaf future decides and stores under one lock.** `Sleep::poll` checks `fired` and
  stores the waker while holding the mutex; the timer sets `fired` and takes the waker while
  holding it. Check-then-store without the lock loses the wake-up when the timer fires in
  between.
- **Wake after unlocking.** `waker.wake()` runs executor code. Calling it under your own lock
  invites a lock-order problem.
- **The executor sleeps in `recv` when nothing is runnable.** Every runtime has this point:
  Tokio sleeps in `epoll_wait`. Waking from it costs a system call on the waker's side and a
  context switch on the sleeper's side, which is the latency a busy-poll loop removes
  (`references/thread-per-core-and-io-uring.md`).

What a production runtime does differently, and why this one is not for a hot path: it
allocates per spawn (`Arc` and `Box`), locks a mutex per poll, uses an unbounded channel as
the run queue, and has one thread. Tokio's multi-thread scheduler makes one
allocation per task, uses a fixed-size queue per worker and steals work between workers
(`references/tokio-runtime.md`).

## 3. `Pin` and structural pinning

A future produced by `async` may hold a reference to one of its own locals across an
`.await` (`work()` in the next example does). Moving such a value would leave the reference
pointing at the old address. `poll` therefore takes `Pin<&mut Self>`: a pointer that promises
the value will not move again before it is dropped.

- **`Unpin`** is an auto trait that says "moving me is harmless even when pinned". Almost
  every type has it. The exceptions are `PhantomPinned`, the futures the compiler generates
  for `async fn` and `async` blocks, and any type that contains one of those. For an `Unpin`
  type, `Pin` does nothing (`Pin::new`, `Pin::get_mut` are safe).
- **Pinning a value you own**: `Box::pin(future)` (heap; the box can then be moved freely) or
  `std::pin::pin!(future)` (Rust 1.68; pins to the current stack frame without allocating).
  Since Rust 1.97, `pin!(x)` with `x: &mut T` always gives `Pin<&mut &mut T>`; from 1.88 to
  1.96 a deref coercion could wrongly give `Pin<&mut T>` (release notes for 1.97).
- **A projection** turns `Pin<&mut Struct>` into access to a field. The choice is per field:
  - *structurally pinned* (`Pin<&mut Field>`): needed when the field is itself a future you
    will poll;
  - *not structurally pinned* (`&mut Field`): for plain data such as counters.
- **Structural pinning has four obligations** (module documentation of `std::pin`): the struct
  is `Unpin` only if the pinned fields are; its destructor must treat `self` as pinned, so it
  must not move those fields, and the struct must not be `#[repr(packed)]`; the pinned fields'
  destructors run before the storage is reused; and no other operation moves the fields out
  while the struct is pinned.

The example is a wrapper that times every poll of the future inside it, which is also a
useful tool: a poll that takes long is a stall for every other task on the thread. It is
written twice: with the projection by hand, and with `pin-project-lite` (0.2.19 of
2026-12-02 is current and is what the Playground built on 2026-12-07), which generates the
projection and leaves no `unsafe` in your crate.

```rust
//! A wrapper future that measures the polls of the future inside it, written twice:
//! with a hand-written pin projection and with `pin-project-lite`.
use std::future::Future;
use std::pin::{Pin, pin};
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PollStats {
    pub polls: u32,
    pub longest: Duration,
    pub total: Duration,
}

/// `inner` is structurally pinned; `stats` is not.
pub struct Timed<F> {
    inner: F,
    stats: PollStats,
}

impl<F> Timed<F> {
    pub fn new(inner: F) -> Self {
        Self {
            inner,
            stats: PollStats::default(),
        }
    }
}

impl<F: Future> Future for Timed<F> {
    type Output = (F::Output, PollStats);

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        // SAFETY: nothing is moved out of `this`. `inner` is only reached through the
        // `Pin` made below. `stats` is `Copy` data that no pinned pointer refers to.
        let this = unsafe { self.get_unchecked_mut() };
        // SAFETY: `inner` is structurally pinned. `Timed` has no `Drop` impl, has no
        // `Unpin` impl of its own (the automatic one requires `F: Unpin`), is not
        // `repr(packed)`, and never moves `inner` after it has been pinned.
        let inner = unsafe { Pin::new_unchecked(&mut this.inner) };

        let started = Instant::now();
        let result = inner.poll(cx);
        let spent = started.elapsed();

        this.stats.polls += 1;
        this.stats.total += spent;
        this.stats.longest = this.stats.longest.max(spent);
        result.map(|output| (output, this.stats))
    }
}

pin_project_lite::pin_project! {
    /// The same type with the projection generated, and no `unsafe` in this crate.
    pub struct TimedLite<F> {
        #[pin]
        inner: F,
        stats: PollStats,
    }
}

impl<F: Future> Future for TimedLite<F> {
    type Output = (F::Output, PollStats);

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.project();
        let started = Instant::now();
        let result = this.inner.poll(cx);
        let spent = started.elapsed();
        this.stats.polls += 1;
        this.stats.total += spent;
        this.stats.longest = this.stats.longest.max(spent);
        result.map(|output| (output, *this.stats))
    }
}

/// Pending on the first poll, ready on the second.
struct TwoStep {
    polled: bool,
}

impl Future for TwoStep {
    type Output = u32;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<u32> {
        if self.polled {
            return Poll::Ready(7);
        }
        self.polled = true;
        cx.waker().wake_by_ref();
        Poll::Pending
    }
}

async fn work() -> u32 {
    let local = [1_u32, 2, 3];
    // `view` borrows `local` across the await: this future refers to itself.
    let view = &local;
    let step = TwoStep { polled: false }.await;
    view.iter().sum::<u32>() + step
}

/// Polls a future to completion on this thread with a waker that does nothing.
fn drive<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut cx) {
            return output;
        }
    }
}

fn main() {
    let (value, stats) = drive(Timed::new(work()));
    assert_eq!((value, stats.polls), (13, 2));
    assert!(stats.longest <= stats.total);

    let (value, stats) = drive(TimedLite {
        inner: work(),
        stats: PollStats::default(),
    });
    assert_eq!((value, stats.polls), (13, 2));
    println!("value {value}, {} polls", stats.polls);
}
```
Prefer the macro. The hand-written version exists here to show what the two `unsafe` lines
claim; in a repository it is two proofs to maintain for no gain. `pin-project` (1.2.0) is the
procedural-macro alternative with more features (enums, pinned drop).

## 4. The state machine and its size

For each `async fn` or block the compiler generates an anonymous type, in effect an enum with
one variant per suspension point. A variant stores the locals that are alive across that
`.await`, including the future being awaited. Two consequences:

- the future is as large as its largest variant;
- a future contains, inline, every future it awaits. A deep call chain of `async fn` is one
  flat value, with no allocation and no pointer chasing, and it can be large.

The layout is not specified by the language. The numbers below are measured, with
`size_of_val`, on rustc 1.100.0 for x86-64 (the same in debug and release builds):

```rust
//! How large the compiler makes a future, measured with `size_of_val`.
use std::future::Future;
use std::hint::black_box;
use std::pin::Pin;
use std::task::{Context, Poll};

/// Pending once, so that an `.await` on it is a real suspension point.
struct Tick(bool);

impl Future for Tick {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.0 {
            return Poll::Ready(());
        }
        self.0 = true;
        cx.waker().wake_by_ref();
        Poll::Pending
    }
}

fn checksum(bytes: &[u8]) -> u64 {
    bytes.iter().map(|&byte| u64::from(byte)).sum()
}

/// The buffer is used after the await, so it is stored in the future.
async fn buffer_across_await() -> u64 {
    let buffer = black_box([0_u8; 4096]);
    Tick(false).await;
    checksum(&buffer)
}

/// The buffer is dead before the await, so it stays on the stack of `poll`.
async fn buffer_before_await() -> u64 {
    let sum = {
        let buffer = black_box([0_u8; 4096]);
        checksum(&buffer)
    };
    Tick(false).await;
    sum
}

/// Two sub-futures awaited one after the other can share the same bytes.
async fn sequential() -> u64 {
    let first = buffer_across_await().await;
    let second = buffer_across_await().await;
    first + second
}

/// Two sub-futures alive at the same time are both stored.
async fn both_alive() -> u64 {
    let first = buffer_across_await();
    let second = buffer_across_await();
    first.await + second.await
}

/// A future passed by value and awaited.
async fn forward<F: Future<Output = u64>>(future: F) -> u64 {
    future.await
}

/// The same with the large future on the heap: this future stores one pointer.
async fn boxed() -> u64 {
    Box::pin(buffer_across_await()).await
}

fn main() {
    let rows = [
        ("Tick", size_of_val(&Tick(false))),
        ("buffer_across_await()", size_of_val(&buffer_across_await())),
        ("buffer_before_await()", size_of_val(&buffer_before_await())),
        ("sequential()", size_of_val(&sequential())),
        ("both_alive()", size_of_val(&both_alive())),
        (
            "forward(buffer_across_await())",
            size_of_val(&forward(buffer_across_await())),
        ),
        (
            "forward(forward(buffer_across_await()))",
            size_of_val(&forward(forward(buffer_across_await()))),
        ),
        ("boxed()", size_of_val(&boxed())),
    ];
    for (name, bytes) in rows {
        println!("{bytes:>6}  {name}");
    }
    // What the language guarantees is less than what is printed: only these relations
    // are safe to rely on.
    assert!(size_of_val(&buffer_across_await()) >= 4096);
    assert!(size_of_val(&buffer_before_await()) < 4096);
    assert!(size_of_val(&both_alive()) >= 2 * 4096);
    assert!(size_of_val(&boxed()) < 4096);
}
```
```text
     1  Tick
  4098  buffer_across_await()
    16  buffer_before_await()
  4120  sequential()
  8216  both_alive()
  8197  forward(buffer_across_await())
 16395  forward(forward(buffer_across_await()))
    16  boxed()
```

Reading the result:

- **A local that is used after an `.await` is in the future; one that is dead before it is
  not.** A 4 KiB buffer scoped before the await costs nothing in the future.
- **Sub-futures awaited in sequence share space; sub-futures alive together add up.**
- **Passing a future by value into an `async fn` and awaiting it stores it twice** in
  rustc 1.100.0 (once as the captured argument, once as the future being awaited). Each
  generic `async` wrapper layer doubles the size. This is a known inefficiency of the
  current code generation, not a language rule; measure on your compiler.
- **`Box::pin` replaces the bytes with a pointer**, at the price of an allocation when the
  future is created.

What size costs: `tokio::spawn` moves the future into the task allocation, so the future's
size is the allocation's size, and a large future is first built on the stack and then
copied. Clippy's `large_futures` (group `pedantic`, off by default) reports futures above
`future-size-threshold`, 16384 bytes by default.

Rules that follow:

- Keep large buffers out of futures: scope them before the await, or own them in a
  long-lived struct (a connection object) that the future borrows.
- Box the rare, large branch (`Box::pin(slow_path()).await`) so the common path stays small.
- Measure with `size_of_val(&future)` in a test and assert an upper bound for the hot tasks.

## 5. Cancellation

A future is cancelled by dropping it. It then stops at the `.await` where it last returned
`Pending`, and its locals are dropped. There is no other mechanism: no exception, no signal
to the code. `select!`, `timeout` and an aborted task are all a drop.

```rust
//! Cancellation is a drop at an await point. Shown with manual polls, so it is deterministic.
#![forbid(unsafe_code)]

use std::collections::VecDeque;
use std::future::Future;
use std::pin::{Pin, pin};
use std::task::{Context, Poll, Waker};

/// Pending on the first poll: stands for "the downstream was not ready".
struct NotReadyOnce(bool);

impl Future for NotReadyOnce {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<()> {
        if self.0 {
            return Poll::Ready(());
        }
        self.0 = true;
        Poll::Pending
    }
}

/// Not cancel-safe: between the two steps the message exists only inside this future.
async fn forward_unsafe(input: &mut VecDeque<u32>, output: &mut Vec<u32>) {
    if let Some(message) = input.pop_front() {
        NotReadyOnce(false).await;
        output.push(message);
    }
}

/// Cancel-safe: wait first, then take and deliver with no await in between.
async fn forward_safe(input: &mut VecDeque<u32>, output: &mut Vec<u32>) {
    NotReadyOnce(false).await;
    if let Some(message) = input.pop_front() {
        output.push(message);
    }
}

/// Runs in `Drop`, so it also runs when the future is cancelled.
struct InFlight<'a>(&'a mut u32);

impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        *self.0 -= 1;
    }
}

async fn tracked(in_flight: &mut u32) {
    *in_flight += 1;
    let _guard = InFlight(in_flight);
    NotReadyOnce(false).await;
}

/// Polls once and then drops the future, which is what a lost `select!` branch
/// or an expired time-out does to it.
fn poll_once_then_drop(future: impl Future<Output = ()>) -> Poll<()> {
    let mut future = pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    future.as_mut().poll(&mut cx)
}

fn main() {
    let mut input = VecDeque::from([1, 2, 3]);
    let mut output = Vec::new();
    assert!(poll_once_then_drop(forward_unsafe(&mut input, &mut output)).is_pending());
    // Message 1 left the queue and never arrived.
    assert_eq!((input.len(), output.len()), (2, 0));

    let mut input = VecDeque::from([1, 2, 3]);
    assert!(poll_once_then_drop(forward_safe(&mut input, &mut output)).is_pending());
    assert_eq!((input.len(), output.len()), (3, 0));

    let mut in_flight = 0;
    assert!(poll_once_then_drop(tracked(&mut in_flight)).is_pending());
    // The guard ran when the future was dropped: destructors are the only code that
    // is certain to run on cancellation.
    assert_eq!(in_flight, 0);
    println!("ok");
}
```
- **Cancel safety is a property of one function**: dropping its future between polls loses
  nothing that the caller cannot recover. The rule for writing one: take from the shared
  state only in the same poll in which you deliver, or keep the partial progress outside the
  future.
- **Only destructors run.** Clean-up that must happen on cancellation goes into a guard's
  `Drop`. `Drop` cannot `.await`; an asynchronous clean-up has to be handed to another task
  or done by the owner after the fact. (`AsyncDrop` exists in the standard library
  documentation as an unstable trait; it is not usable on stable 1.100.)
- **Work that must finish runs in its own task.** A spawned task is not cancelled when the
  `JoinHandle` is dropped.

`select!` in a loop and the lists of cancel-safe Tokio methods are in
`references/tokio-runtime.md`.

## 6. `Send` across an await

A future is `Send` when every value stored in it is `Send`, and what is stored is what is
alive across an `.await`. `tokio::spawn` on any runtime flavour requires
`F: Future + Send + 'static` with `F::Output: Send + 'static`.

```rust
//! What makes a future `Send`: every value that is alive across an await point.
#![forbid(unsafe_code)]

use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

fn require_send<T: Send>(value: T) -> T {
    value
}

async fn pause() {}

/// `Send`: the `Rc` is dropped before the await, so the future does not store it.
async fn rc_before_await() -> u32 {
    let total = {
        let shared = Rc::new(Cell::new(1_u32));
        shared.set(shared.get() + 1);
        shared.get()
    };
    pause().await;
    total
}

/// Not `Send`: the `Rc` is alive across the await and is stored in the future.
async fn rc_across_await() -> u32 {
    let shared = Rc::new(Cell::new(1_u32));
    pause().await;
    shared.get()
}

/// `Send`: the guard is dropped at the end of the block, before the await.
async fn lock_before_await(counter: Arc<Mutex<u32>>) -> u32 {
    let seen = {
        let mut guard = counter.lock().expect("no thread panics with the lock");
        *guard += 1;
        *guard
    };
    pause().await;
    seen
}

fn main() {
    let _checked = require_send(rc_before_await());
    let _checked = require_send(lock_before_await(Arc::new(Mutex::new(0))));

    // Uncommented, the next line fails to compile with
    //   error: future cannot be sent between threads safely
    //   note: future is not `Send` as this value is used across an await
    // let _checked = require_send(rc_across_await());
    let _not_send = rc_across_await();
    println!("ok");
}
```
- **`'static` does not mean "lives for the whole program".** It means the future holds no
  borrow shorter than `'static`: it owns its data or holds `Arc`s. A book consulted for this
  skill states the former; the bound itself and the Reference say the latter.
- **A `std::sync::MutexGuard` held across an await makes the future not `Send`**, and even
  on a single thread it holds the lock while other tasks run. Clippy reports it
  (`await_holding_lock`, group `suspicious`, on by default; `await_holding_refcell_ref` for
  `RefCell`). The lint has a documented false positive for a guard dropped with `drop(guard)`;
  use a block, as above.
- **Not `Send` is a legitimate design.** A thread-per-core service keeps `Rc` and `RefCell`
  state per thread and spawns with `spawn_local`. What is lost is work stealing, which that
  design did not want.
- Clippy's `future_not_send` (group `nursery`, off by default) reports functions whose future
  is not `Send`; a library that must work on multi-thread runtimes can turn it on.

## 7. Async closures and async functions in traits

| Feature | Stable since | Limits on stable 1.100 |
|---|---|---|
| `async fn` in traits, and `-> impl Trait` in traits | 1.75 | A trait with such a method is not dyn compatible. A caller that is generic over the trait cannot add a `Send` bound to the returned future |
| `async` closures (`async \|x\| ...`), traits `AsyncFn`, `AsyncFnMut`, `AsyncFnOnce` (in the prelude of every edition) | 1.85 | The three traits are not dyn compatible |
| An `async fn` in an impl for a trait method declared `-> impl Future` | 1.75 | |

```rust
//! Async closures (Rust 1.85) and async functions in traits (Rust 1.75), with the
//! `Send` bound and the `dyn` question answered explicitly.
#![forbid(unsafe_code)]

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

/// An async closure parameter: `AsyncFn` lets the returned future borrow from the closure.
async fn retry<T, E>(attempts: u32, operation: impl AsyncFn(u32) -> Result<T, E>) -> Result<T, E> {
    let mut attempt = 1;
    loop {
        match operation(attempt).await {
            Ok(value) => return Ok(value),
            Err(error) if attempt == attempts => return Err(error),
            Err(_) => attempt += 1,
        }
    }
}

/// Static dispatch. The trait promises that the future is `Send`, so generic callers
/// can spawn it on a multi-thread runtime.
trait Venue {
    fn send_order(&self, quantity: u32) -> impl Future<Output = Result<u64, String>> + Send;
}

struct Simulated {
    next_id: u64,
}

impl Venue for Simulated {
    // An `async fn` may implement a method declared as `-> impl Future`.
    async fn send_order(&self, quantity: u32) -> Result<u64, String> {
        tokio::time::sleep(Duration::from_millis(1)).await;
        if quantity == 0 {
            return Err("zero quantity".to_owned());
        }
        Ok(self.next_id + u64::from(quantity))
    }
}

/// Compiles only because `Venue::send_order` promises `Send`.
fn spawn_order<V: Venue + Send + Sync + 'static>(
    venue: V,
    quantity: u32,
) -> tokio::task::JoinHandle<Result<u64, String>> {
    tokio::spawn(async move { venue.send_order(quantity).await })
}

type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Dynamic dispatch, written by hand: one allocation and one indirect call per call.
trait DynVenue: Send + Sync {
    fn send_order(&self, quantity: u32) -> BoxFuture<'_, Result<u64, String>>;
}

impl<V: Venue + Send + Sync> DynVenue for V {
    fn send_order(&self, quantity: u32) -> BoxFuture<'_, Result<u64, String>> {
        Box::pin(Venue::send_order(self, quantity))
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let threshold = 3;
    let result = retry(5, async |attempt| {
        // The closure borrows `threshold`; the future it returns borrows it too.
        if attempt < threshold {
            Err(attempt)
        } else {
            Ok(attempt * 10)
        }
    })
    .await;
    assert_eq!(result, Ok(30));

    let filled = spawn_order(Simulated { next_id: 100 }, 5).await;
    assert_eq!(filled.expect("the task does not panic"), Ok(105));

    let venues: Vec<Box<dyn DynVenue>> = vec![Box::new(Simulated { next_id: 200 })];
    for venue in &venues {
        assert_eq!(venue.send_order(1).await, Ok(201));
        assert!(venue.send_order(0).await.is_err());
    }
    println!("ok");
}
```
- **Say `Send` in the trait when implementations will be spawned.** Declare the method as
  `fn name(&self) -> impl Future<Output = T> + Send`; implementations may still write
  `async fn`. A bare `async fn` in a public trait triggers the `async_fn_in_trait` lint for
  this reason. The crate `trait-variant` (0.1.3, from the Rust project's
  `impl-trait-utils` repository) generates a `Send` variant of a trait from one definition.
- **`dyn` needs a boxed future.** Write the `Pin<Box<dyn Future + Send + '_>>` return type by
  hand, as `DynVenue` does, or use the `async-trait` macro (0.1.92), which rewrites every
  method that way. Either costs one allocation and one indirect call per call.
- **On a hot path use static dispatch.** A generic parameter (`V: Venue`) compiles to a
  direct call and the future is stored inline in the caller's future. Keep the `dyn` form for
  the edges: configuration, plug-in points, calls made once per connection.
- **An async closure can lend.** The future from `async |x| ...` may borrow what the closure
  captured, which `|x| async move { ... }` cannot express. Take `impl AsyncFn(Args) -> T` as
  the parameter type.

## 8. What this means on a hot path

| Cost | Where it comes from | How to see it |
|---|---|---|
| One allocation per task | `spawn` | Count allocations in a test (`.claude/skills/rust-memory-allocators/references/hidden-allocations.md`) |
| One allocation and an indirect call per call | `Box<dyn Future>`, `async-trait` | Search for `Box::pin` and `#[async_trait]` on the path |
| A cross-thread hand-off per wake-up | `Waker::wake` from another thread | `perf stat -e context-switches`, `perf trace -s` for `futex` and `epoll_wait` (`references/measuring-and-review.md`) |
| Stack copies of a large future | Futures passed by value | `size_of_val`, Clippy `large_futures` |
| Every other task waits | A long `poll` | A poll timer such as `Timed` above; Tokio's poll-time histogram (`references/tokio-runtime.md`) |

A design that needs none of the above on its critical path does the critical work in one
task that owns its state and its sockets, awaits only I/O readiness, and hands results to
other threads through a bounded queue
(`.claude/skills/rust-lock-free-concurrency/references/queues.md`). Whether to use async at
all for that task is section 5 of `references/thread-per-core-and-io-uring.md`.

## Sources

- doc.rust-lang.org/1.100.0/std: `future::Future`, `task::{Poll, Context, Waker, Wake,
  RawWaker}`, `pin` (module), `pin::pin!`, `marker::Unpin`, `ops::AsyncFn`,
  `future::AsyncDrop`.
- The Rust Reference 1.100: await expressions, closure expressions, traits (dyn
  compatibility).
- Release notes: 1.51 (`Wake`), 1.68 (`pin!`), 1.75 (async fn in traits), 1.83
  (`Waker::new`), 1.85 (async closures, `Waker::noop`), 1.97 (`pin!` and deref coercion).
- blog.rust-lang.org: "Announcing `async fn` and return-position `impl Trait` in traits"
  (2023-12-21), "Announcing Rust 1.85.0".
- Clippy lint list: `await_holding_lock`, `await_holding_refcell_ref`, `large_futures`,
  `future_not_send`.
- docs.rs: `pin-project-lite` 0.2.19, `trait-variant` 0.1.3; crates.io for versions.
