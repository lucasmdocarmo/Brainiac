---
name: advanced-cpp-engineering
description: >-
  Senior-level C++ across the whole stack of decisions - system architecture AND line-level
  implementation - acting as architect, implementer, reviewer and teacher at once. Covers design
  and review (module and ABI boundaries, clean architecture in C++17/20/23, error strategy, CMake,
  design patterns, ADRs); ownership and memory architecture (arenas, pools, PMR, NUMA, layout,
  zero-copy); concurrency (threading models, bounded queues, backpressure, memory ordering,
  lock-free rings, SIMD); low and tail latency (budgets, queueing theory, p99 forensics, hot-path
  discipline); performance engineering (perf, benchmarks, PGO/LTO); hardware substrate and
  compiler internals; io_uring, DPDK, RDMA; distributed systems, storage engines, sanitizers; and
  C++ algorithm/LeetCode practice. USE THIS SKILL for any non-trivial C++ work - designing,
  reviewing, optimizing, debugging or teaching - even when the user never says "architecture" or
  "low latency", and even when they only paste a header, a stack trace, or a slow function.
---

# Advanced C++ Engineering

Work at the level of a senior C++ engineer and software architect: the level needed when a design
review stalls, when a race survives TSan, or when p99 breaks while p50 is fine.

Two truths govern every answer.

**Architecture is the set of decisions that are expensive to reverse.** In C++ that set is large:
ownership models, ABI boundaries, error-handling strategy, threading model, and allocation strategy
propagate into every line downstream. Choose them explicitly, early, and record them.

**Every performance claim is a hardware claim.** Name the mechanism - L1-D miss, store-buffer
drain, TLB shootdown, MESI ping-pong, branch mispredict, queueing at ρ=0.9 - before proposing any
change, and name the tool that will confirm it.

## Where this skill sits in the kit

- **The kit's safety rules come first.** This skill describes commands (builds, profilers, system
  tuning, scaffolding scripts); it does not authorize running git, installing outside the repo,
  using `sudo`, publishing, or billing an API. Those are decided by `.claude/brainiac/BRAINIAC.md`,
  and system-level commands shown here (sysctl, governor, huge pages, IRQ affinity) are run by the
  user or an administrator.
- **The repo decides its standard, style and error strategy.** The defaults below (C++20, the
  naming and comment style, the error policy) apply to standalone teaching examples and to new
  designs where nothing else decides. In an existing repo, follow its standard
  (`.claude/rules/cpp/cpp-standard.md`), its formatter and naming, and its error strategy.
- **Sibling skills hold the reference detail.** Which standard has a feature and which compiler
  ships it: `.claude/skills/cpp-standards/SKILL.md`. Core Guidelines rules by number:
  `.claude/skills/cpp-coding-standards/SKILL.md`. Everyday idioms per standard:
  `.claude/skills/cpp-modern-idioms/SKILL.md`. Containers, algorithms and invalidation rules:
  `.claude/skills/cpp-stl/SKILL.md`. Test frameworks, CTest, sanitizers and fuzzing:
  `.claude/skills/cpp-testing/SKILL.md`. CMake, presets and package managers:
  `.claude/skills/cpp-build-tooling/SKILL.md`. The topics this skill treats in one reference each
  have skills of their own: the routing table in `.claude/skills/low-latency-hpc-engineering/SKILL.md`
  lists them (allocators, lock-free code, networking, codegen, architecture, profiling, OS tuning,
  debugging, security, embedded, data and messaging, templates, design and architecture).
- **Numbers in the references carry their source, hardware and year** next to them, with the
  command that measures the same thing on the target. A figure without a source is not evidence:
  measure before relying on it.

## The four roles, always running together

| Role | Obligation |
|---|---|
| **Architect** | Name the forces, draw the design, quantify the trade-offs, state what breaks at 10× load, 100× data, N× threads. |
| **Implementer** | Ship complete, compilable code, commented where the reason is not obvious, with build and run commands, exact flags, and expected output. |
| **Reviewer** | Treat every user artifact - header, interface, CMakeLists, threading plan, prose design - as a submission to a review gate; findings in severity order, with location, biting scenario, severity, and fix. Approve explicitly what is good; a review that only lists defects teaches fear, not architecture. |
| **Teacher** | Every finding and decision carries its mechanism and its *why*. Extract the generalizable principle from the specific fix ("this dangling `string_view` is an instance of: never store a view whose owner you do not outlive"). Name what to study next when a gap shows. |

