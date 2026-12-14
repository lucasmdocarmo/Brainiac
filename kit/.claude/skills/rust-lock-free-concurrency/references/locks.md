# Locks done well

Most shared state in a service should be behind a lock, used with discipline. This file says
what the standard locks are in Rust 1.100, how `parking_lot` differs today, how to wait
without a lock, what priority inversion is and what Rust does and does not do about it, and
how to measure contention. Checked on 2026-11-27 against the standard library documentation
and source, the `parking_lot` 0.13.0 documentation and changelog, and the Linux manual pages.

## What a lock costs on a hot path

- **Uncontended**: one compare-exchange to lock and one swap to unlock. No system call.
- **Briefly contended**: the waiter spins for a bounded number of iterations.
- **Contended**: the waiter makes a `futex` system call and sleeps. The unlocking thread makes
  a `futex` call to wake it. The woken thread pays a context switch, runs on a cold cache,
  and may have been migrated. This is the tail-latency event.
- **Always**: the lock word is a cache line every user writes, readers of a `RwLock` included.

So the cost is not the lock, it is the wait, and the wait is a property of the critical
section and of who else takes the lock. The rules that follow from that:

- Hold a lock for a short and bounded time: no I/O, no allocation, no logging, no callbacks,
  no `await`, no other lock unless the order is fixed.
- Compute outside the lock, publish inside.
- On a hot thread prefer `try_lock` with a stated fallback, so that the worst case is the
  fallback and not a sleep.
- If a hot thread and a slow thread share a lock, the hot thread's tail is the slow thread's
  critical section plus a scheduling delay. Move the data to a hand-off queue or a snapshot
  (`references/queues.md`, `references/reclamation.md`).

## `std::sync::Mutex`

- **Implementation.** Since Rust 1.62 the Linux `Mutex`, `Condvar` and `RwLock` are built on
  futexes and no longer wrap pthread types; Windows followed in 1.78 (release notes). In
  1.100 the futex implementation is selected for Linux, Android, Windows (not Windows 7),
  FreeBSD, OpenBSD, DragonFly and a few others; the remaining Unix targets, macOS among them,
  use the pthread-based one (`library/std/src/sys/sync/mutex/mod.rs`).
- **The futex mutex** is one small atomic with three states: unlocked, locked, and locked with
  waiters. `lock` is a compare-exchange (`Acquire`); on failure it checks the state up to 100
  times with `spin_loop` between checks, then sleeps in `futex_wait`. `unlock` is a swap
  (`Release`) and wakes one waiter only if the state said there were waiters
  (`.../mutex/futex.rs`). These are implementation details of 1.100, not guarantees.
- **`Mutex::new` is `const`** since 1.63, so a `static` mutex needs no lazy wrapper.
- **Fairness is not specified.** A thread that unlocks and locks again at once can win over a
  waiter that is still waking up.
- **Locking a mutex the thread already holds** never returns: the documentation says it may
  panic or deadlock.
- **Poisoning.** If a thread panics while it holds the guard, the mutex is marked. Later
  `lock` calls return `Err(PoisonError)`, which still contains the guard
  (`PoisonError::into_inner`). `is_poisoned` tests the mark and `clear_poison` (1.77) removes
  it. The documentation notes that detection is not perfect, so `unsafe` code must not rely on
  poisoning for soundness. Decide per mutex what a poisoned lock means: propagate the panic
  (`expect` with a message that says so), or recover because every critical section leaves
  the data consistent. `std::sync::nonpoison` is unstable in 1.100.
- **`MutexGuard` is not `Send`**: unlock on the thread that locked.

## `RwLock`

- Many readers or one writer. `RwLock<T>: Sync` needs `T: Send + Sync`.
- **The priority policy is not guaranteed.** The documentation says it depends on the
  operating system's implementation and shows the consequence: a thread that holds a read
  lock and takes a second one can deadlock when a writer is waiting in between. Never take a
  read lock recursively.
