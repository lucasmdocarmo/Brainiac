# ABA and memory reclamation

Unlinking a node from a shared structure is the easy half. The hard half is knowing when no
other thread still holds a pointer to it, so that it can be freed or reused. This file covers
the ABA problem, the fixes that need no reclamation scheme, and the schemes the crates
provide. Crate facts were checked on 2026-11-27 against docs.rs and crates.io.

## The two problems

**Use after free.** Thread A loads a pointer to node X and is about to read `X.next`. Thread B
unlinks X and frees it. A's read touches freed memory.

**ABA.** Thread A loads `head == X`, reads `X.next == Y`, and prepares
`compare_exchange(X, Y)`. Before it runs, other threads pop X, pop Y, free both, and push a
new node that the allocator placed at X's old address. A's exchange succeeds, because the
address is equal, and installs Y, which is freed. The documentation of
`compare_exchange` warns about exactly this: equal value does not mean same object.

Both come from the same fact: an address can be reused while someone still holds the old
pointer. A structure is exposed when it compares pointers (or indices) that can be recycled.
The three queues in `references/queues.md` avoid the problem by construction: the SPSC ring
and the bounded MPMC queue never free cells and compare monotonic counters; the Vyukov MPSC
queue lets producers swap without comparing, and only the single consumer frees.

## Choosing

| Situation | Use |
|---|---|
| Readers need a consistent snapshot of a value that is replaced as a whole | `Arc` behind a lock, or `arc-swap` |
| A large structure, one writer, readers that must never wait | `left-right` |
| Nodes come from a fixed pool and are named by index | A version tag packed with the index (below) |
| A pointer-based structure with many short operations | Epoch-based reclamation: `crossbeam-epoch`, or `seize` |
| A pointer-based structure where the memory held back must be bounded, or readers can stall | Hazard pointers: `haphazard` |
| A concurrent map or queue | A published crate that has made this choice already (`references/crates.md`) |

Start at the top. Each row down costs more review time than the one above it.

## When `Arc` is enough

`Arc<T>` is a reclamation scheme: the count says when the last reader is gone. Cloning is one
atomic increment and dropping one decrement, on a count shared by every clone, so a hot path
that clones per message makes all threads write one cache line. Used per snapshot, not per
message, it is often all a design needs.

- `Mutex<Arc<T>>` or `RwLock<Arc<T>>`: lock, clone the `Arc`, unlock, then read without the
  lock. The critical section is one increment. Correct, simple, and the baseline to beat.
- `arc-swap` (1.9.5) removes the lock from that pattern. Its documentation states: reads are
  lock-free and most of the time wait-free; `load` usually only borrows and does not touch
  the reference count; a write is more expensive than an uncontended mutex; a thread has a
  limited number of fast slots for borrowed guards (currently 8), so guards are not for
  storing or for holding across an `await`; only `Sized` types are supported.

```rust
//! A read-mostly snapshot: readers never block, the writer replaces the whole value.
//! Rust 1.100, edition 2024. Cargo.toml: arc-swap = "1"
#![forbid(unsafe_code)]

use arc_swap::ArcSwap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Trading limits. Replaced as a whole, so a reader never sees half of an update.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Limits {
    version: u64,
    max_order_quantity: u64,
    max_notional: u64,
}

fn main() {
    const UPDATES: u64 = 1_000;
    let limits = ArcSwap::from_pointee(Limits {
        version: 0,
        max_order_quantity: 100,
        max_notional: 10_000,
    });
    let done = AtomicBool::new(false);

    std::thread::scope(|scope| {
        for _ in 0..3 {
            scope.spawn(|| {
                let mut last = 0;
                // Relaxed: a stop flag. Seeing it one iteration late is harmless.
                while !done.load(Ordering::Relaxed) {
                    // `load` borrows the current snapshot. It does not touch the reference
                    // count, so readers do not write a shared cache line. Keep the guard
                    // short-lived: a thread has a small number of fast slots for them.
                    let snapshot = limits.load();
                    assert_eq!(snapshot.max_notional, snapshot.max_order_quantity * 100);
                    assert!(snapshot.version >= last);
                    last = snapshot.version;
                }
            });
        }

        for version in 1..=UPDATES {
            // The writer builds the new value off to the side and publishes it with one
            // pointer store. The previous value is freed when its last reader lets go.
            limits.store(Arc::new(Limits {
                version,
                max_order_quantity: 100 + version,
                max_notional: (100 + version) * 100,
            }));
        }
        done.store(true, Ordering::Relaxed);
    });

    // `rcu` is read, copy, update: the closure may run more than once if another writer
    // gets in between, so it must have no side effects.
    limits.rcu(|current| Limits {
        version: current.version + 1,
        ..Limits::clone(current)
    });
    // `load_full` returns an `Arc` that can be kept or sent elsewhere.
    let kept: Arc<Limits> = limits.load_full();
    assert_eq!(kept.version, UPDATES + 1);
}
```

