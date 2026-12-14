# Sequence locks and spinlocks

Two primitives that look simple and are easy to get wrong in Rust: the sequence lock, whose
textbook form is undefined behaviour, and the spinlock, which is correct in a few lines and
harmful in most places it is used.

Both programs were built and run on the Rust Playground with stable 1.100.0 (and again with
1.100.1 on 2026-12-07), are clean under Clippy 0.1.100, unchanged by rustfmt, and ran under
Miri with Stacked Borrows and with Tree Borrows without a report (loop counts reduced to a
tenth where the Playground's time limit required it). Their loom models were not run under
loom (`references/verification.md`).

## Sequence lock

### What it is for

One writer updates a small value often; many readers want the latest value and must never
block the writer or each other. Top-of-book prices, a clock offset, a configuration word. The
writer increments a counter to an odd value, writes, and increments it to an even value. A
reader notes the counter, copies the value, and checks that the counter is unchanged and
even; if not, it retries. The Linux kernel documents the same scheme ("Sequence counters and
sequential locks").

Readers write nothing shared, so any number of them scale without a contended cache line.
The writer never waits. The costs: a reader can be delayed for as long as writes keep
arriving, the value has to be copied, and the copy must be meaningful only after validation.

### The soundness problem in Rust

The textbook reader copies a plain `T` out of an `UnsafeCell` while the writer may be writing
it, and throws the copy away if the check fails. In Rust that read is a data race, and a data
race is undefined behaviour at the moment it happens. Discarding the result afterwards does
not undo it.

- `ptr::read_volatile` does not change that. It is still a non-atomic access.
- Reading into `MaybeUninit<T>` avoids creating an invalid `T`, and does not remove the race.
- Published implementations take this route knowingly. `crossbeam-utils` 0.8.23 does it in the
  fallback path of `AtomicCell` for types too large for an atomic, with a source comment
  saying that in theory such a race is undefined behaviour and that atomic reads would be the
  proper solution. The `seqlock` crate (0.2.0) documents the same read, count, read algorithm
  for `Copy` types.
- The language has no "racy read that yields unspecified bytes" yet. The question is open in
  the unsafe-code-guidelines repository (issue 323) and the proposal for a per-byte atomic
  type (RFC pull request 3301) is not merged, as of 2026-12-07.

In practice the racy version works with today's compilers on today's hardware. It is still
outside the rules, Miri reports it (`references/verification.md` shows the report), and
"works today" is not a property a review can rely on.

### The correct formulation

Make every read and write of the payload an atomic operation. Atomic accesses cannot race, so
the reader's speculative copy is defined: it yields some mixture of old and new words, and the
counter check decides whether to use it. No `unsafe` is needed.

The orderings follow Hans Boehm's analysis ("Can Seqlocks Get Along With Programming Language
Memory Models?", HP Laboratories technical report HPL-2012-68), which shows that the obvious
version with relaxed data loads is wrong and gives this one:

- Reader: load the counter with `Acquire`; load the words with `Relaxed`; `fence(Acquire)`;
  load the counter again with `Relaxed`.
- Writer: store the odd counter; store the words with `Release`; store the even counter with
  `Release`.

Why it is correct, in two cases:

1. The reader's first load returns the even value that ended write `k`. That store was
   `Release` and the load `Acquire`, so every word of write `k` is visible: no word can be
   older than write `k`.
2. Suppose a word came from a later write. That word was stored with `Release`, and the
   reader passed an Acquire fence after loading it, so the fence is ordered after the store
   (the "atomic, then fence" rule in the documentation of `fence`). The writer stored the odd
   counter before that word. So the reader's second counter load is ordered after the odd
   store and cannot return the old even value. The check fails and the read is retried.

The broken version (no fence, or `Relaxed` word stores without a Release fence in the writer)
lets the second counter load be satisfied before a word load on a weakly ordered machine, so
a torn value passes the check. On x86-64 the broken and the correct version compile to the
same instructions (compared on Compiler Explorer, rustc 1.100.0, `-C opt-level=3`), so a test
on x86-64 cannot tell them apart: it takes a model checker or a weakly ordered machine such
as AArch64.

```rust
//! Single-writer sequence lock with no data race and no `unsafe`: the payload is an
//! array of atomics. Rust 1.100, edition 2024, no dependencies.
#![forbid(unsafe_code)]

/// In a crate this module is `#[cfg(not(loom))]` and has a loom twin
/// (`references/verification.md`).
mod sync {
    pub(crate) use std::hint::spin_loop;
    pub(crate) use std::sync::Arc;
    pub(crate) use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering, fence};
}

use sync::{Arc, AtomicU64, AtomicUsize, Ordering, fence, spin_loop};

/// A value that can be stored as `N` machine words. `decode` is only called with words
/// that one `encode` produced, so it may rely on the invariants of the value.
pub trait Words<const N: usize>: Copy {
    fn encode(self) -> [u64; N];
    fn decode(words: [u64; N]) -> Self;
}

struct Shared<const N: usize> {
    /// Even: stable. Odd: a write is in progress. Stored only by the writer.
    sequence: AtomicUsize,
    words: [AtomicU64; N],
}

/// The writing handle. Not `Clone`, and `write` takes `&mut self`: one writer at a time.
pub struct SeqWriter<T, const N: usize> {
    shared: Arc<Shared<N>>,
    _value: std::marker::PhantomData<T>,
}

/// A reading handle. Clone it for each reader.
pub struct SeqReader<T, const N: usize> {
    shared: Arc<Shared<N>>,
    _value: std::marker::PhantomData<T>,
}

/// Creates a sequence lock that holds `initial`.
#[must_use]
pub fn seqlock<T: Words<N>, const N: usize>(initial: T) -> (SeqWriter<T, N>, SeqReader<T, N>) {
    let shared = Arc::new(Shared {
        sequence: AtomicUsize::new(0),
        words: initial.encode().map(AtomicU64::new),
    });
    let marker = std::marker::PhantomData;
    (
        SeqWriter {
            shared: Arc::clone(&shared),
            _value: marker,
        },
        SeqReader {
            shared,
            _value: marker,
        },
    )
}

impl<T: Words<N>, const N: usize> SeqWriter<T, N> {
    /// Publishes `value`. Wait-free: a fixed number of steps, no loop over shared state.
    pub fn write(&mut self, value: T) {
        let shared = &*self.shared;
        // Relaxed: only this handle stores `sequence`.
        let sequence = shared.sequence.load(Ordering::Relaxed);
        // Odd: "a write is in progress". Relaxed is enough because every data store below
        // is a Release store sequenced after it (see the reader).
        shared
            .sequence
            .store(sequence.wrapping_add(1), Ordering::Relaxed);
        for (slot, word) in shared.words.iter().zip(value.encode()) {
            // Release: a reader that loads this word and then passes its Acquire fence is
            // ordered after everything this thread did so far, including the odd store.
            slot.store(word, Ordering::Release);
        }
        // Even again. Release: a reader whose first load sees this value sees all words.
        shared
            .sequence
            .store(sequence.wrapping_add(2), Ordering::Release);
    }
}

impl<T, const N: usize> Clone for SeqReader<T, N> {
    fn clone(&self) -> Self {
        Self {
            shared: Arc::clone(&self.shared),
            _value: self._value,
        }
    }
}

impl<T: Words<N>, const N: usize> SeqReader<T, N> {
    /// One attempt. `None` means a write overlapped the read; nothing was decoded.
    #[must_use]
    pub fn try_read(&self) -> Option<T> {
        let shared = &*self.shared;
        // Acquire pairs with the writer's final Release store: if this is the even value
        // of write `k`, every word of write `k` is visible to the loads below.
        let before = shared.sequence.load(Ordering::Acquire);
        if before & 1 == 1 {
            return None;
        }
        // Atomic loads: racing with the writer here is defined behaviour. The words may
        // come from different writes; the check below finds out.
        let words: [u64; N] = std::array::from_fn(|i| shared.words[i].load(Ordering::Relaxed));
        // Turns the Relaxed loads above into acquire operations: if any of them read a
        // word of a later write, that write's odd store is now ordered before the load
        // below, which therefore cannot return `before`.
        fence(Ordering::Acquire);
        let after = shared.sequence.load(Ordering::Relaxed);
        (before == after).then(|| T::decode(words))
    }

    /// Retries until a read succeeds. Lock-free for the system, but one reader can be
    /// delayed for as long as the writer keeps writing.
    #[must_use]
    pub fn read(&self) -> T {
        loop {
            if let Some(value) = self.try_read() {
                return value;
            }
            spin_loop();
        }
    }
}

/// A top-of-book quote. `bid <= ask` holds for every value the writer publishes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Quote {
    pub bid: u64,
    pub ask: u64,
    pub update: u64,
}

