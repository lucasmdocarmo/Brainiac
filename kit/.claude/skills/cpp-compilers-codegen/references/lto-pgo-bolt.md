# Link-time optimisation, profile-guided optimisation and post-link layout

Whole-program and profile-driven optimisation for GCC 16.2, Clang/LLVM 23.1 and MSVC 19.51: what each
step does, complete pipelines, the options that matter, and how to prove a gain. Checked on 2026-11-26
against the GCC manual, the Clang Users Manual, the LLVM documentation (ThinLTO, FatLTO, llvm-profdata,
llvm-profgen), the `ld.lld` manual page, the BOLT and Propeller repositories, the AutoFDO repository,
the Linux kernel's AutoFDO and Propeller documents and Microsoft Learn.

**None of the pipelines below was executed here**: they need a multi-step build, a workload and
`perf`, which the compile service used for this kit does not offer. What was checked by running: every
GCC and Clang compiler option named in this file was accepted by GCC 16.2 or Clang 23.1 on Compiler
Explorer in a build of a small program (instrumented builds were also run), and GNU ld's rejection of
`--icf` is quoted from that run. Tool options are from each tool's own manual.

No speed-up figure is given in this file. Published figures that could be traced to a source (ThinLTO,
PGO, AutoFDO, BOLT, Propeller, each with programs, hardware and year) are collected in
`.claude/skills/advanced-cpp-engineering/references/benchmarking-and-statistics.md`, section 8. The
gain on your binary is what section 8 of this file tells you how to measure.

## 1. What each step can and cannot do

| Step | Sees | Typical effects | Cannot do |
|---|---|---|---|
| per-file `-O2` | one translation unit | inlining and analysis inside the file | inline a function defined in another file |
| LTO | the whole link unit, as compiler IR | cross-file inlining, devirtualisation, constant propagation, dead-function removal, identical-function merging | know which code is hot |
| instrumented PGO | exact execution counts per branch and call target for the training run | inlining by real call frequency, block layout by real branch direction, hot/cold function splitting, indirect-call promotion, size optimisation of code never run | be better than its training workload |
| sampling PGO (AutoFDO) | sampled counts from an optimised binary, mapped back through debug information | the same decisions with approximate counts; profile can come from production | match instrumented precision |
| post-link layout (BOLT, Propeller) | the final machine code and its branch profile | basic-block and function order across the whole binary, hot/cold splitting, at a point where the profile no longer goes stale through later compiler passes | change inlining or anything above machine code (BOLT); work without relocations or metadata |

Order of adoption, each step measured before the next: LTO, then PGO, then post-link layout. The
steps overlap; their gains do not add up.

Why this is a hot-path subject: a latency-critical path that is rarely taken (the order that goes out
once a second while market data arrives a million times) is **cold by count**. A profile gathered from
a realistic run tells the compiler to optimise the busy path and to treat the critical one as cold:
size-optimised, moved out of line, not inlined. Section 7 covers how to train for the path that
matters rather than the path that is frequent.

## 2. Link-time optimisation

### GCC

```bash
# compile: GIMPLE bytecode goes into the object files
g++ -std=c++20 -O2 -flto -c feed.cpp -o feed.o
g++ -std=c++20 -O2 -flto -c book.cpp -o book.o
# link through the compiler driver, repeating the optimisation options
g++ -std=c++20 -O2 -flto=auto feed.o book.o -o app
# static libraries of LTO objects: the plugin-aware wrappers
gcc-ar rcs libcore.a feed.o book.o && gcc-ranlib libcore.a
```

From the manual:

- `-flto` and the optimisation level are given at compile time **and** at link time; the link must go
  through the GCC driver. With no `-O` at link time GCC uses the highest level seen in the objects.
- `-flto=n` runs the link-time code generation as `n` parallel jobs; `-flto=jobserver` uses GNU make's
  job server; `-flto=auto` uses the job server if there is one and otherwise the number of CPU
  threads.
- `-flto-partition=`: `balanced` (default: equally sized partitions), `1to1` (one per original file),
  `max` (one per symbol where possible; the manual calls it for internal testing only), `cache`
  (stable partitions for incremental LTO), `one` (exactly one partition), `none` (no partitioning:
  code generation runs directly from the whole-program analysis phase). Fewer
  partitions means fewer boundaries for late optimisations and a longer, more memory-hungry link.