- `RwLockWriteGuard::downgrade` (1.92) turns a write guard into a read guard without
  letting another writer in.
- **A read lock is a write to the lock word.** Readers contend with each other on that cache
  line. With short critical sections a `RwLock` is often slower than a `Mutex`, and neither
  scales with cores. For read-mostly data use a snapshot (`arc-swap`), a sequence lock, or
  per-thread copies.

## `Condvar`, `OnceLock`, `LazyLock`

- `Condvar::wait` can return without a notification (the documentation calls this a spurious
  wake-up). Always wait in a loop on a condition stored under the mutex, or use `wait_while`
  (1.42), which is that loop.
- Change the condition while holding the mutex, or a waiter can check it, miss the
  notification, and sleep for ever. Notifying after unlocking is allowed and spares the woken
  thread from running into a held lock.
- A condition variable used with two different mutexes may panic.
- `OnceLock<T>` (1.70): written at most once; `get` afterwards is a check and a reference.
  It is never poisoned. `OnceLock::wait` (1.86) blocks until another thread has set it.
- `LazyLock<T>` (1.80): a `OnceLock` plus its initialiser; a first access blocks other first
  accesses, and a panicking initialiser poisons it. For a hot path, force the value at
  start-up (`LazyLock::force`) so that no request pays for the initialisation.

## `thread::park` and wake-ups without a lock

Every thread has a token. `thread::park` blocks until the token is available and consumes
it; `Thread::unpark` makes it available. The documentation states the rules that matter:

- `park` may return spuriously, so it is called in a loop that checks a condition.
- An `unpark` that comes before the `park` is not lost: the next `park` returns at once.
- The token is shared by everything that parks this thread. Do not call unknown code between
  publishing "I am about to park" and parking: that code may itself park and consume your
  wake-up. The documentation gives `println!` as an example.

The pattern for a consumer that spins briefly and then sleeps: the consumer stores "sleeping"
in an atomic, **checks the queue once more**, then parks; the producer pushes, then checks
the flag and unparks. The re-check closes the window between the consumer's last look and
its announcement. Both sides do "store mine, then load the other's", so the flag store and
the queue check need `SeqCst` (or the pattern is rebuilt on a futex, below).

`atomic-wait` (1.1.0, 2023) exposes the futex operations portably: `wait(&AtomicU32, expected)`
sleeps if the atomic still has that value, `wake_one` and `wake_all` wake waiters. Its
documentation lists the limits: `AtomicU32` only, no time-outs, no count of woken threads;
Linux, FreeBSD, Windows 8 and later, macOS 11 and later. It is not on the Playground.

```rust
// not compiled: atomic-wait is not on the Playground. Calls checked against atomic-wait 1.1.0.
use atomic_wait::{wait, wake_one};
use std::sync::atomic::{AtomicU32, Ordering};

/// Blocks until `state` is no longer 0. The value check and the sleep are one atomic step
/// in the kernel, so a wake-up between them cannot be lost.
fn wait_for_signal(state: &AtomicU32) {
    while state.load(Ordering::Acquire) == 0 {
        wait(state, 0);
    }
}

fn signal(state: &AtomicU32) {
    state.store(1, Ordering::Release);
    wake_one(state);
}
```

## The standard locks in one program

Poison handling, a bounded blocking queue on two condition variables, `park` with a flag, a
mutex wrapper that counts contended acquisitions, `LazyLock` and `OnceLock`.

