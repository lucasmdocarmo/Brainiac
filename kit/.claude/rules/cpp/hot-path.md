---
paths:
  - "**/*.{cpp,cc,cxx,c++,cppm,ixx,c,h,hh,hpp,hxx,h++,ipp,inl,tpp}"
  - "**/CMakeLists.txt"
  - "**/*.cmake"
  - "**/CMakePresets.json"
description: >
  C++ hot paths in latency-critical code: no allocation, system call, blocking lock or unbounded
  work in the steady state; data laid out for the cache; dispatch and branches the hardware
  predicts; tail latency measured, not averages. Applies with performance.md, never instead of
  correctness or the safety rules.
---

# Hot-Path Rules

A **hot path** is code whose latency or throughput is a stated requirement (a p99 target, a
per-message budget), or that a profile shows dominates the time. The repo may mark it (a directory, a
comment, a benchmark); if it does not, ask or measure before treating code as hot. These rules add to
`performance.md`: measure first, keep it correct, and never trade a safety rule for speed. Depth:
`.claude/skills/code-reviewer-cpp/references/hot-path-review.md`, and the skills
`.claude/skills/cpp-memory-allocators/SKILL.md`, `.claude/skills/cpp-lock-free-concurrency/SKILL.md`,
`.claude/skills/cpp-computer-architecture/SKILL.md`, `.claude/skills/cpp-profiling-observability/SKILL.md`
and `.claude/skills/cpp-os-kernel-tuning/SKILL.md`.

## Nothing that waits or allocates in the steady state

- **DON'T** allocate on the hot path once it has warmed up: no `new` or `malloc`, no container growth
  past its reserved capacity, no `std::string` longer than its small-string buffer, no
  `std::function` whose callable does not fit its in-place buffer, no throwing in normal flow.
  Rationale: An allocation can take a lock, touch a page for the first time and fault, or return memory
  to the system; its time has no upper bound. The buffer sizes differ per standard library
  (`hot-path-review.md` has the measured values). Prove it with a counting `operator new` in a test
  (`.claude/skills/cpp-memory-allocators/SKILL.md`).

- **DON'T** copy a `std::shared_ptr` per message; pass a reference or a raw pointer whose lifetime is
  known.
  Rationale: Each copy and destruction is an atomic read-modify-write on a count that other threads may
  share, so the cache line moves between cores.

- **DON'T** make a system call on the hot path: no logging that writes, no blocking socket or file
  call, no `sleep`, no lock that can put the thread to sleep. Hand work to another thread through a
  bounded single-producer queue, and log with a logger that only copies the arguments on the hot thread.
  Rationale: A system call costs a kernel transition, and a blocking one adds the scheduler's delay,
  which is where the tail comes from. Count them with `strace -c` or `perf trace -s`.

- **DON'T** take a lock that can be contended for an unbounded time on the hot path. Partition the data
  per thread, or use a single-producer single-consumer queue with a proof of correctness (CP.100).
  Rationale: The waiter's latency is the holder's critical section plus a futex sleep and wake-up.

- **DO** pre-allocate and pre-fault at start-up: reserve containers, size pools for the peak, touch
  the memory once, and lock it (`mlockall`) where the repo's deployment allows.
  Rationale: First-touch page faults and lazy growth then happen before the first message, not during it.

## Data the cache can serve

- **DO** keep hot data contiguous and compact: arrays over node-based containers, hot fields separate
  from cold ones, structure of arrays when a loop reads one field of many objects.
  Rationale: A cache line holds 64 bytes on current x86-64 parts; every line the loop does not need is
  memory traffic it waits for. `perf stat -d` shows the miss rates.

- **DO** put data written by different threads on different cache lines (`alignas` of the target's line
  size, stated in a comment), and check with `perf c2c`.
  Rationale: Two counters on one line make every write invalidate the other core's copy (false
  sharing). `std::hardware_destructive_interference_size` (C++17) can change with compiler and flags,
  and GCC warns when it is used in a header (`-Winterference-size`).

## Dispatch and branches

- **DON'T** call through `virtual`, `std::function` or a function pointer in a tight loop when the
  set of targets is known at compile time; use a template, `std::variant` with `std::visit`, or a
  `final` class. Measure the change.
  Rationale: An indirect call blocks inlining and needs the indirect-branch predictor; a direct call
  can be inlined and vectorised.

- **DON'T** add `[[likely]]`, `__builtin_expect`, branchless rewrites or manual prefetching without
  a measurement on the target hardware (`performance.md`).
  Rationale: Each can make the code slower; the compiler's output and `perf stat` decide.

## Measure the tail

- **DO** report p50, p99, p99.9, p99.99 and the maximum, from enough samples to support the highest
  percentile, with an open-loop load or a coordinated-omission correction (HdrHistogram).
  Rationale: The mean hides the slow requests that users and SLOs see; a closed-loop load generator
  stops sending while the system is slow and so under-reports exactly those.

- **DO** prove a hot-path change with before and after numbers from the same machine, build and input,
  plus the counters that explain them (`perf stat -e cycles,instructions,cache-misses,branch-misses`).
  Rationale: A gain without a mechanism is often noise or a layout accident.

- **DON'T** change kernel, CPU-isolation, frequency or interrupt settings from the code or a script.
  Propose them to the user with the measurement (`.claude/skills/cpp-os-kernel-tuning/SKILL.md`).
  Rationale: They are machine-wide and belong to whoever runs the host.
