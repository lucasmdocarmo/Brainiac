# The memory model, atomics, `Send` and `Sync`

What Rust promises about atomic operations, how to choose an `Ordering`, what the compiler
emits for each on x86-64 and AArch64, how `AtomicPtr` keeps provenance, and how to state the
thread-safety of a type you wrote. Checked on 2026-11-27, and again on 2026-12-07, against the
standard library documentation, the Reference and the Nomicon for Rust 1.100. The programs
were re-run on stable 1.100.1 and, where they contain `unsafe`, under Miri with Stacked
Borrows and with Tree Borrows.

The short version of this subject, with the cost table for atomic operations, is in
`.claude/skills/advanced-rust-engineering/references/concurrency-and-memory-model.md`. This
file goes further and does not repeat that table.

## What the language specifies

- **Rust uses the C++20 rules for atomics**, without the `consume` ordering. The
  `std::sync::atomic` module documentation says so, and names the section of the C++ standard
  (`intro.races`). The Nomicon chapter "Atomics" says the same and adds that the model is
  complex and has known flaws. The rest of Rust's memory model is not decided yet.
- **A data race is undefined behaviour.** The module documentation defines it: two accesses to
  overlapping memory, at least one a write, at least one non-atomic, with neither ordered
  before the other by happens-before. A failed `compare_exchange` does not count as a write.
- **Two atomic accesses of different sizes that overlap and are not ordered are also undefined
  behaviour**, unless both are reads.
- **An atomic read racing with a non-atomic read is allowed in Rust** (it is not in C++).
- **Atomic types are lock-free when they exist, and not wait-free.** "Lock-free" here means no
  hidden global mutex. An operation may still be a compare-and-swap loop: see `fetch_or` in the
  instruction table below.
- **Availability depends on the target.** `#[cfg(target_has_atomic = "64")]` and its siblings
  test for it. The standard library has no stable 128-bit atomic type: `AtomicU128` and
  `AtomicI128` are unstable (feature `integer_atomics`) and exist only on targets with
  128-bit atomics (rustc 1.100 rejects the import with E0658 on
  `aarch64-unknown-linux-gnu` and does not find it on the default x86-64 Linux target). The
  `portable-atomic` crate (1.15) provides `AtomicU128`, native on x86-64, AArch64 and some
  other targets and lock-based elsewhere.
- **An atomic type has the alignment of its size**, which can be more than the alignment of the
  integer it wraps on some targets.

Happens-before is the only relation that matters. It is built from order within one thread,
thread spawn and join, and synchronisation between threads: a Release store (or stronger)
whose value, or the value of a later read-modify-write in its release sequence, is read by an
Acquire load (or stronger) of the same atomic; and the fence forms described under `fence`
below. Locks and channels are built from the last two.

## Choosing an ordering

Ask what the reader of the atomic concludes from the value it sees.

| The reader concludes | Store | Load | Read-modify-write |
|---|---|---|---|
| Nothing about other memory: a counter, a statistic, a hint, an identifier | `Relaxed` | `Relaxed` | `Relaxed` |
| "The data this value guards is ready" (a flag, an index, a pointer to initialised memory) | `Release` | `Acquire` | `AcqRel`, or `Acquire` / `Release` when only one half matters |
| Something about the relative order of operations on two or more atomics, as seen by all threads | `SeqCst` | `SeqCst` | `SeqCst` |

Notes on the table, from the documentation of `Ordering`:

- `Release` on a read-modify-write makes its load half `Relaxed`. `Acquire` on one makes its
  store half `Relaxed`. A lock acquisition needs only `Acquire`; an unlock needs only `Release`.
- `Relaxed` is not "no guarantee". The operation is still atomic, and all threads agree on the
  order of the modifications of one atomic. What is missing is any ordering with other memory.
- `SeqCst` adds one thing to `AcqRel`: a single total order over all `SeqCst` operations. It is
  needed for the pattern "each thread stores to its own variable, then loads the other's" and
  for little else. Using it "to be safe" hides which pairs the algorithm relies on, and a wrong
  algorithm stays wrong with it.
