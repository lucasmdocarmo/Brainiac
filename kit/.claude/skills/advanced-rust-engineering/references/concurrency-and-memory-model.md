# Domain 4 — Concurrency and the Memory Model

Read this for anything involving threads, atomics, locks, or lock-free structures.

## `Send` and `Sync`

- `Send`: ownership may move to another thread.
- `Sync`: `&T` may be shared across threads — equivalently, `T: Sync` iff `&T: Send`.

Both are auto traits: derived structurally unless a field opts out. The negative
cases are the ones worth memorizing because they explain most compile errors:

| Type | `Send` | `Sync` | Why |
| --- | --- | --- | --- |
| `Rc<T>` | No | No | Non-atomic refcount would race |
| `RefCell<T>` | Yes (if `T: Send`) | No | The borrow flag is not atomic |
| `Cell<T>` | Yes (if `T: Send`) | No | Mutation without synchronization |
| `MutexGuard<'_, T>` | No | Yes (if `T: Sync`) | std declares `impl !Send` for it: the guard is dropped on the thread that locked |
| `*const T` / `*mut T` | No | No | Deliberately conservative; you assert it if it holds |
| `Mutex<T>` | Yes (if `T: Send`) | Yes (if `T: Send`) | The lock provides the synchronization |
| `Arc<T>` | Yes iff `T: Send + Sync` | Same | Sharing an `Arc` shares `&T` |

When wrapping a raw pointer, `unsafe impl Send for X {}` is a proof obligation: state
what makes the pointee exclusively owned or internally synchronized. Never assert it
to silence an error.

## Memory ordering

Rust atomics follow the C++20 rules for atomics, without the `consume` ordering
(`std::sync::atomic` module documentation). A data race is undefined behavior. The
rest of Rust's memory model is not yet fully decided (Rust Reference, "Memory
model"). Every atomic operation carries an `Ordering`:

- `Relaxed` — atomicity only, no ordering with respect to other accesses. Correct for
  independent counters and statistics.
- `Release` on store — everything this thread did before the store is ordered before
  any `Acquire` (or stronger) load that reads the stored value; publishes.
- `Acquire` on load — if the value read was written by a `Release` (or stronger)
  store, everything after the load is ordered after that store, so the writer's
  earlier writes are visible.
- `AcqRel` on read-modify-write — `Acquire` for the load half, `Release` for the
  store half.
- `SeqCst` — additionally, all threads see all `SeqCst` operations in one total
  order. Needed only when multiple variables must be observed in a consistent
  order by all threads.

The pairing is the thing to state explicitly: "this `Acquire` load pairs with the
`Release` store on line N, which is what makes the payload written before it visible."

Hardware reality, as rustc 1.100 compiles an `AtomicUsize` at `opt-level=3`: on
x86-64 every load and every `Relaxed` or `Release` store is a plain `mov`; only the
`SeqCst` store differs (`xchg`, which locks implicitly). On AArch64 a `Relaxed`
load/store is `ldr`/`str`, while `Acquire` and `SeqCst` loads use `ldar` and
`Release` and `SeqCst` stores use `stlr`. So orderings that cost nothing extra on
x86-64 select different instructions on ARM — read the assembly (`cargo asm`, from
cargo-show-asm) and benchmark on both targets before claiming portability of a
performance result.

### What an atomic operation costs

| Operation | Figure | Source, hardware, year |
| --- | --- | --- |
| Load, or `Relaxed`/`Release` store, x86-64 | An ordinary `mov`: the cost of a memory access (fastest L1 load: 4 cycles on Skylake Client, 5 on Ice Lake Client) | Assembly from rustc 1.100; Intel 64 and IA-32 Architectures Optimization Reference Manual, 248966-051US (October 2026), tables 2-16 and 2-9 |
| Uncontended read-modify-write (`fetch_add`, `compare_exchange`, a `SeqCst` store), x86-64 | `lock add` and `lock xadd` with a memory operand: 18 clock cycles on Intel Skylake and Skylake-X, about 8 on AMD Zen 3 and Zen 4 | Agner Fog, "Instruction tables", edition of 2025-09-20 (single-threaded measurements) |
| The same operation when another core owns the cache line | No citable single figure: the line has to travel between cores first | Measure: `perf c2c` shows the lines, a benchmark shows the time |
| Mutex lock and unlock, uncontended | 25 ns | Jeff Dean, "Numbers Everyone Should Know", LADIS 2009 keynote: an order of magnitude for 2009 server hardware, no machine named |