Built and run on the Playground with arc-swap 1.9.5; Clippy clean; no `unsafe` in the
example. Under Miri the run completes and Miri prints an "integer-to-pointer cast" warning
for code inside arc-swap, which means Miri's pointer checks are weaker for that crate's
internals.

What it costs: every update allocates a new `T` and frees the old one on whichever thread
drops the last reference, which may be a reader on the hot path. If that matters, hand the
old `Arc` to a housekeeping thread, or use a sequence lock for small plain data
(`references/seqlock-and-spinlock.md`).

`left-right` (0.11.8) keeps two copies of a structure. Its documentation describes the trade:
reads are wait-free and scale with cores; the single writer applies every change twice,
through an operation log, and readers see changes only when the writer publishes; memory is
doubled; operations must be deterministic; several writers need a `Mutex` around the write
handle.

## A version tag: ABA without reclamation

If nodes are never returned to the allocator while the structure lives, use after free cannot
happen, and ABA is the only problem left. Pack a counter next to the pointer or index and
change it on every successful update. A stale compare-exchange then fails, because the
counter differs even when the index is the same.

With 32-bit indices into a preallocated array, the index and a 32-bit counter fit one
`AtomicU64`, and the whole structure needs no `unsafe`. This is also the shape of a lock-free
free list for an object pool.