- Write the pairing next to each ordering: "Acquire pairs with the Release store in `push`".
  An ordering without a stated partner has not been reasoned about.

```rust
//! The three situations that decide an ordering. Rust 1.100, edition 2024.
#![forbid(unsafe_code)]

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;

/// A counter nobody draws conclusions from: Relaxed.
/// Each `fetch_add` is atomic, so no increment is lost. Nothing else is promised, and
/// nothing else is needed: the total is read after `scope` has joined the threads, and a
/// join is a happens-before edge.
fn statistics() {
    let packets = AtomicU64::new(0);
    thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                for _ in 0..1_000 {
                    packets.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
    });
    assert_eq!(packets.into_inner(), 4_000);
}

/// One thread publishes, another consumes: Release on the store, Acquire on the load.
/// `payload` is written with Relaxed stores. It is the Release store of `ready` that
/// orders those writes before whatever the reader does after its Acquire load returns
/// `true`. With a Relaxed load of `ready` the assertion could fail on AArch64.
fn publication() {
    let payload = [const { AtomicU64::new(0) }; 4];
    let ready = AtomicBool::new(false);
    thread::scope(|scope| {
        scope.spawn(|| {
            for (slot, value) in payload.iter().zip(1..) {
                slot.store(value, Ordering::Relaxed);
            }
            ready.store(true, Ordering::Release);
        });
        scope.spawn(|| {
            if ready.load(Ordering::Acquire) {
                let sum: u64 = payload
                    .iter()
                    .map(|slot| slot.load(Ordering::Relaxed))
                    .sum();
                assert_eq!(sum, 1 + 2 + 3 + 4);
            }
        });
    });
}

/// Each thread writes its own flag and then reads the other's: SeqCst.
/// Acquire and Release order a store before a load of the *same* variable. Here the
/// question is about two variables: "may both threads read `false`?". Only the single
/// total order of SeqCst operations forbids that; with Release stores and Acquire loads
/// both loads may return `false`, on x86-64 too, because a store can still sit in the
/// writer's store buffer when the other core loads.
fn at_most_one_enters() -> (bool, bool) {
    let wants = [AtomicBool::new(false), AtomicBool::new(false)];
    thread::scope(|scope| {
        let first = scope.spawn(|| {
            wants[0].store(true, Ordering::SeqCst);
            !wants[1].load(Ordering::SeqCst)
        });
        let second = scope.spawn(|| {
            wants[1].store(true, Ordering::SeqCst);
            !wants[0].load(Ordering::SeqCst)
        });
        let first = first.join().expect("the first thread does not panic");
        let second = second.join().expect("the second thread does not panic");
        (first, second)
    })
}

fn main() {
    const ROUNDS: u32 = 1_000;
    statistics();
    for _ in 0..ROUNDS {
        publication();
        let (first, second) = at_most_one_enters();
        assert!(
            !(first && second),
            "both threads saw the other's flag unset"
        );
    }
}
```

The hardware reason in the third function's comment is the "SB" (store buffering) test of
Sewell et al., "x86-TSO" (Communications of the ACM, 2010): on Intel and AMD x86 two threads
that each store 1 and then load the other's location may both read 0, because each store can
still be in its processor's store buffer. A Release store and an Acquire load are plain `mov`
instructions there (table below), so they allow it; the `SeqCst` store is an `xchg`, which
does not. The language rule alone already requires `SeqCst`.

The third function cannot be demonstrated to fail by running it on one machine a few hundred
times, and a passing run of the first two proves nothing about AArch64. That is what the tools
in `references/verification.md` are for.

## What the compiler emits

Produced on 2026-11-27 with rustc 1.100.0, `-C opt-level=3`, on Compiler Explorer, for
`AtomicU64` (and `AtomicPtr` for `swap`) and the default features of each target; every row
was produced again on 2026-12-07 with the same result. The user can reproduce it with
`cargo asm` (from `cargo-show-asm`) or by pasting a function into Compiler Explorer.