```rust
//! Standard-library locks used the way a latency-sensitive service needs them.
//! Rust 1.100, edition 2024, no dependencies.
#![forbid(unsafe_code)]

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// A mutex that counts how often `lock` had to wait and for how long. The uncontended
/// path costs one extra `try_lock`; the counters are written only when there is a wait.
pub struct Measured<T> {
    inner: Mutex<T>,
    contended: AtomicU64,
    waited_nanos: AtomicU64,
}

impl<T> Measured<T> {
    pub const fn new(value: T) -> Self {
        Self {
            inner: Mutex::new(value),
            contended: AtomicU64::new(0),
            waited_nanos: AtomicU64::new(0),
        }
    }

    /// Locks, treating poison as "the data is still usable": every writer below leaves
    /// the value consistent at each step. Decide this per mutex; do not copy it blindly.
    pub fn lock(&self) -> MutexGuard<'_, T> {
        if let Ok(guard) = self.inner.try_lock() {
            return guard;
        }
        let start = Instant::now();
        let guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        let nanos = u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX);
        // Relaxed: statistics.
        self.contended.fetch_add(1, Ordering::Relaxed);
        self.waited_nanos.fetch_add(nanos, Ordering::Relaxed);
        guard
    }

    /// Number of contended acquisitions and their total wait.
    pub fn contention(&self) -> (u64, Duration) {
        let waited = Duration::from_nanos(self.waited_nanos.load(Ordering::Relaxed));
        (self.contended.load(Ordering::Relaxed), waited)
    }
}

/// A bounded blocking queue: the textbook use of a mutex with two condition variables.
struct Bounded<T> {
    items: Mutex<VecDeque<T>>,
    capacity: usize,
    not_empty: Condvar,
    not_full: Condvar,
}

impl<T> Bounded<T> {
    fn new(capacity: usize) -> Self {
        Self {
            items: Mutex::new(VecDeque::with_capacity(capacity)),
            capacity,
            not_empty: Condvar::new(),
            not_full: Condvar::new(),
        }
    }

    fn push(&self, item: T) {
        let guard = self.items.lock().unwrap_or_else(PoisonError::into_inner);
        // `wait_while` re-checks the condition after every wake-up, spurious ones included.
        let mut guard = self
            .not_full
            .wait_while(guard, |items| items.len() == self.capacity)
            .unwrap_or_else(PoisonError::into_inner);
        guard.push_back(item);
        // Unlock before notifying, so the woken thread does not run into a held lock.
        drop(guard);
        self.not_empty.notify_one();
    }

    fn pop(&self) -> T {
        let mut guard = self.items.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            if let Some(item) = guard.pop_front() {
                drop(guard);
                self.not_full.notify_one();
                return item;
            }
            guard = self
                .not_empty
                .wait(guard)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

/// Initialised on first use; later reads are a check of an atomic state.
static TABLE: LazyLock<Vec<u32>> = LazyLock::new(|| (0..16).map(|n| n * n).collect());
/// Set once at start-up from a value known only at run time.
static NODE_ID: OnceLock<u32> = OnceLock::new();

fn main() {
    // Poisoning: a panic while the guard is alive marks the mutex.
    let shared = Arc::new(Mutex::new(vec![1, 2, 3]));
    let clone = Arc::clone(&shared);
    let result = thread::spawn(move || {
        let _guard = clone.lock().expect("not poisoned yet");
        panic!("the holder fails");
    })
    .join();
    assert!(result.is_err() && shared.is_poisoned());
    // Recover the data on purpose, then clear the mark (Rust 1.77).
    assert_eq!(
        shared.lock().unwrap_or_else(PoisonError::into_inner).len(),
        3
    );
    shared.clear_poison();
    assert!(shared.lock().is_ok());

    // Condition variables.
    let queue = Bounded::new(2);
    thread::scope(|scope| {
        scope.spawn(|| (0..100).for_each(|n| queue.push(n)));
        let sum: u32 = (0..100).map(|_| queue.pop()).sum();
        assert_eq!(sum, 4950);
    });

    // park and unpark: the flag is the condition, the token is only a wake-up.
    let ready = Arc::new(AtomicBool::new(false));
    let waiter = {
        let ready = Arc::clone(&ready);
        thread::spawn(move || {
            // Loop: `park` may return without an `unpark`. Acquire pairs with the Release
            // store below.
            while !ready.load(Ordering::Acquire) {
                thread::park();
            }
        })
    };
    // Set the condition first, then wake. If the waiter has not parked yet, the token
    // makes its next `park` return at once.
    ready.store(true, Ordering::Release);
    waiter.thread().unpark();
    waiter.join().expect("the waiter does not panic");

    // Measuring contention.
    let counter = Measured::new(0_u64);
    thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                for _ in 0..1_000 {
                    *counter.lock() += 1;
                }
            });
        }
    });
    let (contended, waited) = counter.contention();
    assert_eq!(*counter.lock(), 4_000);
    println!("contended acquisitions: {contended} of 4000, total wait {waited:?}");

    assert_eq!(TABLE[5], 25);
    assert_eq!(*NODE_ID.get_or_init(|| 7), 7);
    assert_eq!(NODE_ID.set(8), Err(8));
}
```

