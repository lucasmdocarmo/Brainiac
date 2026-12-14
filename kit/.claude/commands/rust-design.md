---
description: "Designs a Rust component or service for low latency and writes a design note, not code: requirements and a latency budget per stage, threading and data flow (thread-per-core, single-producer hand-offs, shared-nothing), the runtime and I/O model, memory and allocation strategy, crate boundaries, failure handling and back-pressure, the unsafe and panic policy, observability the hot path can afford, and how every claim will be measured, with one-way doors recorded as decisions. Works as a conversation: questions first, then options with a recommendation, then the note, each phase ending with your go-ahead. Use to design or redesign a latency-critical Rust system."
argument-hint: "<what to design> [--output <path>]"
disable-model-invocation: true
---

What to design: $ARGUMENTS

Produce a reviewed design note. No production code: type and trait sketches only, where a
signature says more than a paragraph. Every number in the note is measured (with how), sourced
(with the source), or labelled "assumed" with the measurement that would replace it. Git: none.

Load `.claude/skills/advanced-rust-engineering/SKILL.md` and read the references its pairs name
for a service: domains 9 (low latency and tail), 12 (distributed systems) and 15 (architecture
and workspaces), then 5 and 6 for an async service. `.claude/skills/rust-design-patterns-std/SKILL.md`
covers standard-library choices and architecture patterns (its
`references/low-latency-architecture.md` has the thread-per-core and SPSC hand-off designs). The kit's rules still win:
`.claude/brainiac/BRAINIAC.md` and `.claude/rules/`.

Work in phases. **Each phase ends with the user's go-ahead.**

## Phase 1: requirements and budget

Ask in rounds of at most four questions, the most decision-changing first, each with a suggested
default. Stop when the numbers below are known or the user says to proceed on stated assumptions.

- **Workload:** message or request rates (steady, peak, burst and its length), sizes, fan-in and
  fan-out, how many instruments, sessions or keys.
- **Latency:** between which two points, which percentiles (p50 to p99.99 and the maximum), at
  which load, and what a miss costs.
- **Correctness:** ordering, durability (what an acknowledged write survives), at-least-once or
  at-most-once, recovery after a crash or a gap.
- **Platform:** hardware (cores, sockets, NIC), operating system and kernel, bare metal, VM or
  container, who controls the host settings.
- **Code:** the edition and `rust-version`, the runtime and crates already in use, existing code
  to integrate (C or C++ through FFI included), the error strategy, team constraints.

Write the budget in the form of "The latency budget" in
`.claude/skills/advanced-rust-engineering/references/low-latency-and-tail.md`: a number per stage
before code, with headroom. **Percentiles do not add:** a per-stage budget is a planning device,
and the end-to-end p99 is measured end to end, on the same requests, never computed by adding
the stages' p99s. Do the load arithmetic in the open: rate times size for bandwidth, Little's law
for what is in flight, utilisation per stage and what queueing does to the wait at that
utilisation ("Queueing" in the same file). Challenge vague or contradictory answers with the
arithmetic. End with a summary (scope, numbers, assumptions labelled A-1, A-2 ...) and ask:
"Shall I propose the design options?"

## Phase 2: options and decisions

Propose two or three designs with their benefits, costs and the signal that would change the
choice; recommend one. Each design answers:

1. **Threading and data flow:** which threads and tasks exist, what each owns, how data crosses:
   thread per core, shared-nothing shards and the key that partitions them, one writer per datum,
   bounded single-producer single-consumer rings between stages; what runs on the hot thread and
   what is handed off. "Choosing the mechanism" in
   `.claude/skills/rust-lock-free-concurrency/SKILL.md`;
   `.claude/skills/rust-data-messaging/references/off-the-hot-thread.md`; pinning and scheduling
   in `.claude/skills/rust-embedded-os-systems/references/linux-threads-and-timers.md`.
