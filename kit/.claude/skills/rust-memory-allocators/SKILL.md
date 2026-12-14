---
name: rust-memory-allocators
description: Allocation strategy for latency-critical Rust - where Rust allocates without saying so and how to prove a path allocation-free, the GlobalAlloc and Allocator contracts (Allocator is stable since Rust 1.100), writing sound arena, pool, slab and stack allocators, the allocation crates (bumpalo, slab, slotmap, smallvec, arrayvec, bytes, jemalloc, mimalloc and others), pre-allocation and buffer reuse, mmap, huge pages, mlock, pre-faulting and NUMA first touch on Linux, memory layout and zero-copy with zerocopy, bytemuck and rkyv, and a review checklist for allocation regressions, leaks and fragmentation. Use when designing, implementing, testing or reviewing how a Rust service gets and lays out its memory, when a hot path must not allocate, or when memory grows and the cause is unknown.
---

# Rust memory and allocators

How a latency-critical Rust service should get its memory: which operations allocate, how to
prove that a path does not, how to give a data structure its own allocator, and how to set up
memory with the operating system so that the hot path meets no page fault. Depth is in the files
under `references/`; this page is the map and the rules.

Facts were checked on 2026-11-26, and again on 2026-12-07, against primary documentation for
Rust 1.100 (edition 2024) and the crate versions named in each file. Every Rust example in this
skill is a complete program that was built and run on the Rust Playground with stable 1.100.0
and again with 1.100.1, is clean under Clippy 0.1.100 and unchanged by rustfmt. Every example
that contains `unsafe` was also run under Miri with Stacked Borrows and with Tree Borrows,
except three that depend on Linux facilities Miri does not provide (`references/os-memory.md`
and the last example of `references/review-checklist.md` say which). The few blocks that could not be
compiled on the Playground say so in their first line.

Before acting: the repo's own allocator, crates and `rust-version` win
(`.claude/brainiac/BRAINIAC.md`). Adding a dependency, changing the global allocator or changing
system settings is a proposal with a measurement, not a side effect of another change
(`.claude/rules/rust/performance.md`). `unsafe` needs a `// SAFETY:` comment, a Miri run and a
measured reason (foundation 1 of `.claude/brainiac/rust.md`).

## Which file to read

| Question | File |
|---|---|
| Does this code allocate? How do I prove that a path does not? Which profiler shows where? | `references/hidden-allocations.md` |
| What exactly must a `GlobalAlloc` or `Allocator` implementation uphold? What is stable in 1.100? `Layout`, zero-sized types, allocation failure, `allocator-api2` | `references/allocator-traits.md` |
| How do I write an arena, a pool, a slab or a stack allocator with a safe API, and test it? | `references/writing-allocators.md` |
| Which crate: `bumpalo`, `typed-arena`, `slab`, `slotmap`, `smallvec`, `arrayvec`, `tinyvec`, `heapless`, `bytes`, object pools, jemalloc, mimalloc, snmalloc, talc? | `references/crates.md` |
| `with_capacity`, `reserve` or `reserve_exact`, buffer reuse and pools, `spare_capacity_mut` and `MaybeUninit`, `Box<[T]>`, `Cow`, borrowing, the `SmallVec` trade | `references/preallocation.md` |
| `mmap`, huge pages, `MAP_POPULATE`, `mlock` and `mlockall`, pre-faulting, NUMA placement | `references/os-memory.md` |
| `repr(C)`, `repr(packed)`, `repr(align)`, niches, size assertions, SoA and hot/cold splitting, `zerocopy`, `bytemuck`, `rkyv`, `bytes::Bytes` | `references/layout-and-zero-copy.md` |
| Reviewing a change, or explaining memory growth: leak, unbounded growth, fragmentation or retention? | `references/review-checklist.md` |

The short version of several of these topics, in the context of the other systems domains, is
`.claude/skills/advanced-rust-engineering/references/memory-and-allocation.md`. Tail-latency
measurement is in `.claude/skills/advanced-rust-engineering/references/low-latency-and-tail.md`.

## Why allocation is a hot-path cost

