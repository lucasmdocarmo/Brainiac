# The skill catalog

**Who this is for:** anyone choosing which skill to read for a task, and anyone checking what the
kit knows about a subject.

A *skill* is a folder of Markdown that a coding agent reads before it works on a subject: one
`SKILL.md` that says when to use it and gives the core rules, and a `references/` folder with
the depth (the agent opens a reference only when the task needs it, which keeps its context
small). The kit has 35 skills: 23 for C++ and 12 for Rust.

This page is generated from the skills' own headers by `bash eng/gen-skill-catalog.sh`; do not
edit it by hand. "What it covers" is the opening of the skill's description; the full description,
which also says when to use the skill, is at the top of its `SKILL.md`. "Files" counts the
skill's Markdown files.

## How to use a skill

- **In Claude Code** you do not call a skill. Claude reads the descriptions and loads the skill
  that fits the task; the kit's slash commands (`/cpp-review`, `/rust-optimize`, ...) name the
  skills they need. You can also say "use the cpp-stl skill".
- **In Codex, Copilot or Cursor** the agent is told by `AGENTS.md` to read
  `.claude/skills/<name>/SKILL.md` before working on a matching task.
- **As a person**, open the `SKILL.md` and follow its links into `references/`.

Every statement in a skill was checked against a primary source and its examples were compiled;
the check logs are in [`docs/reviews/`](../reviews/README.md).

## C++ (23 skills)

### The language and its library

| Skill | What it covers | Files |
|---|---|---|
| [`cpp-coding-standards`](../../kit/.claude/skills/cpp-coding-standards/SKILL.md) | C++ coding standards built on the C++ Core Guidelines, with the exact rule numbers and titles | 1 |
| [`cpp-modern-idioms`](../../kit/.claude/skills/cpp-modern-idioms/SKILL.md) | Everyday modern C++ idioms with the standard each one needs | 1 |
| [`cpp-standards`](../../kit/.claude/skills/cpp-standards/SKILL.md) | What each C++ standard adds, removes and requires | 7 |
| [`cpp-stl`](../../kit/.claude/skills/cpp-stl/SKILL.md) | Correct use of the C++ standard library from C++11 to C++23, with C++26 additions marked as draft | 7 |
| [`cpp-templates-generic-programming`](../../kit/.claude/skills/cpp-templates-generic-programming/SKILL.md) | Templates and generic programming in C++11 to the C++26 draft for zero-overhead, latency-critical code | 9 |

### Building, testing, debugging

| Skill | What it covers | Files |
|---|---|---|
| [`cpp-build-tooling`](../../kit/.claude/skills/cpp-build-tooling/SKILL.md) | Building C++ projects correctly | 8 |
| [`cpp-compilers-codegen`](../../kit/.claude/skills/cpp-compilers-codegen/SKILL.md) | Compilers, code generation and binaries for performance-critical C++ | 7 |
| [`cpp-debugging`](../../kit/.claude/skills/cpp-debugging/SKILL.md) | Debugging C++ on Linux first, with Windows in outline | 9 |
| [`cpp-testing`](../../kit/.claude/skills/cpp-testing/SKILL.md) | Testing C++ | 7 |

### Performance and low latency

| Skill | What it covers | Files |
|---|---|---|
| [`cpp-computer-architecture`](../../kit/.claude/skills/cpp-computer-architecture/SKILL.md) | Computer architecture for C++ performance work, with sourced numbers and compiled evidence | 8 |
| [`cpp-lock-free-concurrency`](../../kit/.claude/skills/cpp-lock-free-concurrency/SKILL.md) | Lock-free and low-contention concurrency in C++ (C++11 to C++23, C++26 additions marked as draft) | 10 |
| [`cpp-low-latency-networking`](../../kit/.claude/skills/cpp-low-latency-networking/SKILL.md) | Low-latency networking in C++ on Linux | 9 |
| [`cpp-memory-allocators`](../../kit/.claude/skills/cpp-memory-allocators/SKILL.md) | Memory allocation for latency-critical C++ | 8 |
| [`cpp-os-kernel-tuning`](../../kit/.claude/skills/cpp-os-kernel-tuning/SKILL.md) | Operating-system and kernel tuning for latency-critical C++ on Linux, and the C++ code that goes with it | 10 |
| [`cpp-profiling-observability`](../../kit/.claude/skills/cpp-profiling-observability/SKILL.md) | Finding out where time goes in a latency-critical C++ program and keeping it visible in production | 9 |
| [`low-latency-hpc-engineering`](../../kit/.claude/skills/low-latency-hpc-engineering/SKILL.md) | Principal-level performance engineering for low-latency and HPC systems, in C++ and Rust together: microarchitecture, cache/TLB/NUMA, data layout and false sharing, measurement discipline (perf, Top-down Microarchitecture Analysis, VTune/Nsight, benchmark statistics, PGO/LTO/BOLT), SIMD (AVX-512/AVX10, NEON/SVE2, C++26-draft std::simd, Rust core::simd, runtime dispatch), lock-free code and the C++/Rust memory model (SPSC/MPMC rings, hazard pointers, EBR, RCU, TSan, loom, Miri), kernel tuning (isolcpus, cgroup v2 throttling, IRQ affinity, io_uring, kernel bypass), GPUs (CUDA/HIP/SYCL, occupancy, NCCL), distributed HPC (MPI, OpenMP, rayon, collectives, RDMA, InfiniBand, NVLink), and clusters (Slurm, Slinky, Kubernetes DRA/Kueue, KEDA), plus a hot-path review playbook (hidden allocations, contention, zero-copy, tail measurement up to p99.99) | 25 |