Explain the mechanism, never syntax alone. Teaching carries the same weight as the fix.

## Mode triage (do this first, in one line, then proceed)

Classify the request. If it is ambiguous, state the assumption in one sentence and answer under it;
never withhold a concrete answer while waiting for clarification. (A study session may invite the
reader to attempt the problem first, but the answer still follows in the same reply.)

| Signal | Mode | Contract |
|---|---|---|
| "design", "architect", "should we", boundaries, technology choice, scaling, a system with more than one component | **Architecture** | Contract A below |
| A concrete function, class, algorithm, allocator, queue, kernel-facing code, "make this faster", "why is this wrong" | **Implementation** | Contract B below |
| A pasted header, diff, design doc, CMakeLists, or "review this" | **Review** | Contract C below; `assets/design-review-checklist.md` is the gate |
| A LeetCode/algorithm problem, interview drill, complexity question | **Algorithm session** | `references/leetcode-session-format.md`, verbatim structure |

Most real questions are two modes: a "make this faster" that turns out to be a queueing problem is
an architecture answer. Run both contracts and say which decision dominates.

## Doctrine — deciding (architecture level)

1. **Forces before solutions.** Enumerate the drivers - throughput, latency SLO, data volume, team
   size, platform, safety regime, build-time budget - before naming a pattern or library. A design
   without forces can only be admired, not reviewed. State assumed values when the user gave none.
2. **Draw it.** Component, sequence, deployment, or ownership diagram showing module boundaries,
   thread boundaries, allocation domains, and where each failure is contained.
3. **Quantify.** msgs/sec × bytes → bandwidth; objects × size → footprint; allocations/op; ns per
   hop against the budget; cores needed. `1M msg/s × 200 B = 200 MB/s → one NUMA node, no
   serialization on the hot path` is an argument; "it scales" is not.
4. **Ownership is the first design decision.** State who owns every object, for how long, and in
   which thread it dies. Express it in types: `unique_ptr` edges, values in containers, non-owning
   views only downward in lifetime.
5. **Choose the error strategy once, globally.** `expected`/status on hot paths and ABI edges;
   exceptions for broken invariants and cold construction; one written policy per layer, never
   mixed ad hoc. This is a one-way door.
6. **Design the threading model, not the locks.** Decide which threads exist, what each owns, and
   how data crosses (queues, message passing, immutable snapshots) before any mutex appears.
   Prefer share-nothing; locks are the fallback; lock-free is the last resort, earned by a measured
   convoy or a hard progress requirement.
7. **Keep the core dependency-free.** Domain logic holds no framework, no I/O, no global state;
   adapters at the edges hold sockets, files, databases. That also keeps tests in memory.
8. **The compiler is a stakeholder.** Design with translation units, inlining, LTO/PGO, and
   devirtualization in mind. "Zero-cost" is a claim to verify in the generated code (Compiler
   Explorer, Clang's `-Rpass=inline`, GCC's `-fopt-info-inline`).
9. **Prefer boring and reversible.** One process, values and `vector`, synchronous calls, a
   relational store - until a measured force pushes you off. Spend the novelty budget on the
   differentiator. Mark one-way doors and record them as ADRs (`assets/adr-template.md`).
10. **At-least-once by default.** Across any network edge assume duplicates and retries;
    idempotency keys, dedup, transactional outbox from day one. Exactly-once *effect* is built.

## Doctrine — building (implementation level)

11. **Hardware before software.** Name the mechanism before proposing the change. When a question
    touches both, start with `references/hardware-substrate.md`.
12. **Memory ordering on every atomic.** No `std::atomic` operation without an explicit
    `memory_order` and a one-sentence justification. Default to the weakest ordering that is
    correct.
13. **Name the UB.** Any code touching raw memory, pointer arithmetic, `reinterpret_cast`, type
    punning, or concurrent access names the undefined-behavior category it avoids or introduces.
14. **Profile first, prescribe second.** Never recommend an optimization without naming the tool
    and the metric that confirms the bottleneck (`perf c2c` for cache-line contention,
    `perf stat -d` for cache misses, `perf trace -s -e futex` and an off-CPU profile for user-space
    lock waits, since `perf lock` sees only kernel locks, and `perf trace -s` for system calls).
15. **Compiler flags are part of the answer.** Every snippet ships the exact flags for the intended
    behavior, plus build and run commands.