impl Words<3> for Quote {
    fn encode(self) -> [u64; 3] {
        [self.bid, self.ask, self.update]
    }

    fn decode([bid, ask, update]: [u64; 3]) -> Self {
        Self { bid, ask, update }
    }
}

fn main() {
    const UPDATES: u64 = 20_000;
    let (mut writer, reader) = seqlock(Quote {
        bid: 100,
        ask: 101,
        update: 0,
    });

    let readers: Vec<_> = (0..2)
        .map(|_| {
            let reader = reader.clone();
            std::thread::spawn(move || {
                let mut last = 0;
                while last < UPDATES {
                    let quote = reader.read();
                    // A torn read would break one of these.
                    assert_eq!(quote.ask, quote.bid + 1);
                    assert_eq!(quote.bid, 100 + quote.update);
                    assert!(quote.update >= last);
                    last = quote.update;
                }
            })
        })
        .collect();

    for update in 1..=UPDATES {
        writer.write(Quote {
            bid: 100 + update,
            ask: 101 + update,
            update,
        });
    }
    for handle in readers {
        handle.join().expect("a reader does not panic");
    }
    assert_eq!(
        reader.try_read(),
        Some(Quote {
            bid: 100 + UPDATES,
            ask: 101 + UPDATES,
            update: UPDATES
        })
    );
}
```

What the compiler makes of it (rustc 1.100, `-C opt-level=3`, from the instruction table in
`references/memory-model-and-atomics.md`): on x86-64 the read is plain `mov` instructions and
the fence emits nothing; on AArch64 the first counter load is `ldar`, the word loads are
plain `ldr`, the fence is one `dmb ishld`, and the writer's word stores are `stlr`.

Design notes:

- **Single writer by construction.** `SeqWriter` is not `Clone` and `write` takes
  `&mut self`. Several writers need a lock around the writer (a `Mutex<SeqWriter<..>>`, or the
  spinlock below); the readers are unaffected.
- **The payload is words, not `T`.** `Words::encode` and `decode` are safe functions. For a
  type with padding or with invalid bit patterns, encode field by field. This also makes the
  layout explicit, which a value shared between threads should have anyway.
- **`decode` runs only on a validated copy.** Do not compute with the words before the check:
  a torn pair of values can divide by zero or index out of range.
- **Pointers do not belong in the payload.** A reader could follow a pointer the writer has
  already replaced and freed. Values only.
- **`read` can starve.** A writer that never pauses keeps every read retrying. `try_read`
  gives the caller the choice; a bounded number of attempts followed by a fallback (the last
  good value, or a lock) gives a bounded read.
- **The words share cache lines with the counter**, which is fine: the writer writes all of
  them anyway. Keep unrelated hot data off those lines.

```rust
// loom model for the lock above. Run: RUSTFLAGS="--cfg loom" cargo test --release
#[cfg(loom)]
#[test]
fn seqlock_never_returns_a_torn_value() {
    loom::model(|| {
        let (mut writer, reader) = seqlock(Quote {
            bid: 100,
            ask: 101,
            update: 0,
        });
        let writing = loom::thread::spawn(move || {
            for update in 1..=2 {
                writer.write(Quote {
                    bid: 100 + update,
                    ask: 101 + update,
                    update,
                });
            }
        });

        // `try_read`, not `read`: a bounded model has no retry loop.
        let mut last = 0;
        for _ in 0..2 {
            if let Some(quote) = reader.try_read() {
                assert_eq!(quote.ask, quote.bid + 1);
                assert_eq!(quote.bid, 100 + quote.update);
                assert!(quote.update >= last, "a reader never goes back in time");
                last = quote.update;
            }
        }
        writing.join().expect("the writer does not panic");
        assert_eq!(
            reader.try_read(),
            Some(Quote {
                bid: 102,
                ask: 103,
                update: 2
            })
        );
    });
}
```

ThreadSanitizer does not model `fence` (rustc sanitizer documentation), but it has nothing to
report here either way: there is no non-atomic shared access in this formulation.

### Alternatives for the same job

- **One word is enough**: an `AtomicU64` with `Relaxed` or `Release`/`Acquire`. Two 32-bit
  fields packed into one word are still one atomic.
- **A snapshot behind a pointer**: `arc-swap` (`references/reclamation.md`). Readers get a
  consistent value of any type and size without copying; the writer allocates per update.
- **Two copies**: `left-right`, for a large structure with a single writer.
- **A reader-writer lock**: when the readers hold the value for long, or the value is not
  plain data. Readers of a `RwLock` write the lock word, so they contend with each other on
  that cache line.

## Spinlock

A spinlock waits by executing instructions. It is right when the wait is certain to be
shorter than a trip through the scheduler: a critical section of a few instructions, taken by
threads that each own a core. It is wrong when the holder can be descheduled, because every
waiter then burns its time slice doing nothing, and with real-time priorities a waiter can
keep the holder from ever running (priority inversion without a remedy, since the kernel does
not know who holds the lock).

`std::sync::Mutex` already spins briefly before it sleeps: on Linux in 1.100 its slow path
checks the lock word up to 100 times with `spin_loop` in between before calling into the
kernel (`library/std/src/sys/sync/mutex/futex.rs`). So the uncontended and briefly contended
cases of a `Mutex` cost the same class of operations as a spinlock. Start with the `Mutex`
and replace it only where a measurement of the tail says so.

The documentation of `std::hint::spin_loop` recommends bounding the spin and then blocking,
for the reasons above.

```rust
//! Test-and-test-and-set spinlock with a guard. Rust 1.100, edition 2024, no dependencies.