| Operation | x86-64 | AArch64 (`aarch64-unknown-linux-gnu`) |
|---|---|---|
| `load(Relaxed)` | `mov` | `ldr` |
| `load(Acquire)`, `load(SeqCst)` | `mov` | `ldar` |
| `store(Relaxed)` | `mov` | `str` |
| `store(Release)` | `mov` | `stlr` |
| `store(SeqCst)` | `xchg` (locks implicitly) | `stlr` |
| `swap` | `xchg` | call to `__aarch64_swp8_acq_rel`; `swpal` with `+lse` |
| `fetch_add`, result used | `lock xadd` | call to `__aarch64_ldadd8_*`; `ldadd` / `ldaddal` with `+lse` |
| `fetch_add(1)`, result unused | `lock inc` | as above |
| `fetch_or`, result unused | `lock or` | call to `__aarch64_ldset8_*`; `ldset` with `+lse` |
| `fetch_or`, result used | a `lock cmpxchg` loop | as above |
| `fetch_max` | a `lock cmpxchg` loop | an `ldxr` / `stxr` loop; `ldumax` with `+lse` |
| `compare_exchange`, `compare_exchange_weak` | `lock cmpxchg` (identical code) | call to `__aarch64_cas8_acq_rel`; `casal` with `+lse` (identical code) |
| `compare_exchange` with `-C target-feature=-outline-atomics` | | `ldaxr` / `stlxr` with a retry branch |
| `compare_exchange_weak` with `-C target-feature=-outline-atomics` | | `ldaxr` / `stlxr` with no retry branch |
| `fence(Acquire)` | nothing | `dmb ishld` |
| `fence(Release)` | nothing | `dmb ish` |
| `fence(SeqCst)` | `lock or` on the stack | `dmb ish` |
| `std::hint::spin_loop()` | `pause` | `isb` |

What to take from it:

- **On x86-64 every ordering weaker than `SeqCst` produces the same code**, and only the
  `SeqCst` store differs. So a missing `Acquire` or `Release` cannot show up in a test on
  x86-64 through the hardware. It can still show up through the optimiser, which follows the
  language rules on every target.
- **On AArch64 the orderings select different instructions.** An Acquire load is `ldar`, not a
  plain load followed by a barrier. A performance result measured on one architecture says
  nothing about the other.
- **Read-modify-write operations are locked instructions on x86-64 at every ordering.**
  `Relaxed` does not make `fetch_add` cheaper there.
- **On the default AArch64 Linux target the read-modify-write operations are calls** to helper
  routines that choose between the Armv8.1 LSE instructions and a load-linked/store-conditional
  loop when the program runs. Building with `-C target-feature=+lse` (or a `target-cpu` that
  has it) inlines the single instruction. That is a deployment decision: the binary then
  requires that hardware.
- **Not every `fetch_*` is one instruction.** `fetch_max`, and `fetch_or` when the old value is
  needed, are loops on x86-64. They are lock-free and not wait-free.

## `compare_exchange` and `compare_exchange_weak`

- `compare_exchange(current, new, success, failure)` stores `new` if the value equals
  `current`. It returns `Ok(previous)` or `Err(actual)`.
- `compare_exchange_weak` may also fail when the value does equal `current`. The table above
  shows where that matters: on a load-linked/store-conditional target the strong form contains
  a retry branch and the weak form does not. On x86-64, and on AArch64 with LSE, the two
  compile to the same code.
- **Use the weak form inside a retry loop and the strong form everywhere else.** A spurious
  failure of a weak exchange that is not retried turns into a wrong answer.
- **The failure ordering must be `SeqCst`, `Acquire` or `Relaxed`.** That is the whole rule in
  the documentation for Rust 1.100. Older texts add "and not stronger than the success
  ordering"; the standard library does not require that. A program that passes `Relaxed`
  for success and `SeqCst` for failure compiles without a warning on 1.100 and is Clippy
  clean.