- `-flto-incremental=<dir>` caches link-time translation units between builds.
- Objects are "slim" by default where the linker supports plugins (`-fno-fat-lto-objects`): they hold
  only bytecode and cannot be linked without LTO. `-ffat-lto-objects` adds machine code so the same
  object links either way, at the price of compiling everything twice.
- The bytecode is version-locked: objects built by one GCC release are rejected by another. Do not
  ship LTO static libraries to consumers with a different compiler.
- Use `gcc-ar`, `gcc-nm`, `gcc-ranlib` (or binutils with the plugin installed in `bfd-plugins`); plain
  `ar` without the plugin produces an archive whose LTO members the linker cannot index.
- `-fwhole-program` is not needed when the linker plugin is active: the plugin tells the compiler
  which symbols are visible from outside.
- Code-generation options that must agree across files (`-fPIC`, `-fno-strict-aliasing`, `-fwrapv`,
  `-ffp-contract`) are merged conservatively; the manual describes the rules. Keep one set of flags
  for all LTO objects.

### Clang and lld

```bash
# ThinLTO: per-module summaries, parallel back ends, incremental cache
clang++ -std=c++20 -O2 -flto=thin -c feed.cpp -o feed.o
clang++ -std=c++20 -O2 -flto=thin -c book.cpp -o book.o
clang++ -std=c++20 -O2 -flto=thin -fuse-ld=lld feed.o book.o -o app \
        -Wl,--thinlto-cache-dir=build/thinlto-cache -Wl,--thinlto-jobs=8
# full ("monolithic") LTO: one merged module
clang++ -std=c++20 -O2 -flto -fuse-ld=lld feed.o book.o -o app
# archives of bitcode objects
llvm-ar rcs libcore.a feed.o book.o
```

- **Full LTO** merges all bitcode into one module and optimises it serially: the best view, the most
  memory and time. **ThinLTO** keeps modules separate, links a summary index, imports only the
  functions worth inlining into each module, and runs the per-module back ends in parallel; the
  cache makes a relink after a small change recompile only the affected modules.
- Linkers that can drive it (ThinLTO documentation): `ld.lld`, gold with the LLVM plugin, Apple's
  `ld64`, `lld-link` for COFF. GNU ld (binutils 2.21.51.0.2 and later) also accepts the LLVM gold
  plugin (`LLVMgold.so`, installed in `bfd-plugins`), per LLVM's gold-plugin document. Whether
  another linker supports LTO for your compiler is a question for that linker's own documentation;
  mold's manual page does not describe it, so it is not stated here.
- `-ffat-lto-objects` (with `-flto` or `-flto=thin`) writes both bitcode and machine code; lld picks
  the bitcode unless `-fno-lto` is given at link time.
- `-fwhole-program-vtables` and `-fsanitize=cfi` need LTO and hidden LTO visibility
  (`references/source-level-codegen.md`, section 5).
- LLVM bitcode is not stable across major versions either: build the whole link unit with one
  toolchain.
- lld's own LTO knobs: `--lto-O<n>` (optimisation level of the LTO pipeline), `--lto-partitions=<n>`
  (code-generation parallelism for full LTO), `--thinlto-cache-policy=`.

### MSVC

```bat
cl /std:c++20 /O2 /GL /Gy /Gw /c feed.cpp book.cpp
link /LTCG /OPT:REF /OPT:ICF feed.obj book.obj /OUT:app.exe
```

- `/GL` (whole-program optimisation) stores an intermediate form in the `.obj`; `/LTCG` at link time
  generates the code. The linker restarts with `/LTCG` by itself if it meets a `/GL` object, at the
  cost of a slower link.
- `/LTCG:INCREMENTAL` re-generates only what changed.
- `/GL` objects are tied to the toolset version; Microsoft's documentation warns against shipping a
  `.lib` made of them. `DUMPBIN` and `EDITBIN` cannot read them.

### CMake

`CMAKE_INTERPROCEDURAL_OPTIMIZATION` or the `INTERPROCEDURAL_OPTIMIZATION` target property, after
`check_ipo_supported()`: see `.claude/skills/cpp-build-tooling/references/warnings-hardening-sanitizers.md`.
Read the generated command line in `compile_commands.json` to see which LTO flavour CMake passed
to Clang; add `-flto=thin` or `-flto` yourself only through the project's own options.

### What LTO costs