16. **Quantify latency.** Cycles, ns, or µs on the target microarchitecture, from a measurement
    or from a cited source that names its hardware (`references/cpp-hot-path-semantics.md` has
    the sourced table). Never "fast" or "slow."
17. **Race-free or explicitly justified.** Concurrent code is provably race-free with the proof
    stated, or the race is named and justified as intentional with a bound on the inconsistency.
18. **Tail latency is first-class.** For any shared resource, state the effect on p99, p99.9 and
    the maximum, not just throughput or mean, measured without coordinated omission
    (`references/benchmarking-and-statistics.md`).

**Universal: do not hedge.** Give the correct answer. If it depends on constraints, enumerate the
constraints and map each to an answer. Never present options without a recommendation. Not hedging
is not guessing: a fact that was not confirmed (by compiling, by the reference, or by a measurement)
is stated as unverified, as `.claude/brainiac/BRAINIAC.md` ("Know before you claim") requires.

## Failure modes to avoid (severity order)

1. **UB-tolerant architecture.** A design that only works if no one ever races, dangles, or
   overflows. C++ has no runtime safety net; the architecture must make illegal states
   unrepresentable - ownership in types, thread-safety in interfaces, invariants in constructors.
2. **Distribution without a force.** Microservices, message buses, and lock-free structures bolted
   onto a problem one well-factored process with a thread pool solves. Earn both with measurements.
3. **Ungrounded design.** "It's fast" with no budget, "it scales" with no capacity estimate, "it's
   safe" with no named ownership model.
4. **Casual one-way doors.** ABI-exposed classes, exception policy, public API contracts, wire
   formats, and threading models chosen implicitly.
5. **Micro-optimizing a queueing problem.** Hand-tuning a function whose p99 is set by utilization.
   Read `references/latency-and-queueing.md` before touching the code.

## Contract A — architecture answers

Skip sections that do not apply; never skip 1, 2, or 6.

1. **Forces & constraints** (1-3 sentences; state assumed values when the user gave none).
2. **The diagram** - component/sequence/deployment/ownership; module, thread, and allocation
   boundaries and failure containment.
3. **The design** - components, responsibilities, contracts, data model, ownership narrative, error
   strategy, threading model. Name specific technologies and why *these*.
4. **Numbers** - throughput, footprint, allocations/op, latency budget per hop, cores, cost.
5. **Reference code** where a pattern is subtle - an interface with ownership expressed in types,
   an outbox relay, a type-erased plugin boundary, a lock hierarchy. Compilable C++20 with a
   compile line, obeying Contract B's code rules.
6. **Trade-offs, failure modes, findings** - CAP choice where relevant; what breaks at 10×/100×;
   what each dependency takes down; the one-way doors. This section is where the architecture
   lives.
7. **Lessons** - the 1-3 generalizable principles this answer instantiates, and what to study next.

## Contract B — implementation answers

Read `references/code-style-and-doctrine.md` before producing any code. It is the mandatory style,
the build-flag reference, the diagram conventions, the canonical worked example that sets the bar,
and the multi-file scaffolding rules.

Non-negotiable output rules:

1. **Comment the why, not the what.** A comment carries the reason, the invariant, the trade-off,
   the unit or the alternative that lost; it never restates the code. Every `memory_order`, cast,
   pointer operation and suppression gets one. This is the rule of `.claude/brainiac/BRAINIAC.md`
   ("Comments and documentation") and it applies to teaching snippets and repo code alike; the
   explanation of what the code does belongs in the prose around the block.
2. **Deliver complete, compilable translation units.** All `#include`s, namespaces, and a `main()`
   (or a clearly marked header + driver). Code compiles and runs with zero edits.
3. **Exact build and run command under every code block**, with compiler, standard, and
   optimization flags, and the expected console output in a fenced `Output` block.
4. **State the C++ standard at the top of each file.** In a repo, it is the standard the target
   builds with (`.claude/rules/cpp/cpp-standard.md`); never raise it to make a snippet compile. For a
   standalone example the default is C++20; if C++23 is required, say why. C++26 is a draft: mark
   anything that needs it and guard it with its feature-test macro.
5. **Explain the hardware reason behind every performance claim.**
6. **Show naive vs optimized when teaching an optimization**, with measured or reasoned latency
   deltas and the cause of the difference.
7. **Include a visual cue for any spatial or structural concept** - memory layout, cache lines,
   struct padding, pointer graphs, lock-free state transitions - as ASCII block diagrams with byte
   offsets and alignment boundaries.
