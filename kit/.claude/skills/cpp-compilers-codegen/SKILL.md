---
name: cpp-compilers-codegen
description: Compilers, code generation and binaries for performance-critical C++ - what the optimisation levels of GCC, Clang and MSVC enable according to their manuals (Intel ICX in outline), -march/-mtune and the x86-64-v2/v3/v4 levels, -ffast-math taken apart flag by flag with measured breakages, frame pointers, function multi-versioning; link-time optimisation (GCC, ThinLTO and full LTO, MSVC LTCG), profile-guided optimisation (instrumented, sampling/AutoFDO, context-sensitive), BOLT and Propeller with complete pipelines and how to validate a gain; steering codegen from source ([[likely]], cold paths, inlining attributes, [[assume]], std::unreachable, __restrict, pure/const, devirtualisation, constexpr/consteval/constinit, vectorisation pragmas and reports); reading the result (Compiler Explorer, objdump, llvm-mca, GIMPLE/RTL and LLVM IR dumps, optimisation remarks) and undefined behaviour as an optimiser input with compiled examples; ELF structure, binutils, bloaty, static and dynamic linking, PLT/GOT, lazy binding, interposition, TLS models, RPATH/RUNPATH, linkers (ld, gold's deprecation, lld, mold), PE/COFF and Mach-O differences; template instantiation cost, C++20 modules and import std per compiler; cross compilation with sysroots, triples and zig c++. Use when choosing or reviewing compiler and linker flags, setting up LTO, PGO or BOLT, explaining or changing what the compiler generated for a hot function, investigating a missed inlining or vectorisation, reducing binary size or start-up cost, debugging a linking or loading problem, or building for another target.
---

# Compilers, code generation and binaries

This skill is about the distance between the C++ source and the instructions that run: which
switches change them, which source constructs steer the optimiser, how to read what came out, and
how the linker and loader put it in memory. Its position: the compiler is the first performance tool
and the cheapest, but every one of its levers is a hypothesis until the generated code has been read
and the effect measured on the target.

Every statement was checked against primary sources on 2026-11-26 and 2026-11-27 (the GCC 16.2
manual, the Clang and LLVM 23.1 documentation, Microsoft Learn for MSVC 19.51, the binutils 2.47
manual, the Linux man pages, the x86-64 psABI, and the repositories of BOLT, Propeller, AutoFDO, mold,
bloaty, LIEF, ELFIO and Zig); each reference file lists its sources. Thirteen C++ blocks are
published; eleven are complete programs, compiled without warnings and run on GCC 16.2, Clang 23.1
(with libstdc++ and with libc++) and MSVC 19.51, and on GCC and Clang again under ASan and UBSan
(exceptions are stated next to the example). Assembly, compiler reports and tool outputs that are
quoted were produced on Compiler Explorer on those dates. Multi-step pipelines (PGO, BOLT, Propeller)
and commands that need `perf` could not be run there and are marked "not executed".

Find the standard the target builds with first (`.claude/skills/cpp-standards/SKILL.md`). Build
flags belong to the repository: changing an optimisation level, `-march`, floating-point mode, LTO or
PGO is a task of its own, agreed with the user, with a measurement
(`.claude/rules/cpp/performance.md`). Nothing here authorises running git, installing tools or changing
a machine; commands are for the user to run.

## Reference files

| File | Read it for |
|---|---|
| `references/optimization-flags.md` | what `-O0`..`-O3`, `-Os`, `-Oz`, `-Og`, `-Ofast` and `/O1`, `/O2`, `/Ox` enable per the manuals; `-march`, `-mtune`, `-mcpu`, the x86-64 levels, `/arch`; `-ffast-math` sub-flag by sub-flag with a program that shows what breaks on four compilers; function multi-versioning (`target_clones`, IFUNC); frame pointers; PIC, `-fno-plt`, visibility, `-fno-semantic-interposition`; MSVC `/GL`, `/Gy`, `/Gw`, `/fp`; Intel ICX in outline; how to see what a build used |
| `references/lto-pgo-bolt.md` | what each step can and cannot do; GCC `-flto` and partitions, ThinLTO and full LTO with lld, MSVC LTCG; instrumented PGO on the three compilers; sampling PGO (AutoFDO) with `perf` branch records; context-sensitive PGO; BOLT and Propeller pipelines; hot/cold splitting, `--gc-sections`, identical-code folding; training profiles for latency-critical paths; validating a gain |
| `references/source-level-codegen.md` | `[[likely]]`/`[[unlikely]]`, `__builtin_expect`, `cold`/`hot`; inlining control; `[[assume]]`, `std::unreachable`, alignment promises; `__restrict` and strict aliasing; devirtualisation with the assembly from GCC and Clang; `constexpr`, `consteval`, `constinit`; vectorisation reports and pragmas on the three compilers |
| `references/reading-compiler-output.md` | assembly from the compiler and from the binary; Compiler Explorer as a workflow; what to look for in a hot function; `llvm-mca` and its limits; optimisation remarks, GIMPLE and RTL dumps, LLVM IR and the pass pipeline, `opt`, bisecting passes; undefined behaviour as an optimiser input, with five compiled cases and the flags and sanitizers that expose them |
| `references/binaries-and-linking.md` | ELF sections, segments, symbols, relocations; `readelf`, `nm`, `objdump`, `objcopy`, `strip`, `size`, `bloaty`, `ldd`, `LD_DEBUG`; LIEF and ELFIO; static against dynamic linking; GOT, PLT, lazy binding and `-z now`, interposition, TLS models with the generated code per flag; RPATH and RUNPATH; link order; GNU ld, gold (deprecated), lld, mold; linker scripts in outline; PE/COFF and Mach-O differences; a release-binary checklist |
| `references/templates-modules-cross.md` | template instantiation cost and `extern template`, identical-code folding shown with `nm`; C++20 modules and `import std` per compiler and CMake version; cross compilation: triples, sysroots, GCC and Clang, CMake toolchain files, `zig c++` with its current version and limits |

Related kit content, which this skill extends and does not repeat: the short toolchain chapter in
`.claude/skills/advanced-cpp-engineering/references/compiler-internals.md` (static-initialisation
order, ABI); published speed-up figures with their sources in
`.claude/skills/advanced-cpp-engineering/references/benchmarking-and-statistics.md`; where flags go
in CMake in `.claude/skills/cpp-build-tooling/references/warnings-hardening-sanitizers.md`; build
speed, compiler caches and modules in CMake in
`.claude/skills/cpp-build-tooling/references/build-speed-and-modules.md`; microbenchmarks in
`.claude/skills/cpp-testing/references/benchmarks.md`; SIMD in
`.claude/skills/low-latency-hpc-engineering/references/simd-and-vectorization.md`; finding the hot
function and measuring the tail in `.claude/skills/cpp-profiling-observability/SKILL.md`;
"only fails when optimised" and miscompilation triage in
`.claude/skills/cpp-debugging/references/method-and-triage.md`; what the hardening flags cost and
protect in `.claude/skills/cpp-security-hardening/SKILL.md`.

## 1. The order of work

1. **Measure first, on an optimised build.** Find the hot function with a profiler; a flag or an
   attribute applied to code that is not hot changes nothing a user can see.
2. **Read what the compiler generated** for that function, with the project's real compiler, version
   and flags (`references/reading-compiler-output.md`). Most questions ("is it inlined, is it
   vectorised, is the virtual call gone") are answered in a minute by the assembly and the
   optimisation remarks.
3. **Remove the obstacle in the source before reaching for a switch**: a call across a translation
   unit, possible aliasing, a virtual call in the loop, an exception path or an allocation inline in
   the hot code, a signed/unsigned mix that blocks a loop transformation.
4. **Then the build-wide levers, one at a time, each measured**: a deployment `-march`, LTO, PGO,
   post-link layout.
5. **Validate** with counters that match the mechanism and with the latency distribution on the path
   that matters, on a workload the profile was not trained on
   (`references/lto-pgo-bolt.md`, section 8).
6. **Keep the evidence** with the change: compiler version, flags, before-and-after numbers.
   Codegen is specific to a compiler release; re-check after an upgrade.

## 2. What costs time and where this skill makes it visible

| Cost on a hot path | How the toolchain creates or removes it | See it with |
|---|---|---|
| a call that is not inlined | translation-unit boundary without LTO; a shared-library boundary; `virtual`; `std::function`; a multi-versioned function | assembly (`call`), `-Rpass-missed=inline`, `-fopt-info-inline-missed` |
| an indirect branch | virtual call not devirtualised; PLT call | assembly (`call *`, `@PLT`); `perf stat -e branch-misses` |
| branch mispredictions and taken branches | layout: `[[unlikely]]`, `cold`, PGO, BOLT put the common path in a straight line | `perf stat -e branches,branch-misses`; BOLT `-dyno-stats` |
| instruction-cache and iTLB misses | code size and placement: inlining policy, template instances, hot/cold splitting, function order, huge pages for text | `perf stat -e L1-icache-load-misses,iTLB-load-misses`; `perf stat --topdown` (front-end bound); `bloaty` |
| reloads and missed vectorisation | possible aliasing; floating-point semantics; the `-O2` cost model | vectoriser reports; assembly (scalar `ss`/`sd` instructions, stack loads in the loop) |
| a first-call stall | lazy PLT binding; function-local static initialisation; thread-local wrapper; page faults on cold text | `LD_DEBUG=bindings`, `-z now`; assembly (`__cxa_guard_acquire`, `__tls_get_addr`) |
| start-up time | dynamic relocations, symbol lookup, static constructors | `LD_DEBUG=statistics`; `readelf -r`; `constexpr`/`constinit` |
| a slow rare path that should be fast | PGO trained on what is frequent marks the rare, critical path cold | `llvm-profdata show`; assembly of that path; its own latency histogram |

Tail latency is where layout and binding effects show: a mean barely moves when a cold page of text
is faulted in or a PLT slot is resolved, the maximum does. Report p50, p99, p99.9, p99.99 and the
maximum, from a histogram that is free of coordinated omission, for every change this skill
suggests.

## 3. Rules

### Flags

- **`-O2` is the baseline release level** on GCC and Clang, `/O2` on MSVC. `-O3` is a per-target or
  per-file decision backed by a measurement; on GCC it also changes the vectoriser's cost model.
- **Never `-Ofast`.** It is `-ffast-math` plus, on GCC, permission to introduce data races on
  stores; Clang has deprecated the option.
- **`-ffast-math` is seven flags; enable the one you need on the files that need it.**
  `-ffinite-math-only` deletes NaN checks, including the ones in input validation. A fast-math
  **link** sets FTZ/DAZ for the whole process.
- **`-march=native` is for the machine that builds.** Name the oldest CPU of the fleet
  (`-march=x86-64-v3`, `-mcpu=neoverse-n1`) and tune for the common one; use function
  multi-versioning for the few loops that gain from more.
- **One set of code-generation flags for everything that shares headers.** Mixed `-march`,
  `-O` levels or floating-point modes across translation units make the linker choose one body for
  each inline function and template instance.
- **Keep frame pointers in services that are profiled in production**
  (`-fno-omit-frame-pointer -mno-omit-leaf-frame-pointer`), and measure their cost instead of
  assuming it.
- **Compare compilers with the floating-point model stated.** ICX defaults to a fast model; GCC
  contracts to FMA across statements by default, Clang within an expression.

### LTO, PGO, layout

- **Adopt in order, measuring each step: LTO, then PGO, then BOLT or Propeller.**
- **LTO objects are tied to the compiler version.** One toolchain for the whole link unit;
  `gcc-ar`/`llvm-ar` for archives.
- **An instrumented profile is exact for its training run and wrong for everything else.** Train on
  the workload whose latency matters; on GCC use `-fprofile-partial-training` when coverage is
  incomplete; state `-fprofile-update=atomic` for threaded programs.
- **On Clang use `-fprofile-generate` (IR-level) for optimisation**; `-fprofile-instr-generate` is
  the coverage instrumentation.
- **BOLT needs `-Wl,--emit-relocs`, and with GCC `-fno-reorder-blocks-and-partition`.** The profile
  must come from the binary that is rewritten.
- **The profile is a build input.** Version it with the commit it came from; a build without it must
  fail, not fall back silently.
- **Test the final artifact.** LTO, PGO and BOLT each change which undefined behaviour is exploited.

### Source-level control

- **Profile data beats hints; hints are for what a profile cannot cover.** Put `[[unlikely]]` on the
  rare side and move rare work into a `cold`, non-inlined function.
- **`[[assume]]`, `std::unreachable`, `__restrict`, `pure` and `const` are unchecked promises.**
  Write one only for a fact that nearby code guarantees, keep an assertion beside it in checked
  builds, and never assume anything about external input.
- **`inline` is not an inlining request.** A missing inline is usually a missing definition (no LTO)
  or a boundary (`virtual`, shared library).
- **Prefer static dispatch on per-message paths**; mark leaf classes `final`; check the assembly for
  the indirect call.
- **Build tables with `consteval`, declare globals `constinit` or `constexpr`**: no start-up code,
  no guard check, no initialisation-order problem.
- **Read the vectoriser's report before adding a pragma**, and measure with realistic trip counts.
- **Undefined behaviour is not a performance feature.** A check placed after the undefined operation
  is removed; different compilers remove different things. Fix the source, and use `-fwrapv`,
  `-fno-strict-aliasing` or `-fno-delete-null-pointer-checks` as a deliberate policy or as a
  diagnostic, not as a patch.

### Binaries and linking

- **Link the latency-critical code statically with LTO; bind at start-up** (`-Wl,-z,relro,-z,now`).
  Lazy binding puts a symbol lookup on the first call of every imported function.
- **Shared libraries: hidden visibility by default and an explicit export macro.** On ELF, exported
  functions called inside their own library go through the PLT and are not inlined by GCC unless
  visibility, `-fno-semantic-interposition` or `-Bsymbolic-functions` says otherwise.
- **`thread_local` in a shared library costs a call per access** in the general-dynamic model;
  `initial-exec` or TLS descriptors and `constinit` reduce it.
- **Know which of `DT_RPATH` and `DT_RUNPATH` the binary has** (`readelf -d`); RUNPATH does not apply
  to dependencies of dependencies.
- **gold is deprecated; GNU ld has no ICF.** lld and mold are the maintained fast linkers; run the
  whole test suite when switching, because archive-order semantics differ.
- **Never run `ldd` on an untrusted file**; use `objdump -p` or `readelf -d`.
- **Budget code size** (`bloaty`, `size`) like latency: explain every jump between releases.

### Templates, modules, cross builds

- **Templates on the hot path are paid for by inlining**; an instantiation that is not inlined cost
  code size and bought nothing. `extern template` for the heavy, commonly used specialisations.
- **Modules remove repeated parsing, not instantiation**; a non-inline function in a module
  interface is an inlining boundary without LTO. GCC still needs `-fmodules` and calls the support
  experimental.
- **Cross builds: explicit triple, explicit sysroot, explicit CPU, no host libraries, tests under an
  emulator for correctness and on the target for performance.** `zig c++` is a convenient cross
  toolchain based on Clang 22 and libc++ in Zig 0.17: pin its version.

## 4. Review checklist for a change that touches flags or codegen

- [ ] Is there a measurement on an optimised build that names the hot function, and one after the
      change, with compiler version and flags recorded?
- [ ] Was the assembly of the hot function read before and after, and is the claimed effect visible
      in it (a call gone, a branch moved out of line, a vector width)?
- [ ] Does any new flag change floating-point results, data-race freedom or which CPUs can run the
      binary? Is that agreed, and limited to the files that need it?
- [ ] Are the flags identical for every translation unit that shares inline functions and templates?
- [ ] For each new `[[assume]]`, `unreachable`, `__restrict`, `pure`/`const`: where is the fact
      guaranteed, and which checked build verifies it?
- [ ] For each new `[[likely]]`/`[[unlikely]]`, `always_inline`, `noinline`: which measurement
      justified it, and does a profile (if the build uses one) agree?
- [ ] LTO/PGO/BOLT: is the profile representative of the latency-critical path, versioned, and is a
      missing or stale profile a build error? Was the shipped artifact the one tested?
- [ ] Shared library changes: export list reviewed (`nm -D --defined-only`), visibility hidden by
      default, no new lazy binding or general-dynamic TLS on a hot path?
- [ ] Binary checked: `NEEDED` list, RUNPATH, `BIND_NOW`, no executable stack, text size against the
      previous release?
- [ ] Sanitizer builds still pass at low optimisation on more than one compiler?
- [ ] Tail latency (p99.9, p99.99, maximum) reported for the affected path, not only the mean?

## 5. Tools named by this skill

Compilers: GCC 16.2, Clang/LLVM 23.1, MSVC 19.51, Intel ICX 2026.0 (outline), `zig c++` 0.17
(Clang 22). Profile and layout: `llvm-profdata`, `llvm-profgen`, `create_llvm_prof` and
`create_gcov` (AutoFDO 0.30.1), `perf2bolt`, `llvm-bolt`, `merge-fdata`, Propeller's
`generate_propeller_profiles`, MSVC `pgosweep` and `pgomgr`. Inspection: `objdump`, `readelf`,
`nm`, `size`, `strings`, `objcopy`, `strip`, `c++filt` (binutils 2.47) and their `llvm-` equivalents,
`llvm-mca`, `opt`, `llc`, `opt-viewer`, `bloaty` 1.1, `pahole`, `ldd`, `LD_DEBUG`, `dumpbin`,
Compiler Explorer. Linkers: GNU ld, lld 23, mold 3.0; gold only to say it is deprecated. Libraries:
LIEF 1.0, ELFIO 3.12. GIMPLE, RTL, LLVM IR and MIR are described in outline; MLIR is named only to
say that Clang's C++ pipeline does not use it. Build systems, compiler caches (ccache, sccache) and
package managers are the subject of `.claude/skills/cpp-build-tooling/SKILL.md`.