A call to the allocator is a call into code with a fast path and a slow path. The fast path
takes a block from a per-thread cache. The slow path may take a lock, ask the kernel for memory
with a system call, and return memory whose first touch is a page fault. Which path a call takes
depends on the history of the heap, not on the caller. The standard library does not even
specify which allocator is the default.

So the rule is stated in counts, which are exact and testable:

> The number of allocator calls per hot-path operation is a design parameter. After warm-up the
> target is zero, and a test proves it.

The same reasoning covers the other costs of getting memory late: page faults (touch the memory
at start-up), TLB misses (fewer, larger pages where it measures better), and memory on the wrong
NUMA node (first touch on the pinned thread).

## Designing the allocation strategy for a service

Work through these in order. Each step names the file with the detail.

1. **Classify every piece of data by lifetime.** Process-long (tables, pools, configuration),
   connection- or session-long, request- or message-long, and scratch inside one function.
   Allocation strategy follows lifetime, not type.
2. **Find the maxima.** Largest message, longest batch, most concurrent sessions, deepest queue.
   Measure them in production or take them from the protocol. Every fixed-capacity structure is
   sized from these, with stated headroom.
3. **Choose a mechanism per lifetime class** (table below).
4. **Decide the full case for each bounded structure**: refuse, shed load, apply back-pressure,
   or fail the request. Return `Option` or `Result`; never grow silently, never abort.
5. **Make the hot path borrow.** Inputs as `&[u8]`, `&str`, `&[T]`; outputs written into buffers
   the caller owns; fixed-layout messages read in place (`references/layout-and-zero-copy.md`).
6. **Set up memory at start-up**: allocate everything, fault it in on the thread that will use
   it, lock it, and only then accept traffic (`references/os-memory.md`).
7. **Write the allocation-count test** for each hot operation, and run it in release mode in CI
   (`references/hidden-allocations.md`).
8. **Choose the global allocator last**, by measurement under production-shaped load. With zero
   hot-path calls it affects start-up, slow paths and footprint only (`references/crates.md`).
9. **Soak test**: hours of realistic load with live heap bytes, resident set size, pool
   high-water marks and the latency distribution recorded. Every curve must be flat after
   warm-up (`references/review-checklist.md`).

| Lifetime | Mechanism | Frees | Watch for |
|---|---|---|---|
| Process | Allocate at start-up: `Vec::with_capacity`, `Box<[T]>`, tables built once, `Box::leak` for true statics | Never | Size from measurements; fault in and lock |
| Session or connection | A slab (`slab`, `slotmap`) of pre-sized state; per-session buffers taken from a pool | On close, by key | Stale keys (use generations); removal on every close path |
| Request or message, many small objects | A bump arena reset per request (`bumpalo`, or `Vec<T, &Arena>` since 1.100) | All at once, O(1) | No destructors run; one long-lived value pins the arena |
| Request or message, one buffer | A reused buffer (`clear` keeps capacity), or a buffer pool when the buffer must be queued | On return to the pool | Bound the size on return; decide what "pool empty" means |
| Many values of one type, independent lifetimes | A fixed-size pool with a free list | One at a time, O(1) | Fixed capacity |
| Scratch inside a function | The stack: arrays, `ArrayVec`, `ArrayString`; a stack allocator for nested phases | On scope exit | Stack size; large arrays moved by value |
| Small collections of varying size | `SmallVec` with N from a measured length histogram | With the owner | The inline size is paid by every instance |
| Bytes shared between tasks | `bytes::Bytes` | When the last view drops | A small view keeps the whole buffer; atomic count updates |

## The shape of an allocation-free hot path

