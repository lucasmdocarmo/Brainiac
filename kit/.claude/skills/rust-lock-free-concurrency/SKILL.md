---
name: rust-lock-free-concurrency
description: Atomics, lock-free structures and locks for latency-critical Rust - the memory model Rust takes from C++20 and how to choose each Ordering, compare_exchange against compare_exchange_weak, fence, AtomicPtr and provenance, UnsafeCell, and how to prove Send and Sync for your own types; complete bounded SPSC, Vyukov MPSC and bounded MPMC queues, a sound sequence lock and a spinlock, each with a loom model; the Disruptor pattern; ABA and reclamation with crossbeam-epoch, hazard pointers, arc-swap and left-right; false sharing, CachePadded and perf c2c; std and parking_lot locks, Condvar, park, priority inversion and how to measure contention; which queue, channel and map crates to use instead of writing your own; verification with loom, shuttle, Miri and ThreadSanitizer, and a review checklist for every Relaxed and every unsafe impl Send or Sync. Use when designing, writing, testing or reviewing code that shares state between threads without a lock, when choosing a queue, channel or lock for a hot path, or when a concurrent path shows contention or tail latency.
---

# Rust lock-free concurrency

How threads in a latency-critical Rust service should share state: which ordering each atomic
operation needs and why, how to build and prove a lock-free structure, when a lock or a
published crate is the better answer, and how to check all of it. Depth is in the files under
`references/`; this page is the map and the rules.

Facts were checked on 2026-11-27, and again on 2026-12-07, against primary documentation for
Rust 1.100 (edition 2024) and the crate versions named in each file. Every Rust example is a
complete program that was built and run on the Rust Playground with stable 1.100.0 and again
with 1.100.1, is clean under Clippy 0.1.100 and unchanged by rustfmt; examples with `unsafe`
were also run under Miri with Stacked Borrows and with Tree Borrows. The exceptions say so in
their first line or directly below the block. **The loom models were not run under loom**
(`references/verification.md` says what was done instead).

Before acting: the repo's own primitives, crates and `rust-version` win
(`.claude/brainiac/BRAINIAC.md`). `unsafe` needs a `// SAFETY:` comment, a Miri run and a
measured reason (foundation 1 of `.claude/brainiac/rust.md`). Replacing a lock with a
lock-free structure is a performance change and needs the measurement that
`.claude/rules/rust/performance.md` asks for.

## Which file to read

| Question | File |
|---|---|
| Which `Ordering` does this operation need? What do the orderings compile to on x86-64 and AArch64? `compare_exchange` or `_weak`? `fence`? `AtomicPtr` and tag bits? Which `Send`/`Sync` bounds does my type need? | `references/memory-model-and-atomics.md` |
| A queue between threads: SPSC ring, MPSC, bounded MPMC, the Disruptor pattern; what "full" and "empty" mean; how to measure one | `references/queues.md` |
| One writer, many readers of a small value (sequence lock); when a spinlock is right and how to write one | `references/seqlock-and-spinlock.md` |
| ABA; when a node may be freed; `Arc`, `arc-swap`, `left-right`, version tags, `crossbeam-epoch`, hazard pointers, `seize` | `references/reclamation.md` |
| Threads slow each other down without sharing data: padding, `CachePadded`, `perf c2c` | `references/false-sharing.md` |
| `Mutex`, `RwLock`, `Condvar`, `OnceLock`, `LazyLock`, `park`, `parking_lot` 0.13, priority inversion, deadlock, measuring contention | `references/locks.md` |
| Which crate: `rtrb`, `ringbuf`, `crossbeam-queue`, `crossbeam-channel`, `flume`, `kanal`, `disruptor`, `dashmap`, `scc`, `papaya` | `references/crates.md` |
| loom, shuttle, Miri, ThreadSanitizer, stress tests; the review checklist | `references/verification.md` |

