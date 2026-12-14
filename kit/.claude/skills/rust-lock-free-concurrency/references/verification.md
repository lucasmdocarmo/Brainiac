# Verification and review

A concurrent structure that passes its tests on one machine has shown very little: the
failing interleaving may need a preemption at one instruction, or a reordering that the
development machine's processor never performs. This file describes the tools that search
for such executions, what each can and cannot find, and a review checklist. Checked on
2026-11-27, and again on 2026-12-07, against the loom 0.7.3 and shuttle 0.9.11 documentation
and source, the Miri README and the rustc sanitizer documentation.

## What each tool covers

| Tool | Explores | Weak memory | Finds | Misses |
|---|---|---|---|---|
| loom | Every interleaving of a small model (optionally bounded) | Yes, with documented gaps | Wrong orderings, lost updates, unsynchronised cell access, in the model | Anything outside the model or not using loom's types; some relaxed reorderings; large models |
| shuttle | Random or PCT schedules, many of them | **No**: every atomic is treated as `SeqCst` | Logic races in larger tests | Bugs that need a weak ordering to show |
| Miri | One schedule per seed, with random preemption | Some (stale values from store buffers) | Data races, undefined behaviour in `unsafe` code, leaks, on the path executed | Other schedules; code it cannot interpret (FFI, most system calls) |
| ThreadSanitizer | The schedules that happen at run time, on the real program | No | Data races on non-atomic memory in the full program, FFI included if instrumented | Wrong atomic orderings; `fence`; races that did not happen in the run |
| Stress test | The schedules the hardware produces | Whatever that hardware does | Crashes and broken invariants under load | Nearly everything rare; on x86-64, every ordering bug weaker than `SeqCst` |

They are layers, not alternatives: loom for the protocol, Miri for the `unsafe` code, a stress
test on the weakest hardware you deploy to, ThreadSanitizer for the assembled program.

## loom

loom runs a closure many times and, each time, makes the scheduling and memory-ordering
choices differently, until it has covered the executions that are valid under the C11 memory
model, with state reduction to avoid equivalent ones (crate documentation; the technique is
that of the CDSChecker paper). It sees only operations made through its own types, so the
code under test must take its atomics, cells, `Arc` and threads from a module that can be
switched.

### The `cfg(loom)` layout

```rust
// src/sync.rs. Every protocol type is imported from here and from nowhere else.
#![allow(unexpected_cfgs)] // or declare the cfg in Cargo.toml, as shown below

#[cfg(not(loom))]
mod imp {
    pub(crate) use std::hint::spin_loop;
    pub(crate) use std::sync::Arc;
    pub(crate) use std::sync::atomic::{
        AtomicBool, AtomicPtr, AtomicU64, AtomicUsize, Ordering, fence,
    };

    /// `std::cell::UnsafeCell` behind the closure API of loom's cell.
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

#[cfg(loom)]
mod imp {
    pub(crate) use loom::cell::UnsafeCell;
    pub(crate) use loom::sync::Arc;
    pub(crate) use loom::sync::atomic::{
        AtomicBool, AtomicPtr, AtomicU64, AtomicUsize, Ordering, fence,
    };
    // loom's scheduler is not fair: a waiting loop must say that another thread has to
    // run, or the model does not terminate.
    pub(crate) use loom::thread::yield_now as spin_loop;
}

pub(crate) use imp::*;
```

```toml
# Cargo.toml
[target.'cfg(loom)'.dependencies]
loom = "0.7"

[lints.rust]
unexpected_cfgs = { level = "warn", check-cfg = ['cfg(loom)'] }
```

```text
# not executed here; the user runs it
RUSTFLAGS="--cfg loom" cargo test --release --lib
LOOM_MAX_PREEMPTIONS=3 RUSTFLAGS="--cfg loom" cargo test --release --lib   # bounded search
```

The programs in `references/queues.md` and `references/seqlock-and-spinlock.md` carry the
`std` half of this module inline, cut down to what each uses, so that each is one file. Their
model tests are the blocks marked `#[cfg(loom)]`.

Points that the loom documentation makes and that shape the code:

- **loom's `UnsafeCell` gives access through closures** (`with`, `with_mut`) so that it can
  see where each access starts and ends; it panics when an access is not valid under the
  memory model. The `std` wrapper above gives the same API at no cost.