```rust
//! A lock-free stack of free slot indices, with a version tag against ABA.
//! Rust 1.100, edition 2024, no dependencies, no `unsafe`.
#![forbid(unsafe_code)]

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

const NONE: u32 = u32::MAX;

/// Hands out the indices `0..capacity`, each to one holder at a time.
pub struct IndexPool {
    /// Low 32 bits: index of the first free slot, or `NONE`. High 32 bits: a version that
    /// changes on every successful update.
    head: AtomicU64,
    /// `next[i]` is the free slot after `i`, meaningful only while `i` is in the list.
    next: Box<[AtomicU32]>,
}

fn pack(version: u32, index: u32) -> u64 {
    (u64::from(version) << 32) | u64::from(index)
}

fn unpack(word: u64) -> (u32, u32) {
    // Truncation is the point: the two halves of the word.
    ((word >> 32) as u32, word as u32)
}

impl IndexPool {
    /// Creates a pool with every index free, or `None` if `capacity` does not fit.
    #[must_use]
    pub fn new(capacity: u32) -> Option<Self> {
        if capacity == NONE {
            return None;
        }
        let next = (0..capacity)
            .map(|i| AtomicU32::new(if i + 1 == capacity { NONE } else { i + 1 }))
            .collect();
        let first = if capacity == 0 { NONE } else { 0 };
        Some(Self {
            head: AtomicU64::new(pack(0, first)),
            next,
        })
    }

    /// Takes a free index, or `None` when all are in use.
    pub fn acquire(&self) -> Option<u32> {
        // Acquire pairs with the Release half of the exchange in `release`, which makes
        // that thread's store to `next[index]` visible here.
        let mut current = self.head.load(Ordering::Acquire);
        loop {
            let (version, index) = unpack(current);
            if index == NONE {
                return None;
            }
            // This value may be stale: another thread may have taken `index` and even put
            // it back with a different successor. The exchange below then fails, because
            // every successful update changes the version.
            let successor = self.next.get(index as usize)?.load(Ordering::Relaxed);
            let replacement = pack(version.wrapping_add(1), successor);
            match self.head.compare_exchange_weak(
                current,
                replacement,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return Some(index),
                Err(seen) => current = seen,
            }
        }
    }

    /// Puts `index` back. The caller must hold it: releasing an index twice, or one that
    /// was never acquired, corrupts the list (it cannot cause undefined behaviour).
    pub fn release(&self, index: u32) {
        let Some(link) = self.next.get(index as usize) else {
            return;
        };
        let mut current = self.head.load(Ordering::Relaxed);
        loop {
            let (version, first) = unpack(current);
            // Only the holder of `index` writes its link, so this store races with nothing
            // but the stale reads described in `acquire`, and those are atomic loads.
            link.store(first, Ordering::Relaxed);
            let replacement = pack(version.wrapping_add(1), index);
            // Release publishes the link stored above together with the new head.
            match self.head.compare_exchange_weak(
                current,
                replacement,
                Ordering::Release,
                Ordering::Relaxed,
            ) {
                Ok(_) => return,
                Err(seen) => current = seen,
            }
        }
    }
}

fn main() {
    const SLOTS: u32 = 4;
    const ROUNDS: u32 = 2_000;
    let Some(pool) = IndexPool::new(SLOTS) else {
        return;
    };
    // One counter per slot: non-zero while some thread holds the slot.
    let in_use: Vec<AtomicU32> = (0..SLOTS).map(|_| AtomicU32::new(0)).collect();

    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                for _ in 0..ROUNDS {
                    if let Some(index) = pool.acquire() {
                        let slot = &in_use[index as usize];
                        // If ABA handed one index to two threads, one of them sees 1 here.
                        assert_eq!(slot.fetch_add(1, Ordering::Relaxed), 0);
                        std::hint::spin_loop();
                        assert_eq!(slot.fetch_sub(1, Ordering::Relaxed), 1);
                        pool.release(index);
                    }
                }
            });
        }
    });

    // Everything was returned: exactly `SLOTS` distinct indices come out again.
    let mut all: Vec<u32> = std::iter::from_fn(|| pool.acquire()).collect();
    all.sort_unstable();
    assert_eq!(all, [0, 1, 2, 3]);
}
```

Built and run on the Playground, Clippy clean, run under Miri (no `unsafe`, so Miri checks the
assertions under its own scheduling).

Limits of the technique:

- **The counter can wrap.** A thread would have to sleep across a multiple of 2^32
  successful updates and wake to find the same index. State the assumption; with a 64-bit pointer and a
  16-bit tag in the unused high bits the margin is much smaller.
- **Tagging a full pointer needs a double-width compare-exchange.** The standard library has
  no stable 128-bit atomic (`AtomicU128` is unstable, `references/memory-model-and-atomics.md`).
  `portable-atomic` (1.15) provides `AtomicU128`: native on x86-64
  (`cmpxchg16b`, detected at run time when not enabled at compile time), AArch64 and a few
  other targets, with a lock-based fallback elsewhere, per its documentation. Check
  `is_lock_free` on the target before calling the result lock-free.
- **Tags in spare pointer bits** (alignment bits at the bottom, unused address bits at the
  top) must go through the provenance-preserving methods
  (`references/memory-model-and-atomics.md`). Unused high address bits are an assumption
  about the platform, not a guarantee of the language.
- **It does not allow freeing.** The stale read of `next[index]` above is harmless only
  because the array outlives every reader.

## Epoch-based reclamation

`crossbeam-epoch` (0.9.21). From its documentation: a thread *pins* itself before it loads
shared pointers; an unlinked object is put aside with the current epoch; it is destroyed once
every thread that was pinned at that time has unpinned. Pinning is re-entrant.
`Atomic<T>` is the shared pointer, `Shared<'g, T>` a loaded pointer tied to a guard,
`Owned<T>` a not-yet-shared allocation.

What follows from the design:

