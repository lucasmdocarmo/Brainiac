---
description: "Designs a C++ component or service for low latency and writes a design note, not code: requirements and a latency budget per stage, threading and data flow (thread-per-core, single-producer hand-offs, shared-nothing), memory and allocation strategy, I/O model, failure handling and back-pressure, observability the hot path can afford, and how every claim will be measured, with one-way doors recorded as decisions. Works as a conversation: questions first, then options with a recommendation, then the note, each phase ending with your go-ahead. Use to design or redesign a latency-critical C++ system."
argument-hint: "<what to design> [--output <path>]"
disable-model-invocation: true
---

What to design: $ARGUMENTS

Produce a reviewed design note. No production code: interface sketches only, where a type says more
than a paragraph. Every number in the note is measured (with how), sourced (with the source), or
labelled "assumed" with the measurement that would replace it. Git: none.

Load `.claude/skills/advanced-cpp-engineering/SKILL.md` (its "Contract A" and doctrine) and
`.claude/skills/low-latency-hpc-engineering/SKILL.md` (its modeling contract and the routing table to
the deeper skills) and `.claude/skills/cpp-design-architecture/SKILL.md` (seams, API and ABI
boundaries, error strategy per layer, the low-latency service architecture and its worked examples). The kit's
rules still win: `.claude/brainiac/BRAINIAC.md` and `.claude/rules/`.

Work in phases. **Each phase ends with the user's go-ahead.**

## Phase 1: requirements and budget

Ask in rounds of at most four questions, the most decision-changing first, each with a suggested
default. Stop when the numbers below are known or the user says to proceed on stated assumptions.

- **Workload:** message or request rates (steady, peak, burst and its length), sizes, fan-in and
  fan-out, how many instruments, sessions or keys.
- **Latency:** between which two points, which percentiles (p50 to p99.99 and the maximum), at which
  load, and what a miss costs.
- **Correctness:** ordering, durability (what an acknowledged write survives), at-least-once or
  at-most-once, recovery after a crash or a gap.
- **Platform:** hardware (cores, sockets, NIC), operating system and kernel, bare metal, VM or
  container, who controls the host settings.
- **Code:** the C++ standard and compilers, existing code and libraries to integrate, the error
  strategy, team constraints.

Fill a latency budget: `.claude/skills/advanced-cpp-engineering/assets/latency-budget-template.md`
or `.claude/skills/low-latency-hpc-engineering/assets/latency-budget-template.md`. Do the load
arithmetic in the open: rate times size for bandwidth, Little's law for what is in flight,
utilisation per stage and what queueing does to the tail at that utilisation
(`.claude/skills/advanced-cpp-engineering/references/latency-and-queueing.md`). Challenge vague or
contradictory answers with the arithmetic. End with a summary (scope, numbers, assumptions labelled
A-1, A-2 ...) and ask: "Shall I propose the design options?"

## Phase 2: options and decisions

Propose two or three designs with their benefits, costs and the signal that would change the choice;
recommend one. Each design answers:

1. **Threading and data flow:** which threads exist, what each owns, how data crosses: thread per
   core, shared-nothing shards and the key that partitions them, one writer per datum, single-producer
   single-consumer rings between stages (`.claude/skills/cpp-lock-free-concurrency/references/queues.md`),
   what runs on the hot thread and what is handed off
   (`.claude/skills/cpp-data-messaging/references/hot-path-hand-off.md`), thread placement
   (`.claude/skills/cpp-computer-architecture/references/thread-placement.md`).
2. **Memory:** everything sized, allocated, pre-faulted and placed at start-up; arenas per message,
   pools per type, what the general-purpose allocator still serves; huge pages, NUMA first touch,
   locked memory; what happens when a pool is exhausted
   (`.claude/skills/cpp-memory-allocators/SKILL.md` section 2, `references/os-memory.md`).
3. **I/O model:** blocking, epoll, io_uring, busy polling or kernel bypass, and the cost of each
   choice in CPU and operations (`.claude/skills/cpp-low-latency-networking/SKILL.md`); the wire
   format and its evolution rules
   (`.claude/skills/cpp-data-messaging/references/serialization-formats.md`).
4. **Failure and back-pressure:** every queue bounded, and what happens when it is full (drop and
   count, reject, slow the producer); overload and admission control; crash, restart and recovery;
   sequence gaps; one error strategy per layer
   (`.claude/skills/low-latency-hpc-engineering/references/latency-budgets-and-tails.md`).
5. **Observability:** binary logging with formatting off the hot thread, per-thread counters,
   stage timestamps, histograms merged rather than averaged
   (`.claude/skills/cpp-profiling-observability/references/logging-and-telemetry.md`).
6. **Security:** the trust boundaries and where validation sits, so that no check has to be removed
   from the hot path later (`.claude/skills/cpp-security-hardening/SKILL.md`).
7. **Host:** CPU isolation, scheduling class, interrupt placement, power states: proposals for
   whoever runs the host, with the measurement that justifies each
   (`.claude/skills/cpp-os-kernel-tuning/SKILL.md`).
8. **Measurement:** the two points of each latency number, an open-loop load generator, percentiles
   to p99.99 and the maximum with sample counts, a soak run, and the regression gates in CI
   (`.claude/skills/cpp-profiling-observability/references/investigation-playbook.md`, part B).

Mark the one-way doors (threading model, wire format, public API and ABI, error strategy, ownership
across module boundaries). Let the user choose or override, then ask: "Shall I write the design
note?"

## Phase 3: the design note

- **Where:** `--output <path>`, else `docs/design/<kebab-name>.md`. Ask before creating `docs/` when
  the repo has none.
- **Contents:** forces and requirements; the budget table; a diagram (components, threads, queues,
  allocation domains, where failures are contained); the design per item of phase 2; the numbers;
  interface sketches with ownership in the types; trade-offs and what breaks at ten times the load;
  the measurement plan; open questions; assumptions with how to replace each.
- **Decisions:** one record per one-way door, from
  `.claude/skills/advanced-cpp-engineering/assets/adr-template.md`, next to the note.
- **Independent check:** before showing it, give the note to the `cpp-architect` agent (read-only)
  with the requirements and the budget, and fold its findings in or answer them in the note. Then
  run `.claude/skills/advanced-cpp-engineering/assets/design-review-checklist.md` yourself.

Show a short summary: the chosen design, the top risks, the open questions. Iterate until the user
approves. Then list the files written, say what to commit (run no git command), and append one line
to `.claude/progress.log`. Implementation is separate work (`/cpp-feature`, one slice at a time).