These figures say which operations are in the same class, not what the code under
review costs. To measure on the target: a criterion benchmark of the operation
(`performance-tuning.md` has the template, with benchmarks for `fetch_add`, an
uncontended `Mutex` and `Arc::clone`), run pinned to a core, plus
`perf stat -e cycles,instructions` over the same binary for cycles per operation.
The contended case needs one benchmark thread per core, all sharing the atomic.

## Compare-and-swap loops

`compare_exchange_weak` may fail even when the comparison succeeds; std documents
that this "can result in more efficient code on some platforms", so it is the form
for a retry loop. `compare_exchange` fails only when the value differs: use it when
there is no loop to retry in. `fetch_update` (Rust 1.45 on the integer atomics, 1.53
on `AtomicBool` and `AtomicPtr`), and `update` and `try_update` (Rust 1.95), write the
retry loop for you.

Two terms that are often mixed up: an algorithm is **lock-free** when some thread
always makes progress, and **wait-free** when every thread finishes in a bounded
number of its own steps. A CAS retry loop is lock-free and not wait-free: one thread
can lose the race any number of times. The SPSC queue below has no loop in `push` or
`pop`, so each call finishes in a fixed number of steps.

## SPSC ring buffer

```rust
// edition 2024, stable (inline `const` needs Rust 1.79); Cargo.toml: crossbeam-utils = "0.8"
use crossbeam_utils::CachePadded;
use std::mem::MaybeUninit;

// Every type that takes part in the protocol comes from `sync`, so that a loom build
// (`--cfg loom`) can swap in loom's instrumented versions without touching the queue.
#[cfg(not(loom))]
mod sync {
    pub(crate) use std::sync::Arc;
    pub(crate) use std::sync::atomic::{AtomicUsize, Ordering};

    pub(crate) struct Slot<T>(std::cell::UnsafeCell<super::MaybeUninit<T>>);

    impl<T> Slot<T> {
        pub(crate) fn empty() -> Self {
            Self(std::cell::UnsafeCell::new(super::MaybeUninit::uninit()))
        }

        /// # Safety
        ///
        /// The slot holds no value, and no other access to it overlaps this call.
        pub(crate) unsafe fn put(&self, value: T) {
            // SAFETY: the caller guarantees exclusive access, so writing through the
            // cell's pointer does not race; the slot is empty, so no value is overwritten.
            unsafe { (*self.0.get()).write(value) };
        }

        /// # Safety
        ///
        /// The slot holds a value, and no other access to it overlaps this call.
        /// Afterwards the slot is empty again.
        pub(crate) unsafe fn take(&self) -> T {
            // SAFETY: the caller guarantees exclusive access and an initialized slot.
            unsafe { (*self.0.get()).assume_init_read() }
        }
    }
}

use sync::{Arc, AtomicUsize, Ordering, Slot};

struct Spsc<T, const N: usize> {
    head: CachePadded<AtomicUsize>,
    tail: CachePadded<AtomicUsize>,
    buf: [Slot<T>; N],
}

// SAFETY: a `Spsc` is reachable only through one `Producer` and one `Consumer`, whose
// methods take `&mut self`. So at most one thread runs `push` (the only code that
// stores `tail` and fills slots) and at most one runs `pop` (the only code that stores
// `head` and empties slots). The Acquire/Release pairs below order each slot write
// before the read of that slot, and each slot read before the slot is written again.
// `T: Send` is required because values move from the producer's thread to the consumer's.
unsafe impl<T: Send, const N: usize> Sync for Spsc<T, N> {}

/// The sending half. Not `Clone`: exactly one producer exists.
pub struct Producer<T, const N: usize>(Arc<Spsc<T, N>>);

/// The receiving half. Not `Clone`: exactly one consumer exists.
pub struct Consumer<T, const N: usize>(Arc<Spsc<T, N>>);

/// Creates a queue that holds up to `N - 1` values. `N` must be a power of two, at least 2;
/// any other `N` is a compile error.
pub fn spsc<T, const N: usize>() -> (Producer<T, N>, Consumer<T, N>) {
    const { assert!(N.is_power_of_two() && N >= 2) };
    let q = Arc::new(Spsc {
        head: CachePadded::new(AtomicUsize::new(0)),
        tail: CachePadded::new(AtomicUsize::new(0)),
        buf: std::array::from_fn(|_| Slot::empty()),
    });
    (Producer(Arc::clone(&q)), Consumer(q))
}

impl<T, const N: usize> Producer<T, N> {
    /// Appends `value`, or hands it back when the queue is full.
    pub fn push(&mut self, value: T) -> Result<(), T> {
        let q = &*self.0;
        // Relaxed: only this handle stores `tail`, so it reads its own last store.
        let tail = q.tail.load(Ordering::Relaxed);
        let next = (tail + 1) & (N - 1);
        // Acquire pairs with the Release store of `head` in `pop`.
        if next == q.head.load(Ordering::Acquire) {
            return Err(value);
        }
        // SAFETY: slot `tail` is empty: it was never filled, or the consumer emptied it
        // before the Release store of `head` that the Acquire load above observed. The
        // consumer does not touch it until the Release store of `tail` below.
        unsafe { q.buf[tail].put(value) };
        q.tail.store(next, Ordering::Release);
        Ok(())
    }
}

impl<T, const N: usize> Consumer<T, N> {
    /// Removes the oldest value, or returns `None` when the queue is empty.
    pub fn pop(&mut self) -> Option<T> {
        let q = &*self.0;
        // Relaxed: only this handle stores `head`.
        let head = q.head.load(Ordering::Relaxed);
        // Acquire pairs with the Release store of `tail` in `push`.
        if head == q.tail.load(Ordering::Acquire) {
            return None;
        }
        // SAFETY: `head != tail`, so the producer filled slot `head` before the Release
        // store that the Acquire load above observed, and it does not fill the slot
        // again until `head` moves past it below.
        let value = unsafe { q.buf[head].take() };
        q.head.store((head + 1) & (N - 1), Ordering::Release);
        Some(value)
    }
}

impl<T, const N: usize> Drop for Spsc<T, N> {
    fn drop(&mut self) {
        // `&mut self`: both handles are gone, so plain loads see the final indices.
        let tail = self.tail.load(Ordering::Relaxed);
        let mut head = self.head.load(Ordering::Relaxed);
        while head != tail {
            // SAFETY: slots in `head..tail` were filled and not popped, and nothing
            // else can reach the queue any more.
            drop(unsafe { self.buf[head].take() });
            head = (head + 1) & (N - 1);
        }
    }
}
```

