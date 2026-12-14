---
name: cpp-computer-architecture
description: Computer architecture for C++ performance work, with sourced numbers and compiled evidence - out-of-order pipelines, ports, latency against throughput, branch prediction, branchless code with the assembly that proves cmov, setcc or csel was selected and the cases where branchless loses, speculation mitigations and their cost; cache geometry and associativity, write policies, hardware and software prefetch, the store buffer and store-to-load forwarding, false and true sharing, TLB reach and page walks; the System V AMD64, Microsoft x64, AAPCS64 and RISC-V calling conventions and which C++ types travel in registers, name mangling, the libstdc++ dual ABI and ABI stability; reading x86-64, AArch64 and RISC-V assembly, inline asm, rdtsc, rdtscp, lfence, pause and invariant TSC; SIMD in depth (SSE2 to AVX-512 and its frequency behaviour, AVX10, NEON, SVE, RISC-V V, std::simd, Highway, xsimd, EVE, masking, tails, alignment, run-time dispatch, reading the vectoriser's report); thread affinity, hyper-thread siblings and hybrid P and E cores; honest microbenchmarking with Google Benchmark, perf stat and llvm-mca. Use when a hot path is limited by the hardware and you need to know which resource, when reading or justifying generated assembly, when designing an interface that crosses an ABI boundary, when writing or reviewing intrinsics or dispatch code, when placing threads, or when a benchmark result needs an explanation in cycles and counters.
---

# Computer architecture for C++ engineers

This skill is the layer between the C++ source and the machine: what the core does with the
instructions, what each structure in it costs when it runs out, and how to see all of it. Its
method is the same in every file: state the mechanism, give the number with its source and the core
it holds for, show the command that reads the real value on the target, and show compiled code.

Every statement was checked against primary sources on 2026-11-26, and the riskiest again on
2026-11-30; each reference file lists them.
Hardware numbers come from Intel's *Optimization Reference Manual* (248966-051US, October 2026),
Agner Fog's microarchitecture guide (2026-05-23), AMD's Hot Chips 2024 presentation of Zen 5 and
uops.info, and each carries its core. AMD's and Arm's own documentation sites could not be fetched;
what is said about their cores comes from the sources named next to it. Twenty example programs
and functions are in the reference files: the x86-64 programs were compiled without warnings on GCC
16.2, Clang 23.1 (with libstdc++ 15 and with libc++ 23) and MSVC 19.51 and run, and run again under
ASan and UBSan on GCC and Clang; the AArch64 and RISC-V code was compiled with GCC 16.2 and
Clang 23.1 for those targets and not run. Assembly and tool output shown in the files is real output
of those compilers. Timings printed by the examples are illustrations from shared hosts, labelled
as such: take your own on the target.

Find the standard the target builds with first (`.claude/skills/cpp-standards/SKILL.md`), and the
rules about measuring before changing (`.claude/rules/cpp/performance.md`).

## Reference files

| File | Read it for |
|---|---|
| `references/pipeline-and-branches.md` | hazards and how an out-of-order core removes them; widths and buffer sizes of current cores; latency against throughput with instruction costs; dependency chains and `llvm-mca`; branch prediction and misprediction penalties; five branchless shapes with the emitted assembly on x86-64, AArch64 and RISC-V; when branchless loses; `[[likely]]`, `__builtin_unpredictable`; Spectre mitigations (retpoline, IBRS, IBPB, STIBP), how to see them and where they cost |
| `references/memory-hierarchy.md` | cache levels, sets and ways, aliasing and splits; write-back, read for ownership, non-temporal stores; independent against dependent misses with a pointer-chase latency probe; hardware prefetchers and what each needs; software prefetch and an honest example where it does not help; store buffer and store-to-load forwarding; false and true sharing with `perf c2c`; TLB entries, reach and page walks; the table of numbers with the command to read each on the target |
| `references/abi-and-calling-conventions.md` | the four calling conventions side by side; which C++ types pass in registers (measured on four targets) and what that means for `span`, `string_view`, `unique_ptr`, small structs and return values; Itanium and MSVC name mangling; the libstdc++ dual ABI; what breaks a C++ ABI and how to keep one stable |
| `references/reading-assembly.md` | getting a listing; x86-64, AArch64 and RISC-V registers, syntax and idioms; what to look for in a hot loop; extended inline asm on GCC and Clang and its absence in MSVC for x64; `rdtsc`, `rdtscp`, `lfence`, serialising instructions, invariant TSC, with a fenced TSC timer; `pause` and its cost per core |
| `references/simd.md` | instruction sets and how to detect them; x86 intrinsics with a complete SSE2, AVX2 and AVX-512 kernel; tails, masks, alignment; run-time dispatch four ways (`__builtin_cpu_supports`, `target_clones`, Highway, per-level builds); AVX-512 frequency behaviour by generation; AVX10; NEON, SVE and RISC-V V functions; `std::simd` (C++26) and `std::experimental::simd`; Highway, xsimd, EVE; reading the vectoriser's report |
| `references/thread-placement.md` | reading the topology (`lscpu`, sysfs, hwloc); `sched_setaffinity` and `pthread_setaffinity_np` with their inheritance rules, the Windows call; hyper-thread siblings; hybrid P and E cores and what they do to latency; a placement plan |
| `references/microbenchmarking.md` | what a microbenchmark can claim; the effects that corrupt it and their controls; Google Benchmark with `DoNotOptimize` and `ClobberMemory`; explaining a result with `perf stat`; `llvm-mca`; nanoBench and uarch-bench in outline; how to report |

Related kit content that this skill builds on and does not repeat:
`.claude/skills/low-latency-hpc-engineering/references/computer-architecture.md` (the pipeline
overview, the latency ladder, coherence, the table of server parts),
`.claude/skills/low-latency-hpc-engineering/references/memory-and-cache.md` (data layout),
`.claude/skills/low-latency-hpc-engineering/references/simd-and-vectorization.md` (when to vectorise,
portable libraries, reassociation), `.claude/skills/cpp-memory-allocators/references/os-memory.md`
(huge pages, NUMA policy), `.claude/skills/cpp-lock-free-concurrency/SKILL.md` (atomics and memory
ordering).

## 1. The model in one page

A core is a set of finite resources. Performance work is finding the one a hot path exhausts.

| Resource | You exhaust it by | You see it as | First file to read |
|---|---|---|---|
| Pipeline width | simply having many instructions per unit of work | high instructions per element; `perf stat --topdown` shows mostly "retiring" | `references/pipeline-and-branches.md` |
| Dependency chain | each step needing the previous result (an accumulator, a pointer chase, a division) | low instructions per cycle with few misses; `llvm-mca` total cycles far above block throughput | `references/pipeline-and-branches.md` |
| Branch predictor | branching on data with no pattern; one call site with many targets | `branch-misses`; "bad speculation" | `references/pipeline-and-branches.md` |
| Cache capacity and associativity | a working set larger than a level; power-of-two strides | cache-miss counters by level | `references/memory-hierarchy.md` |
| Memory-level parallelism | dependent misses | time per element near the DRAM latency | `references/memory-hierarchy.md` |
| Store forwarding | narrow writes then a wide read; values passed through memory | `ld_blocks.store_forward` (Intel) | `references/memory-hierarchy.md`, `references/abi-and-calling-conventions.md` |
| Line ownership | two cores writing one line | HITM records in `perf c2c` | `references/memory-hierarchy.md` |
| TLB reach | a working set beyond entries times page size | `dTLB-load-misses` | `references/memory-hierarchy.md` |
| Registers at a call | arguments the ABI sends through memory | loads and stores around a non-inlined call | `references/abi-and-calling-conventions.md` |
| Vector units and the clock | scalar code where lanes were possible; wide vectors on a core that slows down for them | scalar instructions in the listing; achieved frequency | `references/simd.md` |
| The core itself | a busy sibling thread, a migration, an efficiency core | bimodal latency; `perf stat --per-core` | `references/thread-placement.md` |

## 2. Working order

1. **Measure the symptom** on an optimised build with the product's flags: time and its
   distribution, then counters (`perf stat -d`, `--topdown`).
2. **Name the resource** from the table above. One hypothesis, with the counter that would confirm
   it.
3. **Read the assembly** of the hot function from the shipping configuration. Most surprises are
   visible there: a call that was not inlined, a branch on data, a value living on the stack, a
   scalar loop.
4. **Change one thing**, preferring the change that removes work (layout, algorithm, an interface
   that keeps values in registers) over the one that hides it (a prefetch, a hint).
5. **Confirm with the same counter** and with the latency distribution up to p99.99 and the
   maximum. If the time moved and the counter did not, the explanation is wrong.
6. **Record** the core, the compiler, the flags, the numbers and the method next to the change.

## 3. Rules

### Pipeline and branches

- **A loop-carried dependency sets the floor**, whatever the width of the core. Split
  accumulators in the source; the compiler will not reorder floating-point additions for you.
- **A division costs up to tens of cycles** (9 to 90 for a 64-bit `div`, by core; uops.info).
  Divide by constants, or multiply by a precomputed reciprocal.
- **A misprediction costs 15 to 25 cycles** on current x86 cores. Replace a branch only when
  `perf` attributes misses to it.
- **A ternary operator is a request, not a guarantee.** GCC 16.2 emitted `cmov` for a binary
  search step and Clang 23.1 emitted a branch for the same line; `__builtin_unpredictable` (Clang)
  restored the conditional move. Check the assembly on every compiler, and again after upgrades.
- **Branchless is slower when the branch was predictable**, when one side is expensive, and when
  it turns independent loads into a dependent chain. Measure both on predictable and on random
  data.
- **`[[likely]]` changes code layout, not the predictor.** Use it from a profile, not a guess.
- **Mitigation settings belong to the machine's owner.** Read them
  (`/sys/devices/system/cpu/vulnerabilities/`), measure their cost, and keep system calls and
  context switches off the hot path so that the setting does not matter.

### Memory

- **Independent misses overlap; dependent misses queue.** The fix for a pointer chase is a
  different data structure, then batching, and only then a prefetch.
- **Do not add a software prefetch to a loop the hardware already handles**: sequential or
  constant-stride access, or independent loads with a small body. Keep each prefetch with its
  measurement and its distance.
- **Pad what is written from different threads to its own line; pad nothing else.** Prove false
  sharing with `perf c2c`, on different cores, not on two hyper-threads of one core.
- **Avoid a wide read right after narrow writes** to the same bytes, and keep hot scalars in
  locals: a blocked store forward costs about 11 to 13 cycles.
- **Never hard-code the line size, the page size or the cache sizes** without a check against the
  values read at run time.

### ABI

- **Outside Windows, a trivially copyable type of up to 16 bytes travels in registers**; larger
  ones (except an AArch64 homogeneous floating-point aggregate of up to four members) and any type
  with a non-trivial copy, move or destructor go through memory. On Windows x64 the limit is 8
  bytes and the size must be 1, 2, 4 or 8.
- **Pass `std::span` and `std::string_view` by value.** Pass owners by reference, or by value
  when ownership moves, knowing that `std::unique_ptr` by value is passed through memory at a
  non-inlined call.
- **Keep small wrapper types trivial** (all special members defaulted) and assert it.
- **One standard library, one `_GLIBCXX_USE_CXX11_ABI`, one set of layout-affecting flags per
  program.** A mismatch that changes a symbol is a link error; one that changes only a layout is
  silent.
- **Put stable ABIs at coarse boundaries**; hot code is compiled with its callers.

### Assembly and timing

- **Read the listing of the shipping build**, in Intel syntax, with the calling convention at hand.
- **Prefer intrinsics and built-ins to inline assembly.** MSVC has no inline assembler for x64 or
  ARM64. An inline-asm statement with a missing clobber is a latent miscompile.
- **`steady_clock` first.** Raw TSC only with the invariant-TSC check, calibration, fences and a
  fallback; TSC ticks are time, not core cycles.
- **Bound spin loops by time, not by iterations**: one `pause` is 9 cycles on Haswell, about 140
  on Skylake and 65 on Zen 2 to Zen 5.

### SIMD

- **Baseline plus dispatch, or one binary per level**; never `-march=native` in a binary that
  leaves the build machine. Detection includes operating-system support.
- **Dispatch per buffer, not per element.**
- **Handle the tail without reading past the end**, and test every tail length against a scalar
  reference.
- **On Intel cores with frequency licences, measure the tail latency of the code after a 512-bit
  burst**, not only the kernel's throughput. On Zen 4 512-bit code runs on 256-bit units; on Zen 5
  desktop and server parts the data path is 512 bits wide.
- **A vectoriser report that says "vectorized" does not prove the dependency chain is gone.** For
  a floating-point reduction, read the assembly.
- **`std::simd` is C++26 and exists in GCC 16 only**: guard it, and keep it out of interfaces.

### Placement and measurement

- **Read the topology; never assume the numbering.** Pin from inside the thread, before it
  allocates; the mask is inherited by threads created afterwards.
- **A critical thread gets a core, not a hardware thread**: keep its sibling idle.
- **On hybrid CPUs pin critical threads and benchmarks to P-cores read from sysfs**, and state
  that this goes against Intel's general advice for ordinary applications.
- **A microbenchmark describes the warm steady state.** Per-event code is measured in place, with
  percentiles.
- **Explain every result with a counter** that moved the way the explanation predicts.

## 4. Common mistakes

| Mistake | What goes wrong | Correct form |
|---|---|---|
| assuming `a < b ? x : y` compiles to a conditional move | the compiler may emit a branch, and may change its mind between versions | read the assembly; on Clang, `__builtin_unpredictable` for a condition known to have no pattern |
| replacing every branch with arithmetic | predictable branches become dependency chains; both sides are always computed | replace only branches that `perf` shows mispredicting |
| `if (x) [[likely]]` to "help the predictor" | it moves code; a wrong hint moves the hot path out of line | use a profile, or no hint |
| a spin loop of `n` iterations with `pause` | waits 15 times longer on Skylake than on Haswell | a deadline in time |
| `rdtsc` without fences around a short region | the read overlaps the code being measured | `lfence; rdtsc` before, `rdtscp; lfence` after; subtract the empty interval |
| treating TSC ticks as cycles | the TSC runs at a fixed rate while the core's clock changes | TSC for time, `perf` for cycles |
| `__builtin_prefetch(node->next)` in a list walk | the address is known only when the node arrives: no lead time | a contiguous layout, or batching |
| a prefetch in a loop of independent loads | the window already issued those misses; the prefetch only adds instructions | remove it; measure |
| demonstrating false sharing on two hyper-threads of one core | they share the first-level cache: no line moves | two different cores; `perf c2c` |
| `alignas(64)` on every struct | memory grows, cache holds fewer objects | pad only objects written from different threads |
| writing four `uint16_t` fields and reading them back as one `uint64_t` | the load cannot be forwarded from the store buffer | build the wide value in a register, store once |
| a 24-byte struct by value across a hot non-inlined call | copied through the stack at every call | `const&`, or shrink it to 16 bytes |
| adding a destructor to a pointer-sized wrapper | on Itanium-ABI targets it stops being passed in a register | keep it trivial; assert `is_trivially_copyable` and `is_trivially_destructible` |
| linking objects built with different `_GLIBCXX_USE_CXX11_ABI` | link errors mentioning `__cxx11`, or silent layout mismatch through a class member | one value for the whole program |
| `#include <avx2intrin.h>` | "Never use <avx2intrin.h> directly" | `#include <immintrin.h>` |
| testing only the AVX2 CPUID bit | the operating system may not save the wider registers | `__builtin_cpu_supports`, or `IsProcessorFeaturePresent` |
| `__builtin_cpu_supports` inside an ifunc resolver without `__builtin_cpu_init()` | the detection data is not initialised yet | call `__builtin_cpu_init()` first, as GCC's manual shows |
| `float* __attribute__((aligned(32))) p` | aligns the pointer variable, not the data | `std::assume_aligned<32>(p)` (C++20) on storage that really is aligned |
| an unmasked vector load across the end of a buffer | may fault at a page boundary | a masked load, a scalar tail, or owned padding |
| assuming an Arm server has 256-bit or wider SVE | Neoverse V2 implements 128-bit SVE2; Apple's M4 has no SVE | query the length; write length-agnostic code |
| `rdcycle` from user space on RISC-V Linux | illegal instruction with the default `perf_user_access` | `rdtime`, or `perf` |
| pinning the main thread, then creating workers | every worker inherits the single-CPU mask | pin each thread from inside itself |
| "CPUs 0 and 1 are two cores" | they may be siblings of one core | read `topology/core_cpus_list` |
| a benchmark whose loop body was optimised away | measures an empty loop | `DoNotOptimize` on inputs and a named result; check the assembly |
| one benchmark input, reused | the predictor memorises it | large or varied inputs; predictable and random cases |

## 5. Evidence to keep with a change

| Claim | Evidence |
|---|---|
| "The loop is limited by a dependency chain" | `llvm-mca` timeline, or cycles per element near the instruction's latency with instructions per cycle low and no misses |
| "The branch mispredicts" | `perf stat -e branches,branch-misses` and `perf annotate` on the function |
| "The branchless form is emitted" | the disassembly of the function on each compiler in use |
| "It is false sharing" | `perf c2c report` showing two offsets of one line written by different threads |
| "It is TLB misses" | `perf stat -d -d`, and the same run on huge pages |
| "The argument travels in registers" | the assembly of the call site on each target ABI |
| "The kernel is vectorised with the intended width" | the listing, and the dispatch decision logged at start-up |
| "512-bit code does not hurt the tail" | the latency distribution of the surrounding code, both builds, on the production CPU |
| "The thread has its core" | the topology read at start-up, the mask, and `perf stat --per-core -a` |
| "It is faster" | repetitions with spread, the counters that explain it, and the latency percentiles of the real path |

## 6. Trade-offs to state

- **Portability.** Every number here belongs to one core. Code tuned to one microarchitecture
  (a prefetch distance, a vector width, a block size) can be slower on the next; keep the
  measurement so that it can be repeated.
- **Maintainability.** Branchless arithmetic, intrinsics and inline assembly are harder to review
  than the plain code they replace, and each needs a test against the plain version.
- **Safety.** `__restrict__`, `std::assume_aligned`, unmasked loads at buffer ends and hand-written
  clobber lists are promises the compiler cannot check; a wrong one is undefined behaviour or a
  miscompile, not a slowdown.
- **Compiler dependence.** Code generation changes between compilers and versions (the binary
  search example). Evidence taken once goes stale; put the check in a test where it matters.
- **Machine-wide settings** (SMT, mitigations, frequency governor, isolation) are the
  administrator's: this skill describes and measures them, and never changes them.
- **Reach.** Linux is the primary platform for the tools; Windows calls are given where they were
  checked; macOS was not examined beyond Apple's arm64 ABI document.

## Related skills

- `.claude/skills/low-latency-hpc-engineering/SKILL.md`: the performance method, data layout, profiling and kernel tuning.
- `.claude/skills/cpp-memory-allocators/SKILL.md`: where memory comes from; huge pages and NUMA policy.
- `.claude/skills/cpp-lock-free-concurrency/SKILL.md`: atomics, memory ordering, queues.
- `.claude/skills/cpp-low-latency-networking/SKILL.md`: the network path and its system calls.
- `.claude/skills/cpp-os-kernel-tuning/SKILL.md`: core isolation, interrupts, scheduling policy and frequency settings.
- `.claude/skills/cpp-compilers-codegen/SKILL.md`: listings, optimisation reports and code generation flags.
- `.claude/skills/cpp-standards/SKILL.md`: which standard and library version has a feature.
- `.claude/skills/cpp-testing/SKILL.md`: sanitizer builds and test structure.