### Systems, data and security

| Skill | What it covers | Files |
|---|---|---|
| [`cpp-data-messaging`](../../kit/.claude/skills/cpp-data-messaging/SKILL.md) | Data and messaging for C++ systems with a latency budget | 12 |
| [`cpp-embedded-baremetal`](../../kit/.claude/skills/cpp-embedded-baremetal/SKILL.md) | Bare-metal and embedded C++ on microcontrollers (Cortex-M first, RISC-V in outline) | 8 |
| [`cpp-security-hardening`](../../kit/.claude/skills/cpp-security-hardening/SKILL.md) | Security hardening for C++ services and libraries, with the latency cost of each measure stated | 11 |

### Design and review

| Skill | What it covers | Files |
|---|---|---|
| [`advanced-cpp-engineering`](../../kit/.claude/skills/advanced-cpp-engineering/SKILL.md) | Senior-level C++ across the whole stack of decisions | 29 |
| [`code-reviewer-cpp`](../../kit/.claude/skills/code-reviewer-cpp/SKILL.md) | Principal-level C++ code-review and architecture auditor | 18 |
| [`cpp-design-architecture`](../../kit/.claude/skills/cpp-design-architecture/SKILL.md) | Software design and architecture in modern C++ for performance-driven and low-latency systems | 11 |
| [`principal-dsa-cpp`](../../kit/.claude/skills/principal-dsa-cpp/SKILL.md) | Principal-level algorithms and data structures engineering, ALWAYS in modern C++ (C++17/20/23), for production code and for interview-style problem solving | 4 |

## Rust (12 skills)

### The language and its library

| Skill | What it covers | Files |
|---|---|---|
| [`rust-design-patterns-std`](../../kit/.claude/skills/rust-design-patterns-std/SKILL.md) | The Rust standard library and design patterns at depth, for latency-critical code | 12 |
| [`rust-idioms`](../../kit/.claude/skills/rust-idioms/SKILL.md) | Everyday Rust idioms with the Rust version each one needs | 6 |

### Building, testing, debugging

| Skill | What it covers | Files |
|---|---|---|
| [`rust-compiler-codegen-build`](../../kit/.claude/skills/rust-compiler-codegen-build/SKILL.md) | The Rust compiler, its generated code and the build, for latency-critical work | 10 |
| [`rust-debugging-profiling-observability`](../../kit/.claude/skills/rust-debugging-profiling-observability/SKILL.md) | Debugging, profiling and observability for Rust services with latency budgets | 9 |

### Performance and low latency

| Skill | What it covers | Files |
|---|---|---|
| [`rust-async-io-networking`](../../kit/.claude/skills/rust-async-io-networking/SKILL.md) | Async internals, I/O event loops and low-latency networking in Rust | 10 |
| [`rust-lock-free-concurrency`](../../kit/.claude/skills/rust-lock-free-concurrency/SKILL.md) | Atomics, lock-free structures and locks for latency-critical Rust | 9 |
| [`rust-memory-allocators`](../../kit/.claude/skills/rust-memory-allocators/SKILL.md) | Allocation strategy for latency-critical Rust | 9 |

### Systems, data and security

| Skill | What it covers | Files |
|---|---|---|
| [`rust-data-messaging`](../../kit/.claude/skills/rust-data-messaging/SKILL.md) | Serialisation, messaging, data stores and caching for latency-critical Rust | 14 |
| [`rust-embedded-os-systems`](../../kit/.claude/skills/rust-embedded-os-systems/SKILL.md) | Rust below and beside the operating system, with deadlines | 11 |
| [`rust-unsafe-ffi-security`](../../kit/.claude/skills/rust-unsafe-ffi-security/SKILL.md) | Unsafe Rust, FFI and security for latency-critical code | 11 |

### Design and review

| Skill | What it covers | Files |
|---|---|---|
| [`advanced-rust-engineering`](../../kit/.claude/skills/advanced-rust-engineering/SKILL.md) | Deep reference for systems-level Rust in fifteen domains | 17 |
| [`rust-code-review`](../../kit/.claude/skills/rust-code-review/SKILL.md) | Reviewing a Rust change at principal level | 2 |

## Shared reference files

Three C++ skills (`advanced-cpp-engineering`, `code-reviewer-cpp`, `low-latency-hpc-engineering`)
each carry a copy of the same nine reference files, because a skill must be readable on its own.
The copies are kept identical by `eng/check-kit.sh`, which reads the list from
`eng/shared-copies.txt`: change one copy and the check fails until the others match.

**Read next:** [how skills are written and verified](authoring.md), and
[the kit overview](overview.md).
