# Log: `rust-lock-free-concurrency` skill (new)

Dates: 2026-11-26 and 2026-11-27. Scope: `kit/.claude/skills/rust-lock-free-concurrency/`
(`SKILL.md`, `NOTICE.md` and eight files under `references/`). The skill is new; nothing was
imported. It serves item 26 and Part IV section B of the maintainer's master guideline, Rust
column.

## How the content was verified

- **Toolchain:** the Rust Playground, stable channel, rustc 1.100.0 (2026-11-09), edition
  2024, debug mode; rustfmt 1.11.0; Clippy 0.1.100 with default lints; Miri on the
  Playground's nightly (rustc 1.102.0-nightly, 2026-11-25), default settings (Stacked
  Borrows, seed 0; the Playground accepts no Miri flags).
- **Published text is what was compiled.** After the files were written, a script extracted
  every `rust` block from the published files and sent each to `/format` (must come back
  unchanged), `/execute`, `/clippy` and, when the block contains `unsafe`, `/miri`. For Miri,
  loop constants of 1000 or more were divided by ten.
- **Instruction listings:** Compiler Explorer, compiler `r11000` (rustc 1.100.0),
  `-C opt-level=3`, targets x86-64 (default) and `aarch64-unknown-linux-gnu`, the latter also
  with `-C target-feature=+lse` and with `-C target-feature=-outline-atomics`. One source file
  of nineteen one-line functions over `AtomicU64` and `AtomicPtr`; every row of the table in
  `memory-model-and-atomics.md` is read from that output.
- **Facts** come from pages fetched on the two days. Stabilisation versions are from the
  release notes (`doc.rust-lang.org/stable/releases.html`). Crate versions, dates and MSRV
  are from the crates.io API; behaviour from docs.rs for the version named.

## Results: 26 Rust blocks

| Result | Count | Blocks |
|---|---|---|
| Built, run (exit 0, no compiler warning), rustfmt-stable, Clippy clean | 16 | all programs except the three below |
| As above, and Miri stops it with the data race the text announces | 1 | `verification.md` 3 (the racy sequence lock, shown as a counter-example) |
| Built as a library (a module file), rustfmt-stable, Clippy clean apart from dead-code warnings because nothing uses the module | 1 | `verification.md` 1 (`src/sync.rs` layout) |
| loom model, checked through the stand-in harness (below) | 5 | `queues.md` 2, 4, 6; `seqlock-and-spinlock.md` 2, 4 |
| Not compiled, stated in the block | 3 | `crates.md` 1 (rtrb), `locks.md` 1 (atomic-wait), `verification.md` 2 (shuttle) |

Miri, for the programs that contain `unsafe`:

| Miri result | Blocks |
|---|---|
| Clean | `memory-model-and-atomics.md` 3 (`AtomicPtr`), `queues.md` 1, 3, 5 (SPSC, MPSC, MPMC), `seqlock-and-spinlock.md` 3 (spinlock), and also the `unsafe`-free `seqlock-and-spinlock.md` 1 (sequence lock) and `reclamation.md` 2 (index pool), run for their scheduling |
| Reports the data race, as the text says | `verification.md` 3 |
| **Fails inside a dependency** | `reclamation.md` 3 (Treiber stack on crossbeam-epoch 0.9.21): "Undefined Behavior: trying to retag ... for SharedReadWrite permission ... that tag does not exist in the borrow stack", reported inside `crossbeam_epoch::pin`. A four-line program that only calls `crossbeam_epoch::pin()` from two threads fails the same way, so the example's own code is not the cause. The text next to the example says this |
| Clean, with an "integer-to-pointer cast" warning from the dependency | `reclamation.md` 1 (arc-swap 1.9.5), run although it has no `unsafe` |

Also run under Miri during drafting, clean: `orderings.rs`, `cas.rs`, `locks.rs`, `cb.rs`
(no `unsafe`).

### The loom models

**None of the five models was run under loom**: loom is not on the Playground and no
toolchain was available. Each model was checked this way:

1. Every loom item used was checked against the loom 0.7.3 documentation on docs.rs.
2. A harness joined: a stand-in `loom` module backed by `std` with the documented signatures
   (`model`, `thread::{spawn, yield_now}`, `sync::Arc`, `sync::atomic::*`, `cell::UnsafeCell`
   with `new`, `with`, `with_mut`); the loom half of the `sync` module as published; the
   structure as published, minus its inline `std` shim and its `main`; and the model as
   published, minus `#[cfg(loom)]`.
3. That was built as a library with tests on the Playground, linted with Clippy, run with the
   stand-in `model` calling the closure 300 times with real threads, and run under Miri with
   15 iterations. All five: build ok, Clippy clean, test passed, Miri clean.

One consequence found this way: loom's constructors are not `const`, so `SpinLock::new` is
not `const` in the published code.

### Not compiled, and why

| Block | Reason | Checked against |
|---|---|---|
| `crates.md`, rtrb | not on the Playground | rtrb 0.4.1 on docs.rs: `RingBuffer::new`, `Producer::push`, `PushError::Full`, `Consumer::pop`, `PopError::Empty`, `Consumer::is_abandoned` |
| `locks.md`, atomic-wait | not on the Playground | atomic-wait 1.1.0 crate page: `wait(&AtomicU32, u32)`, `wake_one(&AtomicU32)` |
| `verification.md`, shuttle | not on the Playground | shuttle 0.9.10 crate page: `check_random(f, iterations)`, `shuttle::sync::{Arc, Mutex}`, `shuttle::thread::spawn` |

Shell commands (`perf c2c`, `perf trace`, `perf stat`, `perf sched`, `offcputime`,
`cargo miri`, the loom and ThreadSanitizer invocations) were checked against the manual pages
or the tool's documentation and are marked "not executed here".

Extra compile check behind a statement: `compare_exchange(0, 1, Relaxed, SeqCst)` and
`compare_exchange_weak(_, _, Release, Acquire)` compile without a warning and are Clippy
clean on 1.100 (the failure ordering may be stronger than the success ordering).

## Sources per file

- **`memory-model-and-atomics.md`**: std `sync::atomic` module, `Ordering`, `Atomic<T>`
  (methods and their "since" versions), `fence`, `compiler_fence`, `hint::spin_loop`, `ptr`
  module (provenance, strict provenance), `UnsafeCell`, `Send`, `Sync`; Nomicon "Atomics",
  "Send and Sync", "Data races"; release notes (1.19, 1.45, 1.53, 1.64, 1.75, 1.84, 1.91,
  1.95, 1.98); portable-atomic 1.15.0; Compiler Explorer output.
- **`queues.md`**: Vyukov's pages for the non-intrusive MPSC queue and the bounded MPMC queue
  and the site's licence page (`sites.google.com/site/1024cores`); `crossbeam-queue` 0.3.14
  source header of `array_queue.rs`; LMAX Disruptor user guide; `disruptor` 4.4.0 and `rtrb`
  0.4.1 on docs.rs.
- **`seqlock-and-spinlock.md`**: Boehm, HPL-2012-68; std `fence`; kernel documentation
  "Sequence counters and sequential locks"; `crossbeam-utils` 0.8.23 source of
  `atomic_cell.rs`; `seqlock` 0.2.0; GitHub API for unsafe-code-guidelines issue 323 (open)
  and rust-lang/rfcs pull request 3301 (open, not merged); std source
  `library/std/src/sys/sync/mutex/futex.rs` at 1.100.0; `Backoff` in crossbeam-utils;
  `spin` 0.12.3.
- **`reclamation.md`**: std `compare_exchange` ("Considerations"); arc-swap 1.9.5 (crate page,
  `docs::performance`, `docs::limitations`); left-right 0.11.8; crossbeam-epoch 0.9.21 (crate
  page, `Guard`); crossbeam's `ci/miri.sh`; seize 0.5.1; haphazard 0.1.8; portable-atomic.
- **`false-sharing.md`**: `CachePadded` in crossbeam-utils 0.8.23; `perf-c2c(1)`; kernel ABI
  file `sysfs-devices-system-cpu`; Cargo profiles reference; sources of crossbeam-queue and
  rtrb for their use of `CachePadded`.