- **loom's constructors are not `const`.** A `const fn new` in your type needs a
  `#[cfg(not(loom))]` and a `#[cfg(loom)]` version, or has to be non-`const`.
- **Everything nondeterministic must go through loom.** Objects are created inside the
  `loom::model` closure, not in statics. Random numbers and time are mocked or removed.
- **Spin loops must yield** (`loom::thread::yield_now`), as above.
- **Models must be tiny.** The number of executions grows exponentially with threads and
  with operations. loom 0.7 allows at most 5 threads including the main one (`MAX_THREADS`).
  Two or three threads and two or three operations each is the normal size. Choose the
  smallest capacity that still reaches "full", "empty" and wrap-around.
- **`LOOM_MAX_PREEMPTIONS`** (or `Builder::preemption_bound`) bounds the search to executions
  with at most that many preemptions. The documentation says 2 or 3 catches most bugs. A
  bounded run is no longer exhaustive: say which one was run.
- **A failing execution can be replayed**: `LOOM_CHECKPOINT_FILE` with the `checkpoint`
  feature, then `LOOM_LOG=trace` and `LOOM_LOCATION=1` for the trace.

Its limits, to state next to any "verified with loom":

- **Not every relaxed behaviour is modelled.** The documentation gives an example with
  `Relaxed` loads and stores whose legal outcome loom cannot produce, because it does not
  reorder operations within a thread.