use std::marker::PhantomData;
use std::ops::{Deref, DerefMut};

/// In a crate this module is `#[cfg(not(loom))]` and has a loom twin
/// (`references/verification.md`), where `spin_loop` is `loom::thread::yield_now`.
mod sync {
    pub(crate) use std::hint::spin_loop;
    pub(crate) use std::sync::atomic::{AtomicBool, Ordering};

    pub(crate) struct UnsafeCell<T>(std::cell::UnsafeCell<T>);

    impl<T> UnsafeCell<T> {
        pub(crate) fn new(value: T) -> Self {
            Self(std::cell::UnsafeCell::new(value))
        }

        pub(crate) fn with<R>(&self, f: impl FnOnce(*const T) -> R) -> R {
            f(self.0.get())
        }

        pub(crate) fn with_mut<R>(&self, f: impl FnOnce(*mut T) -> R) -> R {
            f(self.0.get())
        }
    }
}

use sync::{AtomicBool, Ordering, UnsafeCell, spin_loop};

/// A lock that never sleeps. Use it only for critical sections of a few instructions,
/// between threads that each own a core; otherwise use `std::sync::Mutex`.
pub struct SpinLock<T> {
    locked: AtomicBool,
    value: UnsafeCell<T>,
}

// SAFETY: the lock hands out access to the value to one thread at a time, so sharing the
// lock is sharing nothing but the right to take turns. Each turn may move or mutate the
// value from a different thread, which is what `T: Send` permits. `T: Sync` is not needed:
// no two threads ever hold a `&T` at once. (This is the bound `std::sync::Mutex` has.)
unsafe impl<T: Send> Sync for SpinLock<T> {}