- **`locks.md`**: std `Mutex`, `RwLock`, `Condvar`, `OnceLock`, `LazyLock`, `thread::park`,
  `sync::nonpoison`; release notes (1.42, 1.62, 1.63, 1.70, 1.77, 1.78, 1.80, 1.86, 1.92);
  std source `sys/sync/mutex/mod.rs` and `futex.rs` at 1.100.0; parking_lot 0.13.0 README,
  changelog and `Mutex` page; atomic-wait 1.1.0; `futex(2)`; `libc` 0.2.191;
  `perf-lock(1)`, `perf-trace(1)`, `perf-sched(1)`, bcc `offcputime` examples.
- **`crates.md`**: crates.io API and docs.rs for every crate named; flume's feature list from
  the crates.io API; the Playground's crate list (`/meta/crates`).
- **`verification.md`**: loom 0.7.3 crate page, `model::Builder`, `cell::UnsafeCell`, and
  source (`rt/atomic.rs` for `fence`, `rt/thread.rs` for the disabled `seq_cst`, `rt/mod.rs`
  for `MAX_THREADS = 5`); shuttle 0.9.10 crate page and `sync::atomic` module; Miri README;
  rustc unstable book, sanitizer chapter.

## Errors found in the inputs

**Skill pack**

| Where | Statement | What primary sources say |
|---|---|---|
| `memory-model/references/cpp-memory-ordering.md` | "On ARM, every Acquire needs a `dmb ish` barrier" | rustc 1.100 emits `ldar` for an Acquire load and `stlr` for a Release store on AArch64; `dmb` appears only for `fence` |
| same | "failure ordering must not be stronger than success ordering" | The std documentation requires only that it be `SeqCst`, `Acquire` or `Relaxed`; a stronger failure ordering compiles and is lint-free |
| `memory-model/SKILL.md` | "Stronger ordering = ... slower" as a general rule; "Lock-free queue with multiple producers and consumers: SeqCst (safest to start)"; "Mutual exclusion: AcqRel / SeqCst" | On x86-64 all orderings below `SeqCst` compile identically; a lock needs `Acquire` to take and `Release` to free; the sequence-number MPMC queue needs no `SeqCst` |
| `rust-sanitizers-miri/SKILL.md` | Lists `-Zmiri-check-number-validity` and `-Zmiri-tag-raw-pointers` | Neither is in the current Miri README |
| same | "`-Zmiri-num-cpus=N`: simulate N CPUs (for concurrency)" | The README: it only changes the number reported to the program and does not affect how threads are run |
| same | Miri as "compile-time UB detection" | Miri is an interpreter: it reports what happens on the executed path |

**Books**

| Book | Statement | What primary sources say |
|---|---|---|
| Hands-On Concurrency with Rust (2018) | Four stable atomic types | All fixed-width integer atomics exist; the module page lists them |
| same | `compare_and_swap` throughout | Deprecated; `compare_exchange` and `compare_exchange_weak` replace it |
| same | `Relaxed` "implies no guarantees" | The operation is atomic and the modification order of one atomic is consistent |
| same | `Mutex` as a wrapper around `pthread_mutex_t` | Futex-based on Linux since 1.62 |
| Programming Rust (2018) | Atomic statics need `ATOMIC_USIZE_INIT` | `AtomicUsize::new` is `const` since 1.24; the `*_INIT` constants are deprecated |
| same | "When in doubt, use `Ordering::SeqCst`" | Kept out of this skill: it hides the pairing, and the store becomes `xchg` on x86-64 |
| Rust Standard Library Cookbook (2018) | `SeqCst` everywhere, including a hand-written "naive mutex" | As above |

**Existing kit content (not edited; for the coordinator)**

- `advanced-rust-engineering/references/concurrency-and-memory-model.md`, section "Locks",
  recommends `perf lock record` and `perf lock report` "for the time spent waiting" on a
  mutex. The lock types in `perf-lock(1)` are kernel lock types; a Rust mutex is a user-space
  word plus `futex` calls and is not named by that tool. The new `locks.md` gives `perf trace
  -s`, off-CPU stacks and a counting wrapper instead.
- The same file's lock table says `parking_lot::Mutex` is "unfair by default, `unlock_fair` on
  request", which is right for 0.13; it does not mention that 0.13 (2026-10-21) removed the
  automatic eventual fairness that 0.12 had.