Why the two handles: `push` and `pop` are only correct with one producer and one
consumer. If they were `&self` methods on a `Sync` queue, safe code could call `push`
from two threads and cause a data race. Each handle is unique and its method takes
`&mut self`, so the compiler enforces the single-producer, single-consumer rule that
the `unsafe impl Sync` relies on. One slot stays empty to tell full from empty, so the
capacity is `N - 1`. The slot type and the atomics come from the private `sync` module
so that the loom test at the end of this file can replace them.

Verified on Rust 1.100.1: built and run in debug and release with two threads (200
`String`s through a queue of 8, values left queued for `Drop`), Clippy clean, unchanged
by rustfmt, and run under Miri with both Stacked and Tree Borrows with no undefined
behavior and no leak. rustc warns about the unknown `cfg` name `loom` unless
`Cargo.toml` declares it:
`[lints.rust] unexpected_cfgs = { level = "warn", check-cfg = ['cfg(loom)'] }`.

Cost note: push and pop contain no `SeqCst` operation and no read-modify-write, so on
x86-64 every atomic access is a plain `mov`. The cache padding keeps `head` and `tail`
on different cache lines — without it, producer and consumer invalidate each other's
line on every operation. `CachePadded` aligns to 128 bytes on x86-64 and AArch64
(crossbeam-utils 0.8.23). Padding removes false sharing, not the true sharing the
protocol needs: every `push` loads `head` and every `pop` loads `tail`, so each call
still reads the line the other thread writes. The hot-path version keeps a cached
copy of the other side's index and reloads it only when the copy says full or empty
(`.claude/skills/rust-lock-free-concurrency/references/queues.md`, which also uses
every slot). Measure the effect with a benchmark on the target hardware:
two pinned threads, a fixed number of values, with and without the padding, and
`perf c2c` to confirm that the contended lines are gone.

Before writing a queue, check the published ones (overview only; lock-free structures
are a subject of their own): `rtrb` 0.4 documents itself as a realtime-safe SPSC ring
buffer whose reads and writes are lock-free and wait-free and allocate nothing after
construction; `crossbeam-queue` 0.3 has `ArrayQueue` (bounded MPMC, one buffer
allocated at construction) and `SegQueue` (unbounded MPMC that allocates segments on
demand, so not for an allocation-free path).