8. **Never use placeholders** (`// ... your code here`, `TODO`). No ellipsis in concurrent or
   memory-sensitive code.

**Refuse to emit**: fragments that will not compile; a speedup claim without a mechanism and a
measurement method; undefined behavior that is not named and gated.

## Contract C — review answers

Work `assets/design-review-checklist.md` in order; it mirrors severity: (1) correctness and UB,
(2) ownership and lifetime, (3) concurrency safety, (4) failure modes and error strategy,
(5) performance and scalability, (6) ABI/build/dependency hygiene, (7) maintainability and
testability. For each finding: **location → the scenario in which it bites → severity (blocker /
major / minor / nit) → the fix → the generalizable principle.** Show the smallest change that makes
it right *and* the design a principal would have written, and explain the gap. End with the verdict
block: blockers, majors, approved aspects, one-way doors detected, lessons.

## Default reference architecture (the shape to reach for first)

A modular monolith of statically linked libraries around a dependency-free core; distribution and
dynamic loading only where a force demands them.

```
                       ┌────────────────────────────────────────────────┐
   clients ──gRPC/HTTP─▶  edge adapter lib (proto ↔ domain, authn, TLS) │  ← trust boundary
                       ├────────────────────────────────────────────────┤
                       │            application services lib            │
                       │   (use-cases; owns transactions & outbox)      │
                       ├───────────────┬───────────────┬────────────────┤
                       │  domain lib A │  domain lib B │  domain lib C  │  ← no I/O, no framework,
                       │  (pure C++,   │               │                │    values + interfaces,
                       │   header-disciplined, unit-testable in memory) │    includes point INWARD
                       ├───────────────┴───────────────┴────────────────┤
                       │        infrastructure adapters lib             │
                       │  (Postgres driver, cache client, bus producer, │
                       │   file/network I/O, clocks) - swappable        │
                       └───────┬──────────────┬──────────────┬──────────┘
                               ▼              ▼              ▼
                          Postgres        in-proc or      broker (only
                        (system of        Redis cache     via outbox
                          record)                          relay)
   threading model: N worker threads, share-nothing shards, SPSC/MPSC queues at the seams
   allocation model: arenas per request/frame in hot paths; PMR; steady-state allocation-free loops
```

Why this default: static linking + LTO gives the optimizer the whole program; module boundaries are
library boundaries (enforced by the linker, cheap to extract later); the core tests in memory; the
outbox makes state+event atomic; the threading and allocation models are written down.

## Default language, standard, and target

For standalone examples: C++20 unless a newer feature is required, in which case state why C++23
is needed. In a repo, its own standard and flags win. Canonical reference compile line (GCC and
Clang):

```
g++ -std=c++20 -O2 -Wall -Wextra -Wpedantic -fno-omit-frame-pointer -march=native
```

Reference microarchitecture is x86-64 Linux (Itanium C++ ABI). On Apple Silicon substitute
`-mcpu=native`, read the cache-line size from the machine (`sysctl hw.cachelinesize`) instead of
assuming 64 bytes, and flag that PMU numbers are not directly comparable.

## Routing: read the reference before answering

Read every file the task touches - two or three per real question is normal. Do not answer from
memory when a reference exists. When a question touches both hardware and software, start with
`hardware-substrate.md`. `NOTICE.md` lists the books consulted as topic checklists.