## Findings worth the maintainer's attention

- **crossbeam-epoch 0.9.21 fails Miri's default check in `pin()`** on the Playground's nightly
  (see the Miri table). The skill reports it next to the example and does not call the
  example Miri-clean.
- **arc-swap 1.9.5 and crossbeam-epoch 0.9.21 use integer-to-pointer casts** (Miri warning),
  so Miri's provenance checks are weaker inside them.
- **loom 0.7.3 does not model `SeqCst` as stronger than `AcqRel`** (source comment), so
  algorithms that need `SeqCst` can fail under it.
- **shuttle treats all atomics as `SeqCst`** (its documentation).
- **parking_lot 0.13.0** removed automatic eventual fairness and hardware lock elision and
  raised its MSRV to 1.95.
- `www.1024cores.net` now serves an unrelated site; the skill cites
  `sites.google.com/site/1024cores`.

## Left unconfirmed

- **Running the five loom models under loom.** Stated in `SKILL.md`, `queues.md`,
  `seqlock-and-spinlock.md` and `verification.md`.
- **Miri with other flags** (many seeds, Tree Borrows, strict provenance): not possible on
  the Playground. Every Miri result here is for default settings and seed 0.
- **AArch64 execution.** The instruction listings were generated for AArch64; no example was
  run on AArch64 hardware.
- The hardware explanation for the `SeqCst` case in `orderings.rs` (a store waiting in a
  store buffer on x86-64) is stated in a code comment from general knowledge of the
  architecture; the processor manual was not fetched. The need for `SeqCst` there follows
  from the language rules and does not depend on it.
- `heapless` is named in `crates.md` as a pointer only; its queue documentation was not
  reviewed.
- `seize` and `haphazard` are described from their crate pages; their APIs were not
  exercised.

## Final revision (2026-12-07)

An independent second review of every file of the skill, as the soundness core of the kit:
every `// SAFETY:` argument and every `Ordering` was re-derived from the std atomics
documentation, the Nomicon and the Reference's list of undefined behaviour; every block with
`unsafe` was run under Miri with Stacked Borrows and with Tree Borrows; every
`unsafe impl Send`/`Sync` was checked against what the type lets another thread do.

### The Vyukov MPSC queue: the ordering finding of the C++ kit, checked here

The C++ kit's final revision found that its port of the queue argued the exchange could be
weaker than acquire-release. The Rust queue already used `AcqRel` and its comment said why; the
proof was re-derived and the evidence made explicit:

- The new node's `next` is written without an atomic operation when the node is created
  (`AtomicPtr::new` inside `Box::new`). The next producer later stores to that `next`
  atomically. The only happens-before edge between the two is this producer's swap (its
  Release half) read by the next producer's swap (its Acquire half). Without it the two
  accesses are a data race: undefined behaviour, not only a broken list.
- **Measured**: the published program with the swap changed to `Relaxed`, to `Release` and to
  `Acquire` (and `PER_PRODUCER` reduced to 100) is stopped by Miri, under both aliasing
  models, with "Undefined Behavior: Data race detected" between the write that created the
  node and the atomic store to `(*prev).next` (Stacked Borrows reports the first access as a
  retag write, Tree Borrows as a non-atomic write). The `AcqRel` program is clean under both.
- On x86-64 rustc 1.100.0 emits `xchg` for the swap at `Relaxed` and at `AcqRel` alike; on
  AArch64 it calls `__aarch64_swp8_relax` against `__aarch64_swp8_acq_rel` (`swp` against
  `swpal` with `+lse`), so the difference exists only where the hardware can reorder.

