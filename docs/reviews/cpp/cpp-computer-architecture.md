# Log: skill `cpp-computer-architecture` (new)

Written 2026-11-26 and 2026-11-27. Files: `kit/.claude/skills/cpp-computer-architecture/SKILL.md`,
`NOTICE.md` and seven files under `references/`. Scope: master guideline item 8, the assembly part of
the skill pack, and "Cache and memory access" and "Branching and dispatch" of Part IV.

## 1. How it was checked

- Pages were fetched with `curl` and read as text; PDFs were converted with `pdftotext -layout`.
  The Intel manual, Agner Fog's guide, AMD's Hot Chips slides, the AVX10.2 specification and the
  uops.info pages that an earlier agent had used were downloaded again for this skill.
- Examples were compiled and run through the Compiler Explorer API:

  | Name | Compiler | Flags |
  |---|---|---|
  | gcc | GCC 16.2 (`g162`, libstdc++ 16) | `-std=c++NN -Wall -Wextra -Wpedantic -Werror -O2 -pthread` |
  | clang | Clang 23.1 (`clang2310`, libstdc++ 15) | the same |
  | libcxx | Clang 23.1 with libc++ 23 | the same, `-stdlib=libc++` |
  | msvc | MSVC 19.51 (`vcpp_v19_51_VS18_6_x64`) | `/std:c++NN` (`c++latest` above C++20) `/W4 /WX /permissive- /EHsc /O2` |
  | san | GCC 16.2 and Clang 23.1 | `-O1 -g -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer` |
  | arm64 | ARM64 GCC 16.2 (`arm64g1620`), armv8-a Clang 23.1 (`armv8-clang2310`) | as gcc; `-march=armv8.2-a+sve` for the SVE function; compile only |
  | rv64 | RISC-V 64 GCC 16.2 (`rv64-gcc1620`), Clang 23.1 (`rv64-clang2310`) | as gcc; `-march=rv64gcv` for the vector function; compile only |

  Compiler Explorer executes x86-64 programs built with GCC, Clang and MSVC; it does not execute
  the AArch64 and RISC-V builds.