## Reclamation: the hard part of lock-free

Removing a node from a shared structure is easy; knowing when no reader still holds a
pointer to it is the problem. Options:

- **Epoch-based reclamation** (`crossbeam-epoch`): readers pin the current epoch;
  retired objects are freed once no pinned participant can still reference them.
  A reader that stays pinned delays reclamation, so memory can lag.
- **Hazard pointers** (`haphazard`): a reader publishes the pointer it is reading; the
  reclaimer frees an object only when no published hazard pointer refers to it.
- **`Arc`**: the simplest correct answer. Each read clones an `Arc` (one atomic
  increment). Often fast enough; measure before reaching for epochs.
- **ABA**: an address is freed and reused, so a CAS succeeds against a different
  logical value. Packing a counter into spare bits of the pointer, or the reclamation
  schemes above, are the fixes. The standard library has no stable 128-bit atomic
  (Rust 1.100: `AtomicU128` is unstable behind `integer_atomics`), so a full-width
  pointer-plus-counter CAS needs a crate or a platform intrinsic.

## Locks

| Primitive | Uncontended | Contended | Notes |
| --- | --- | --- | --- |
| `std::sync::Mutex` | Futex-based on Linux (since 1.62) and Windows (since 1.78) | The waiter sleeps in the kernel | Poisoned when a thread panics while holding it; `lock()` then returns `Err` |
| `parking_lot::Mutex` | One byte of lock state | Waiters are parked | No poisoning. Since 0.13 fairness only through the explicit fair-unlock calls (`MutexGuard::unlock_fair`); 0.12 also handed the lock over fairly now and then on its own |
| `std::sync::RwLock` | Many readers at once | Reader/writer priority depends on the OS; std guarantees no policy | Prefer `ArcSwap` for read-mostly |
| Spinlock | Never sleeps | Burns CPU, and stalls every waiter if the holder is descheduled | Only with pinned threads and short critical sections |
| `ArcSwap` (crate `arc-swap`) | Built for read-mostly data: readers load the current `Arc` | A write publishes a new snapshot | Config, routing tables, feature flags |

The table has no timings: no primary source gives lock timings that hold across
platforms, contention levels and critical sections. The one dated figure is in "What
an atomic operation costs" above (uncontended lock and unlock, 25 ns, 2009). To
compare candidates: a criterion benchmark with the real critical section, once
uncontended and once with as many threads as production runs
(`performance-tuning.md`), off-CPU stacks (`offcputime` from bcc, or `perf sched`) for the time
spent waiting, and `perf stat -e context-switches` to see how often a waiter slept. `perf lock`
reports kernel lock types, not a Rust mutex (perf-lock(1));
`.claude/skills/rust-lock-free-concurrency/references/locks.md` has the full method.

The discipline that matters more than the choice: **hold the lock for a bounded,
stated time, and never across an `await` or a syscall.** A lock held across I/O makes
every waiter wait for the I/O, and that shows up in the tail latency
(`.claude/rules/rust/performance.md`). Compute outside, mutate inside.

## Channels

| Channel | Shape | Use |
| --- | --- | --- |
| `std::sync::mpsc` | Multi-producer, single consumer | Fine for coarse work handoff |
| `crossbeam-channel` | MPMC, `select!`, bounded/unbounded | The default for sync code |
| `tokio::sync::mpsc` | Async, bounded gives backpressure | Async pipelines; bounded, always |
| `tokio::sync::broadcast` | Fan-out, a lagging receiver gets `RecvError::Lagged` and skips ahead | Event notification |
| `tokio::sync::watch` | Latest-value only | Config updates, shutdown signals |

Unbounded channels are a latency and memory bug in disguise: they convert
backpressure into unbounded queueing, and queue delay is latency. Choose a bound and
decide explicitly what happens when it fills — block, shed, or drop oldest.

A bound does not make a channel allocation-free. `tokio::sync::mpsc` stores messages in
blocks of 32 that it allocates as the queue fills (127 allocations to fill 4 096 slots,
tokio 1.54.1), while `std::sync::mpsc::sync_channel(n)` with `n > 0` preallocates its
buffer (`.claude/skills/rust-data-messaging/references/off-the-hot-thread.md` has the
measurement).

## Testing concurrency: `loom`