The short version of this subject, among the other systems domains, is
`.claude/skills/advanced-rust-engineering/references/concurrency-and-memory-model.md`; its
table of what an atomic operation costs is not repeated here. Tail-latency measurement is in
`.claude/skills/advanced-rust-engineering/references/low-latency-and-tail.md`.

## What sharing costs on a hot path

- **A cache line written by two cores moves between them on every write.** That transfer, not
  the instruction, is the cost of a contended atomic, of a lock word, of an `Arc` count and
  of two unrelated variables that share a line.
- **A lock that is contended ends in a system call and a sleep.** The woken thread pays a
  context switch and a cold cache. That is a tail event, invisible in a mean.
- **A compare-exchange loop has no bound for one thread.** Lock-free means the system makes
  progress, not that this call does.
- **Reclamation moves `free` calls to a thread and a moment you did not choose.**
- **A thread that is descheduled inside a "lockless" structure can stall the others** for a
  scheduler time slice.

The design goal that follows: on the hot path, each piece of mutable state has one writer,
and it crosses to another thread through a bounded, wait-free hand-off.

## Choosing the mechanism

Work down this list and stop at the first that fits.

1. **Do not share.** One thread owns the state; others send it messages. Per-thread or
   per-core instances, summed on read.
2. **Share immutable data.** `Arc<T>` built at start-up; a new snapshot swapped in when it
   changes (`arc-swap`).
3. **A single atomic** for a counter, a flag, a sequence number or a small value that fits a
   word.
4. **A bounded queue from a crate** for hand-off: `rtrb` for one producer and one consumer,
   `crossbeam-queue::ArrayQueue` or a channel otherwise.
5. **A lock with a short critical section**, taken with `try_lock` on the hot thread.
6. **A sequence lock** for one writer and many readers of small plain data.
7. **A lock-free structure of your own**, when a measurement shows that none of the above
   meets the latency target. It comes with a written protocol, a loom model that was run,
   Miri runs, a stress test on the weakest-ordered hardware you deploy to, and a benchmark
   against the alternative it replaces.

## Rules

**Orderings**

- **Choose the ordering from what the reader concludes.** Nothing about other memory:
  `Relaxed`. "The data behind this value is ready": `Release` store, `Acquire` load. A claim
  about the order of operations on two atomics: `SeqCst`.
- **Write the partner next to every `Acquire` and `Release`**, and the reason next to every
  `Relaxed`.
- **`SeqCst` is not a safe default.** It hides which pairs the algorithm relies on, and on
  x86-64 it turns a store from `mov` into `xchg`.
- **x86-64 proves nothing about orderings.** Every ordering below `SeqCst` compiles to the
  same instructions there. AArch64 uses different instructions for each.
- **`compare_exchange_weak` in a retry loop, `compare_exchange` when there is no loop.** The
  failure ordering is `SeqCst`, `Acquire` or `Relaxed`, chosen by what is done with the `Err`
  value.
- **A successful compare-exchange proves equality, not identity.** If the value is an address
  or an index that can be reused, that is the ABA problem.
- **Rust 1.95 has `update` and `try_update`**; their closure may run several times.

**Unsafe and thread-safety proofs**

- **A data race is undefined behaviour, including a read whose result is thrown away.** The
  textbook sequence lock over a plain value is not valid Rust; use atomics for the payload.
- **Pointers live in `AtomicPtr`, never in `AtomicUsize`**, and tag bits go through
  `map_addr`, `fetch_or` and `fetch_and` so that provenance is kept.
- **`AtomicPtr<T>` is `Send + Sync` for every `T`.** A type built on it must switch the
  automatic impls off with a marker field and state its own bounds.
- **Bounds: `T: Send` when a value can end up on another thread; `T: Sync` when two threads
  can hold `&T` at once.** A queue or a lock needs only `T: Send` to be `Sync`; a guard that
  gives `&T` is `Sync` only when `T: Sync`.
- **The API enforces the single-thread assumptions**: split handles that are not `Clone`,
  methods on `&mut self`.
- **Every `unsafe impl Send` or `Sync` carries a `// SAFETY:` comment that states the access
  protocol.**