- The published `cpp` blocks were extracted from the finished markdown files and compiled again
  (script `test.js` in the task's scratch folder), so what is in the kit is what was compiled.
- Assembly excerpts, vectoriser messages, mangled names and `llvm-mca` output in the files are
  output captured from those compilers and from Compiler Explorer's `llvm-mca` tool
  (`-mcpu=skylake -iterations=100`), shortened and annotated.
- Shell commands (`perf`, `lscpu`, `numactl`, `taskset`, `objdump`, `hwloc-bind`, Google Benchmark
  flags) were not executed; options were checked against the man page or manual named in the file
  and are marked "not executed here".

## 2. Examples: 20 blocks

"ran" means compiled without diagnostics and exit code 0. Results are from the final pass over the
published files (section 6 lists the one defect that the first pass found). The "san" column is
the ASan and UBSan run on GCC 16.2 and Clang 23.1.

| File | Block | Std | gcc, clang, libcxx | msvc | san (gcc, clang) | Other targets |
|---|---|---|---|---|---|---|
| pipeline-and-branches.md | dependency chains (one and four accumulators) | 20 | ran | ran | ran | |
| pipeline-and-branches.md | five branchless shapes | 20 | ran | ran | ran | assembly of `select_smaller` and of the search loop also taken on arm64 and rv64 |
| memory-hierarchy.md | cache geometry reader | 17 | ran | ran (compile-time constants only) | ran | |
| memory-hierarchy.md | pointer-chase latency probe | 20 | ran | ran | ran | |
| memory-hierarchy.md | software prefetch on indirect loads | 20 | ran | ran | ran | |
| memory-hierarchy.md | false sharing | 20 | ran | ran | ran | |
| abi-and-calling-conventions.md | argument and result passing | 20 | ran | ran | ran | assembly taken on arm64 (GCC) and rv64 (GCC) |
| abi-and-calling-conventions.md | mangling declarations (no `main`) | 20 | compiled | compiled | not applicable | symbols also taken with `-D_GLIBCXX_USE_CXX11_ABI=0` and with libc++ |
| reading-assembly.md | raw counter and spin hint, three architectures | 17 | ran | ran | ran | compiled on arm64 (GCC, Clang) and rv64 (GCC, Clang) |
| reading-assembly.md | fenced TSC timer | 20 | ran | ran | ran | |
| simd.md | byte count: scalar, SSE2, AVX2, AVX-512BW with dispatch | 20 | ran (selected `avx512bw` or `avx2` by host) | ran (selected `avx2`) | ran | |
| simd.md | `target_clones` | 20 | ran | ran (attribute compiled out) | ran | |
| simd.md | Highway dynamic dispatch | 17 | gcc and clang ran against Highway trunk (`-I.`); libcxx not tried | not compiled | ran | |
| simd.md | NEON | 17 | not applicable | not applicable | not applicable | compiled on arm64 (GCC, Clang) |
| simd.md | SVE | 17 | not applicable | not applicable | not applicable | compiled on arm64 (GCC, Clang) with `+sve` |
| simd.md | RISC-V V | 17 | not applicable | not applicable | not applicable | compiled on rv64 (GCC, Clang) with `rv64gcv` |
| simd.md | `std::simd` (C++26) | 26 | gcc ran the real program (4 lanes; 8 with `-march=x86-64-v3`); clang and libcxx ran the fallback `main` | ran the fallback `main` | ran | |
| simd.md | `std::experimental::simd` | 17 | gcc and clang ran (4 lanes); libcxx ran the fallback `main` | ran the fallback `main` | ran | compiled on arm64 and rv64 (GCC) |
| thread-placement.md | affinity and topology | 20 | ran | ran (Windows branch) | ran | |
| microbenchmarking.md | Google Benchmark | 17 | gcc and clang ran against Google Benchmark trunk | not compiled | not run | |

Additional compilations that are not published as examples:

- `__builtin_speculation_safe_value`: accepted by GCC 16.2, rejected by Clang 23.1 ("use of
  undeclared identifier"). The text says so.
- `__builtin_expect_with_probability`: accepted by both.
- `#include <avx2intrin.h>`: rejected by GCC 16.2 and Clang 23.1 with the message quoted in the
  skill.
- Macros predefined by GCC 16.2 for `-march=x86-64-v2`, `-v3`, `-v4` (`-dM -E`): the feature lists
  in `simd.md`, section 1.
- `-march=rva23u64` and `-march=rv64gc_zicond` are accepted by RISC-V GCC 16.2; the resulting
  `min` and `czero` sequences are quoted.
- Four small loops compiled with `-fopt-info-vec-*` (GCC) and `-Rpass*=loop-vectorize` (Clang) at
  `-O3`: the messages in `simd.md`, section 12, and the assembly showing that GCC's "vectorized"
  float sum is four in-order `addss`.

Not compiled, and why:

- Highway and Google Benchmark examples on MSVC: the libraries were used through Compiler
  Explorer's library mechanism on GCC and Clang only.
- The NEON, SVE and RISC-V functions were compiled but not executed (no execution for those targets).
  Their results were not checked by a run; their logic mirrors the x86 `scale_add` that was run.
- Windows topology calls beyond `SetThreadAffinityMask` (`GetLogicalProcessorInformationEx`,
  `SetThreadSelectedCpuSets`) are named from Microsoft's documentation only.

## 3. Sources fetched, per file

Each reference file ends with its own list. Summary:

- **pipeline-and-branches.md**: Intel ORM 248966-051US (2.1.1.1, 2.4, 2.7.2, 2.8.2.1, 3.4.1.x,
  3.6.3); Fog microarchitecture guide (3.8, 3.13, chapters 24, 25); AMD Hot Chips 2024 Zen 5 slides;
  uops.info pages `CMOVZ_R64_R64`, `IMUL_R64_R64`, `DIV_R64`, `MOV_R64_M64`, `LFENCE`; kernel
  documentation "Spectre Side Channels" and kernel parameters; GCC manual (x86 options, other
  built-ins); Clang language extensions and command-line reference; LLVM `X86CmovConversion.cpp`;
  llvm-mca manual; SDM LFENCE (felixcloutier.com rendering).
- **memory-hierarchy.md**: Intel ORM (tables 2-10, 2-16, 2-17; 2.4, 2.6.1, 2.7.3, 3.6.3, 3.6.4,
  3.6.7, 3.6.9 to 3.6.11, 3.7.1 to 3.7.3, 3.11.5, 15.8, performance-monitoring chapter); Fog 11.12,
  11.13, 25.17; AMD HC2024; GCC `__builtin_prefetch`; kernel "5-level paging", arm64 memory layout,
  sysfs CPU ABI; glibc tunables; cppreference `hardware_destructive_interference_size`; `perf-c2c(1)`,
  `perf-stat(1)`, `lscpu(1)`, `numactl(8)`, `sysconf(3)`.
- **abi-and-calling-conventions.md**: System V AMD64 psABI draft 0.99 (Linux Foundation copy);
  Microsoft x64 calling convention, software conventions, stack usage, ARM64 ABI, decorated names,
  binary compatibility 2015-2026; AAPCS64 (ARM-software/abi-aa); Apple "Writing ARM64 code for Apple
  platforms"; RISC-V psABI calling convention; Itanium C++ ABI; libstdc++ dual ABI and ABI policy;
  GCC 16 release notes; Fog calling conventions; libabigail `abidiff` manual; GCC `-Wabi-tag`.
- **reading-assembly.md**: Intel ORM (2.3.3, 2.7.4, 2.8.1, 3.5.1.7, chapter 15, 64-bit guidelines);
  SDM entries RDTSC, RDTSCP, LFENCE, PAUSE, SERIALIZE, CPUID (felixcloutier.com rendering);
  uops.info `RDTSC`, `RDTSCP`, `LFENCE`, `PAUSE`; GCC extended asm, x86 and RISC-V built-ins;
  Microsoft inline assembler and `__rdtsc`; kernel sources `cpufeatures.h`, arm64 `arch_timer.h`
  and `vdso/processor.h`, riscv `insn-def.h` and `vdso/processor.h`; kernel timekeeping
  documentation; `sysctl/kernel` (`perf_user_access`).
- **simd.md**: Intel ORM (2.3.1, 2.6.3, 2.7.3, chapters 15 and AVX-512); AVX10.2 specification
  361050-007US revision 7.0; Fog chapters 11, 12, 24, 25; AMD HC2024; GCC manual (x86, AArch64,
  optimise options, function multiversioning, loop pragmas, x86 built-ins) and GCC 16 release notes;
  libstdc++ status tables; libgcc `cpuinfo.h`; Clang attribute reference and language extensions;
  LLVM vectorizers documentation and `AArch64Processors.td`; ACLE; kernel SVE and RISC-V hwprobe
  documentation; RVV specification and intrinsics specification; AWS Graviton guide; Microsoft
  `IsProcessorFeaturePresent`, `__cpuid`, `/arch`; cppreference (C++26 simd, experimental simd,
  `assume_aligned`); Highway README and quick reference; xsimd and EVE READMEs; GitHub API for
  versions.
- **thread-placement.md**: `sched_setaffinity(2)`, `pthread_setaffinity_np(3)`, `CPU_SET(3)`,
  `getcpu(2)`, `taskset(1)`, `lscpu(1)`, `numactl(8)`; kernel sysfs CPU ABI (stable and testing),
  perf `intel-hybrid.txt`, Intel HFI documentation, kernel parameters; Intel ORM 2.3, 2.7.4, 2.8.2.1;
  hwloc site and `hwloc-bind(1)`; Microsoft `SetThreadAffinityMask` and CPU sets.
- **microbenchmarking.md**: Google Benchmark `user_guide.md`, `perf_counters.md`,
  `reducing_variance.md`, `tools.md`, `include/benchmark/utils.h`; `perf-stat(1)`; kernel perf
  security documentation; llvm-mca manual; nanoBench and uarch-bench READMEs; GitHub API.

Sources that could not be fetched: amd.com (time-out, as for the earlier agent); developer.arm.com
(the page shell loads without content); the current x86-64 psABI on gitlab.com (HTTP 403). The
replacements are named in the files: AMD's Hot Chips slides, Fog and uops.info for AMD cores; the
ACLE and AAPCS64 repositories, the kernel documentation, the AWS Graviton guide and LLVM's processor
definitions for Arm; psABI draft 0.99 plus compiler output for System V.

## 4. Errors found in the inputs

### Skill pack

| Where | What it says | What is true, and the source |
|---|---|---|
| `assembly-x86`, register table | `r8` to `r11` are "5th-8th args" | only `r8` and `r9` carry arguments (5th and 6th); `r10` and `r11` are scratch (psABI) |
| `assembly-arm`, Darwin table | Linux AArch64 has a 128-byte red zone, Apple has none | the reverse: AAPCS64 defines none, Apple's arm64 ABI defines 128 bytes (Apple, "Writing ARM64 code for Apple platforms"). The same file says elsewhere that AArch64 has no red zone |
| `assembly-arm`, register table | `h0` and `b0` are 16 and 8-bit views of `x0`; `x8` and `x18` have assembler aliases `xr` and `pr` | `h` and `b` are views of the vector registers; AAPCS64 gives roles, not assembler names |
| `assembly-arm`, `arm-sve`, `apple-silicon` | Apple M4 has SVE2 | LLVM's definition of `apple-m4` has SME and SME2 and no SVE |
| `assembly-riscv/references/riscv-abi.md` | arguments larger than 64 bits are passed by reference | on RV64 the limit is 2 x XLEN = 128 bits (RISC-V psABI) |
| `assembly-riscv`, inline asm | `rdcycle` as a user-space cycle counter | on Linux direct access traps by default (`perf_user_access=1`); the `time` CSR is always accessible (kernel sysctl documentation) |
| `simd-intrinsics/references` | include `<avxintrin.h>`, `<avx2intrin.h>`, `<avx512fintrin.h>` | GCC and Clang reject direct inclusion |
| `simd-intrinsics` | a `cpuid` test of the AVX2 bit as "portable" detection | misses operating-system support for the YMM state; libgcc's detection reads `xgetbv` |
| `simd-intrinsics/references` | an ifunc resolver calling `__builtin_cpu_supports` | GCC's manual requires `__builtin_cpu_init()` first in a resolver |
| `simd-intrinsics` | `float32x8_t` as an SVE type; `float* __attribute__((aligned(32))) buf` as an alignment hint; "unknown trip count: add `__builtin_expect`" | no such type; the attribute aligns the pointer object; `__builtin_expect` does not address a trip count |
| `arm-sve` | `_x` is "merging"; `svdot_s32(pred, a, b)` as an SVE2 feature; `-Rpass=vectorize` | `_m` merges and `_x` is "don't care" (ACLE); `svdot` takes an accumulator first and is not SVE2-only; the pass name is `loop-vectorize` |
| `memory-hierarchy-and-caches` | `#ifdef __builtin_prefetch` | a built-in is not a macro: the block is never compiled |
| `cpu-cache-opt` | prefetching `node->next` in a list walk as a pattern; "prefetch distance typically 8-32 elements"; fixed cycle counts per cache level without a core | no lead time in a pointer chase; distances and latencies depend on the core and must be measured or cited |
| `cpu-cache-opt/references` | an `AlignedAllocator` calling `aligned_alloc(Align, n * sizeof(T))` | the size must be a multiple of the alignment |
| `cpu-pipelines-and-hazards` | `perf stat -e stalls-frontend,stalls-backend` | these names appear neither in `perf-list(1)` nor in `perf-stat(1)`; the skill uses `perf stat --topdown` and tells the reader to take event names from `perf list` on the target |
| `riscv-vector` | profile names in `-march` are rejected by GCC (stated for GCC 14) | GCC 16.2 accepts `-march=rva23u64` (compiled) |

### Books

| Book | What it says | What is true, and the source |
|---|---|---|
| C++ CPU SIMD Vectorization (Spuler) | "The basic AVX intrinsics are 128-bits (4 float values), AVX-2 is 256 bits" | SSE is 128 bits; AVX is 256 bits for floating point; AVX2 extends integer operations to 256 bits (Intel ORM 2.8.5) |
| the same | lists "likely() and unlikely() condition markers (C++20)" | C++20 has the attributes `[[likely]]` and `[[unlikely]]`; `likely()` is a macro over `__builtin_expect` |
| the same | memory orders "act as memory barriers that can prevent any undesirable types of out-of-order execution" | out-of-order execution is invisible to a single thread; memory orders concern what other threads observe |
| the same | overuse of alignment-safe (unaligned) primitives "is always slower" | not stated by any primary source consulted; what costs is a line or page split (Intel ORM 2.7.3) |
| the same | the ternary operator as the way to obtain a conditional move | Clang 23.1 compiled a ternary in a binary search into a branch (shown in the skill) |
| SIMD in Modern C++ (Alheraki) | `native_simd` uses the widest registers including SVE and RVV | libstdc++'s manual: on Arm the native ABI is 16 bytes or scalar; on other targets, scalar |

## 5. What is left unconfirmed

None stated as fact. Things deliberately left out because they could not be confirmed:

- Frequency-licence levels for Intel servers after Skylake server (no table in the manual);
  the skill says to measure.
- AMD's own statement on AVX-512 frequency behaviour for Zen 4 and Zen 5 (amd.com unreachable); the
  skill reports only what Fog and the Hot Chips slides say.
- Apple cache-line and page sizes; the path of the kernel's clocksource sysfs file; `lscpu -e`
  column names; the System V stack alignment rule for 512-bit arguments (newer psABI draft not
  reachable). All were removed from the text.
- The cost of each Spectre mitigation in numbers: the kernel documentation gives none, and the
  skill gives the measurement method instead.

## 6. Defects found by compiling the published files

- First pass: the false-sharing program used `std::ref` without `<functional>`; it compiled with
  libstdc++ and MSVC and failed with libc++ 23. Fixed; second pass results are in section 2.
- Sanitizer pass (ASan and UBSan, GCC 16.2 and Clang 23.1, 15 programs with a `main` that run on
  x86-64, the Highway program included): 30 runs, all compiled without diagnostics and exited 0 with
  no report. The false-sharing and timing programs print different timings under the sanitizers;
  their checks do not depend on timing.
- Final pass over the published files: 20 blocks, 0 failures.

## 7. For the coordinator

- `reading-assembly.md` names the `cpp-compilers-codegen` skill in prose (no path), because its
  `SKILL.md` did not exist yet when this was written. Add the path once it does.
- `THIRD-PARTY-NOTICES.md`: no third-party text or code was imported. The books and the skill pack
  are acknowledged in the skill's `NOTICE.md` as consulted, not copied.
- No check-kit exception is needed: `bash eng/check-kit.sh` passes with this skill present.
- Root files (`README.md`, `CHANGELOG.md`, `docs/roadmap.md`, version files) were not touched.
- Consistency note: this skill quotes the same Intel ORM, Fog, AMD HC2024 and uops.info figures as
  `low-latency-hpc-engineering/references/computer-architecture.md` (sections 9 and 11); no
  contradiction was found. One addition that file may want: Clang 23.1 does not provide
  `__builtin_speculation_safe_value`.

## Final revision (2026-11-30)

A second, independent review of every file, start to end. The sourced hardware numbers were
re-read from their sources (uops.info pages fetched again, Fog's guide of 2026-05-23 downloaded and
searched, Intel's 051 revision confirmed), and the ABI and SIMD facts re-checked by compiling.

### Changes, with the source that settles each

| File | Was | Now | Source |
|---|---|---|---|
| `references/memory-hierarchy.md`, pointer-chase program | size in MiB (smallest 1 MiB), so the text's instruction to run it "with a size below L1" could not be followed; `mebibytes * 1024 * 1024` computed from `argv` before any check; one lap of the chain | size in KiB (16 KiB fits L1), range checked before the multiplication, and whole laps up to at least 4 Mi steps so that a small chain is not timed on its cold first pass | the text's own instruction; `.claude/rules/security.md` ("Check before you compute"); compiled and run (default 64 MiB, four compilers: 6.9 to 10.4 ns sequential and 124 to 257 ns random per step; the range quoted under the program now covers both review days) |
| `references/abi-and-calling-conventions.md`, `take_tracked` note | "Microsoft's rule for arguments looks at the size and the copy constructor" (not shown by the program or by Microsoft's page) | what was observed: MSVC passed an 8-byte class with a user-provided destructor and a trivial copy constructor in `rcx`; a destructor alone did not take it out of the registers | the program's assembly; Microsoft, "x64 calling convention" (states only size rules) |
| `references/abi-and-calling-conventions.md`, design consequences; `SKILL.md`, ABI rule | "a 16-byte value type is the largest that stays in registers (outside Windows)"; "larger ones ... go through memory" | adds the exception: on AArch64 a homogeneous floating-point aggregate of up to four members travels in vector registers | AAPCS64 (HFA rule, already in this file's table); GCC 16.2 for AArch64 passed `struct { double a, b, c, d; }` (32 bytes) in `d0` to `d3` |
| `references/abi-and-calling-conventions.md`, Microsoft x64 row | returned in `rax` "if it is 8 bytes or less and has no user-provided constructor ..." | "1, 2, 4 or 8 bytes", "user-defined" as Microsoft writes it, and the missing condition "no non-static data member of reference type" | Microsoft, "x64 calling convention", Return values (page updated 2026-05-21) |
| `references/abi-and-calling-conventions.md`, section 6 | GCC 16's `std::variant` layout change described without its condition on the base | adds "with a non-trivial destructor": the change affects an empty base of the alternative's type only when that type has a non-trivial destructor | GCC 16 release notes (gcc.gnu.org/gcc-16/changes.html), 2026-11-30 |
| `references/reading-assembly.md`, TSC timer output | one host's figures (2.9 ticks/ns, 44 to 46 ticks) | the range over the hosts of both review days and three compilers: 2.3 to 3.8 ticks/ns, 36 to 56 ticks, about 15 ns per empty interval | runs on Compiler Explorer, 2026-11-26 and 2026-11-30 |
| `references/simd.md`, section 10 | "compiles on GCC 16.2 only" | adds that libstdc++ 16 implements `<simd>` partially and GCC 16.2 does not define `__cpp_lib_simd`, which is why the example's guard tests the header and the compiler; agrees with `cpp-standards/references/cpp26.md` | GCC 16.2 probe (`#ifdef __cpp_lib_simd` after `<simd>`), 2026-11-30; GCC 16 release notes ("improved experimental support ... `std::simd`") |
| `references/simd.md`, Highway output | `target AVX3_SPR` on one host and `AVX3_DL` on another | `AVX3_SPR`, `AVX3_DL` or `AVX2` depending on the host, both review days | runs on Compiler Explorer |
| `references/simd.md`, detection | `prctl(PR_SVE_GET_VL)` gives the vector length in bytes | the result must be masked with `PR_SVE_VL_LEN_MASK`: it also carries flags such as `PR_SVE_VL_INHERIT` | kernel documentation, "Scalable Vector Extension support for AArch64 Linux" |
| `SKILL.md`, pipeline rules | "A division is tens of cycles (10 to 90 for 64 bits, by core)" | "costs up to tens of cycles (9 to 90 for a 64-bit `div`, by core; uops.info)": Zen 3 and Zen 4 measure 9 to 17/18, as `pipeline-and-branches.md` already said | uops.info `DIV_R64` |
| `SKILL.md`, related skills; `references/thread-placement.md` | skills named without paths; kernel isolation pointed only to `low-latency-hpc-engineering` | in-repo paths, plus `cpp-os-kernel-tuning` and `cpp-compilers-codegen`, which exist now (section 7 above asked for the latter) | the files exist (`eng/check-kit.sh`) |

### Re-verified and found correct (no change)

- **uops.info** (fetched 2026-11-30): `CMOVZ_R64_R64` (latency 2 on Haswell, 1 elsewhere;
  throughput 0.5, 0.2 on Zen 5), `IMUL_R64_R64` (3; 1.0, 0.33 on Zen 5), `DIV_R64` (Skylake 32 to
  90, throughput 21; Ice Lake and Alder Lake-P throughput 10; Zen 3 and 4 9 to 18; Zen 5 10 to 18,
  throughput 7), `MOV_R64_M64` throughputs, `LFENCE` (4.3, 5.25, 12, 10 to 11), `PAUSE` (9.25,
  141.9, 144.9, 164.8, 43.2 on Arrow Lake-P, 65 on Zen 2 to 5), `RDTSC` (25, 27, 26; 35 to 38),
  `RDTSCP` (32, 36, 33; 65 to 69, 71 unrolled on Zen 3).
- **Fog**, guide updated 2026-05-23: misprediction penalties (15 to 20 Haswell to Skylake; about 18
  Zen 1 to 3; 15 to 18 Zen 4; 15 to 25 Zen 5), loop prediction (Zen 3 and 4 up to 64, Zen 5 up to
  128), store forwarding on Skylake (11.13: 4/5 cycles, 1 to 3 extra offset, about 11 extra for a
  larger read) and Zen 5 (25.17: 2, 9 and 11 cycles; about 12 for a partial overlap; up to 28
  unaligned), Zen 4 µop cache 6912 entries and 9 per cycle, Zen 4 and Zen 5 vector paths.
- **Intel ORM 051** (October 2026) exists: Intel's change document 355308-051 and volume 2
  356477-051, both dated October 2026.
- **Compilers**: GCC 16.2 with `-march=skylake-avx512 -O3` vectorises with `ymm` (and with `zmm`
  under `-mprefer-vector-width=512`); LLVM `X86CmovConversion.cpp` states the 25%-of-penalty rule;
  GCC 16 notes for `-march=novalake` (AVX10.1, AVX10.2), the removal of `-mavx10.1-256`,
  `-mavx10.1-512` and `-mevex512`, and experimental C++26 `std::simd`; Microsoft's "C++ binary
  compatibility 2015-2026" (v140 to v145, the linker and redistributable rules, `/GL` and `/LTCG`).
- **Libraries and tools**: Highway 1.4.0 (2026-04-23), xsimd 14.3.0, EVE's last release 2023-02-15
  with the repository active, Google Benchmark v1.10.0 (2026-10-14) and its guide
  (`MaybeReenterWithoutASLR` in `reducing_variance.md`, the `DoNotOptimize` caveat,
  `--benchmark_min_time`, the Mann-Whitney U test in `tools.md`), nanoBench (2026-03-29),
  uarch-bench (2022-02-08), hwloc 2.16.0.

### Compiled and run (2026-11-30)

All 20 blocks, extracted from the published files:

- **x86-64, 15 blocks** (pipeline 2, memory hierarchy 4, ABI 2, reading assembly 2, thread
  placement 1, SIMD 4: the dispatch kernel, `target_clones`, `std::simd`, `std::experimental::simd`):
  GCC 16.2, Clang 23.1 (libstdc++ 15), Clang 23.1 with libc++ 23 and MSVC 19.51, all compiled
  without diagnostics and ran with exit 0 on all four (Compiler Explorer now executes MSVC
  programs; the Linux-only and libstdc++-only programs run their fallback there). ASan and UBSan
  (`-O1 -g -fsanitize=address,undefined -fno-sanitize-recover=all`) on GCC and Clang: all clean.
- The C++26 `std::simd` program on GCC 16.2 printed 4 lanes by default and 8 with
  `-march=x86-64-v3`, as stated.
- Highway (trunk) program: GCC and Clang, ran, `target AVX2` and `target AVX3_DL` on that day's
  hosts; the text now lists all three targets seen.
- AArch64, compile only (GCC 16.2 `arm64g1620`, Clang 23.1 `armv8-clang2310`): the raw-counter
  program, the ABI program (GCC), NEON, SVE with `-march=armv8.2-a+sve`, `std::experimental::simd`
  (GCC). RV64, compile only (GCC 16.2, Clang 23.1): the raw-counter program, RVV with
  `-march=rv64gcv`, the ABI program and `std::experimental::simd` (GCC).
- Google Benchmark (trunk): compiles on GCC and Clang; this pass did not execute it.
- The pointer-chase program with its new size argument: 16 KiB gave 1.96 ns per step in both
  orders (a first-level hit), 1024 KiB 4.75 and 10.83 ns; 256 MiB was killed by the sandbox's memory
  limit (exit 137), not by the program.

### Left open

Nothing stated as fact is unconfirmed. Section 5's exclusions stand (frequency-licence tables for
Intel servers after Skylake, AMD's own AVX-512 frequency statements, per-mitigation costs).
