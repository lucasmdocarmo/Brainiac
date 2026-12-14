# Log: cpp-compilers-codegen (new skill)

Written 2026-11-26 and 2026-11-27. Files: `kit/.claude/skills/cpp-compilers-codegen/SKILL.md`,
`NOTICE.md` and six files under `references/`. This log records the sources fetched per file, what was
compiled and where, what could not be compiled or run, errors found in the inputs, and what is left
open.

## 1. How it was checked

- Pages were fetched with `curl` and read as text: the GCC 16.2 manual (gcc.gnu.org/onlinedocs/gcc-16.2.0),
  GCC 11, 12, 15 and 16 release notes, the Clang, LLVM, lld and libc++ documentation for 23.1.0
  (releases.llvm.org/23.1.0) and, where a page was not available there as text, the current
  documentation on clang.llvm.org and llvm.org, Microsoft Learn, the binutils 2.47 manuals on
  sourceware.org, man7.org (elf(5), ld.so(8), ldd(1)), the x86-64 psABI source on gitlab.com,
  cmake.org (CMake 4.5.1), docs.kernel.org (AutoFDO, Propeller), ziglang.org, qemu.org, and raw files
  and release feeds of llvm/llvm-project (BOLT, `ld.lld.1`), google/llvm-propeller, google/autofdo,
  google/bloaty, lief-project/LIEF, serge1/ELFIO and rui314/mold on GitHub.
- Web searches (results read, primary pages named in the reference files) settled three points:
  Intel's discontinuation of the classic compiler in oneAPI 2024.0, musl's lack of IFUNC support, and
  the Fedora 38 and Ubuntu 24.04 frame-pointer decisions.
- Examples were compiled and run through the Compiler Explorer API:

  | Name | Compiler | Flags |
  |---|---|---|
  | gcc | GCC 16.2 (libstdc++ 16) | `-std=c++NN -Wall -Wextra -Wpedantic -Werror -pthread -O2` |
  | clang | Clang 23.1 (libstdc++) | the same |
  | libcxx | Clang 23.1 (libc++ 23) | the same, `-stdlib=libc++` |
  | msvc | MSVC 19.51 | `/std:c++NN` (`c++latest` for C++23) `/W4 /WX /permissive- /EHsc /O2` |
  | gccsan | GCC 16.2 | `-O1 -g -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer` |
  | clangsan | Clang 23.1 | the same |

  Compiler Explorer also offers Intel ICX 2026.0, `zig c++` 0.17.0 and the tools `llvm-mca`,
  `readelf`, `nm`, `ldd` and `bloaty` 1.1, which were used for the outputs quoted in the skill.
- The published blocks were extracted from the finished markdown files and compiled again, so what
  is in the kit is what was compiled.

## 2. Examples: 13 published C++ blocks

| File | Block | Standard | gcc, clang, libcxx | msvc | gccsan, clangsan |
|---|---|---|---|---|---|
| source-level-codegen.md | branch hints and cold path | C++20 | compiled, ran | compiled, ran | compiled, ran |
| source-level-codegen.md | inlining attributes, `pure`/`const` | C++17 | compiled, ran | compiled, ran | compiled, ran |
| source-level-codegen.md | `[[assume]]`, `std::unreachable` | C++23 | compiled, ran | compiled, ran | compiled, ran |
| source-level-codegen.md | `__restrict` | C++17 | compiled, ran | compiled, ran | compiled, ran |
| source-level-codegen.md | devirtualisation | C++17 | compiled, ran | compiled, ran | compiled, ran |
| source-level-codegen.md | `consteval` table, `constinit` | C++20 | compiled, ran | compiled, ran | compiled, ran |
| source-level-codegen.md | vectorisation pragmas | C++17 | compiled, ran, with `-fopenmp-simd` | compiled, ran (the OpenMP pragma is excluded there by the preprocessor) | gccsan compiled, ran; **clangsan excluded**: Clang reports `-Wpass-failed` because the instrumented loop cannot be vectorised |
| optimization-flags.md | Kahan sum and NaN test | C++17 | compiled, ran | compiled, ran | compiled, ran |
| optimization-flags.md | `target_clones` and CPU detection | C++17 | compiled, ran (the run printed "x86-64-v3") | compiled, ran (fallback branch) | compiled, ran |
| reading-compiler-output.md | `llvm-mca` region markers | C++17 | compiled (no `main`) | **not compiled**: GNU inline assembly | not applicable |
| reading-compiler-output.md | five undefined-behaviour cases | C++17 | compiled without warnings (no `main`; not run by design) | compiled | not applicable to the published block |
| binaries-and-linking.md | visibility, PLT and TLS | C++17 | compiled, ran | compiled, ran | compiled, ran |
| templates-modules-cross.md | `extern template`, folding | C++17 | compiled, ran | compiled, ran | compiled, ran |