- Link time and memory: the link becomes a compile of the whole program. Budget CI for it.
- Undefined behaviour that was hidden by a file boundary becomes visible to the optimiser: a
  one-definition-rule violation, a type mismatch between a declaration and its definition, an
  uninitialised read. GCC reports some of these at link time (`-Wodr` and `-Wlto-type-mismatch`,
  both on by default). A program that "breaks under LTO" was already wrong.
- Debugging: more inlining across files; keep `-g` and test the debugger workflow on the LTO binary.

## 3. Instrumented PGO

### GCC

```bash
# 1. instrumented build (same optimisation level as the final build)
g++ -std=c++20 -O2 -flto=auto -fprofile-generate -fprofile-update=atomic \
    -fprofile-dir=build/pgo *.cpp -o app.instrumented
# 2. training run(s): writes .gcda files at exit, merging with existing ones
./app.instrumented --replay training-day.capture
# 3. optimised build from the same sources
g++ -std=c++20 -O2 -flto=auto -fprofile-use -fprofile-dir=build/pgo \
    -fprofile-partial-training *.cpp -o app
```

- `-fprofile-update=single|atomic|prefer-atomic`: the default is `single` (plain increments, wrong
  counts under threads) unless `-pthread` is on the command line, when the driver picks
  `prefer-atomic`. State `atomic` explicitly for multi-threaded programs. The manual warns that
  threads still running at exit can corrupt the profile: join them.
- `-fprofile-use` also enables a set of optimisations that GCC applies only with a profile:
  `-fbranch-probabilities`, `-fprofile-values`, `-funroll-loops`, `-fpeel-loops`, `-ftracer`, `-fvpt`,
  `-finline-functions`, `-fipa-cp-clone`, `-fpredictive-commoning`, `-fsplit-loops`,
  `-funswitch-loops`, `-fgcse-after-reload`, the vectorisers with the `dynamic` cost model,
  `-fprofile-reorder-functions`.
- **Code that the training never executed is optimised for size.** `-fprofile-partial-training` turns
  that off: functions without counts are compiled as if there were no profile. Use it whenever the
  training does not cover everything that matters, which for a latency-critical path is the usual
  case.
- A profile that does not match the source is an error by default (`-Wno-error=coverage-mismatch`
  downgrades it); a missing one is a warning (`-Wmissing-profile`).
- `-fprofile-correction` smooths counts made inconsistent by non-atomic updates. It is a repair for
  a profile gathered with `single`; prefer gathering it right.
- `-fprofile-prefix-path=` and `-fprofile-reproducible=` exist for builds in different directories
  and for reproducible profiles; `gcov-dump -l` prints a `.gcda` file.

### Clang

```bash
# 1. instrumented build: IR-level instrumentation
clang++ -std=c++20 -O2 -flto=thin -fuse-ld=lld -fprofile-generate=build/pgo \
        -fprofile-update=atomic *.cpp -o app.instrumented
# 2. training run(s): writes build/pgo/default_<id>.profraw, merged across runs
./app.instrumented --replay training-day.capture
# 3. convert (required even for one file)
llvm-profdata merge -output=build/app.profdata build/pgo/
# 4. optimised build
clang++ -std=c++20 -O2 -flto=thin -fuse-ld=lld -fprofile-use=build/app.profdata *.cpp -o app
```

- Clang has **two** instrumentations. `-fprofile-generate` instruments LLVM IR; the Users Manual
  recommends it for optimisation (lower overhead, smaller profiles, better results).
  `-fprofile-instr-generate` instruments in the front end and is the one for source coverage. Both
  kinds of profile are read by `-fprofile-use=` and `-fprofile-instr-use=`.
- The file name comes from `-fprofile-generate=<dir>` or the `LLVM_PROFILE_FILE` environment variable
  (which wins). Patterns: `%p` process id, `%h` host name, `%m` an identifier of the binary (with it the
  runtime merges successive runs into one file; `-fprofile-generate=<dir>` uses `default_%m.profraw`).
  `-fprofile-continuous` keeps the file in sync while the program runs, so a process that is killed
  or never calls `exit` still leaves a profile.
- `llvm-profdata merge -output=out.profdata a.profraw b.profraw`; weight one workload with
  `-weighted-input=3,a.profraw`; inspect with `llvm-profdata show --all-functions out.profdata`;
  compare two profiles with `llvm-profdata overlap`.