| File | Was | Now | Source |
|---|---|---|---|
| `queues.md`, `unsafe impl Sync for Shared<T>` | `// SAFETY:` named the producer-to-receiver edge only | Also names the producer-to-producer edge: the next producer stores `next` only after its `AcqRel` swap took the node from this producer's `AcqRel` swap | Analysis above; std `Ordering` (Release, Acquire, AcqRel); Miri runs above |
| `queues.md`, review bullet on the swap | "Its Release half publishes the new node's fields to the next producer ...; its Acquire half receives the previous node" | Neither half may be dropped; the mechanism (non-atomic creation against the next producer's atomic store); the Miri result for the three weaker orderings; `xchg` at every ordering on x86-64 | Same |
| `queues.md`, bullet on freeing the old stub | "permitted because the reference points entirely into an `UnsafeCell`" | Names the reference (the `&self` of `store`) and states the 1.64 rule exactly | Release notes 1.64: "valid to deallocate memory pointed to by a shared reference `&T` if every byte in `T` is inside an `UnsafeCell`" |
| `queues.md`, opening note | Built on 1.100.0, Miri (default model) | Also re-run on 1.100.1, rustfmt unchanged, Miri with both models | Runs below |

### Other changes, with sources

| File | Was | Now | Source |
|---|---|---|---|
| `memory-model-and-atomics.md` | "There is no 128-bit atomic type in the standard library" | No *stable* one: `AtomicU128`/`AtomicI128` exist, unstable (`integer_atomics`), only on targets with 128-bit atomics | Compiler Explorer, rustc 1.100.0: `use std::sync::atomic::AtomicU128` gives E0658 (unstable library feature `integer_atomics`, issue 99069) on `aarch64-unknown-linux-gnu` and E0432 (not found) on x86-64 Linux |
| same | Happens-before "built from three things: ... a Release store read by an Acquire load" | Adds release sequences (a later read-modify-write read by the Acquire load) and the fence forms | std `sync::atomic` module (C++20 `intro.races` rules); `fence` documentation |
| same | A reference entirely inside an `UnsafeCell` "may outlive the memory it points to" | May still be live (for example as the `&self` of a returning call) when the memory is freed; using it afterwards is still a use after free | Release notes 1.64 (wording above) |
| same, `Send`/`Sync` table | "Read a shared snapshot and also drop the last handle to it (`Arc`, a lazy cell): `T: Send + Sync` for both" | `Arc` row kept; new lazy-cell row: `Sync` needs `T: Send + Sync`, `Send` needs only `T: Send`; `OnceLock`'s impls added to the reference points. The old row contradicted the file's own `SharedLazy` (`Send` with `T: Send`) | std `OnceLock`: `impl<T: Send> Send`, `impl<T: Sync + Send> Sync` |
| same, `AtomicPtr` example | `pub struct Lazy<T>`: a public type whose automatic `Send`/`Sync` the text itself calls unsound | `Lazy` is private, with a doc line saying why; only `SharedLazy` (explicit, correct bounds) is exported | std `AtomicPtr` (in 1.100 a type alias of `Atomic<*mut T>`): `impl<T> Send/Sync for Atomic<T> where T: AtomicPrimitive`, so `AtomicPtr<T>` is `Send + Sync` for every `T` |
| same | The `SeqCst` example's hardware explanation was "from general knowledge" (left unconfirmed in the first log) | Sourced in the text: the "SB" litmus test of Sewell et al., "x86-TSO", CACM 2010 (allowed on Intel and AMD; store buffering), and that paper's statement that `XCHG` is implicitly locked and a locked instruction flushes the store buffer | Paper fetched from cl.cam.ac.uk; instruction table below |
| same | Instruction table "produced on 2026-11-27" | Every row produced again on 2026-12-07, identical | Compiler Explorer, `r11000` (rustc 1.100.0), `-C opt-level=3`, x86-64; `aarch64-unknown-linux-gnu` default, `+lse`, `-outline-atomics` |
| `seqlock-and-spinlock.md` | "On x86-64 the broken and the correct version compile to the same instructions, so only a model checker or an AArch64 machine can tell them apart" | The same claim with its evidence, and "a test on x86-64 cannot tell them apart: it takes a model checker or a weakly ordered machine" | Compiler Explorer, rustc 1.100.0: reader with and without `fence(Acquire)`, writer with `Release` and `Relaxed` word stores: identical x86-64 code; on AArch64 `ldar`, `ldr`, `dmb ishld`, `stlr` exactly as the text says |
| same | RFC 3301 and UCG issue 323 "as of 2026-11-27" | "as of 2026-12-07": both still open, RFC not merged | GitHub API |
| `reclamation.md` | The version counter fails after "exactly 2^32" updates | "a multiple of 2^32" | Arithmetic of a wrapping 32-bit counter |
| same | "The standard library has no 128-bit atomic" | "no stable 128-bit atomic" | As above |
| same, crossbeam-epoch Miri note | Stacked Borrows only; "could not be checked under Tree Borrows" | Stacked Borrows: still stops inside `pin`. Tree Borrows (loops /10): runs to the end with no aliasing or data-race report; Miri then reports 361 leaked allocations, all made through crossbeam-epoch (243 `Node<String>` whose deferred destruction had not run, 113 garbage-bag nodes, 5 per-thread `Local` records), none of the example's `String` buffers | Miri runs below; crossbeam-epoch stores these pointers as integers (Miri's integer-to-pointer warning at its `atomic.rs:204`) |
| `verification.md`, `crates.md` | shuttle 0.9.10 | 0.9.11 (2026-12-02); its documentation still says it treats all atomics as `SeqCst` and is not sound | crates.io API; docs.rs shuttle 0.9.11 (crate root, `sync::atomic`) |
| `verification.md` | "The Playground's Miri accepts no flags ... default settings and seed 0 only" | It accepts the aliasing model only; everything was checked with both models, seed 0 | Playground `/miri` with `aliasingModel` |
| `SKILL.md`, `crates.md`, file headers | Dates and toolchain of the first pass | Re-check dates; 1.100.1; rustfmt; both Miri models | This revision |