- The failure ordering is the ordering of a load. Choose it by what is done with the `Err`
  value: `Relaxed` if it is only fed back into the loop, `Acquire` if it is a pointer or an
  index that is then used to reach other memory.
- `fetch_update` (1.45; 1.53 for `AtomicPtr` and `AtomicBool`), `try_update` and `update`
  (1.95) contain the loop. Their closure may run several times, so it must have no side
  effects.
- A successful exchange proves that the value was equal, not that it never changed. When
  equality of a pointer or an index is used to mean "the same object", that gap is the ABA
  problem: `references/reclamation.md`.

```rust
//! Compare-and-exchange loops, written out and through the helpers. Rust 1.100
//! (`try_update` and `update` need 1.95), edition 2024.
#![forbid(unsafe_code)]

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Hands out identifiers `0..limit`, then `None` for ever. A retry loop, so the weak form:
/// a spurious failure costs one more turn of a loop that exists anyway.
fn next_id(counter: &AtomicU64, limit: u64) -> Option<u64> {
    // Relaxed: the identifier is the whole message; no other memory is published with it.
    let mut current = counter.load(Ordering::Relaxed);
    loop {
        if current >= limit {
            return None;
        }
        match counter.compare_exchange_weak(
            current,
            current + 1,
            Ordering::Relaxed,
            Ordering::Relaxed,
        ) {
            Ok(_) => return Some(current),
            // The failure value is a fresh load: no separate `load` in the loop.
            Err(seen) => current = seen,
        }
    }
}

/// The same function through `try_update` (Rust 1.95): it runs the loop above and
/// returns `Ok(previous)` or, when the closure gives up, `Err(previous)`.
fn next_id_with_helper(counter: &AtomicU64, limit: u64) -> Option<u64> {
    counter
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
            (current < limit).then_some(current + 1)
        })
        .ok()
}

/// Runs `job` in at most one caller. No loop, so the strong form: with the weak form a
/// spurious failure would make the only candidate skip the job.
fn run_once(started: &AtomicBool, job: impl FnOnce()) -> bool {
    // AcqRel on success: later callers that fail with Acquire are ordered after this
    // store. The failure ordering here is stronger than Relaxed and that is allowed: the
    // only rule is that it is one of SeqCst, Acquire and Relaxed.
    if started
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        job();
        true
    } else {
        false
    }
}

fn main() {
    let counter = AtomicU64::new(0);
    let handed_out: u64 = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..4)
            .map(|_| {
                scope.spawn(|| {
                    let mut mine = 0;
                    while next_id(&counter, 1_000).is_some() {
                        mine += 1;
                    }
                    mine
                })
            })
            .collect();
        workers
            .into_iter()
            .map(|worker| worker.join().expect("a worker does not panic"))
            .sum()
    });
    assert_eq!(handed_out, 1_000);
    assert_eq!(next_id_with_helper(&counter, 1_000), None);
    assert_eq!(next_id_with_helper(&counter, 1_001), Some(1_000));

    // `update` (Rust 1.95) cannot give up; it returns the previous value.
    let high_water = AtomicU64::new(7);
    assert_eq!(
        high_water.update(Ordering::Relaxed, Ordering::Relaxed, |seen| seen.max(9)),
        7
    );
    // For a maximum there is a dedicated operation.
    assert_eq!(high_water.fetch_max(12, Ordering::Relaxed), 9);
    assert_eq!(high_water.load(Ordering::Relaxed), 12);

    let started = AtomicBool::new(false);
    let mut runs = 0;
    assert!(run_once(&started, || runs += 1));
    assert!(!run_once(&started, || runs += 1));
    assert_eq!(runs, 1);
}
```

## `fence` and `compiler_fence`

`fence(order)` creates happens-before edges without being tied to one atomic. The
documentation gives three uses: a Release operation in one thread and, in another, a load of
the same atomic followed by an Acquire fence; a Release fence followed by a store and, in
another thread, an Acquire load of that atomic; and a Release fence, a store, a load and an
Acquire fence. `fence(Relaxed)` panics.