- **Context-sensitive PGO** (a second instrumentation after inlining):

  ```bash
  clang++ -O2 -fprofile-use=build/app.profdata -fcs-profile-generate=build/cspgo *.cpp -o app.cs
  ./app.cs --replay training-day.capture
  llvm-profdata merge -output=build/app.cs.profdata build/cspgo/ build/app.profdata
  clang++ -O2 -fprofile-use=build/app.cs.profdata *.cpp -o app
  ```

  `-fcs-profile-generate` cannot be combined with `-fprofile-generate` in one build; the second
  merge takes both the context-sensitive and the first profile.
- `-fprofile-list=<file>` limits instrumentation to listed functions or files;
  `-ftemporal-profile` records first-call order for start-up layout.
- When the code has changed so that Clang can no longer use the profile data for a function, it
  warns and compiles that function without it (Users Manual). Treat those warnings as errors in the
  release build.

### MSVC

```bat
cl /std:c++20 /O2 /GL /Gy /c *.cpp
link /LTCG /GENPROFILE *.obj /OUT:app.exe
app.exe --replay training-day.capture
link /LTCG /USEPROFILE *.obj /OUT:app.exe
```

- `/GENPROFILE` favours precise counts (64-bit counters by default), `/FASTGENPROFILE` favours a
  light instrumented binary (32-bit counters); both accept `EXACT` for thread-safe increments (the
  default is `NOEXACT`), `PATH`, `TRACKEH` and `PGD=<file>`.
- Each run writes `app!N.pgc`; the linker merges them into `app.pgd` at the `/USEPROFILE` step.
  `pgosweep` closes the current `.pgc` of a running process and starts a new one; `PgoAutoSweep` does
  it from code; `pgomgr` is the tool for adding `.pgc` data to a `.pgd` by hand.
- `/LTCG:PGINSTRUMENT` and `/LTCG:PGOPTIMIZE` are the deprecated spellings (since Visual Studio 2015).
- Supported for x86, x64 and ARM64 native targets.

## 4. Sampling PGO (AutoFDO)

No instrumented binary: profile the optimised binary, in production if needed, with branch records.

### Clang

```bash
# 1. the binary to profile: optimised, with the debug information that maps samples to source
clang++ -std=c++20 -O2 -gline-tables-only -fdebug-info-for-profiling \
        -funique-internal-linkage-names *.cpp -o app
# 2. sample taken branches with the last-branch record
perf record -b -e BR_INST_RETIRED.NEAR_TAKEN:uppp -o perf.data -- ./app --replay day.capture
# 3. convert
llvm-profgen --binary=./app --perfdata=perf.data --output=app.afdo
#    or, from the AutoFDO project:  create_llvm_prof --binary=./app --out=app.afdo
# 4. rebuild with the profile and the same debug-information options
clang++ -std=c++20 -O2 -gline-tables-only -fdebug-info-for-profiling \
        -funique-internal-linkage-names -fprofile-sample-use=app.afdo *.cpp -o app
```

- `-b` asks `perf` for branch stacks: LBR on Intel, BRS on AMD Zen 3 and LBR v2 on Zen 4 (the kernel's
  AutoFDO document names `/proc/cpuinfo` flags `brs` and `amd_lbr_v2`), and on Arm either SPE or ETE/ETM
  traces converted with `perf inject`. Without branch records, `create_llvm_prof --use_lbr=false`
  works from plain samples with a poorer profile. Virtual machines often do not expose LBR.
- The event in the Clang manual's example is `BR_INST_RETIRED.NEAR_TAKEN` with the `uppp` modifiers
  (user space, most precise); on AMD the kernel document uses
  `--pfm-events RETIRED_TAKEN_BRANCH_INSTRUCTIONS`.
- `-fdebug-info-for-profiling` adds discriminators that tell apart branches on one source line;
  `-funique-internal-linkage-names` gives `static` functions with the same name distinct symbols.
  `-fpseudo-probe-for-profiling` (in both builds) replaces line-based matching with probes that
  survive optimisation better; `-fsample-profile-use-profi` infers missing counts.
- A sampling profile ages gracefully: it is keyed by function and line offset, so a profile from last
  week's release still applies to most of this week's code. That is the property that makes a
  "profile from production, apply to the next build" loop workable.

### GCC

```bash
perf record -e br_inst_retired:near_taken -b -o perf.data -- ./app --replay day.capture
create_gcov --binary=./app.unstripped --profile=perf.data --gcov=app.afdo
g++ -std=c++20 -O2 -fauto-profile=app.afdo *.cpp -o app
```