### Re-verified and found correct (bulk)

- Every row of the instruction table (19 functions, four target configurations).
- std `sync::atomic` module text: data-race definition, a failed `compare_exchange` is not a
  write, the mixed-size rule, atomic and non-atomic reads may race in Rust, lock-free but not
  wait-free, alignment equal to size; `Ordering` (Release or Acquire on a read-modify-write
  gives a Relaxed half; AcqRel); `compiler_fence` (same-thread synchronisation, no machine
  code); `fence(Relaxed)` panics.
- Since-versions from the release notes: `fetch_update` 1.45 (integers) and 1.53
  (`AtomicBool`, `AtomicPtr`); `update`/`try_update` 1.95; `addr`/`with_addr`/`map_addr`,
  `without_provenance`, `expose_provenance`, `with_exposed_provenance` 1.84;
  `AtomicPtr::fetch_or`, `fetch_byte_add`, `fetch_ptr_add` 1.91; `AtomicPtr::from_ptr` 1.75
  (1.84 is only its `const` stabilisation); `Atomic*::from_mut` 1.98; `cast_signed` 1.87;
  `is_multiple_of` 1.87; Linux futex `Mutex`/`Condvar`/`RwLock` 1.62, Windows 1.78;
  `Mutex::new` const 1.63; `clear_poison` 1.77; `RwLockWriteGuard::downgrade` 1.92;
  `wait_while` 1.42; `OnceLock` 1.70, `OnceLock::wait` 1.86; `LazyLock` 1.80; `mpsc` built
  from crossbeam-channel 1.67, `Sender: Sync` 1.72; the `MutexGuard` `Sync` fix 1.19;
  `std::sync::nonpoison` still unstable (`sync_nonpoison`).
- std source at tag 1.100.0: `sys/sync/mutex/mod.rs` (the targets that select the futex
  mutex) and `futex.rs` (compare-exchange `Acquire`, up to 100 spins of `spin_loop` with
  loads, swap `Release` on unlock); the `hint::spin_loop` documentation (bounded spin, then
  block).
- The Miri README for every flag in the table (`many-seeds` default `0..64`,
  `preemption-rate` 0.01, weak failure rate 0.8, cross-thread address reuse,
  `num-cpus` only reported, `strict-provenance`, `tree-borrows`, deterministic concurrency);
  the unstable book's sanitizer chapter (TSan targets, no `fence` support, the
  RealtimeSanitizer attribute); loom 0.7.3 source (`MAX_THREADS = 5`, the disabled
  `seq_cst` with its comment, `fence` for Acquire/Release/AcqRel/SeqCst,
  `LOOM_MAX_PREEMPTIONS`, `LOOM_CHECKPOINT_FILE`, `LOOM_LOCATION`, `LOOM_LOG`).