```rust
#![forbid(unsafe_code)]

use std::fmt::Write as _;

/// Everything the hot path needs, sized once at start-up from measured maxima.
struct Encoder {
    line: String,
    batch: Vec<u8>,
}

impl Encoder {
    fn new(max_line: usize, max_batch: usize) -> Self {
        Self {
            line: String::with_capacity(max_line),
            batch: Vec::with_capacity(max_batch),
        }
    }

    /// Encodes one batch. Borrows its input, reuses its buffers, returns a view.
    /// Returns `None` instead of growing when the batch does not fit.
    fn encode(&mut self, prices: &[(u32, i64)]) -> Option<&[u8]> {
        self.batch.clear();
        for &(instrument, price_ticks) in prices {
            self.line.clear();
            writeln!(self.line, "{instrument}={price_ticks}").ok()?;
            if self.batch.len() + self.line.len() > self.batch.capacity() {
                return None;
            }
            self.batch.extend_from_slice(self.line.as_bytes());
        }
        Some(&self.batch)
    }
}

fn main() {
    let mut encoder = Encoder::new(32, 256);
    let capacity = (encoder.line.capacity(), encoder.batch.capacity());

    for round in 0..1000_i64 {
        let encoded = encoder.encode(&[(1, 10_000 + round), (2, 20_000 - round)]);
        assert!(encoded.is_some_and(|bytes| bytes.ends_with(b"\n")));
    }
    // No buffer grew: the path made no allocation after `new`.
    assert_eq!(
        (encoder.line.capacity(), encoder.batch.capacity()),
        capacity
    );

    // An oversized batch is refused, not absorbed by a reallocation.
    let too_many = [(7_u32, 1_i64); 128];
    assert!(encoder.encode(&too_many).is_none());
    assert_eq!(encoder.batch.capacity(), capacity.1);
}
```

The buffers are sized once, the input is borrowed, the output is a view into a reused buffer,
and the full case is an explicit `None`. The capacity assertion is a cheap check; the real proof
is the counting-allocator test in `references/hidden-allocations.md`.

## Rules

**Allocation**

- **Count, do not guess.** A zero-allocation claim needs the counting test. The optimiser may
  remove allocator calls but never adds them, so a test for zero is stable; a test for an exact
  non-zero count is not.
- **Reserve from a measured size, outside the loop.** `with_capacity(n)` requests exactly `n`
  elements. The growth factor of `Vec` is not a documented guarantee.
- **`reserve` for repeated growth, `reserve_exact` once for a known size.**
- **Reuse with `clear`.** It keeps the capacity. `shrink_to` a returned pool buffer so that one
  huge message does not set the footprint for ever.
- **No `format!`, `to_string`, `clone` of an owned type, `collect`, `Box::new`, `Arc::new` or
  `spawn` per message.** Use `write!` into a reused buffer, borrow, `extend` a reused `Vec`, an
  enum or a generic instead of `Box<dyn Trait>`, and tasks created per connection.
- **`Arc::clone` does not allocate, and it is not free**: an atomic update on a count that every
  clone shares. Clone per task, pass `&T` per message.
- **Bounded means preallocated only if the documentation says so.** A bounded Tokio channel was
  measured allocating as it filled (`references/hidden-allocations.md`).

**Allocators**

- **`#[global_allocator]` belongs to the binary crate**, once. A library never sets it.
- **Inside a `GlobalAlloc`: no allocation, no panic, no `std` beyond what its documentation
  guarantees.** Forward `realloc` and `alloc_zeroed` in a wrapper.
- **`Allocator` (Rust 1.100) covers `Vec<T, A>` and `Box<T, A>` only.** `VecDeque`, `HashMap`,
  `BTreeMap`, `Rc`, `Arc` with an allocator, and all `try_*_in` constructors are still unstable;
  `String` has no allocator parameter. For a `rust-version` below 1.100 use `allocator-api2`,
  whose trait is a different trait.
- **Use an allocator by reference** (`Vec::new_in(&arena)`), keep its memory behind a pointer,
  and put everything that invalidates memory (`reset`, drop) behind `&mut self`. The borrow
  checker then proves that no collection outlives its memory.
- **A custom allocator handles zero-sized requests, never unwinds, and returns `Err` when
  full.** `GlobalAlloc::alloc` with a zero-sized layout is undefined behaviour on the caller's
  side.
- **Prefer a maintained crate to a hand-written allocator**, and safe code to `unsafe`: the slab
  and the buffer pool in this skill contain no `unsafe` at all.
- **Every allocator gets Miri, edge-case tests, a must-not-compile test for its API, and a
  benchmark against what it replaces.** No measurable gain means no custom allocator.

**Uninitialised memory**

- **`set_len` only over elements already written** through `spare_capacity_mut`. `with_capacity`
  followed by `set_len` is denied by Clippy (`uninit_vec`) for good reason.
- **Never give uninitialised memory to `Read::read`.** Zero the buffer once and reuse it.