The commands are the GCC manual's (`-fauto-profile`); `create_gcov` comes from the AutoFDO project.
`-fauto-profile` enables `-fprofile-correction` and the same profile-only optimisations as
`-fprofile-use`. GCC 16's release notes say AutoFDO is now tested regularly on AArch64 and that Arm
SPE was added as a profile source for the `gcc-auto-profile` script. GCC's AutoFDO support has had
less use than LLVM's: validate the result with extra care.

## 5. Post-link layout: BOLT and Propeller

### BOLT (part of the LLVM project, `bolt/`)

BOLT rewrites a linked x86-64 or AArch64 ELF binary: it disassembles it, rebuilds the control-flow
graphs, reorders basic blocks and functions from a branch profile, splits cold parts away, and writes
a new binary.

```bash
# 0. link with relocations kept; with GCC also switch off its own partitioning
clang++ -std=c++20 -O2 -flto=thin -fuse-ld=lld -fprofile-use=build/app.profdata \
        -Wl,--emit-relocs *.cpp -o app
#    g++ ... -fno-reorder-blocks-and-partition -Wl,--emit-relocs ...
# 1. profile with branch records
perf record -e cycles:u -j any,u -o perf.data -- ./app --replay day.capture
# 2. convert
perf2bolt -p perf.data -o app.fdata ./app
# 3. rewrite
llvm-bolt ./app -o app.bolt -data=app.fdata -reorder-blocks=ext-tsp -reorder-functions=cdsort \
          -split-functions -split-all-cold -split-eh -dyno-stats
```

From BOLT's README and option reference:

- **`--emit-relocs`** (`-q`) at link time lets BOLT move functions; without it BOLT can reorder only
  inside functions. Check with `readelf -S app | grep rela.text`. The binary must keep its symbol
  table (`strip -g` is acceptable, a full strip is not).
- **GCC builds: add `-fno-reorder-blocks-and-partition`.** The README states that BOLT is
  incompatible with that option, and GCC enables it at `-O2` on x86.
- Profile with cycles and branch stacks (`-j any,u`); the README recommends cycle events over
  `BR_INST_RETIRED.*` for BOLT, and about one billion instructions of coverage as reported by
  `-dyno-stats`. Without branch records, `perf2bolt -ba` accepts plain samples with lower quality.
  Where `perf` is not available, `llvm-bolt app -instrument -o app.instr` produces an instrumented
  binary that writes `/tmp/prof.fdata` (path set with `-instrumentation-file=`).
- `-reorder-blocks=ext-tsp` (layout for the instruction cache), `-reorder-functions=cdsort`
  (cache-directed sort; `hfsort`, `hfsort+`, `pettis-hansen`, `exec-count` are the alternatives; works
  only with relocations), `-split-functions` with `-split-all-cold` and `-split-eh` (cold blocks and
  exception landing pads out of the hot text), `-icf=safe|all`, `-dyno-stats` (taken branches and
  executed instructions before and after, from the profile), `-update-debug-sections` (rewrite DWARF
  for the new layout), `-hugify` (map the hot text on 2 MB pages at start-up).
- `merge-fdata *.fdata > combined.fdata` combines workloads.
- A BOLTed binary carries a `.note.bolt_info` section: `readelf -S app.bolt | grep bolt`.
- The profile must come from the **same binary** that BOLT rewrites; BOLT reports functions whose
  profile is stale.

### Propeller (github.com/google/llvm-propeller)

Propeller reaches a similar layout by relinking instead of rewriting: the compiler emits basic-block
sections and an address map, a tool turns a `perf` profile into a compiler profile and a linker
symbol order, and a second build applies both. It does not disassemble the binary, so it scales to
very large binaries and distributed builds; it needs Clang and lld (the kernel's Propeller document
asks for LLVM 19 or later) and the `generate_propeller_profiles` tool, which builds with Clang 19 or
newer.

```bash
# 1. build with the address map (on top of the PGO or AutoFDO build)
clang++ -O2 -fuse-ld=lld -fbasic-block-address-map ... -o app
# 2. profile with branch records, as for AutoFDO
perf record -b -e BR_INST_RETIRED.NEAR_TAKEN:uppp -o perf.data -- ./app --replay day.capture
# 3. make the two profiles
generate_propeller_profiles --binary=./app --profile=perf.data \
    --cc_profile=cc_profile.txt --ld_profile=ld_profile.txt
# 4. rebuild with them
clang++ -O2 -fuse-ld=lld -fbasic-block-sections=list=cc_profile.txt \
        -Wl,--symbol-ordering-file=ld_profile.txt -Wl,--no-warn-symbol-ordering ... -o app
```