- `parking_lot` 0.13.0 README and changelog (one-byte `Mutex`, no spurious `Condvar`
  wake-ups, task-fair `RwLock`, eventual fairness and lock elision removed, `RecursiveRwLock`,
  MSRV 1.95); crossbeam-utils 0.8.23 (`CachePadded` table, `repr(C)` since 0.8.22, the
  `atomic_cell.rs` comment on racy volatile reads); portable-atomic 1.15.0 (native 128-bit
  targets, run-time `cmpxchg16b` detection, lock fallback); `perf-c2c(1)` (Zen 3 not
  supported, Arm64 peer mode by default, `--double-cl`).
- Crate versions on crates.io on 2026-12-07: all unchanged except shuttle (above).
- Every `unsafe impl` in the skill: `Ring<T>: Sync` (`T: Send`), `Shared<T>: Send + Sync`
  (`T: Send`), `Mpmc<T>: Sync` (`T: Send`), `SharedLazy<T>` (`Send`: `T: Send`; `Sync`:
  `T: Send + Sync`), `SpinLock<T>: Sync` (`T: Send`), `SpinGuard<T>: Sync` (`T: Sync`, never
  `Send`). Each matches what the type lets another thread do; automatic impls that would be
  too wide are switched off with `PhantomData<*mut _>` where the text says so.
- The orderings of the SPSC ring, the bounded MPMC queue (cell sequence Release/Acquire,
  counters Relaxed), the sequence lock (Boehm's reader with the Acquire fence; each word store
  Release, so the odd store is ordered before it), the spinlock (Acquire/Release), the index
  pool (release sequence on `head`; `Acquire` failure ordering where the value is used to
  read `next`), the epoch stack and the `Lazy` cell.

### What was run (Rust Playground, 2026-12-07)

Stable 1.100.1, edition 2024; rustfmt; Clippy 0.1.100; Miri on nightly 1.102 with
`aliasingModel` `stacked` and `tree`.

| Result | Blocks |
|---|---|
| rustfmt unchanged | All 26 `rust` blocks, the loom models and the uncompiled ones included |
| Built, run, Clippy clean | All 17 programs |
| Built as a library, unused-import and dead-code warnings only (a module nothing uses) | `verification.md` 1 |
| Miri clean, both models | `memory-model-and-atomics.md` 2, 3; `queues.md` 1 (Tree Borrows with loops /10), 3, 5; `seqlock-and-spinlock.md` 1 (loops /10), 3 (Tree Borrows with loops /10); `reclamation.md` 1 (arc-swap; loops /10; arc-swap's integer-to-pointer warning under both, plus Tree Borrows' note that it does not support such casts), 2 (loops /10); `locks.md` 2, 3; `crates.md` 2 |
| Miri reports the data race the text announces, both models | `verification.md` 3 |
| Miri fails inside crossbeam-epoch | `reclamation.md` 3, as described above |
| Miri on the MPSC queue with a weaker swap | Data race under both models for `Relaxed`, `Release`, `Acquire` |
| Not compiled, as stated | `crates.md` 1 (rtrb), `locks.md` 1 (atomic-wait), `verification.md` 2 (shuttle); the five loom models |

The two edited programs (`memory-model-and-atomics.md` 3 with the private `Lazy`, `queues.md`
3 with the longer `// SAFETY:`) were run again after the edit: build, run, Clippy, rustfmt,
Miri with both models, all clean.

### Still not done

- The five loom models were not run under loom (unchanged; stated in the skill).
- No example was run on AArch64 hardware; the AArch64 statements rest on the generated code
  and the memory model.

### For the coordinator

- `FACTS-RUST.md` could add: the MPSC Miri result (data race with `Relaxed`, `Release` or
  `Acquire` on the swap); crossbeam-epoch 0.9.21 under Tree Borrows (no aliasing report,
  leak reports only); shuttle 0.9.11; `AtomicU128` unstable (`integer_atomics`), not absent.
- Outside this skill: `advanced-rust-engineering/references/concurrency-and-memory-model.md`
  says "The standard library has no 128-bit atomic (Rust 1.100)". True of stable Rust, but
  `AtomicU128` exists as an unstable item; "no stable 128-bit atomic" would match this skill.
  Not edited (another skill's file).
