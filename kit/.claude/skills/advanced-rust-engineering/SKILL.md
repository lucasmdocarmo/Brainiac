---
name: advanced-rust-engineering
description: Deep reference for systems-level Rust in fifteen domains - ownership and lifetimes, traits and type-system design, memory layout and allocation, concurrency and atomics, async runtimes, OS and scheduler interaction, the compiler and code generation, performance tuning, tail latency, data parallelism and SIMD, unsafe and FFI, distributed services, Kubernetes deployment, testing and verification, and workspace architecture. Use when a Rust task needs more than everyday idioms - a borrow-checker error that resists the obvious fix, an API or trait design decision, an allocation or latency budget, lock-free or async internals, an unsafe block or FFI boundary, a build-profile or codegen question, or a service that must behave under load.
---

# Advanced Rust engineering

Reference material for the hard parts of Rust: the questions where the answer depends on how the borrow
checker, the type system, the allocator, the runtime, the kernel or the code generator actually behave.
Each domain has one file under `references/`. This page says which one to read and what rules apply when
you act on it.

The references were checked against Rust 1.100 (edition 2024) and the crate versions they name. A
statement that depends on a version says so. A timing figure appears only with its source, the
hardware and the year it holds for, and next to the way to measure the same thing on the target
(a criterion benchmark, `perf stat`, an allocation count). Where no source exists, the reference
gives the mechanism and the measurement, and no number.

## How to use this skill

1. **Identify the domain.** Match the question to a row of the table below. A question often spans two
   (a lock held across `.await` is Domain 4 and Domain 5); read both.