- **`SeqCst` is not modelled as stronger than `AcqRel`.** In the 0.7.3 source the handling of
  sequentially consistent accesses is disabled, with a comment that this may reject correct
  code but will not accept wrong code. An algorithm that needs `SeqCst` (two threads that
  each store and then load the other's variable) can therefore fail under loom although it is
  correct. `fence` is supported for `Acquire`, `Release`, `AcqRel` and `SeqCst`.
- **It checks the model, not the program.** A model with two pushes says nothing about the
  path taken on the 2^32th push.

### What was and was not done for this skill

The five models in this skill **were not run under loom**. loom is not on the Rust
Playground and no toolchain was available. What was done instead, for each model:

- every loom item used was checked against the loom 0.7.3 documentation on docs.rs
  (`loom::model`, `loom::thread::{spawn, yield_now}`, `JoinHandle::join`,
  `loom::sync::Arc::{new, clone, strong_count}`, the `new`, `load`, `store`, `swap`,
  `compare_exchange` and `compare_exchange_weak` methods of the atomic types,
  `loom::sync::atomic::fence`, `loom::cell::UnsafeCell::{new, with, with_mut}`);
- the structure, the loom half of the `sync` module and the model were compiled together
  against a stand-in `loom` module with those signatures, backed by `std`;
- with that stand-in the model body ran 300 times with real threads, and 15 times under
  Miri, without a failure.

That shows the models compile against the documented API and that their assertions hold on
the schedules that occurred. It is not an exhaustive exploration. Run them under loom in the
repository before relying on them; a model that fails there is a finding about the structure
or about the model, and either is worth having.

## shuttle

shuttle (0.9.11, from AWS Labs) runs a test under a scheduler it controls, with random
schedules (`check_random`), probabilistic concurrency testing (`check_pct`) or depth-first
search (`check_dfs`), and can replay a failing schedule. Its documentation is direct about the
trade: it is not sound (a pass proves nothing) and it scales to much larger tests than loom.

The limit that matters here is in the documentation of its atomics: **shuttle treats every
atomic operation as `SeqCst`**. It cannot find a bug that needs `Relaxed`, `Acquire` or
`Release` behaviour to show. Use it for logic races in code built from locks, channels and
`SeqCst` atomics, and for tests too large for loom. Do not use it as evidence for an
ordering.

```rust
// not compiled: shuttle is not on the Playground. Calls checked against shuttle 0.9.11.
use shuttle::sync::{Arc, Mutex};
use shuttle::thread;

#[test]
fn both_increments_land() {
    // 1000 random schedules of this closure.
    shuttle::check_random(
        || {
            let total = Arc::new(Mutex::new(0_u32));
            let workers: Vec<_> = (0..2)
                .map(|_| {
                    let total = Arc::clone(&total);
                    thread::spawn(move || *total.lock().unwrap() += 1)
                })
                .collect();
            for worker in workers {
                worker.join().unwrap();
            }
            assert_eq!(*total.lock().unwrap(), 2);
        },
        1000,
    );
}
```

## Miri

Miri interprets the program and checks each operation against the language rules. For
concurrent code it detects data races, runs threads under its own scheduler with random
preemption (by default a 1% chance at the end of each basic block), makes
`compare_exchange_weak` fail spuriously (80% of the time by default), and emulates some
weak-memory effects: an atomic load may return an older value. The README states the limits:
one execution per run, and weak-memory emulation that is incomplete, with a pointer to loom
for complicated atomic code.

```text
# not executed here; the user runs these
cargo +nightly miri test
MIRIFLAGS="-Zmiri-many-seeds" cargo +nightly miri test            # seeds 0..64
MIRIFLAGS="-Zmiri-many-seeds=0..16" cargo +nightly miri test
MIRIFLAGS="-Zmiri-seed=7" cargo +nightly miri test                # replay one seed
MIRIFLAGS="-Zmiri-strict-provenance" cargo +nightly miri test     # reject integer-to-pointer casts
MIRIFLAGS="-Zmiri-tree-borrows" cargo +nightly miri test          # the other aliasing model
```

Flags that matter for concurrent code, from the README:

| Flag | Effect |
|---|---|
| `-Zmiri-many-seeds[=from..to]` | Runs the program once per seed (default `0..64`); each seed gives a different schedule and different addresses |
| `-Zmiri-seed=<n>` | Fixes the seed; a failure found with many seeds is reproduced with its seed |
| `-Zmiri-preemption-rate=<p>` | Probability of preempting at the end of a basic block; default `0.01` |
| `-Zmiri-compare-exchange-weak-failure-rate=<p>` | Spurious failure rate of weak exchanges; default `0.8` |
| `-Zmiri-address-reuse-cross-thread-rate=<p>` | How often a freed address is reused by another thread; relevant to ABA |
| `-Zmiri-disable-weak-memory-emulation` | Turns the stale-value emulation off; a test that only fails with it on has an ordering bug |
| `-Zmiri-deterministic-concurrency` | Removes the randomness; convenient for debugging and useless for finding races |
| `-Zmiri-num-cpus=<n>` | Only changes the number of CPUs the program is told about; it does not change how threads are run |

A report looks like this. The program is the textbook sequence lock from
`references/seqlock-and-spinlock.md`, written the way that is undefined behaviour:

```rust
// miri: reports a data race. This is the textbook sequence lock, shown as what not to write.
use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicUsize, Ordering};

struct RacySeqLock {
    sequence: AtomicUsize,
    value: UnsafeCell<[u64; 2]>,
}

// SAFETY: none. This impl is the bug: `read` and `write` access `value` without ordering.
unsafe impl Sync for RacySeqLock {}

impl RacySeqLock {
    fn write(&self, value: [u64; 2]) {
        let sequence = self.sequence.load(Ordering::Relaxed);
        self.sequence
            .store(sequence.wrapping_add(1), Ordering::Release);
        // A non-atomic write that a reader may overlap.
        unsafe { self.value.get().write(value) };
        self.sequence
            .store(sequence.wrapping_add(2), Ordering::Release);
    }

    fn read(&self) -> [u64; 2] {
        loop {
            let before = self.sequence.load(Ordering::Acquire);
            // A non-atomic read, volatile or not, that may overlap the write above:
            // undefined behaviour at this line, whatever the check below decides.
            let value = unsafe { self.value.get().read_volatile() };
            if before & 1 == 0 && self.sequence.load(Ordering::Acquire) == before {
                return value;
            }
        }
    }
}

fn main() {
    let lock = RacySeqLock {
        sequence: AtomicUsize::new(0),
        value: UnsafeCell::new([0, 0]),
    };
    std::thread::scope(|scope| {
        scope.spawn(|| {
            for n in 1..=200 {
                lock.write([n, n]);
            }
        });
        for _ in 0..200 {
            let [a, b] = lock.read();
            assert_eq!(a, b);
        }
    });
}
```

Miri on the Playground (nightly 1.102.0; runs of 2026-11-25 and, with Stacked Borrows and
with Tree Borrows, 2026-12-07) stops it with:

```text
error: Undefined Behavior: Data race detected between (1) non-atomic read on thread `main`
and (2) non-atomic write on thread `unnamed-1`
```

and points at the `read_volatile` line and the `write` line. On hardware the same program
runs and its assertion holds, which is the point: the defect is in the rules, not yet in the
behaviour.

Practical notes:

- Miri is slow: scale loop counts down for it with `cfg!(miri)`. Where the Playground's time
  limit required it, the examples in this skill were run under Miri with their loop constants
  divided by ten.
- The Playground's Miri accepts only the choice of aliasing model, so everything in this
  skill was checked with Stacked Borrows and with Tree Borrows, otherwise default settings,
  seed 0 only. In a repository, run many seeds.
- A dependency can fail under Miri where your code is fine; `references/reclamation.md`
  records such a case with crossbeam-epoch 0.9.21. Read the backtrace before deciding whose
  problem it is.
- Miri says nothing about soundness for inputs the tests did not exercise.

## ThreadSanitizer

Nightly only. The rustc documentation lists the supported targets (Linux on x86-64 and
AArch64, macOS on both, FreeBSD on x86-64) and says the standard library should be rebuilt
with the sanitizer to avoid false reports:

```text
# not executed here; the user runs it, on nightly
RUSTFLAGS=-Zsanitizer=thread cargo +nightly test -Zbuild-std --target x86_64-unknown-linux-gnu
```

It instruments memory accesses and intercepts the pthread functions, and reports two
unsynchronised accesses to the same non-atomic memory that actually occurred. It is the tool
for the whole program, C and C++ libraries included when they are instrumented too. Its
limits for this subject: the same documentation says it does not support `fence` or
synchronisation done in inline assembly, and it knows nothing of orderings, so a `Relaxed`
that should be `Acquire` is invisible to it unless a plain memory access races as a result.

The same page documents `-Zsanitizer=realtime` (RealtimeSanitizer), which reports calls with
unbounded execution time, such as `malloc`, from functions marked
`#[sanitize(realtime = "nonblocking")]`. It is nightly-only and not a race detector, and it
is the closest thing to a tool for "this function must not block or allocate".

## Stress tests

A stress test earns its place when it checks an invariant, starts its threads together,
varies its timing, and can be replayed.

```rust
//! Shape of a stress test for a concurrent structure. Rust 1.100, edition 2024.
//! The structure under test here is `crossbeam_queue::ArrayQueue`; put your own in its place.
//! Cargo.toml: [dev-dependencies] crossbeam-queue = "0.3"
#![forbid(unsafe_code)]

use crossbeam_queue::ArrayQueue;
use std::sync::Barrier;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

/// A small deterministic generator, so a failing seed can be replayed.
fn next_random(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

fn run(seed: u64, producers: usize, consumers: usize, per_producer: usize) {
    let queue = ArrayQueue::new(4);
    // Start every thread at the same instant: without this the first thread often finishes
    // before the last one has been created, and nothing overlaps.
    let start = Barrier::new(producers + consumers);
    let consumed = AtomicUsize::new(0);
    let checksum = AtomicU64::new(0);
    let total = producers * per_producer;

    std::thread::scope(|scope| {
        for id in 0..producers {
            let (queue, start) = (&queue, &start);
            scope.spawn(move || {
                let mut random = seed ^ (id as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                start.wait();
                for n in 0..per_producer {
                    let mut item = (id, n);
                    while let Err(back) = queue.push(item) {
                        item = back;
                        std::thread::yield_now();
                    }
                    // Vary the timing so that runs differ from each other.
                    if next_random(&mut random).is_multiple_of(8) {
                        std::thread::yield_now();
                    }
                }
            });
        }
        for _ in 0..consumers {
            let (queue, start, consumed, checksum) = (&queue, &start, &consumed, &checksum);
            scope.spawn(move || {
                // Per-producer order must hold in what each consumer sees.
                let mut last_seen = vec![None; producers];
                start.wait();
                while consumed.load(Ordering::Relaxed) < total {
                    let Some((id, n)) = queue.pop() else {
                        std::thread::yield_now();
                        continue;
                    };
                    assert!(
                        last_seen[id] < Some(n),
                        "seed {seed}: producer {id} went backwards"
                    );
                    last_seen[id] = Some(n);
                    checksum.fetch_add((id * per_producer + n) as u64, Ordering::Relaxed);
                    consumed.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
    });

    // Nothing lost, nothing duplicated: the sum of all item numbers is exact.
    let expected = (total as u64) * (total as u64 - 1) / 2;
    assert_eq!(checksum.into_inner(), expected, "seed {seed}");
    assert!(queue.is_empty(), "seed {seed}");
}

fn main() {
    // In a repository this is a test function that reads the seed and the sizes from the
    // environment, so that CI can run it for longer than a developer does.
    for seed in 1..=20 {
        run(seed, 3, 2, 500);
    }
}
```

Built and run on the Playground; Clippy clean; no `unsafe`.

- **Check a conserved quantity** (a sum, a count per producer, an order), not just "did not
  crash".
- **Run it where the bug can show**: on AArch64 if you deploy there, in release mode, with
  more threads than cores for some runs (forces preemption inside the structure) and with
  pinned threads for others.
- **Run it for minutes in CI and for hours before a release.** Record the seed and the
  machine with any failure.
- **A stress test on x86-64 cannot find a missing `Acquire` or `Release`** through the
  hardware: the instruction table in `references/memory-model-and-atomics.md` shows the same
  code for all of them.

## Review checklist

For every `Ordering::Relaxed`:

- [ ] What does the reader of this atomic do with the value? If it then touches other memory
      that the writer prepared, `Relaxed` is wrong.
- [ ] Is it a load of a variable only this thread stores (then it is fine), or a counter or
      statistic (fine), or a flag that gates access to data (not fine)?
- [ ] Is it the failure ordering of a compare-exchange whose `Err` value is then
      dereferenced or used as an index? Then it must be `Acquire`.
- [ ] Is there a comment naming why no ordering is needed? "Performance" is not a reason.

For every `Acquire` and `Release`:

- [ ] Does the comment name the partner operation, and does the partner exist on every path?
- [ ] Is the data written before the Release store and read after the Acquire load, on
      every path including early returns?
- [ ] For a read-modify-write: which half matters? `Release` alone makes the load `Relaxed`;
      `Acquire` alone makes the store `Relaxed`.

For every `SeqCst`:

- [ ] Which two variables does the argument relate? If only one, `SeqCst` is hiding a
      missing analysis.

For every `unsafe impl Send` or `unsafe impl Sync`:

- [ ] Does the `// SAFETY:` comment state the access protocol, not just "this is safe"?
- [ ] Are the bounds on `T` right? Values handed to another thread or dropped there:
      `T: Send`. `&T` visible to two threads at once: `T: Sync`.
- [ ] Would the automatic impl have been too permissive (an `AtomicPtr<T>` or a `&Lock<T>`
      field)? Is there a marker that switches it off?
- [ ] Is every single-thread assumption enforced by the API (`&mut self` on a handle that is
      not `Clone`), not by a comment?
- [ ] Is there a test that the type is `Sync` or `Send` where intended, and a
      must-not-compile test where not?

For the structure as a whole:

- [ ] Progress: is it wait-free, lock-free or blocking, at each operation, and is the claim
      in the documentation the true one?
- [ ] What do "full" and "empty" mean under concurrency, and do callers rely on more?
- [ ] ABA: is any compared value an address or index that can be reused? What prevents it?
- [ ] Reclamation: who frees, when, on which thread, and how much can pile up?
- [ ] `Drop`: are the values still inside dropped exactly once? Is a panic in a value's
      `Drop` survivable?
- [ ] Panic safety: if a user closure or `Clone` panics in the middle of an operation, is
      the structure left consistent?
- [ ] Overflow: do counters wrap correctly (`wrapping_add`, comparisons by difference)?
- [ ] False sharing: are fields written by different threads on different cache lines, and
      was that checked with `perf c2c`?
- [ ] Does every spin loop call `spin_loop`, and is the spin bounded where the thread may
      not own a core?
- [ ] Evidence: a loom model that was run (and with which bound), Miri with many seeds, a
      stress test on the weakest-ordered deployment hardware, and a latency distribution
      against the simpler alternative.
- [ ] Is there a published crate that does this, and what does the measurement say against
      it?