Additional runs that back statements but are not published as examples:

- The Kahan program with `-ffast-math`, with its sub-flags, with `/fp:fast` and on ICX 2026.0 with
  and without `-fp-model=precise`: the output table in optimization-flags.md.
- `-fopt-info-vec-*`, `-Rpass=loop-vectorize` and `/Qvec-report:2` on the `__restrict` example: the
  table in source-level-codegen.md. Instruction counts with and without `[[assume]]`.
- Assembly of the devirtualisation example on GCC 16.2 and Clang 23.1; of the linkage example under
  seven flag sets (`-fPIC`, `-fno-plt`, `-fno-semantic-interposition`, `-ftls-model`,
  `-mtls-dialect=gnu2`); of the five undefined-behaviour functions with and without `-fwrapv`,
  `-fno-delete-null-pointer-checks`, `-fno-strict-aliasing`, `-fno-aggressive-loop-optimizations`.
- A driver program calling the undefined-behaviour functions under UBSan, ASan and Clang's
  TypeSanitizer, at `-O0` and `-O1`.
- `readelf -h/-l/-d/-s`, `nm`, `ldd` and `bloaty` on built binaries; a static link of a
  `getaddrinfo` caller (the glibc warning quoted in binaries-and-linking.md); `nm` with and without
  `--icf=all` under lld.
- Acceptance of options by the compilers: Clang 23.1 accepted `-flto=thin`, `-ffat-lto-objects`,
  `-fwhole-program-vtables`, `-fprofile-generate`, `-fprofile-update=atomic`, `-fcs-profile-generate`,
  `-fdebug-info-for-profiling`, `-funique-internal-linkage-names`, `-fpseudo-probe-for-profiling`,
  `-fbasic-block-sections=all`, `-fbasic-block-address-map`, `-fsplit-machine-functions`,
  `-Xclang -fdebug-pass-manager`, `-mllvm -print-pipeline-passes`, `-mllvm -print-after=`,
  `-mllvm -print-changed=quiet`, `-mllvm -opt-bisect-limit=`; GCC 16.2 accepted `-flto=auto`,
  `-flto-partition=one`, `-fno-fat-lto-objects`, `-fno-reorder-blocks-and-partition`,
  `-fprofile-generate` with `-fprofile-update=atomic` and `-fprofile-dir`, `-fprofile-use` with
  `-fprofile-partial-training`, `-fdump-tree-optimized=stderr`, `-fopt-info-inline-all`,
  `-fuse-ld=gold`. GNU ld rejected `--icf=safe`. ICX 2026.0 accepted `-xHost`, `-axCORE-AVX2`,
  `-qopt-report=2`, `-ipo`, `-fp-model=precise`.

Not compiled or not run, and why:

- All shell pipelines (LTO across files, PGO, AutoFDO, BOLT, Propeller, `perf`, `objdump`, `opt`,
  `llc`, `opt-viewer`, cross builds): the service compiles one file and has no `perf`. Each is marked
  "not executed" in its file and its options were checked against the tool's manual.