- **One stalled reader holds back all reclamation.** A thread that stays pinned (blocked,
  descheduled, or in a long computation) keeps every object retired since then alive.
  `Guard::repin` and `Guard::repin_after` exist for long operations. Never hold a guard
  across a blocking call.
- **There is no bound on when a destructor runs.** The documentation of `defer` says the only
  guarantee is that it does not run before currently pinned threads unpin, and that in theory
  it might never run. Do not put anything with an observable effect in a deferred destructor.
- **Deferred destructors run inside later calls of whichever thread gets to them** (the
  documentation of `defer` says some may be executed as the caches fill). On a
  latency-critical thread that is an unpredictable number of `free` calls.
  `Guard::flush` moves local garbage to the global queue; it does not make timing
  predictable.
- **Pinning solves ABA for the pinned thread**: an address it has loaded cannot be freed and
  reused while it stays pinned.

```rust
//! Treiber stack with epoch-based reclamation. Rust 1.100, edition 2024.
//! Cargo.toml: crossbeam-epoch = "0.9"

use crossbeam_epoch::{self as epoch, Atomic, Owned};
use std::mem::ManuallyDrop;
use std::ptr;
use std::sync::atomic::Ordering;

struct Node<T> {
    /// Moved out by the `pop` that unlinks the node; never dropped with the node.
    value: ManuallyDrop<T>,
    next: Atomic<Node<T>>,
}

/// An unbounded lock-free stack. `Atomic<Node<T>>` is `Send + Sync` when `T` is, and `pop`
/// only moves values out, so the automatic `Send` and `Sync` (both need `T: Send + Sync`)
/// are sound, if stricter than necessary.
pub struct Stack<T> {
    head: Atomic<Node<T>>,
}

impl<T> Stack<T> {
    #[must_use]
    pub fn new() -> Self {
        Self {
            head: Atomic::null(),
        }
    }

    pub fn push(&self, value: T) {
        let mut node = Owned::new(Node {
            value: ManuallyDrop::new(value),
            next: Atomic::null(),
        });
        // Pinned: while `guard` lives, no node unlinked from now on is freed.
        let guard = &epoch::pin();
        loop {
            let head = self.head.load(Ordering::Relaxed, guard);
            node.next.store(head, Ordering::Relaxed);
            // Release publishes the node's contents with the pointer.
            match self.head.compare_exchange_weak(
                head,
                node,
                Ordering::Release,
                Ordering::Relaxed,
                guard,
            ) {
                Ok(_) => return,
                // The failed exchange hands the node back for the next attempt.
                Err(failed) => node = failed.new,
            }
        }
    }

    pub fn pop(&self) -> Option<T> {
        let guard = &epoch::pin();
        loop {
            // Acquire pairs with the Release exchange in `push`.
            let head = self.head.load(Ordering::Acquire, guard);
            // SAFETY: `head` was loaded under `guard`, so if it is non-null the node is
            // not freed before `guard` is dropped, even if another thread unlinks it.
            let node = unsafe { head.as_ref() }?;
            let next = node.next.load(Ordering::Relaxed, guard);
            // The node cannot be freed and reused while this thread is pinned, so `head`
            // comparing equal means it is still the same node: no ABA.
            if self
                .head
                .compare_exchange_weak(head, next, Ordering::Release, Ordering::Relaxed, guard)
                .is_ok()
            {
                // SAFETY: this thread unlinked the node, so it alone takes the value, and
                // the node's destructor never drops it (`ManuallyDrop`). Other pinned
                // threads may still read `next` of the node; they never touch `value`
                // unless their own exchange succeeds, and it cannot.
                let value = unsafe { ptr::read(&*node.value) };
                // SAFETY: the node is unreachable from `head`. It is freed only after every
                // thread that was pinned at this moment has unpinned.
                unsafe { guard.defer_destroy(head) };
                return Some(value);
            }
        }
    }
}

impl<T> Default for Stack<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Drop for Stack<T> {
    fn drop(&mut self) {
        // `&mut self`: no other thread can be in `push` or `pop`. `pop` frees the nodes
        // (deferred) and hands back the values, which are dropped here.
        while self.pop().is_some() {}
    }
}

fn main() {
    const PER_THREAD: usize = 1_000;
    let stack = Stack::new();
    let popped: usize = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..4)
            .map(|id| {
                let stack = &stack;
                scope.spawn(move || {
                    let mut seen = 0;
                    for n in 0..PER_THREAD {
                        stack.push(format!("{id}:{n}"));
                        if n % 2 == 1 && stack.pop().is_some() {
                            seen += 1;
                        }
                    }
                    seen
                })
            })
            .collect();
        workers
            .into_iter()
            .map(|worker| worker.join().expect("a worker does not panic"))
            .sum()
    });

    let mut left = 0;
    while stack.pop().is_some() {
        left += 1;
    }
    assert_eq!(popped + left, 4 * PER_THREAD);

    // Values still on the stack are dropped with it.
    stack.push(String::from("left behind"));
}
```