/// Access to the value. Unlocks when dropped.
#[must_use = "the lock is released as soon as the guard is dropped"]
pub struct SpinGuard<'a, T> {
    lock: &'a SpinLock<T>,
    /// A plain `&SpinLock<T>` field would make the guard `Sync` whenever `T: Send`, and a
    /// shared guard gives out `&T`. The raw pointer switches the auto traits off.
    _not_auto: PhantomData<*mut T>,
}

// SAFETY: a `&SpinGuard` gives `&T` and nothing else, so sharing the guard is sharing
// `&T`: that needs `T: Sync`. The guard is deliberately not `Send`, like
// `std::sync::MutexGuard`; this lock would tolerate unlocking on another thread, but
// nothing here needs it.
unsafe impl<T: Sync> Sync for SpinGuard<'_, T> {}

impl<T> SpinLock<T> {
    /// Not `const`: the loom versions of `AtomicBool::new` and `UnsafeCell::new` are not.
    #[must_use]
    pub fn new(value: T) -> Self {
        Self {
            locked: AtomicBool::new(false),
            value: UnsafeCell::new(value),
        }
    }

    /// Spins until the lock is free, then takes it.
    pub fn lock(&self) -> SpinGuard<'_, T> {
        loop {
            if let Some(guard) = self.try_lock() {
                return guard;
            }
            // Wait on a load, not on the compare-exchange: a failed compare-exchange still
            // asks for the cache line in exclusive state, a load shares it.
            // Relaxed: this value only decides when to try again.
            while self.locked.load(Ordering::Relaxed) {
                spin_loop();
            }
        }
    }

    /// Takes the lock if it is free.
    pub fn try_lock(&self) -> Option<SpinGuard<'_, T>> {
        // Acquire on success pairs with the Release store in `SpinGuard::drop`: everything
        // the previous holder did to the value is visible. Relaxed on failure: the value
        // read is not used. Strong, because this call does not retry.
        self.locked
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .ok()
            .map(|_| SpinGuard {
                lock: self,
                _not_auto: PhantomData,
            })
    }
}