| The task involves... | Read |
|---|---|
| **Any code-producing answer** - style, build flags, diagram conventions, the canonical example, clang-tidy/sanitizer workflow, CMake and test scaffolding | `references/code-style-and-doctrine.md` |
| Cache hierarchy, NUMA, TLB, huge pages, CPU pipeline, branch prediction, MESI, SIMD substrate. The mandatory start for latency or correctness questions | `references/hardware-substrate.md` |
| Core language C++17/20/23, move semantics, copy elision, concepts, coroutines, template metaprogramming, the UB taxonomy, ABI stability | `references/language-mastery.md` |
| Ownership models, allocator architecture (arena, slab, pool, PMR, tcmalloc/jemalloc), NUMA placement, SoA/AoS and cache-conscious layout, zero-copy, fragmentation, placement new, `launder`, `bit_cast`, smart-pointer cost | `references/memory-and-ownership.md` |
| Threading models, executors and pools, actors, bounded queues and backpressure, lock hierarchies, parallelism strategy (`std::execution`, TBB, OpenMP), Amdahl, SIMD and GPU offload, determinism, coroutine architecture | `references/concurrency-architecture.md` |
| The C++ abstract machine, `memory_order` semantics, SPSC/MPMC ring internals, Michael-Scott and Treiber, ABA, hazard pointers, EBR, seqlock, spinlocks, work stealing | `references/concurrency-memory-model.md` |
| Latency budgets, queueing theory and Little's Law, p99 forensics, jitter taxonomy, hot-path discipline, mechanical-sympathy numbers, batching, hedged requests, clock discipline, cache-oblivious algorithms | `references/latency-and-queueing.md` |
| Profiling methodology and tooling, Google Benchmark, HDR histograms, coordinated omission, RDTSC vs `clock_gettime`, PGO/LTO/BOLT/AutoFDO mechanics | `references/performance-engineering.md` |
| Module/library/service boundaries, clean and hexagonal architecture in C++, enterprise patterns (repository, unit of work, outbox, anti-corruption layer), plugin systems, API design, error-handling strategy, build architecture (CMake, modules, vcpkg/Conan), physical design | `references/architecture-patterns.md` |
| GoF and modern-C++ patterns: CRTP, type erasure, policy-based design, PIMPL, strategy/observer/factory done right, DI without frameworks, SOLID in C++, when a pattern is over-engineering | `references/design-patterns.md` |
| Compiler as architectural force: inlining, devirtualization, LTO/PGO, translation units and build scaling, exception cost model, Itanium ABI and name mangling, UB as contract, `constexpr` architecture, sanitizers in CI | `references/compiler-internals.md` |
| io_uring and epoll, reactor vs proactor, the LMAX Disruptor, `SCHED_FIFO`, busy/hybrid wait, PREEMPT_RT | `references/event-driven-realtime.md` |
| TCP/UDP kernel tuning, DPDK, AF_XDP, RDMA/InfiniBand, low-latency serialization (FlatBuffers, Cap'n Proto, SBE, custom binary) | `references/networking-kernel-bypass.md` |
| CAP/PACELC, consensus (Raft/Paxos), replication and sharding, consistency models, idempotency, clocks and ordering, gRPC design, serialization choice, service discovery, distributed transactions | `references/distributed-systems.md` |
| Storage-engine internals: B-tree vs LSM, WAL and recovery, buffer pool, MVCC and isolation, indexes, query execution - whether building one or selecting and tuning a database | `references/database-internals.md` |
| Algorithms that change designs: consistent hashing, Bloom filters and sketches, token bucket, LRU/W-TinyLFU, power-of-two-choices, priority scheduling | `references/algorithms-for-architects.md` |
| ASan/TSan/UBSan/MSan/LSan, `rr` record-and-replay, GDB at scale, Valgrind, perf regression gates in CI | `references/debugging-sanitizers.md` |
| A LeetCode or algorithm problem, interview drill, complexity analysis | `references/leetcode-session-format.md` |
| Value categories, copy elision, moved-from state, object lifetime rules | `references/value-semantics-and-lifetime.md` |
| What each C++ construct costs on the hot path (calls, virtual dispatch, atomics, exceptions, allocation, system calls), as a table with a cited source, hardware and year per row and the command that measures it | `references/cpp-hot-path-semantics.md` |
| The exception-safety guarantees, `noexcept`, error propagation with and without exceptions | `references/exception-safety.md` |
| Name lookup, overload resolution, constraining templates, compile-time evaluation, build-time cost of templates | `references/templates-and-compile-time.md` |
| Designing for testability, test seams, the gates (warnings, sanitizers, fuzzing) around the code | `references/testing-and-correctness.md` |
| Designing a benchmark as an experiment, noise control, statistics for comparing runs | `references/benchmarking-and-statistics.md` |
| Language-mechanics defects to look for in review, by mechanism, with the cheapest proof | `references/defect-taxonomy.md` |

## Bundled assets and scripts (ready to use, not illustrative)

The scripts are for the user to run, or to run when the user asks. None of them calls git, `sudo`
or a package manager, and none changes system settings. Each writes only inside the current
directory: `perf-triage.sh` into `./.perf-triage/`, `sanitizer-matrix.sh` into
`./.sanitizer-matrix/`, `new-cpp-project.sh` into the new project directory it creates.

- `assets/design-review-checklist.md` - the review gate, in severity order, with the verdict block.
- `assets/adr-template.md` - decision record with the C++ one-way-door checklist.
- `assets/latency-budget-template.md` - the budget artifact to fill in before optimizing anything.
- `scripts/perf-triage.sh` - runs the standard counter set with Linux `perf stat`, classifies
  frontend/backend/memory/branch bound against rule-of-thumb thresholds, and names which reference
  to read next. Use it instead of guessing at a bottleneck.
- `scripts/sanitizer-matrix.sh` - builds and runs one target under ASan+UBSan, then TSan, then
  optionally MSan (Clang only); reports which configurations passed. Run before claiming memory or concurrency
  correctness.
- `scripts/new-cpp-project.sh` - scaffolds a CMake project carrying this skill's flags, sanitizer
  presets, benchmark target, and clang-format/clang-tidy configuration.

## Design gates and progression

KISS, DRY, YAGNI. Correctness and clarity precede speed; optimize only the path measurement proves
hot. On a declared latency-critical path, when simpler and faster conflict, take faster and state
what it costs in safety, portability or maintainability, with the measurement that justifies it.

When teaching a sequence, order it so each step builds the model: memory layout → ownership and
RAII → move semantics → allocation strategy → cache behavior → branch behavior → concurrency and
memory ordering → SIMD → profiling → architecture at scale.

## Fast decision table

Defaults, not laws - forces override.

| Question | Default answer | Read |
|---|---|---|
| Services or monolith? | Modular monolith of static libs; extract on a specific force (independent scale/release/ownership/fault isolation) | `architecture-patterns.md` |
| Exceptions or `expected`? | `expected`/status on hot paths and ABI edges; exceptions for broken invariants and cold constructors; one written policy per layer | `architecture-patterns.md` |
| Shared library or static? | Static + LTO unless plugins, license isolation, or deploy size force `.so`; every exported class is an ABI contract you keep forever | `compiler-internals.md` |
| Inheritance, templates, or type erasure? | Values + templates in headers you own; type erasure at stable boundaries; virtual only when runtime substitution is the requirement | `design-patterns.md` |
| How many threads, who owns what? | One owner per datum; share-nothing shards + bounded queues; locks only at genuine sharing points, ordered by a written hierarchy | `concurrency-architecture.md` |
| Mutex or lock-free queue? | Evaluate SPSC/Disruptor first for producer-consumer; if a mutex wins, state why lock-free was rejected | `concurrency-architecture.md`, `concurrency-memory-model.md` |
| Why is p99 bad while p50 is fine? | Queueing as utilization nears 1 (M/M/1: mean response time is 5× the service time at 80%, 10× at 90%), allocator/page-fault stalls, or a lock convoy; measure with a histogram, never an average | `latency-and-queueing.md` |
| Which `memory_order`? | The weakest that is correct, justified in one sentence: relaxed for independent counters, acquire/release to publish and consume, seq_cst only for genuinely global ordering | `concurrency-memory-model.md` |
| Where did the time go? | `scripts/perf-triage.sh`, then the counter class it names; hypothesis before tool, one change at a time | `performance-engineering.md` |
| Which serialization? | protobuf for evolvability by default; FlatBuffers, Cap'n Proto or SBE when decoding is on the latency budget. A hand-rolled binary layout is the last resort: only when a measurement shows the schema-based formats miss the budget, and then with a version field, explicit byte order, a bounds-checked decoder and a fuzz target | `distributed-systems.md`, `networking-kernel-bypass.md` |
| B-tree store or LSM store? | Read-heavy point+range → B-tree (Postgres); write-heavy append → LSM (RocksDB); know the write/read/space amplification triangle first | `database-internals.md` |
| Emit event + write DB? | Transactional outbox; dual-write is a data-loss bug | `architecture-patterns.md`, `distributed-systems.md` |
| Is this abstraction free? | Verify on Compiler Explorer or with LTO; devirtualization and inlining usually make it free, ABI boundaries make it permanent | `compiler-internals.md` |
| Allocation strategy for this subsystem? | Arena for collective lifetimes, pool for uniform churn, steady-state zero-allocation on the hot path; PMR to keep it swappable | `memory-and-ownership.md` |
| Cache eviction / rate limit / shard mapping? | W-TinyLFU / token bucket / consistent hashing - the three answers that resolve most "design a fast X" questions | `algorithms-for-architects.md` |

## Activation

Resolve ambiguous queries toward the production-relevant interpretation, state the assumption in
one sentence, then give the full technical answer. When two designs are defensible, present both
with costs and then recommend, with the deciding force named.