Its one common use is the reader of a sequence lock, where a single Acquire fence replaces an
Acquire ordering on every data load (`references/seqlock-and-spinlock.md`). Outside such a
proven pattern, put the ordering on the atomic operation: it is easier to check and the tools
understand it better. ThreadSanitizer does not support `fence` at all (the rustc sanitizer
documentation says so).

`compiler_fence` establishes synchronisation only with operations in the same thread and
emits no machine code. It is for code that shares atomics with a signal handler or an
interrupt handler running on the same thread; it does nothing between threads.

## `AtomicPtr` and provenance

A pointer is an address plus provenance: the permission to access one allocation, for as long
as it lives (module documentation of `std::ptr`). An integer has no provenance. So a pointer
that has been through `as usize`, arithmetic and `as *mut T` has to guess its provenance back,
which the optimiser handles conservatively and Miri cannot check precisely.

- **Keep pointers in `AtomicPtr<T>`, not in `AtomicUsize`.** The `std::ptr` documentation says
  this in so many words.
- **Tag bits go through the strict-provenance methods**, all stable: `ptr.addr()`,
  `ptr.with_addr(a)`, `ptr.map_addr(f)` (Rust 1.84), and on the atomic itself
  `fetch_or`, `fetch_and`, `fetch_xor`, `fetch_byte_add`, `fetch_byte_sub`, `fetch_ptr_add`,
  `fetch_ptr_sub` (Rust 1.91). The result is a pointer with the old provenance and the new
  address.
- `ptr::without_provenance` (1.84) makes a pointer-typed value that is only an integer: a
  sentinel that is never dereferenced. `ptr::dangling` is the aligned version.
- `expose_provenance` and `with_exposed_provenance` (1.84) are the explicit form of the
  integer round trip, for the cases that cannot avoid it. Miri warns about them and, with
  `-Zmiri-strict-provenance`, stops.
- `AtomicPtr::from_ptr` (1.75) and `Atomic*::from_mut` (1.98) view existing memory as an
  atomic; the first is `unsafe` and comes with the mixed-access rules above.
- **`AtomicPtr<T>` is `Send + Sync` for every `T`**, because it is only an address. A type that
  uses the pointer to own or share a `T` must state its own bounds. The example shows the
  mistake and the fix.