- `-static-pie`: the Compiler Explorer GCC installation could not link one.
- Linking with `zig c++`: building the C library exceeded the service's time limit; compilation and
  `--version` for a glibc-versioned target were run.
- `-fuse-ld=lld` and `-fuse-ld=mold` with GCC on Compiler Explorer (the linkers are not on that
  installation's path); lld was exercised through Clang.

## 3. Sources per file

| File | Primary sources |
|---|---|
| optimization-flags.md | GCC: Optimize Options, x86 Options, AArch64 Options, Code Gen Options, Link Options, Function Multiversioning, Common and x86 Attributes; Clang: Command Line Reference, Users Manual, Attribute Reference; Microsoft Learn: `/O1 /O2`, `/Ox`, `/Ob`, `/Oy`, `/arch (x64)`, `/vlen`, `/favor`, `/fp`, `/Gw`, `/Gy`, `/OPT`; x86-64 psABI; ld.so(8) |
| lto-pgo-bolt.md | GCC: Optimize Options, Instrumentation Options, GCC 16 release notes; Clang Users Manual "Profile Guided Optimization"; ThinLTO and FatLTO documents; llvm-profdata, llvm-profgen; `ld.lld.1`; GNU ld Options; mold manual page; BOLT README and option reference; Propeller and AutoFDO READMEs; kernel AutoFDO and Propeller documents; Microsoft Learn: `/GL`, `/LTCG`, `/GENPROFILE`, `/USEPROFILE`, "Profile-guided optimizations" |
| source-level-codegen.md | GCC: Common Attributes, Other Built-in Functions, Loop-Specific Pragmas, Warning Options, Developer Options; Clang: Language Extensions, Attribute Reference, Users Manual, "Auto-Vectorization in LLVM"; Microsoft Learn: `__assume`, `__restrict`, `noinline`, inline functions, `#pragma loop`, `/Qvec-report`, vectoriser messages, conformance table; the kit's `cpp-standards` tables (feature versions) |
| reading-compiler-output.md | GCC Developer Options; LLVM: llvm-mca, opt, New Pass Manager, Remarks, OptBisect, llvm-objdump; Clang Users Manual; binutils objdump; Microsoft Learn `/FA`, DUMPBIN; Compiler Explorer's API listings |
| binaries-and-linking.md | elf(5), ld.so(8), ldd(1); GNU ld Options and Scripts; binutils utilities manual; binutils 2.44 announcement (gold); GCC Code Gen and Link Options; `ld.lld.1`, lld "--warn-backrefs" page, lld Mach-O pages; mold manual page and README; Microsoft Learn "PE Format", DUMPBIN, `/OPT`; bloaty, LIEF and ELFIO READMEs and release feeds |
| templates-modules-cross.md | GCC "Where's the Template?", "C++ Modules", GCC 15 and 16 release notes; Clang "Standard C++ Modules", "Cross-compilation using Clang"; libc++ "Modules in libc++"; Microsoft Learn import-std tutorial and conformance table; cmake-cxxmodules(7), cmake-toolchains(7); ziglang.org download page, overview, 0.17.0 release notes; QEMU user-mode documentation |

## 4. Errors and weaknesses found in the inputs

### Skill pack (`low-level-dev-skills`)

| Where | What it says | What the primary source says |
|---|---|---|
| `compilers/gcc/references/flags.md` | `-Oz` is "clang only; GCC has `-Os`" | the GCC 16.2 manual documents `-Oz` |
| same, and `binaries/linkers-lto` | `-flto=auto` "uses jobserver" | GCC manual: `-flto=jobserver` uses the job server; `auto` uses it if available and otherwise the number of CPU threads |
| `compilers/gcc/SKILL.md` | `-gsplit-dwarf` is "needed for debuginfod" | no such requirement in the GCC manual; unrelated mechanisms |
| `compilers/pgo` (SKILL.md and reference) | `-fprofile-instr-generate` is "IR-based, preferred" | Clang Users Manual: `-fprofile-instr-generate` is the front-end instrumentation; `-fprofile-generate` is the IR-level one, recommended for PGO |
| `compilers/pgo/SKILL.md` | sampling PGO "Step 1: build with frame pointers" and no debug options | Clang Users Manual: the profiled binary needs `-gline-tables-only` (or more) and `-fdebug-info-for-profiling`; frame pointers are not part of it |
| `compilers/pgo` | "PGO will likely help 5-30%", BOLT "additional 5-15%", ThinLTO "5-10x faster" links | no source given; not repeated |
| `compilers/pgo/SKILL.md` | GCC PGO: "`-fprofile-correction` ... Always include it" | GCC manual: it smooths inconsistent multi-threaded profiles; the direct control is `-fprofile-update=atomic` |
| `compilers/pgo` | BOLT recipe for GCC builds without `-fno-reorder-blocks-and-partition` | BOLT README: BOLT is incompatible with that option, which GCC enables by default |
| `compilers/clang/references/flags.md` | `-fsanitize-blacklist=file` | renamed `-fsanitize-ignorelist=` in current Clang |
| `compilers/msvc-cl` | `/Ox` is "full optimisation (like `-O3`)" | Microsoft Learn: `/Ox` enables only a subset of what `/O2` enables (no `/GF`, no `/Gy`) |
| `compilers/llvm/SKILL.md` | `clang -O2 -mllvm -debug-pass=Structure` to dump the pipeline | that is the legacy pass manager's option; on Clang 23.1 `-Xclang -fdebug-pass-manager` and `-mllvm -print-pipeline-passes` work (run here) |
| `compilers/cpp-modules` | GCC modules with `-fmodules-ts`; "Clang `-fmodules-ts`" as a trigger | GCC 16.2 manual: `-fmodules`; Clang lists `-fmodules-ts` as superseded |
| `compilers/cpp-modules/SKILL.md`, section 9 | a module unit that starts with `export module cjson;` followed by `module;` | ill-formed: the global module fragment must come first |
| `compilers/cpp-modules` reference | "`import std;` support: CMake 3.30 (with MSVC STL)" | cmake-cxxmodules(7): `import std` support "added in version 4.5" (experimental before) |
| `compilers/cpp-templates` | `clang -ftemplate-depth=32` offered as a way to "limit backtrace depth" | `-ftemplate-depth` is the instantiation-depth limit; the backtrace option is `-ftemplate-backtrace-limit` |
| `compilers/cpp-templates` | "class templates instantiate eagerly" | members of a class template are instantiated only when used (implicit instantiation) |
| `binaries/linkers-lto` | gold recommended as "faster than ld"; lld "required for Clang LTO" | gold is deprecated (binutils 2.44 announcement); LLVM LTO also works through the gold plugin interface with GNU ld |
| `binaries/linkers-lto` | "On macOS, the linker strips dead code by default" | `-dead_strip` is an option; lld's Mach-O notes describe it as such |
| `binaries/linkers-lto` reference | `--icf=safe` listed under "GNU ld / gold flags" | GNU ld has no `--icf`: "unrecognized option" (run here) |
| `binaries/dynamic-linking` | RPATH is "old default", RUNPATH "new default"; difference described as search priority only | GNU ld manual: new dtags are off by default (distributions change it); ld.so(8): RUNPATH does not apply to dependencies of dependencies |
| `binaries/dynamic-linking` | "Link with `-ldl`" for `dlopen` | not needed with current glibc; harmless but outdated (not verified against a glibc document for this log: left out of the skill) |
| `binaries/dynamic-linking` | `__attribute__((visibility("hidden"))) static int ...` | a `static` function has internal linkage; visibility does not apply |
| `binaries/elf-inspection` | `readelf -d prog \| grep GNU_RELRO` | `GNU_RELRO` is a program header: `readelf -l` |
| `binaries/elf-inspection` | "ET_DYN = PIE" from `readelf -h` | shared libraries are also `DYN`; current readelf prints "Position-Independent Executable file" for a PIE |
| `binaries/elf-inspection` | `ldd` recommended without caveat | ldd(1): never use it on an untrusted executable |

### Books

| Book | Passage | Problem |
|---|---|---|
| C++ Multithreading and Low-Level Optimizations, branch-hints list | "likely() and unlikely() condition markers (C++20)" | C++20 has the attributes `[[likely]]` and `[[unlikely]]`; there are no standard functions of those names |
| same list | "noexcept attribute (C++11)" | `noexcept` is a specifier, not an attribute |
| C++ Low-Level Internals and Common Pitfalls, UB table | signed overflow leads to a "garbage value" | understates it: the compilers tested remove the comparison entirely (reading-compiler-output.md, section 4) |
| C++ High Performance (2nd ed.), on `std::function` | wrapped calls are "nearly impossible" to inline | stronger than the evidence: it depends on whether the optimiser can see the target; not repeated |

The books say little about compiler flags, LTO, PGO, linkers or binary formats; nothing in them
contradicted the manuals beyond the rows above.

### Existing kit content (not edited by this task; for the coordinator)

- `advanced-cpp-engineering/references/compiler-internals.md` (and its copies in
  `low-latency-hpc-engineering` and `code-reviewer-cpp`): the GCC pipeline followed by the BOLT step
  does not mention `-fno-reorder-blocks-and-partition`, which the BOLT README requires for GCC
  builds. Its Clang recipe uses `-fprofile-generate`, which is right.
- The same file's BOLT line uses `-reorder-functions=hfsort+`; BOLT's README now recommends
  `cdsort` (both exist in the option reference).

## 5. Unconfirmed, and how each is marked in the skill

- **Intel ICX option descriptions.** Intel's documentation pages are rendered by script and could
  not be read as text. The options named were accepted by ICX 2026.0 on Compiler Explorer and the
  floating-point default was measured; the skill says so and calls the list an outline.
- **The Propeller pipeline as a whole** (lto-pgo-bolt.md): assembled from the Propeller README,
  the kernel document and Clang's option reference; tool flags differ between those documents. Marked
  "unconfirmed as a whole" in the file.
- **The Mach-O column** of the format comparison: from lld's Mach-O documentation and general
  knowledge, not from Apple's documentation. Marked as an outline to verify on the platform.
- **ClangBuildAnalyzer**: named with its repository, marked "not verified further".
- **Compiler Explorer's pane features** (remark view, pipeline view, GIMPLE/RTL dump view): stated
  from use of the site; the API listing confirmed compilers and tools only.
- **MSVC and `[[assume]]`**: MSVC 19.51 accepts the attribute without a diagnostic, the kit's
  `cpp-standards` table lists 19.51, Microsoft's conformance page still says "no", and no codegen
  effect was observed. The skill reports all three facts.

## 6. For the coordinator

- Root files: add the skill to `README.md`, `CHANGELOG.md` and `docs/roadmap.md`; add the skill pack
  and book notice to `THIRD-PARTY-NOTICES.md` if that file tracks per-skill notices.
- `eng/check-kit.sh` needs no exception for this skill.
- Consider the two corrections to `compiler-internals.md` listed in section 4.

## Final revision (2026-11-30)

Second, independent pass over `SKILL.md`, `NOTICE.md` and the six reference files, read in full.

### Changes

| File | Was | Now | Source |
|---|---|---|---|
| `references/optimization-flags.md` | Clang `-Og` "like `-O1`"; `-Ofast` replacement given as the command-line reference's `-O3 -ffast-math` only | `-Og` runs the `-O1` optimisations plus `-fextend-variable-liveness`; both 23.1 spellings of the `-Ofast` replacement (command-line reference: `-O3 -ffast-math`, or `-O3` for conforming optimisations; manual page: `-O3 -ffast-math -fstrict-aliasing`, with `-fstrict-aliasing` the default except on Windows and UEFI) | releases.llvm.org/23.1.0 `CommandGuide/clang.html` and `ClangCommandLineReference.html`, read 2026-11-30 |
| `references/templates-modules-cross.md` | ClangBuildAnalyzer "not verified further for this file" | what it does per its README (aggregates `-ftime-trace` files with `--start`, `--stop`, `--analyze`; slowest files, template instantiations, headers) and its latest release, 1.6.0 (January 2025) | github.com/aras-p/ClangBuildAnalyzer `readme.md` and release feed |
| `SKILL.md` | related-content paragraph did not point to the newer skills | adds `cpp-profiling-observability` (finding the hot function, the tail), `cpp-debugging/references/method-and-triage.md` ("only fails when optimised") and `cpp-security-hardening` by path | `eng/check-kit.sh` (paths exist) |

### Re-verified and found correct

- GCC 16 release notes: modules "still experimental and must be enabled by `-fmodules`"; default
  dialect `gnu++20`; `--compile-std-module`; AutoFDO regularly tested on AArch64 with Arm SPE in
  `gcc-auto-profile` (gcc.gnu.org/gcc-16/changes.html). GCC 15 notes: `std` and `std.compat` modules,
  also for C++20.
- CMake `cmake-cxxmodules(7)` (4.5.1): generators (Ninja 1.11+, Visual Studio 17 2022 and 18 2026),
  compilers (MSVC toolset 14.34+, Clang 16+, GCC 14+, clang-cl 19.1+ from 4.4 without the Visual
  Studio generators), header units not supported, `import std` added in 4.5 with Clang 18.1.2+, MSVC
  14.36+, GCC 15+ (16+ on macOS), Ninja generators only: matches `templates-modules-cross.md` and
  `cpp-build-tooling/references/build-speed-and-modules.md`.
- GCC 16.2 manual: `-fhardened`, `-fprofile-update` (`prefer-atomic` with `-pthread`, otherwise
  `single`), `-fsanitize=thread` not combinable with `address`/`leak`.
- Versions: mold 3.0.0 (release feed, October 2026); Clang `-Ofast` deprecated since 19.
- Re-measured on Compiler Explorer: the `-ffast-math` table rows for GCC 16.2 `-O2`, GCC 16.2
  `-O2 -ffast-math` and Clang 23.1 `-O2 -ffast-math` (same outputs and the same
  `-Wnan-infinity-disabled` warning).
- Consistency with FACTS.md: `zig c++` 0.17 is Clang 22.1.8; BOLT needs
  `-fno-reorder-blocks-and-partition` with GCC and the README recommends `-reorder-functions=cdsort`;
  gold deprecated since binutils 2.44; GNU ld rejects `--icf`; RUNPATH not transitive; `GNU_RELRO`
  read with `readelf -l`; `ldd` never on untrusted files; `import std` in CMake from 4.5. All agree.

### Compiled on 2026-11-30

`optimization-flags.md` (2 blocks), `binaries-and-linking.md` (1), `templates-modules-cross.md` (1):
GCC 16.2, Clang 23.1 and MSVC 19.51 with `-std=c++17 -Wall -Wextra -Wpedantic -Werror -pthread`
(MSVC `/std:c++17 /W4 /WX /permissive- /EHsc`), run on GCC and Clang: 12 compilations, 0 failures.
The Kahan program was also run with the three flag sets above.

### Left as it was, for the coordinator

- Intel ICX: Intel's option pages still return no readable text (tried 2026-11-30); the file keeps its
  "outline" wording and the measured behaviour.
- The Propeller pipeline ("unconfirmed as a whole") and the Mach-O column ("outline to verify on the
  platform") are unchanged, as FACTS.md records for Propeller; neither Apple's linker documentation
  nor a single consistent Propeller document could be read.
- Compiler Explorer pane features and MSVC `[[assume]]` are unchanged; both are stated as observed.