**Structures**

- **Bounded, with a decided answer to "full".** Drop, overwrite the oldest, or push back.
- **Capacity a power of two; counters that wrap; comparisons by difference.**
- **State the progress guarantee honestly**: wait-free, lock-free, or blocking without a
  mutex. The Vyukov MPSC and bounded MPMC queues are in the last class at one point each.
- **"Empty" from a concurrent queue means "nothing was ready"**, not "nothing was pushed".
- **Pad what different threads write, and only that.** `CachePadded` aligns to 128 bytes on
  x86-64 and AArch64.
- **Every spin loop calls `std::hint::spin_loop`.** Spin without bound only on a thread that
  owns its core.
- **Reclamation is a design decision**: who frees, when, on which thread, and how much can
  wait. Prefer designs that free nothing while running.

**Locks**

- **Hold a lock for a short, bounded time**: no I/O, allocation, logging, callback or `await`
  inside.
- **The standard `Mutex` is futex-based on Linux (since 1.62) and spins briefly before it
  sleeps.** Start with it.
- **Decide what a poisoned mutex means, per mutex.**
- **`RwLock` readers write the lock word**, its priority policy is unspecified, and a
  recursive read lock can deadlock.
- **`Condvar::wait` and `thread::park` return spuriously**: wait in a loop on a condition.
- **`parking_lot` 0.13 removed automatic eventual fairness**; fairness is explicit
  (`unlock_fair`, `FairMutex`).
- **Neither the standard `Mutex` nor `parking_lot` documents priority inheritance.** Between
  real-time priorities, use a wait-free hand-off or a pthread mutex with the inheritance
  protocol.

**Evidence**

- **A loom model for the protocol, Miri with many seeds for the `unsafe`, a stress test on
  the weakest-ordered hardware you deploy to, ThreadSanitizer for the assembled program.**
  Say which were run and with which bounds.
- **shuttle treats every atomic as `SeqCst`**: it is not evidence for an ordering.
- **Report latency as a distribution** (p50, p99, p99.9, p99.99, maximum), measured with
  pinned threads at the production rate, against the simpler alternative.

## How to see it

The user runs these; each is explained in the file named.

| Question | Tool | File |
|---|---|---|
| What does this atomic operation compile to on my target? | `cargo asm` (cargo-show-asm), Compiler Explorer | `references/memory-model-and-atomics.md` |
| Which cache lines bounce between cores, and is it false or true sharing? | `perf c2c record`, `perf c2c report` | `references/false-sharing.md` |
| How often does this lock make a thread wait? | A counting wrapper around the lock; `perf trace -s` for `futex` calls | `references/locks.md` |
| Where do threads block or get descheduled? | Off-CPU stacks (`offcputime`), `perf sched`, `perf stat -e context-switches,cpu-migrations` | `references/locks.md` |
| Is the protocol correct under every interleaving of a small model? | loom | `references/verification.md` |
| Is the `unsafe` code free of data races and other undefined behaviour on the tested paths? | `cargo +nightly miri test` with `-Zmiri-many-seeds` | `references/verification.md` |
| Does the assembled program race? | `-Zsanitizer=thread` on nightly | `references/verification.md` |
| What does the queue or lock do to the tail? | An HDR histogram of per-message latency at a fixed rate | `references/queues.md` |

## What this costs

- **Lock-free code is the most expensive code in a repository to change.** Each edit reopens
  the proof. Keep such code small, in one module, behind a safe API.
- **Padding spends cache**, pre-allocated rings spend memory, spinning spends a core.
- **Weak orderings buy nothing on x86-64 and something on AArch64**; the reason to get them
  right is correctness on both.
- **A crate moves the proof to its maintainers, not out of existence.** Check its version,
  its tests and what it actually promises (`references/crates.md`).
- **Tools give partial evidence.** loom checks a small model, Miri one schedule per seed,
  ThreadSanitizer the runs that happened. None of them proves the structure correct.