Steps 1 and 3 use the option and tool names from the Propeller README and Clang's option reference
(`-fbasic-block-address-map`, `-fbasic-block-sections=list=`); the exact tool flags have changed
between Propeller releases (the kernel document shows `--out` and `--propeller_symorder`), so check
`generate_propeller_profiles --help` for the version in use. This pipeline is **unconfirmed as a
whole**: it was assembled from those three documents and not run.

### Compiler-side splitting and ordering without a post-link tool

| Option | Compiler | Effect |
|---|---|---|
| `-freorder-blocks-and-partition` | GCC, on at `-O2` for x86 | hot and cold basic blocks of a function go to different sections (`.text.unlikely`); needs a profile or `hot`/`cold` attributes to have much to work with |
| `-freorder-functions` | GCC, `-O2` | functions sorted into `.text.hot`, `.text.unlikely` and the rest; effective only with a profile or attributes |
| `-fprofile-reorder-functions` | GCC, with `-fprofile-use` | order by first execution, for start-up |
| `-fsplit-machine-functions` | Clang, x86 and AArch64 ELF | late hot/cold splitting of functions using the profile |
| `-fbasic-block-sections=all` | Clang | every basic block in its own section, for linker-driven ordering |
| `--symbol-ordering-file=<file>`, `--call-graph-profile-sort=cdsort\|hfsort\|none` | lld | explicit order; or order from the call-graph profile that a PGO build embeds (on by default) |
| `/ORDER:@file`, PGO function layout | MSVC linker | explicit order for packaged functions (`/Gy`); PGO orders automatically |

## 6. Smaller text: sections, garbage collection, identical-code folding

```bash
g++ -O2 -ffunction-sections -fdata-sections -c *.cpp
g++ *.o -Wl,--gc-sections -Wl,--print-gc-sections -o app          # GNU ld, lld, mold
clang++ *.o -fuse-ld=lld -Wl,--gc-sections -Wl,--icf=safe -Wl,--print-icf-sections -o app
```

- `-ffunction-sections`/`-fdata-sections` put each function and each datum in its own input section;
  `--gc-sections` then drops sections that nothing reachable from the entry point references. In a
  shared library every exported symbol is a root, so hidden visibility is what makes it effective.
- **Identical-code folding** merges functions whose machine code is byte-identical (template
  instantiations for `int` and `unsigned`, for pointers to different types). lld: `--icf=all`,
  `--icf=safe`, `--icf=none`; `safe` folds only functions whose address is not significant, `all`
  can make two different functions compare equal by address. `--keep-unique=<symbol>` exempts one.
  GNU ld has no ICF: `ld: unrecognized option '--icf=safe'` (GCC 16.2 on Compiler Explorer). mold
  3.0 has `--icf=safe|all|none`. GCC folds inside the compiler with `-fipa-icf`
  (`-O2`). MSVC: `/OPT:ICF` (on by default in a non-debug link, with `/OPT:REF`).
- Folding and garbage collection reduce the hot text's footprint in the instruction cache and iTLB
  only if the removed code was interleaved with hot code. Measure text size (`size app`,
  `bloaty app`) and iTLB misses (`perf stat -e iTLB-load-misses`), not just file size.
- A stack trace or a profile shows one name for all folded functions. That is confusing, not wrong.

## 7. Profiles for latency-critical code

- **Train on what must be fast, not on what is frequent.** A replay of a production day optimises the
  average. For a path whose worst case matters, add a training run that exercises that path
  heavily (weighted with `llvm-profdata merge -weighted-input`, or simply repeated for GCC, whose
  `.gcda` files accumulate), or exclude the critical functions from profile-based size optimisation:
  `-fprofile-partial-training` on GCC, `[[gnu::hot]]` on functions the profile would call cold (GCC
  ignores the attribute when a profile exists, so for GCC use the training run), and for Clang a
  profile in which the function has counts.