Built and run on the Playground with crossbeam-epoch 0.9.21; Clippy clean.
**Not Miri-clean on the Playground, because of the crate, not of the example**, under either
aliasing model (Miri on nightly 1.102, runs of 2026-11-25 and 2026-12-07):

- With Stacked Borrows, a program that does nothing but call `crossbeam_epoch::pin()` from
  two threads is stopped with "trying to retag ... that tag does not exist in the borrow
  stack", reported inside `pin` after an integer-to-pointer cast in the crate. The example
  stops at the same place.
- With Tree Borrows (loop count reduced to a tenth), the example runs to the end with no
  aliasing or data-race report, and Miri's leak check then lists the allocations still held
  by crossbeam-epoch at exit: nodes whose deferred destruction had not run yet, and the
  crate's own bags and per-thread records. The crate keeps those pointers as integers, which
  Miri's warning about integer-to-pointer casts also points out. No value of the example
  (the `String`s) is in the list: every one was moved out and dropped.

The Playground accepts no other Miri flag, so the example could not be run with
`-Zmiri-ignore-leaks` or with permissive provenance. In a repository, run the Miri tests of
code that uses crossbeam-epoch with the flags the crate's own CI uses, and treat a report
inside the dependency as a finding to raise upstream, not to suppress.

`seize` (0.5.1) is the reclamation library under the `papaya` hash map. Its documentation
describes it as based on the Hyaline scheme: reference counts are used only for retired
objects, and a batch is freed when the threads that could see it have left. It presents this
as a middle way: lower per-access cost than hazard pointers, more predictable reclamation
than epochs. Its API (a `Collector`, guards, protected loads) was not exercised here: the
crate is not on the Playground.

## Hazard pointers

`haphazard` (0.1.8, last released December 2023). From its documentation: it implements the
hazard-pointer scheme as proposed for the C++ concurrency technical specification, adapted
from Folly. A reader publishes the pointer it is about to use in a `HazardPointer`; a writer
*retires* an unlinked object; the library reclaims a retired object only when no hazard
pointer refers to it. Loads go through `AtomicPtr::safe_load(&mut hazard)`.

Compared with epochs:

- **A stalled reader holds back only the objects it protects**, so the memory waiting to be
  freed is bounded by the number of hazard pointers.
- **Every protected load writes shared memory**: the algorithm stores the pointer in the
  hazard slot and then loads the source again to confirm it. That is a cost on every
  traversal step, where an epoch scheme pays once per operation.
- The crate documents itself as incomplete in places (several "TODO" sections) and has had no
  release in almost three years. Weigh that before depending on it.

## Review questions for any reclaiming structure

- Which thread frees each node, and what proves no other thread can still reach it?
- What is the largest amount of memory that can be waiting to be freed, and what happens to
  it when a reader is descheduled for a second?
- On which thread do the destructors run, and is that thread on the hot path?
- Is any compare-exchange comparing an address or index that can be recycled? What changes on
  every reuse?
- Does `Drop` of the structure free everything that is still linked, and everything that is
  still waiting in a deferred list?
- Does the structure's `Send`/`Sync` proof cover values being dropped on a thread other than
  the one that created them?