2. **Read the matching reference before answering.** Do not answer from memory when the reference
   covers the point. If the reference does not cover it, check the primary documentation
   (the Rust Reference, the standard library docs, the Cargo and rustc books, the crate's own docs) and
   say which version the answer holds for.
3. **Verify with the compiler.** Compile the code you propose, in the repo's edition and toolchain. For
   a claim about generated code, read the assembly; for a claim about allocations or time, measure it.
   When the compiler and the expectation disagree, the compiler is right: read the diagnostic.
4. **State what was not verified.** If something could not be compiled, run or measured here, say so
   next to it.

## Reference files

| Domain | File | Read it for |
|---|---|---|
| 1 | `references/ownership-and-lifetimes.md` | Borrow-checker errors and their restructuring, lifetime regions (NLL), variance, elision, HRTB, drop order and temporaries, `Pin`, `PhantomData`, interior mutability, reference-returning APIs |
| 2 | `references/traits-and-type-system.md` | Static or dynamic dispatch, dyn compatibility, associated types or generic parameters, coherence and the orphan rule, GATs, sealed traits, typestate, const generics, zero-sized types, niche optimisation, error type design |
| 3 | `references/memory-and-allocation.md` | `repr` attributes and struct layout, what allocates, hidden allocations on a hot path, counting allocations, arenas and generational indices, choosing a global allocator, allocation-free patterns, cache-conscious layout, false sharing, stack size |
| 4 | `references/concurrency-and-memory-model.md` | `Send` and `Sync`, atomic orderings and what an atomic operation costs, compare-and-swap loops, a single-producer single-consumer ring buffer with its loom model, memory reclamation in lock-free code, lock and channel choice, `loom`, why adding threads stopped helping |
| 5 | `references/async-and-runtimes.md` | How `async fn` becomes a state machine, `Pin` and `Unpin`, tokio's cooperative budget and schedulers, thread-per-core and io_uring runtimes, cancellation safety, graceful shutdown, `async fn` in traits |
| 6 | `references/schedulers-and-os.md` | The kernel scheduler under the runtime, cgroup CPU throttling, thread pool sizing, pinning and real-time scheduling, syscall crates, epoll and io_uring, mmap, signals, eBPF, `no_std` |
| 7 | `references/compiler-and-codegen.md` | The compilation pipeline, reading generated assembly, `#[inline]`, `#[cold]` and the `std::hint` functions, the release profile (LTO, codegen units, `panic`, `target-cpu`), PGO with cargo-pgo, bounds-check elimination, aliasing information, `const fn`, compile-time triage, panic strategy, target features |
| 8 | `references/performance-tuning.md` | The order of work for an optimisation, which profiler answers which question, benchmarks that can be trusted, coordinated omission, regression gates, how to report a result |
| 9 | `references/low-latency-and-tail.md` | Latency budgets, what costs time on a hot path (with sourced figures), where tail latency comes from, measuring up to p99.99, a hot-path review checklist, queueing and utilisation, allocation-free hot paths, busy-poll or park, hedged requests, removing jitter |
| 10 | `references/hpc-and-parallelism.md` | Choosing the shape of parallelism, rayon, SIMD, NUMA partitioning, diagnosing poor scaling, GPU offload, distributed compute |
| 11 | `references/unsafe-and-ffi.md` | What `unsafe` permits, kinds of undefined behaviour, the Miri workflow, building a sound safe abstraction, FFI with C and C++, generating bindings, migrating a C or C++ codebase |
| 12 | `references/distributed-systems.md` | Service structure, backpressure, timeouts and retries, idempotency, consensus and replication, serialisation, failure-mode reasoning, latency observability |
| 13 | `references/kubernetes-and-deployment.md` | Container builds for Rust, cgroup limits as seen by the process, requests and limits, probes and shutdown, operators with kube-rs, node tuning, observability wiring |
| 14 | `references/testing-and-verification.md` | Which test layer catches what, property tests, fuzzing, Miri and loom in CI, deterministic simulation, test layout in a workspace |
| 15 | `references/architecture-and-workspaces.md` | Crate boundaries, dependency direction, error strategy across crates, API design, feature flags, semver, configuration, observability structure |
| all | `references/code-style-and-doctrine.md` | How a teaching snippet is written and delivered: comments, completeness, Cargo profiles and flags, diagram conventions, the tool sequence, a workspace layout |

Pairs that are usually read together:

- A latency problem in an async service: Domains 5, 6 and 9, then 13 if it runs in a container.
- A lock-free or `unsafe` data structure: Domains 4 and 11, then 14 for Miri and loom.
- "Why is this slow": Domain 8 first for the method, then 3, 7 or 10 for the cause.
- A new service or workspace: Domains 15 and 12, then 2 for the trait and error design.

## Working rules

The repo's rules come first. `.claude/brainiac/rust.md` holds the foundations and the verification
commands; the rules in `.claude/rules/` hold the detail. This skill adds depth and does not override
either. Where a reference and a rule disagree, the rule wins, and the repo's own `AGENTS.md` wins over
both.

- **Safe Rust first.** Reach for `unsafe` only when the safe form cannot express the operation or a
  measurement shows the safe form is the cost (foundation 1 in `.claude/brainiac/rust.md`). Never use
  it to quiet the borrow checker: Domain 1 lists the restructurings that fix the ownership instead.
- **Every `unsafe` block carries a `// SAFETY:` comment** that states why each requirement of the
  operation holds, every `unsafe fn` and `unsafe trait` has a `# Safety` section, the unsafe code sits
  behind a safe API, and it is tested under Miri. Domain 11 and Domain 14 describe how.
- **Errors are values.** Expected failures return `Result`; panics are for bugs. See
  `.claude/rules/rust/error-handling.md`. Examples in the references that call `unwrap()` or `expect()` do
  so in `main`, in tests or at start-up, where that rule allows it.
- **Measure before and after.** No optimisation without a measurement in release mode, and no claim
  about speed without the method that produced it. See `.claude/rules/rust/performance.md` and Domain 8.
- **Verify with the kit's commands.** Format, Clippy with warnings denied, tests, the locked build and,
  for crates with `unsafe`, Miri: the exact commands and the "warnings are errors" setting are in the
  "Commands" section of `.claude/brainiac/rust.md`. Use the repo's own commands when it has them.
  `references/code-style-and-doctrine.md` lists further tools (ThreadSanitizer, loom, benchmarks) for
  the cases that need them.
- **Tests follow `.claude/rules/rust/testing.md`;** naming, visibility and lint configuration follow
  `.claude/rules/rust/coding-style.md`.
- **Comments follow the comment rules of `.claude/brainiac/BRAINIAC.md`:** a comment says why, and
  does not restate the code. This holds for the examples in the references and for snippets shown
  to a reader as much as for code committed to a repo (`references/code-style-and-doctrine.md`).
- **Nightly needs agreement.** Several references name nightly-only tools and flags (Miri,
  sanitizers, `-Z build-std`, `-Z self-profile`) and label them. Using a nightly toolchain or a
  `#![feature]` in the repo is the user's decision (foundation 5).
- **Commands that reach outside the repo are the user's to run.** The references describe host-level
  steps (kernel boot parameters, `perf`, `numactl`, installing Cargo subcommands, cluster changes).
  Describe the command and what it shows; the user runs it.
- **Dependencies are a decision.** The references name crates (allocators, arenas, runtimes, channels).
  Adding one follows foundation 5: check licence, maintenance and advisories, and prefer what the repo
  already uses.

## What the references do not replace

- The compiler. An example in a reference was compiled on Rust 1.100; the repo may use another
  toolchain, edition or crate version. Compile in the repo.
- A measurement. The references say where cost usually comes from and which tool shows it. They do not
  say how fast something is on the reader's hardware.
- The primary documentation for anything they do not state.

## Related skills

- `rust-idioms` (`.claude/skills/rust-idioms/SKILL.md`): everyday Rust idioms. Start there for ordinary
  code; come here when the question is about why the language or the machine behaves as it does.

Each domain this skill treats in one reference has a skill of its own with verified commands and
compiled examples. Lead with this skill's reasoning; take the mechanics from:

| Topic in depth | Skill |
| --- | --- |
| Hidden allocations, `GlobalAlloc` and `Allocator`, arenas and pools, huge pages, NUMA | `.claude/skills/rust-memory-allocators/SKILL.md` |
| Atomics and orderings, lock-free queues, seqlocks, reclamation, false sharing, loom | `.claude/skills/rust-lock-free-concurrency/SKILL.md` |
| Futures and executors, Tokio internals, thread-per-core and io_uring, sockets, multicast, wire codecs | `.claude/skills/rust-async-io-networking/SKILL.md` |
| Profiles and flags, LTO, PGO, BOLT, codegen control, SIMD, binary size, builds, cross-compiling | `.claude/skills/rust-compiler-codegen-build/SKILL.md` |
| Debuggers, Miri and sanitizers, perf and flame graphs, benchmarks, tail latency, telemetry | `.claude/skills/rust-debugging-profiling-observability/SKILL.md` |
| Unsafe Rust, FFI and interop, supply chain, verification tools, hardening | `.claude/skills/rust-unsafe-ffi-security/SKILL.md` |
| `no_std` and embedded, Linux threads and timers, kernel tuning, kernel-side Rust, containers | `.claude/skills/rust-embedded-os-systems/SKILL.md` |
| Serialization, messaging clients, data stores, caches kept off the hot thread | `.claude/skills/rust-data-messaging/SKILL.md` |
| The standard library in depth, design patterns as Rust writes them, Rust for C++ engineers | `.claude/skills/rust-design-patterns-std/SKILL.md` |
| Reviewing a change: severities, the checks by area, the hot-path checklist | `.claude/skills/rust-code-review/SKILL.md` |