- **Keep the profile under version control or in an artifact store with the commit it came from.**
  The build is now a function of the profile. A build without it must fail loudly, not silently fall
  back (`-Werror=missing-profile` on GCC; check Clang's warnings).
- **Refresh on a schedule and on big changes.** Instrumented profiles are tied to the source
  structure; sampling profiles and BOLT profiles tolerate drift but decay.
- **Instrumented binaries are slow and are not for production.** Counter updates on every edge,
  atomically if asked, and file output at exit. Sampling is the production-safe way.
- **Check that the training covered the code**: `llvm-profdata show --all-functions --topn=50`,
  `gcov` on the `.gcda` files, or `llvm-bolt -dyno-stats`.

## 8. Validating a gain

A profile-driven build changes layout, and layout effects are the same size as measurement noise.

1. **Fix the method first** (`.claude/skills/advanced-cpp-engineering/references/benchmarking-and-statistics.md`):
   pinned cores, fixed frequency, the same input, enough runs for a confidence interval, and a
   comparison of distributions, not two single numbers.
2. **Measure the mechanism as well as the time.** `perf stat -e
   instructions,cycles,branches,branch-misses,L1-icache-load-misses,iTLB-load-misses ./app`
   before and after. Layout optimisation should lower taken branches, i-cache and iTLB misses and
   raise instructions per cycle; if the time moved and none of these did, suspect noise. Front-end
   bound share from `perf stat --topdown` says whether layout was the bottleneck at all.
3. **Measure the tail on the path that matters**: p50, p99, p99.9, p99.99 and the maximum from a
   histogram recorded in the program, on a workload the profile was **not** trained on. A gain that
   exists only on the training input is overfitting.
4. **Check the binary is the one you think**: `readelf -S app | grep bolt` for BOLT;
   `readelf -p .GCC.command.line app` when built with `-frecord-gcc-switches`; for PGO,
   compare a hot function's assembly between the two builds.
5. **Run the whole test suite on the final binary.** LTO, PGO and BOLT each change which undefined
   behaviour is exploited; BOLT additionally rewrites machine code. The artifact that ships is the
   artifact that is tested.
6. **Keep the baseline build in CI** so that a regression can be bisected to "source change" or
   "profile change".

## Sources

- GCC 16.2 manual, Optimize Options: `-flto`, `-flto-partition`, `-flto-incremental`,
  `-ffat-lto-objects`, `-fuse-linker-plugin`, `-fwhole-program`, `-fprofile-use`,
  `-fprofile-partial-training`, `-fprofile-correction`, `-fauto-profile`,
  `-freorder-blocks-and-partition`, `-freorder-functions`, `-fprofile-reorder-functions`, `-fipa-icf`;
  Instrumentation Options: `-fprofile-generate`, `-fprofile-update`, `-fprofile-dir`,
  `-fprofile-prefix-path`, `-fprofile-reproducible`. GCC 16 release notes (gcc.gnu.org/gcc-16/changes.html).
- Clang 23.1 Users Manual, "Profile Guided Optimization" (sampling profilers, instrumentation,
  `-fprofile-generate`, `-fcs-profile-generate`, `LLVM_PROFILE_FILE`, `-fprofile-list`,
  `-ftemporal-profile`); Clang Command Line Reference (`-fsplit-machine-functions`,
  `-fbasic-block-sections`, `-fbasic-block-address-map`, `-ffat-lto-objects`); clang.llvm.org/docs/ThinLTO.html;
  llvm.org/docs/FatLTO.html; llvm-profdata and llvm-profgen command guides.
- `ld.lld` manual page, release/23.x (`--icf`, `--keep-unique`, `--print-icf-sections`,
  `--symbol-ordering-file`, `--call-graph-profile-sort`, `--thinlto-cache-dir`, `--thinlto-jobs`,
  `--lto-O`, `--lto-partitions`, `--emit-relocs`); GNU ld manual (`--gc-sections`,
  `--print-gc-sections`, `--emit-relocs`); mold manual page (`docs/mold.md`, release 3.0.0).
- BOLT: `bolt/README.md` and `bolt/docs/CommandLineArgumentReference.md` in llvm/llvm-project.
- Propeller: README of github.com/google/llvm-propeller; AutoFDO: README of github.com/google/autofdo.
- Linux kernel documentation: "Using AutoFDO with the Linux kernel", "Using Propeller with the
  Linux kernel" (docs.kernel.org/dev-tools).
- Microsoft Learn: `/GL`, `/LTCG`, `/GENPROFILE` and `/FASTGENPROFILE`, `/USEPROFILE`,
  "Profile-guided optimizations", `/OPT`, `/Gy`, `/Gw`.