`loom` replaces the atomics, cells and locks with instrumented versions and runs the
test many times, permuting the possible concurrent executions that are valid under
the C11 memory model (loom 0.7 documentation). It finds ordering bugs that survive
millions of stress-test iterations because the real hardware never produced the
interleaving.

loom only sees what goes through its own types. That is why the queue above takes
`Arc`, `AtomicUsize`, `Ordering` and its `Slot` from one private module: the loom
build supplies a second version of that module. loom's `UnsafeCell` does not hand
out a plain raw pointer to keep; it passes the pointer to a closure (`with`,
`with_mut`) so that it can see where each access starts and ends, and it panics when
an access is not valid under the Rust memory model.

```rust
// Cargo.toml: [target.'cfg(loom)'.dependencies] loom = "0.7"
// The loom twin of the `sync` module above (that one is `#[cfg(not(loom))]`).
#[cfg(loom)]
mod sync {
    pub(crate) use loom::sync::Arc;
    pub(crate) use loom::sync::atomic::{AtomicUsize, Ordering};

    pub(crate) struct Slot<T>(loom::cell::UnsafeCell<super::MaybeUninit<T>>);

    impl<T> Slot<T> {
        pub(crate) fn empty() -> Self {
            Self(loom::cell::UnsafeCell::new(super::MaybeUninit::uninit()))
        }

        /// # Safety
        ///
        /// As for the `std` version. loom also checks it: an overlapping access panics.
        pub(crate) unsafe fn put(&self, value: T) {
            // SAFETY: the caller guarantees exclusive access to an empty slot.
            self.0.with_mut(|slot| unsafe { (*slot).write(value) });
        }

        /// # Safety
        ///
        /// As for the `std` version.
        pub(crate) unsafe fn take(&self) -> T {
            // SAFETY: the caller guarantees exclusive access to an initialized slot.
            self.0
                .with_mut(|slot| unsafe { (*slot).assume_init_read() })
        }
    }
}
```

```rust
#[cfg(loom)]
#[test]
fn spsc_keeps_order_and_loses_nothing() {
    loom::model(|| {
        // N = 2 is a capacity of one value: the smallest queue that can be both full and empty.
        let (mut tx, mut rx) = spsc::<u32, 2>();
        let producer = loom::thread::spawn(move || {
            tx.push(1).expect("an empty queue accepts one value");
            // Accepted only if the consumer has already taken the first value.
            tx.push(2).is_ok()
        });
        let mut got = Vec::new();
        got.extend(rx.pop());
        let second_accepted = producer.join().expect("the producer thread does not panic");
        while let Some(value) = rx.pop() {
            got.push(value);
        }
        let expected: &[u32] = if second_accepted { &[1, 2] } else { &[1] };
        assert_eq!(got, expected);
    });
}
```

Run with `RUSTFLAGS="--cfg loom" cargo test --release` (the form the loom
documentation gives). **Not run under loom for this page**: no Rust toolchain was
available and loom is not on the Rust Playground. What was checked instead: every
loom call against the loom 0.7.3 documentation on docs.rs (`loom::model`,
`loom::thread::spawn`, `loom::sync::Arc`,
`loom::sync::atomic::AtomicUsize::{new, load, store}`,
`loom::cell::UnsafeCell::{new, with_mut}`); the two blocks compile on Rust 1.100.1,
and add no Clippy warning, against a stand-in module with those documented signatures;
and the test body ran 50 times with real threads, in debug and release builds and under
Miri with both Stacked and Tree Borrows, without a failure. Run it under loom in the
repository before relying on it.

Keep loom models tiny — the state space grows exponentially with thread count and
operation count. loom 0.7 models at most 5 threads, the main one included
(`MAX_THREADS`), and `LOOM_MAX_PREEMPTIONS` bounds the search when a model is too large
to explore fully.

## Scaling diagnosis checklist

When adding threads stops helping, check these five causes:

1. **False sharing** — `perf c2c`. Fix with cache padding.
2. **Lock contention** — off-CPU stacks ending in `futex_wait`, or a contention counter. Fix by sharding the lock
   or shrinking the critical section.
3. **Allocator contention** — threads contend inside the allocator. Try an allocator
   with per-thread caches (mimalloc, jemalloc) and measure.
4. **Memory bandwidth saturation** — `perf stat -d` (adds L1 and last-level-cache counters); adding cores
   cannot add bandwidth. Fix with layout, not parallelism.
5. **Amdahl** — the serial fraction dominates. Measure it before optimizing anything
   else; if it is 10%, the ceiling is 10× no matter how many cores you buy.