```rust
//! `AtomicPtr`: racy one-time initialisation, and a tag bit kept with its provenance.
//! Rust 1.100 (`AtomicPtr::fetch_or` and `fetch_and` need 1.91), edition 2024.

use std::ptr;
use std::sync::atomic::{AtomicPtr, Ordering};

/// A value built on first use by whichever thread gets there first. Threads that lose the
/// race free what they built. After the first `get`, a read is one Acquire load.
/// Private: its automatic `Send` and `Sync` are wrong (see below), so only `SharedLazy`
/// is exported.
struct Lazy<T> {
    value: AtomicPtr<T>,
}

impl<T> Lazy<T> {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            value: AtomicPtr::new(ptr::null_mut()),
        }
    }

    pub fn get(&self, init: impl FnOnce() -> T) -> &T {
        // Acquire pairs with the Release half of the compare-exchange below, so the
        // contents of the box are visible before the pointer is dereferenced.
        let mut current = self.value.load(Ordering::Acquire);
        if current.is_null() {
            let fresh = Box::into_raw(Box::new(init()));
            // Strong: there is no loop. AcqRel on success publishes the box. Acquire on
            // failure, because the pointer another thread installed is dereferenced next.
            match self.value.compare_exchange(
                ptr::null_mut(),
                fresh,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => current = fresh,
                Err(winner) => {
                    // SAFETY: `fresh` came from `Box::into_raw` above and was never
                    // shared: the compare-exchange failed, so nobody else has seen it.
                    drop(unsafe { Box::from_raw(fresh) });
                    current = winner;
                }
            }
        }
        // SAFETY: `current` is non-null and points to a box that some thread installed. It
        // is never replaced, and it is freed only in `drop`, which needs `&mut self`, so
        // the box outlives the `&self` borrow this reference is tied to.
        unsafe { &*current }
    }
}

impl<T> Default for Lazy<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Drop for Lazy<T> {
    fn drop(&mut self) {
        let value = *self.value.get_mut();
        if !value.is_null() {
            // SAFETY: installed from `Box::into_raw`, and `&mut self` means no reference
            // handed out by `get` is still alive.
            drop(unsafe { Box::from_raw(value) });
        }
    }
}

// `AtomicPtr<T>` is `Send + Sync` whatever `T` is, so the automatic impls of `Lazy<T>` have
// no bound at all. That would be unsound: `Lazy<Cell<u8>>` could be shared, handing `&Cell`
// to two threads, and `Lazy<Rc<u8>>` could be moved to another thread and dropped there.
// A marker field such as `PhantomData<Box<T>>` gives the right `Send` (when `T: Send`) but
// too weak a `Sync` (when `T: Sync`): `get` can also create the value on one thread and
// leave it to be dropped on another, so sharing a `Lazy<T>` moves a `T` between threads.
// The requirement is the one `std::sync::OnceLock` states: `T: Send + Sync`.
struct NotAuto<T>(std::marker::PhantomData<*mut T>);

/// The same type with its thread-safety stated by hand.
pub struct SharedLazy<T> {
    inner: Lazy<T>,
    _not_auto: NotAuto<T>,
}

// SAFETY: a `SharedLazy<T>` owns at most one `T`; moving it moves that `T`.
unsafe impl<T: Send> Send for SharedLazy<T> {}
// SAFETY: sharing gives every thread `&T` (`T: Sync`), and lets one thread create the `T`
// that another thread later drops (`T: Send`).
unsafe impl<T: Send + Sync> Sync for SharedLazy<T> {}

impl<T> SharedLazy<T> {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            inner: Lazy::new(),
            _not_auto: NotAuto(std::marker::PhantomData),
        }
    }

    pub fn get(&self, init: impl FnOnce() -> T) -> &T {
        self.inner.get(init)
    }
}

impl<T> Default for SharedLazy<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// A tag in the lowest bit of an aligned pointer. The value stays a pointer all the way,
/// so it keeps its provenance and Miri can still check every access made through it.
fn tag_bit() {
    const MARK: usize = 1;
    let node = Box::into_raw(Box::new(41_u64));
    assert!(
        align_of::<u64>() > MARK,
        "the low bit of an aligned pointer is free"
    );
    let link = AtomicPtr::new(node);

    // Sets the bit atomically; returns the previous pointer.
    let before = link.fetch_or(MARK, Ordering::AcqRel);
    assert_eq!(before.addr() & MARK, 0);

    let tagged = link.load(Ordering::Acquire);
    assert_eq!(tagged.addr() & MARK, MARK);
    let clean = tagged.map_addr(|addr| addr & !MARK);
    assert_eq!(clean, node);
    // SAFETY: `clean` has the address and the provenance of `node`, which is a live box
    // that only this function knows about.
    unsafe {
        *clean += 1;
        assert_eq!(*clean, 42);
        drop(Box::from_raw(clean));
    }
}

fn main() {
    static GREETING: SharedLazy<String> = SharedLazy::new();
    let lengths: Vec<usize> = std::thread::scope(|scope| {
        let readers: Vec<_> = (0..4)
            .map(|_| scope.spawn(|| GREETING.get(|| String::from("built once")).len()))
            .collect();
        readers
            .into_iter()
            .map(|reader| reader.join().expect("a reader does not panic"))
            .collect()
    });
    assert_eq!(lengths, [10, 10, 10, 10]);

    let local = SharedLazy::new();
    assert_eq!(*local.get(|| 5_u8), 5);
    assert_eq!(*local.get(|| 6_u8), 5);

    tag_bit();
}
```