**Operating system (Linux)**

- **`mmap` gives address space, not memory.** Populate (`MAP_POPULATE`, or
  `MADV_POPULATE_WRITE`, which reports failure), or touch every page, before the hot path.
- **`mlock` after populating; check the result.** `MAP_LOCKED` and `MAP_POPULATE` do not report
  failure. `mlockall(MCL_CURRENT | MCL_FUTURE)` needs `RLIMIT_MEMLOCK` or `CAP_IPC_LOCK`.
- **Explicit huge pages are predictable; transparent huge pages can stall the faulting thread**
  (`defrag`). Measure the tail under each setting.
- **NUMA placement is decided by first touch**: pin the thread, then allocate and touch on it.
  Verify with `/proc/<pid>/numa_maps`.
- **The user runs system-level commands and changes system settings**; say which and why.

**Layout and zero-copy**

- **Default layout is unspecified.** Anything another program reads is `repr(C)`; a wire struct
  is `repr(C, packed)` or, better, `repr(C)` with alignment-1 byte-order field types.
- **No reference to a packed field** (E0793). Copy it out, or `&raw const` and `read_unaligned`.
- **Bytes become typed data through `zerocopy`, `bytemuck` or `rkyv`**, with the checking
  function at the trust boundary. No hand-written pointer casts.
- **Assert the size of hot structs at compile time**:
  `const _: () = assert!(size_of::<T>() == N);`.
- **Split hot from cold fields and consider SoA** when a loop reads few fields of many
  elements; pad only the fields that different threads write. Confirm with `perf`.

**Leaks and growth**

- **Back-references are `Weak`.** Leaking is safe Rust; the compiler will not catch a cycle.
- **Every spawned task has an owner** that stops it.
- **Every pointer that crosses FFI is freed by the allocator that made it**, through a wrapper
  type with `Drop`.
- **Growing RSS is not yet a leak.** Compare live heap bytes with RSS before choosing a fix.

## How to see it

The user runs these; each is explained in the file named.

| Question | Tool | File |
|---|---|---|
| How many allocator calls does this operation make? | A counting `#[global_allocator]` in an integration test | `references/hidden-allocations.md` |
| Where do the allocations come from? | `dhat` (the crate) or `valgrind --tool=dhat`; heaptrack; jemalloc profiling with `jeprof` | `references/hidden-allocations.md` |
| Is the hot path taking page faults or making system calls? | `perf stat -e page-faults,minor-faults,major-faults -p <pid>`; `perf trace -s -p <pid>` | `references/hidden-allocations.md`, `references/os-memory.md` |
| Are TLB misses significant? | `perf stat -e dTLB-loads,dTLB-load-misses` | `references/os-memory.md` |
| Is memory on the right NUMA node? | `/proc/<pid>/numa_maps`, `numastat -p <pid>` | `references/os-memory.md` |
| Is this layout hurting the cache, or false sharing? | `perf stat -e cache-references,cache-misses`; `perf c2c record` and `perf c2c report` | `references/layout-and-zero-copy.md` |
| Is the unsafe code sound on the paths the tests run? | `cargo +nightly miri test` | `references/writing-allocators.md` |
| Leak, growth, fragmentation or retention? | Live heap bytes against `VmRSS`; jemalloc `stats.allocated`, `active`, `resident`; Miri or Memcheck for unreachable blocks | `references/review-checklist.md` |

Report latency as a distribution (p50, p99, p99.9, p99.99 and the maximum), never as a mean: an
allocator's slow path and a page fault are tail events.

## What this costs

- **Fixed capacities move failure from "slow" to "refused".** That is the point, and it needs a
  designed overload path and capacity monitoring.
- **Pre-allocated and locked memory is committed whether used or not**, and huge-page pools are
  taken out of general use.
- **Arenas and pools tie correctness to lifetimes.** The borrow checker enforces it for the
  designs shown here; a design that needs `unsafe` to escape those lifetimes needs a review.
- **Custom allocators and layout control are code to maintain**, with `unsafe`, Miri runs and
  benchmarks. Use them where a measurement shows the default is the problem.
- **Most of the operating-system set-up is Linux-specific** and needs privileges and
  configuration that the repo cannot grant itself.