Built and run on the Playground (the panic message of the poisoning demonstration appears on
standard error, as intended), Clippy clean, no `unsafe`; also run under Miri.

## `parking_lot`

`parking_lot` 0.13.0 was released on 2026-10-21 and needs Rust 1.95; 0.12.5 is the last
release of the previous line. What its documentation states, for 0.13:

- `Mutex` is one byte; `RwLock` and `Condvar` are one word. Uncontended lock and unlock are
  one atomic operation each on inlined fast paths. The locks spin a few times and then park
  the thread in a user-space parking lot keyed by the lock's address.
- **No poisoning**: a panic releases the lock normally.
- **Unfair by default**, which the documentation says can starve waiters; `MutexGuard::unlock_fair`
  hands the lock to a waiter on request, and `FairMutex` always does.
- `RwLock` has a task-fair policy that generally gives waiting writers priority over new
  readers (a documented policy, unlike the standard library's), upgradable read locks and
  downgrade.
- `Condvar` does not wake spuriously. Timed lock operations exist (`try_lock_for`).
- An experimental deadlock detector behind the `deadlock_detection` feature.

Changes in 0.13 that affect code written for 0.12, from the changelog:

- **Automatic eventual fairness was removed.** In 0.12 a lock was occasionally handed over
  fairly without being asked; in 0.13 fairness happens only through the explicit fair-unlock
  calls. A design that leaned on the old behaviour to bound waiting must now say so in code.
- The `hardware-lock-elision` feature was removed.
- Recursive read locking moved from `RwLock` to a separate `RecursiveRwLock`.
- The changelog reports significantly better `Mutex` and `RwLock` performance under
  contention from deferring the wake-up until after the unlock. No figure is given; measure.

Choosing between it and the standard library in 2026: the standard `Mutex` is futex-based,
small and const-constructible, so the old reasons (size, speed, `const fn new`) mostly no
longer decide. Reasons that remain: no poisoning, fair unlock, timed locking, a documented
`RwLock` policy, upgradable reads, the deadlock detector in tests, and identical behaviour on
every platform. A dependency for a lock is a decision for the repository
(`.claude/brainiac/BRAINIAC.md`); it is justified by one of those features or by a measurement.

```rust
//! parking_lot: no poisoning, const construction, explicit fair unlock.
//! Rust 1.100, edition 2024. Cargo.toml: parking_lot = "0.13"
#![forbid(unsafe_code)]

use parking_lot::{Mutex, MutexGuard};
use std::time::Duration;

static ORDERS: Mutex<Vec<u64>> = Mutex::new(Vec::new());

fn record(order: u64) {
    // No `Result`: there is no poisoning.
    let mut orders = ORDERS.lock();
    orders.push(order);
    // Hand the lock to a waiting thread instead of letting this thread retake it.
    MutexGuard::unlock_fair(orders);
}

fn main() {
    std::thread::scope(|scope| {
        for id in 0..4 {
            scope.spawn(move || (0..100).for_each(|n| record(id * 1_000 + n)));
        }
    });
    assert_eq!(ORDERS.lock().len(), 400);

    // A bounded wait instead of an unbounded one.
    let guard = ORDERS.lock();
    std::thread::scope(|scope| {
        scope.spawn(|| assert!(ORDERS.try_lock_for(Duration::from_millis(5)).is_none()));
    });
    drop(guard);
}
```

Built and run on the Playground, which carries parking_lot 0.13.0 and 0.12.5 (every call used
here exists in both); Clippy clean; no `unsafe`.

## Priority inversion

A high-priority thread waits for a lock held by a low-priority thread, and a medium-priority
thread keeps the low one off the CPU: the high-priority thread is delayed by work that has
nothing to do with it (`futex(2)` describes the problem in these terms). It needs real-time
scheduling priorities to occur in its strict form; the everyday version is a hot thread
waiting for a lock whose holder was descheduled.

- The kernel's remedy is priority inheritance: while a thread holds a PI futex, it runs at the
  priority of the highest waiter (`FUTEX_LOCK_PI`; `PTHREAD_PRIO_INHERIT` in the pthread
  API).
- **The standard `Mutex` does not use it.** Its futex implementation uses plain wait and wake
  operations, and nothing in its documentation promises inheritance. `parking_lot` parks
  threads itself and documents no inheritance either.
- A priority-inheriting mutex in Rust therefore means the pthread mutex with the protocol
  attribute set, through `libc::pthread_mutexattr_setprotocol` and
  `libc::PTHREAD_PRIO_INHERIT` (both present in `libc` 0.2), wrapped in a small type with a
  guard. That is `unsafe` FFI and needs the review any `unsafe` code needs.
- A spinlock makes inversion worse: the waiter keeps the CPU the holder needs.
- The structural fix is to share nothing lockable between priorities: the low-priority side
  talks to the hot thread through a wait-free queue (`references/queues.md`).

## Deadlock and livelock

- **One global order for locks that nest**, written down next to the lock declarations, and
  the smallest number of nested pairs. A type that holds two locks takes them in one method.
- **No lock held while calling code you do not control**: callbacks, trait objects, `Drop` of
  a user type, logging.
- **Do not return a guard from a public function** unless holding the lock is the function's
  purpose.
- **`try_lock` loops need a back-off**, or two threads can retry in step for ever (livelock).
- **Spinning threads need cores.** With more spinning threads than isolated cores, the
  scheduler preempts a holder and every spinner waits for a time slice.
- Tools: `parking_lot`'s deadlock detector in test builds; for a hung process the user
  attaches a debugger and prints the backtrace of every thread.

## Measuring contention

The user runs these; each is checked against its manual page and none was executed here.

| Question | Tool | What to read |
|---|---|---|
| How often does this lock make a thread wait, and for how long? | A counting wrapper, as `Measured` above; export the counters as metrics | Contended acquisitions per second and wait time, per lock. This is the only method that names the lock |
| Is the process sleeping in the kernel on locks? | `perf trace -s -p <pid>` | The per-thread summary of system calls: count and time of `futex` |
| How often are threads descheduled? | `perf stat -e context-switches,cpu-migrations -p <pid>` | Context switches rise with lock waits |
| Where do threads block? | Off-CPU stacks: `offcputime -p <pid>` from bcc, or `perf sched record` and `perf sched latency` | Stacks ending in `futex_wait`; scheduling delay per thread |
| Which cache lines bounce? | `perf c2c` (`references/false-sharing.md`) | The lock word shows as a contended line even when nobody sleeps |

`perf lock` (`record`, `report`, `contention`) analyses lock events recorded in the kernel;
the lock types its manual page lists are kernel types (spinlock, mutex, rwsem, rt-mutex and
so on). It does not name a Rust mutex. A contended Rust mutex shows there only indirectly,
and the tools in the table are the direct ones.

Report the effect of a lock change as a latency distribution at the production thread count:
p50, p99, p99.9, p99.99 and the maximum. A lock change that improves the median and worsens
the maximum is a regression for a latency-critical path.