2. **Runtime and I/O model:** the Tokio multi-thread runtime, a current-thread runtime per core, a
   mio loop, a synchronous busy-poll thread, io_uring or kernel bypass, and the cost of each in
   CPU, system calls and operations ("Choosing the mechanism" in
   `.claude/skills/rust-async-io-networking/SKILL.md`); the wire format and its evolution rules
   ("Choosing" in `.claude/skills/rust-data-messaging/SKILL.md`,
   `.claude/skills/rust-async-io-networking/references/protocols-and-codecs.md`).
3. **Memory:** every structure sized, allocated, pre-faulted and placed at start-up; arenas per
   message, pools and slabs per lifetime, what the global allocator still serves, huge pages, NUMA
   first touch, locked memory, and what happens when a pool is full ("Designing the allocation
   strategy for a service" in `.claude/skills/rust-memory-allocators/SKILL.md`, and its
   `references/os-memory.md`).
4. **Crates and boundaries:** crate boundaries and dependency direction, feature flags, which
   crates may contain `unsafe` and which forbid it, where FFI sits
   (`.claude/skills/advanced-rust-engineering/references/architecture-and-workspaces.md`).
5. **Failure and back-pressure:** every queue and channel bounded, and what happens when it is
   full (drop and count, reject, slow the producer); overload and admission control; deadlines,
   retries and idempotency (`.claude/skills/advanced-rust-engineering/references/distributed-systems.md`);
   crash, restart and recovery; sequence gaps; one error strategy per layer
   (`.claude/rules/rust/error-handling.md`); `panic = "unwind"` or `"abort"` and what a panic in a
   worker means.
6. **Observability:** logs as plain data handed off the hot thread, per-thread counters on their
   own cache lines, stage timestamps, histograms merged rather than averaged, drops counted
   (`.claude/skills/rust-debugging-profiling-observability/references/logging-and-telemetry.md`).
7. **Security:** the trust boundaries and where validation sits, so that no check has to be
   removed from the hot path later; the `unsafe` and FFI surface and how it is proven
   (`.claude/skills/rust-unsafe-ffi-security/SKILL.md`).
8. **Host:** CPU isolation, scheduling class, interrupt placement, power states, container and
   cluster placement: proposals for whoever runs the host, with the measurement that justifies
   each (`.claude/skills/rust-embedded-os-systems/references/kernel-tuning.md`,
   `references/orchestration.md` of the same skill).
9. **Measurement:** the two points of each latency number, an open-loop load generator,
   percentiles to p99.99 and the maximum with sample counts, a soak run, and the regression gates
   in CI (allocation counts, instruction counts)
   (`.claude/skills/rust-debugging-profiling-observability/references/latency-measurement.md`,
   section 5 of its `references/benchmarking.md`).

Mark the one-way doors (threading model and runtime, wire format, public API and semver, error
strategy, ownership across crate boundaries, panic strategy, `unsafe` policy). Let the user
choose or override, then ask: "Shall I write the design note?"

## Phase 3: the design note

- **Where:** `--output <path>`, else `docs/design/<kebab-name>.md`. Ask before creating `docs/`
  when the repo has none.
- **Contents:** forces and requirements; the budget table; a diagram (components, threads and
  tasks, queues, allocation domains, where failures are contained); the design per item of phase
  2; the numbers; type and trait sketches with ownership in the signatures; trade-offs and what
  breaks at ten times the load; the measurement plan; open questions; assumptions with how to
  replace each.
- **Decisions:** one record per one-way door, from `.claude/knowledge/decisions/template.md`,
  next to the note.
- **Independent check:** before showing it, give the note to the `rust-architect` agent
  (read-only) with the requirements and the budget, and fold its findings in or answer them in the
  note. Then go through the "Hot-path review checklist" of
  `.claude/skills/advanced-rust-engineering/references/low-latency-and-tail.md` yourself for the
  hot path the note describes.

Show a short summary: the chosen design, the top risks, the open questions. Iterate until the
user approves. Then list the files written, say what to commit (run no git command), and append
one line to `.claude/progress.log`. Implementation is separate work (`/rust-feature`, one slice
at a time).