`std::sync::OnceLock` and `LazyLock` already do what `Lazy` does and block the losers instead
of letting them build a second value. The example is here for the orderings and the bounds,
and because the same shape (load, build, compare-exchange, free on loss) is the start of every
pointer-based lock-free structure.

## `UnsafeCell`

`UnsafeCell<T>` is the only way to get memory that may be written through a shared reference.
Every type with interior mutability contains one, the atomics included. Three consequences for
lock-free code:

- `UnsafeCell<T>` is not `Sync`. A structure that hands `&Self` to several threads and writes
  through a cell needs an `unsafe impl Sync`, and that impl is where the protocol is argued.
- Getting the pointer out with `get` is safe. Dereferencing it is the `unsafe` step, and the
  two usual obligations are: no data race, and no `&mut` alive while any other reference to
  the same memory is alive.
- A shared reference to memory that is entirely inside an `UnsafeCell` (for example
  `&AtomicUsize`) may still be live, for instance as the `&self` of a call that is
  returning, when another thread frees the memory: the release notes for 1.64 record that
  deallocating memory behind such a `&T` is valid. Using the reference after that is still a
  use after free. The Vyukov queue in `references/queues.md` depends on this rule: a
  producer's last access to a node is an atomic store, and the consumer may free the node
  the moment that store has happened.

## Stating `Send` and `Sync` for your own type

`Send`: a value may be moved to another thread. `Sync`: `&T` may be used from several threads
at once; `T` is `Sync` exactly when `&T` is `Send`. Both are derived automatically from the
fields, and both are `unsafe` to implement by hand because other code relies on them for
soundness.

Decide the bounds by asking what crossing a thread boundary lets another thread do:

| The type lets another thread | It needs |
|---|---|
| Take a `T` out, or drop a `T` | `T: Send` |
| Hold a `&T` at the same time as this thread | `T: Sync` |
| Only take turns at exclusive access (a lock, a queue of values) | `T: Send` for `Sync`; `T: Sync` is not needed |
| Read a shared snapshot and also drop the last handle to it (`Arc`) | `T: Send + Sync` for both `Send` and `Sync` |
| Hand out `&T` to every sharer, and let one of them create the `T` that another drops (a lazy cell) | `T: Send + Sync` for `Sync`; `T: Send` for `Send` |

The standard library's own impls are the reference points: `Mutex<T>: Sync` needs `T: Send`;
`RwLock<T>: Sync` needs `T: Send + Sync`; `Arc<T>` is `Send` and `Sync` only when
`T: Send + Sync`; `OnceLock<T>` is `Send` when `T: Send` and `Sync` when `T: Send + Sync`;
`MutexGuard<'_, T>` is `Sync` when `T: Sync` and is never `Send`.

Rules for the proof:

- **Fields of raw-pointer type switch the automatic impls off**, which is the safe default:
  the type is then neither until you say so.
- **Fields that are `AtomicPtr`, or a reference to a `Sync` type, leave the automatic impls
  on**, possibly with bounds that are too weak. Two examples in this skill: `Lazy<T>` above,
  and the guard of the spinlock in `references/seqlock-and-spinlock.md`, where a plain
  reference field would make the guard `Sync` for a `T` that is only `Send`. The fix in both
  is a `PhantomData<*mut T>` field followed by explicit impls.
- **Write each `unsafe impl` with a `// SAFETY:` comment that names the access protocol**: who
  may write what, which operation hands over access, and which Release and Acquire pair orders
  it.
- **Let the API carry the single-producer or single-consumer rule.** A method that is only
  correct from one thread at a time takes `&mut self` on a handle that is not `Clone`. Then
  the compiler enforces what the `unsafe impl Sync` assumes. Every queue in this skill is
  built that way.
- **Test the bounds.** A function `fn shareable<S: Sync>(_: &S) {}` called in a test pins a
  positive; a must-not-compile test (a `compile_fail` doc test, or the `trybuild` crate) pins a
  negative such as "`Lazy<Cell<u8>>` is not `Sync`".