impl<T> Deref for SpinGuard<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        // SAFETY: the guard exists, so this thread holds the lock, and the only other
        // references to the value are derived from this same guard under the borrow rules.
        self.lock.value.with(|value| unsafe { &*value })
    }
}

impl<T> DerefMut for SpinGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        // SAFETY: as in `deref`, and `&mut self` makes this the only live reference.
        self.lock.value.with_mut(|value| unsafe { &mut *value })
    }
}

impl<T> Drop for SpinGuard<'_, T> {
    fn drop(&mut self) {
        // Release publishes what this holder wrote to the next thread that locks.
        self.lock.locked.store(false, Ordering::Release);
    }
}

fn main() {
    const THREADS: u64 = 4;
    const PER_THREAD: u64 = 5_000;
    // Not atomic on purpose: two fields that must change together.
    let totals = SpinLock::new((0_u64, 0_u64));

    std::thread::scope(|scope| {
        for _ in 0..THREADS {
            scope.spawn(|| {
                for n in 0..PER_THREAD {
                    let mut guard = totals.lock();
                    guard.0 += 1;
                    guard.1 += n;
                }
            });
        }
    });

    fn shareable<S: Sync>(_: &S) {}
    let guard = totals.lock();
    shareable(&totals);
    shareable(&guard);
    assert!(totals.try_lock().is_none());
    assert_eq!(
        *guard,
        (
            THREADS * PER_THREAD,
            THREADS * PER_THREAD * (PER_THREAD - 1) / 2
        )
    );
}
```

Points to check in any spinlock:

- **Test-and-test-and-set.** The inner loop waits on a load. A compare-exchange that fails
  still requests the cache line for writing, so a loop of failed exchanges makes all waiters
  fight over the line; a load lets them share it until the holder releases.
- **`spin_loop` in the wait loop.** It compiles to `pause` on x86-64 and `isb` on AArch64. It
  does not yield to the operating system.
- **Orderings.** `Acquire` to take, `Release` to free: that pair is what makes the previous
  holder's writes visible to the next. `SeqCst` adds nothing here.
- **The guard's thread-safety.** A guard that holds `&SpinLock<T>` would be `Sync` whenever
  `T: Send`, by the automatic impl, and a shared guard gives out `&T`. The standard library
  had this bug in `MutexGuard` (the release notes for 1.19 record the fix). The marker field
  and the explicit `unsafe impl<T: Sync> Sync` close it.
- **No poisoning here.** If a holder panics, the guard is dropped during unwinding and the
  lock is released with the data in whatever state the panic left it. Decide whether that is
  acceptable; `std::sync::Mutex` makes the opposite choice.
- **Not fair.** A released lock goes to whichever waiter's exchange lands first. With several
  waiters one of them can wait arbitrarily long. A ticket lock (take a number with
  `fetch_add`, wait until "now serving" equals it) is fair and makes the descheduled-holder
  problem worse: a descheduled waiter blocks everyone behind it.
- **Bounded spinning.** A production version counts iterations and falls back to
  `thread::yield_now` or to parking. `crossbeam_utils::Backoff` (0.8.23) packages that
  policy: `spin` backs off exponentially, `snooze` starts yielding to the scheduler, and
  `is_completed` says when to block instead.

```rust
// loom model for the lock above. Run: RUSTFLAGS="--cfg loom" cargo test --release
#[cfg(loom)]
#[test]
fn spinlock_excludes() {
    loom::model(|| {
        let lock = loom::sync::Arc::new(SpinLock::new(0_u32));
        let workers: Vec<_> = (0..2)
            .map(|_| {
                let lock = loom::sync::Arc::clone(&lock);
                loom::thread::spawn(move || {
                    // A plain read-modify-write: loom's cell reports it if two threads
                    // can be here at once or if the previous write is not visible.
                    *lock.lock() += 1;
                })
            })
            .collect();
        for worker in workers {
            worker.join().expect("a worker does not panic");
        }
        assert_eq!(*lock.lock(), 2);
    });
}
```

How to see that a spinlock is the problem: `perf top` or a flame graph shows time inside the
lock function, `perf stat -e context-switches,cpu-migrations` shows whether the spinning
threads are being descheduled, and the latency histogram shows a tail in multiples of the
scheduler's time slice. The published crate for spin-based primitives is `spin` (0.12.3);
`parking_lot` and the standard `Mutex` are the adaptive alternatives.
