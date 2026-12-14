---
paths:
  - "**/*.rs"
  - "**/Cargo.toml"
description: >
  Rust hot paths in latency-critical code: no allocation, system call, blocking lock or unbounded
  work in the steady state; data laid out for the cache; static dispatch where the target is known;
  tail latency measured, not averages. Applies with performance.md, never instead of correctness or
  the safety rules.
---

# Hot-Path Rules

A **hot path** is code whose latency or throughput is a stated requirement (a p99 target, a
per-message budget), or that a profile shows dominates the time. The repo may mark it (a module, a
comment, a benchmark); if it does not, ask or measure before treating code as hot. These rules add to
`performance.md`: measure first, keep it correct, and never trade a safety rule or foundation 1 of
`.claude/brainiac/rust.md` for speed. Depth: `.claude/skills/rust-memory-allocators/SKILL.md`,
`.claude/skills/rust-lock-free-concurrency/SKILL.md`, `.claude/skills/rust-async-io-networking/SKILL.md`,
`.claude/skills/rust-compiler-codegen-build/SKILL.md` and
`.claude/skills/rust-debugging-profiling-observability/SKILL.md`, the hot-path checklist in
`.claude/skills/rust-code-review/SKILL.md`, and the one in
`.claude/skills/advanced-rust-engineering/references/low-latency-and-tail.md`.

## Nothing that waits or allocates in the steady state

- **DON'T** allocate on the hot path once it has warmed up: no `Box::new`, no `Vec` or `String` growth
  past the reserved capacity, no `format!`, `to_string`, `to_owned` or `collect` into a new container,
  no `clone` of an owned buffer, no new `Box<dyn Trait>` per message.
  Rationale: The global allocator can take a lock, touch a page for the first time and fault, or
  return memory to the system; its time has no upper bound. Prove the path allocation-free with a
  counting `#[global_allocator]` in a test (`.claude/skills/rust-memory-allocators/SKILL.md`).

- **DON'T** clone an `Arc` per message; borrow, or pass the reference you already hold.
  Rationale: `Arc` counts references with atomic operations (std documentation), so each clone and drop
  is an atomic read-modify-write on a line other threads may share.

- **DON'T** make a system call on the hot path: no `println!` or other writes to stdout, no blocking
  socket or file call, no `thread::sleep`, no lock that can put the thread to sleep. Hand work to
  another thread through a bounded single-producer queue, and log through a non-blocking writer.
  Rationale: Every `Stdout` handle shares one buffer behind a mutex (std documentation), and a system
  call costs a kernel transition; a blocking one adds the scheduler's delay, which is where the tail
  comes from. Count them with `strace -c` or `perf trace -s`.

- **DON'T** block in async code on the hot path, and don't hold a lock across an `.await`
  (`performance.md`). Bound every queue and channel.
  Rationale: A blocked task stops its executor thread; an unbounded queue turns overload into growing
  memory and latency instead of back-pressure. A bound alone does not stop allocation: Tokio's
  bounded `mpsc` allocates blocks as it fills
  (`.claude/skills/rust-data-messaging/references/off-the-hot-thread.md`).

- **DO** pre-allocate and pre-fault at start-up: `with_capacity` for the peak, pools sized up front,
  memory touched once, and locked (`mlockall`) where the repo's deployment allows. A `HashMap` whose
  keys come and go can reallocate even below its capacity: size it above the peak and prove it with
  the allocation test (`.claude/skills/rust-design-patterns-std/references/collections.md`).
  Rationale: First-touch page faults and lazy growth then happen before the first message, not during it.

## Data the cache can serve

- **DO** keep hot data contiguous and compact: slices and `Vec` over linked structures, hot fields
  separate from cold ones, structure of arrays when a loop reads one field of many values. Check sizes
  with `size_of` assertions in tests.
  Rationale: Every cache line the loop does not need is memory traffic it waits for; `perf stat -d`
  shows the miss rates. The default representation guarantees no field order (the compiler may
  reorder fields to save padding), so state the layout with `#[repr(C)]` only where it matters.

- **DO** put data written by different threads on different cache lines (`#[repr(align(N))]` with the
  target's line size stated, or `crossbeam_utils::CachePadded`, which uses 128 bytes on x86-64 and
  AArch64), and check with `perf c2c`.
  Rationale: Two counters on one line make every write invalidate the other core's copy (false sharing).

## Dispatch, bounds checks, branches

- **DON'T** call through `dyn Trait` or a boxed closure in a tight loop when the set of types is known
  at compile time; use a generic or an `enum` with `match`. Measure the change.
  Rationale: A dynamic call cannot be inlined, which also blocks vectorising the loop around it.

- **DO** let the compiler drop bounds checks with iterators, slices of known length or an `assert!`
  on the length before the loop. Use `get_unchecked` only with a measurement and a `// SAFETY:` proof.
  Rationale: A check the optimiser can prove redundant costs nothing; an `unsafe` index trades a panic
  for undefined behaviour.

- **DON'T** add `#[inline(always)]`, `#[cold]`, `std::hint` calls or `target-cpu` flags without a
  measurement on the target hardware. `std::hint::likely` and `unlikely` are not stable in Rust 1.100;
  `std::hint::cold_path` is.
  Rationale: Each can make the code slower or the binary unportable; the generated code and
  `perf stat` decide.

## Measure the tail

- **DO** report p50, p99, p99.9, p99.99 and the maximum, from enough samples to support the highest
  percentile, with an open-loop load or a coordinated-omission correction (the `hdrhistogram` crate).
  Rationale: The mean hides the slow requests that users and SLOs see; a closed-loop load generator
  stops sending while the system is slow and so under-reports exactly those.

- **DO** prove a hot-path change with before and after numbers from the same machine, build profile
  and input, plus the counters that explain them (`perf stat -e cycles,instructions,cache-misses,branch-misses`).
  Rationale: A gain without a mechanism is often noise or a layout accident.

- **DON'T** change kernel, CPU-isolation, frequency or interrupt settings from the code or a script.
  Propose them to the user with the measurement (`.claude/skills/rust-embedded-os-systems/SKILL.md`).
  Rationale: They are machine-wide and belong to whoever runs the host.
