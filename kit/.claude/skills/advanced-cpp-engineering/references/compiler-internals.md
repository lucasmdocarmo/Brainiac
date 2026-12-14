# Compiler Internals as an Architectural Force

The compiler and linker are stakeholders in every C++ architecture: they decide what abstractions
cost, what boundaries are real, how long builds take, and which bugs are legal for the optimizer
to exploit. Design with the toolchain, not despite it.

## The optimization pipeline (what to rely on, what to verify)

- Frontend → IR → optimization passes → codegen. The passes that shape design: **inlining** (the
  gateway optimization - enables constant propagation, dead-code elimination, vectorization
  across what used to be call boundaries), **devirtualization** (a virtual call becomes direct -
  and then inlinable - when the compiler proves the dynamic type: final classes/methods, local
  provenance, LTO whole-program view), **SROA/mem2reg** (LLVM's scalar replacement of aggregates
  and promotion of memory to registers: your small structs live in registers),
  **auto-vectorization** (needs contiguous access and no cross-iteration deps - a data-layout
  property, i.e., yours). The switches: GCC enables `-fdevirtualize` and
  `-fdevirtualize-speculatively` at `-O2`, and `-Wsuggest-final-types` /
  `-Wsuggest-final-methods` name the classes and functions where `final` would let it
  devirtualize more; Clang's whole-program devirtualization is `-fwhole-program-vtables`, which
  requires `-flto` and applies to classes with hidden LTO visibility.
- Consequence for design: "zero-cost abstraction" is real *within an optimization boundary* and
  verifiable - check Compiler Explorer or the optimization remarks (Clang `-Rpass=inline`,
  `-Rpass-missed=loop-vectorize`; GCC `-fopt-info-inline`, `-fopt-info-vec-missed`; MSVC
  `/Qvec-report:2` for the vectorizer) rather than assuming either way. A lambda passed to a
  template can be inlined into the loop; the same logic behind a virtual call across a
  shared-library boundary cannot. Where you place boundaries decides which of the two you get.
- **Optimization boundaries** the compiler cannot see across: translation units (without LTO),
  calls into another shared library, function-pointer/virtual calls it cannot devirtualize, and
  anything marked `noinline`. (`extern "C"` changes linkage and name mangling only; it is not an
  optimization boundary when the definition is visible.) Architecture translation: keep hot paths within one
  optimization domain; static-link + LTO the performance-critical binary.

## LTO, PGO, BOLT (free performance that costs process)

- **LTO/ThinLTO**: whole-program optimization across TUs - cross-module inlining and
  devirtualization; ThinLTO keeps link times sane at scale. Requires build-system buy-in.
- **PGO**: profile a representative workload, recompile; compiler lays out hot/cold code, weights
  branches, inlines by real frequency. The architectural cost: a maintained, representative
  profiling scenario in CI (an unrepresentative profile can *pessimize*).
- **BOLT/post-link layout** for very large binaries: reorders functions and basic blocks for
  i-cache/iTLB.
- Expected magnitudes: no percentage is given here. The published figures that could be traced to
  a source (ThinLTO, PGO in Chrome, Clang and rustc, AutoFDO, BOLT, Propeller, each with its
  programs, hardware and year) are in `benchmarking-and-statistics.md` (section 8); the gain on
  your binary is something to measure, step by step, because stacking is sub-additive.

### The runnable workflow (this is the one to hand someone)

```bash
# --- Clang, instrumented PGO + ThinLTO ---
clang++ -std=c++20 -O2 -flto=thin -fprofile-generate=./prof -o app.inst *.cpp
./app.inst <representative workload>                 # must be representative or PGO pessimizes
llvm-profdata merge -output=app.profdata ./prof/*.profraw
clang++ -std=c++20 -O3 -flto=thin -fprofile-use=app.profdata \
        -Wl,--thinlto-cache-dir=.thinlto-cache -o app *.cpp

# --- Clang, sampling PGO (AutoFDO): no instrumented build, profile production directly ---
# the profiled binary must carry line tables: build it with
#   -gline-tables-only -fdebug-info-for-profiling -funique-internal-linkage-names
perf record -b -e cycles:u -o perf.data -- ./app <workload>     # -b needs branch records (LBR on Intel)
llvm-profgen --binary=./app --perfdata=perf.data --output=app.afdo
clang++ -O3 -flto=thin -gline-tables-only -fdebug-info-for-profiling \
        -funique-internal-linkage-names -fprofile-sample-use=app.afdo -o app *.cpp

# --- GCC ---
g++ -std=c++20 -O2 -flto=auto -fprofile-generate -fprofile-dir=./prof -o app.inst *.cpp
./app.inst <workload>
g++ -std=c++20 -O3 -flto=auto -fprofile-use -fprofile-dir=./prof \
    -fprofile-correction -fprofile-partial-training -o app *.cpp

# --- BOLT, after either of the above ---
clang++ ... -Wl,--emit-relocs -o app                 # relocations must survive the link
# With GCC, add -fno-reorder-blocks-and-partition: BOLT cannot process binaries built with
# -freorder-blocks-and-partition, which its README says GCC 8 and later enable by default.
perf record -e cycles:u -j any,u -o bolt.data -- ./app <workload>
perf2bolt -p bolt.data -o app.fdata ./app
llvm-bolt ./app -o app.bolt -data=app.fdata \
  -reorder-blocks=ext-tsp -reorder-functions=cdsort -split-functions -split-all-cold -dyno-stats
```

CMake equivalent for the LTO half: call `check_ipo_supported()` (module `CheckIPOSupported`) and
then either `set(CMAKE_INTERPROCEDURAL_OPTIMIZATION ON)` for every target created afterwards or
the `INTERPROCEDURAL_OPTIMIZATION` property on one target. PGO has no portable CMake abstraction -
wire it as two build presets.

The failure modes, which matter more than the flags:

- **A stale or unrepresentative profile actively pessimizes.** GCC treats code with no profile data
  as cold and optimizes it for size; `-fprofile-partial-training` disables that for partially
  covered binaries. Regenerate the profile whenever the workload or the code shape changes, and
  keep the profiling scenario in CI as a maintained artifact, not a one-off.
- **LTO with static libraries needs the wrapper tools**: `gcc-ar`/`gcc-ranlib` (or
  `llvm-ar`/`llvm-ranlib`), or the IR in the archive is invisible to the linker.
- **Shared libraries built with GCC need `-fno-semantic-interposition`** to let intra-library
  calls inline and devirtualize; without it GCC must assume that an exported symbol can be
  replaced at load time (an `LD_PRELOAD`, for example) and does not optimize across it. Pair with
  `-Wl,-Bsymbolic-functions` at link time when the ABI allows.
- **`-march=native` is not deployable** if the build host differs from the target fleet. Pick the
  actual floor (`-march=x86-64-v3` is the usual modern answer) and pair it with `-mtune=` for the
  dominant part, or build multi-versioned hot functions with `__attribute__((target_clones(...)))`.
- **Debuggability**: PGO+LTO+BOLT binaries need `-g` kept and split debug info (`-gsplit-dwarf`,
  and `--gdb-index` with lld), or the crash dumps from the fastest binary you ship are the least
  readable.
- **Reproducibility**: profile data makes the build input-dependent. Version the profile alongside
  the source, or the build is no longer hermetic and "it was fast last week" is unfalsifiable.
- Decide these in the build architecture up front - they prefer static linking and shape the CI
  pipeline. Published gains are in `benchmarking-and-statistics.md` (section 8).

## Undefined behavior is the contract (teach it as such)

The optimizer assumes UB never happens and transforms accordingly: signed overflow "can't" wrap
(loops get vectorized on that assumption), null "can't" be dereferenced (checks after use get
deleted), data races "can't" occur (reads get hoisted/cached). Therefore:

- UB is not "works on my machine"; it is "the compiler may delete your safety check at -O2, next
  release." The documented mechanisms: GCC's `-fdelete-null-pointer-checks` (on by default on
  most targets) lets it "assume that programs cannot safely dereference null pointers", so a null
  check after a dereference can go; `-faggressive-loop-optimizations` (on by default) assumes
  loops do not overflow a signed integer or index out of bounds; and the effect is not confined
  to what follows the bad operation - up to C++23 the standard places no requirement on a program
  that reaches undefined behaviour, "not even with regard to operations preceding the first
  undefined operation" (C++23 [intro.abstract]; R. Chen, "Undefined behavior can result in time
  travel", 2014). The C++26 draft limits this to what comes after the last observable checkpoint.
- Architecture response: sanitizers as CI gates (ASan+UBSan on all tests, TSan on concurrent
  targets, MSan (Clang only) or hardened allocators where inputs are hostile), fuzzing (libFuzzer/AFL++) on every
  parser/decoder boundary, `-ftrapv`/`-fwrapv` decisions made explicitly, warnings-as-errors with
  a curated clang-tidy profile. These are architecture because they are *gates*, not habits.
- Aliasing: type-punning through casts is UB (use `memcpy`/`bit_cast`); `restrict`-style promises
  only where provable - aliasing pessimism is a top reason auto-vectorization silently fails.

## ABI: the promise you didn't know you made

- The Itanium C++ ABI (GCC and Clang on Linux, macOS and most non-Windows targets; MSVC has its
  own ABI) governs name mangling, vtable layout, object layout, exception tables.
  Breaks come from: changing class members/virtual order in exported types, differing standard
  libraries (libc++ documents compatibility with libstdc++ only "for some low-level features such
  as exception objects, rtti and memory allocation", not for the layout of `std` types), mixing
  debug and release runtime libraries on MSVC (objects built with a different
  `_ITERATOR_DEBUG_LEVEL` or runtime library fail to link, error LNK2038; memory allocated by
  one CRT and freed by another corrupts the heap), and dual-ABI strings. The Core Guidelines
  state the consequence as rule I.26: for a cross-compiler ABI, use a C-style subset.
- The libstdc++ `std::string` transition is the canonical lesson: C++11 forbade copy-on-write
  strings, and libstdc++ changed the layout in GCC 5.1 behind the `_GLIBCXX_USE_CXX11_ABI` macro
  (the "dual ABI"). An STL type in a public
  signature makes *the STL's* layout your public contract. Hence the stable-edge toolkit
  (`.claude/skills/advanced-cpp-engineering/references/architecture-patterns.md`): C facades,
  PIMPL, opaque handles, no STL/exceptions across the edge.
- Exceptions through C frames, or between modules built with different C++ runtimes: not
  something to rely on - catch at the edge, translate to status.
- Within one statically-linked binary built by one toolchain, ABI is a non-issue - one more reason
  the default reference architecture is static.

## Program startup: static initialization order

Every object with static storage duration lands in one of three phases, and which phase is decided
by the form of its initializer, not by where it is written.

- **Phase 1 - static initialization**, before the program runs: constant initialization for a
  variable whose initializer is a constant expression, zero-initialization for every other one.
  The result is bytes in the image - on ELF, `.rodata` when read-only, `.data` when mutable and
  non-zero, `.bss` when all-zero (zero bytes on disk, zero-filled by the loader's mapping).
  Startup cost: none.
- **Phase 2 - dynamic initialization**, running the remaining initializers; on ELF platforms from
  `.init_array` before `main` (the standard also allows an implementation to defer it until
  before the first use of something defined in that TU). Within one TU it is *ordered* by
  definition order, with real exceptions: implicitly or explicitly instantiated static data
  members of class templates and variable templates are **unordered**, and inline variables are
  only **partially ordered** (an inline variable is initialized before a later variable only if
  it is defined before it in every TU that defines the later one). Across TUs the order of
  ordered variables is **unspecified** - the linker may emit `.init_array` entries in any order
  it likes.
- **Phase 3 - destruction**, in reverse order of the completion of construction (on Itanium-ABI
  platforms, `__cxa_atexit`-registered destructors in reverse order of registration), inheriting
  phase 2's cross-TU indeterminacy exactly.

**The static initialization order fiasco** is a phase-2 object in TU A reading a phase-2 object in
TU B. It is not a race and not a coin flip: for a fixed toolchain and link line it is deterministic
and reproducible, which is precisely why it passes CI for a year and then fires when someone
reorders sources in `CMakeLists.txt`, adds a static library, or enables LTO. Signature at the crash
site: the stack is inside a constructor, `main` has not been entered, and the dependency reads as
null/empty/zero rather than as garbage, because every static object is zero-initialized before
any dynamic initialization runs.

Why `constexpr` dissolves it: phase 1 completes for **every** static object in **every** TU before
phase 2 begins for any of them, so a constant-initialized object is never a participant in the
ordering at all. The guarantee is not that the compiler resolves a cross-TU dependency graph -
there is no cross-TU scheduler. A constant expression may not read an object that is not itself
constant-initialized, so the dependency is unrepresentable. The type system forecloses the problem;
nothing schedules around it. This is the same move as `constexpr` table-building under "Builds at
scale" below: work that moves to compile time cannot fail at phase 2.

Fixes, strongest first:

| Rank | Tool | Guarantees | Residual cost |
|---|---|---|---|
| 1 | No global at all - construct at the top of `main`, inject downward | Ordering is your call graph, and it is visible | Requires the DI discipline in `design-patterns.md` |
| 2 | `inline constexpr` (C++17) | Constant init, literal type, constant destruction, one entity across all TUs | Value must be computable at compile time |
| 3 | `constinit` (C++20) | Constant init for a *mutable* global | **Destruction order fiasco survives** unless the destructor is trivial |
| 4 | Function-local `static` (Meyers) | Thread-safe initialization on first use, guaranteed since C++11 | Guard byte load + branch per call, blocks constant folding and inlining of the value, registers a destructor |
| 5 | Namespace-scope object with a non-trivial constructor reading another TU | Nothing | This is the bug |

Traps to state explicitly when teaching this:

- `constinit` is not `constexpr`. It constrains initialization only and does not imply `const`. A
  `constinit` global with a non-trivial destructor still teardown-orders against every other TU.
  Fix it with a trivial destructor or a deliberate leak (construct into aligned storage and never
  destroy), not by adding `constinit` and declaring victory.
- At namespace scope `constexpr` implies `const`, and `const` at namespace scope implies **internal
  linkage**: every includer gets a private copy with its own address. Harmless for an `int`,
  wasteful for a 4 KB lookup table, an outright bug if addresses are compared. `inline constexpr`
  (C++17) restores external linkage and collapses it to one entity.
- `constexpr` on a *function* permits compile-time evaluation and does not require it. Only
  `consteval`, or use in a context that demands a constant expression, forces it. `constexpr` on a
  *variable* does guarantee constant initialization - the asymmetry is the common misreading.
- The Meyers singleton's threading hazard is a C++03 artifact. Since C++11 the standard requires
  concurrent callers to wait for the initialization; Itanium-ABI compilers implement that with
  `__cxa_guard_acquire`/`__cxa_guard_release`, and MSVC does so since Visual Studio 2015
  (`/Zc:threadSafeInit`, on by default). The steady-state cost is a guard check per call. Reject it for the real reasons - it defeats constant folding
  and converts an initialization-order bug into a destruction-order bug - not for a race that no
  longer exists.
- `thread_local` is the same shape one level down: `constinit` removes the TLS wrapper's
  initialization check from every access on the hot path.
- Ordering hacks that are not fixes: `__attribute__((init_priority))` (GCC and Clang) and the
  Schwarz counter (the classic `<iostream>` mechanism; libstdc++ since GCC 13 constructs the
  standard streams inside the library instead) work only within one linked binary and one toolchain, and they
  encode link-order assumptions that the next refactor breaks. Treat them as legacy interop, never
  as a design.

## Builds at scale (compile time is a design force)

- Cost drivers: header fan-out (every include is recompiled into every includer), template
  instantiation repetition, LTO link time. Levers, in order: header discipline + forward
  declarations, PIMPL firewalls on churn-heavy interfaces, precompiled headers for the stable
  prefix (`target_precompile_headers`, CMake 3.16), explicit template instantiation for hot
  templates, C++20 modules at library boundaries (a named module does not export macros), a
  compiler cache (ccache, sccache) or distributed compilation (distcc, Icecream), ThinLTO.
  Find the offenders first: Clang's `-ftime-trace` writes a per-file trace, GCC's
  `-ftime-report` prints the time per pass.
- `constexpr`/`consteval` architecture: moving validation and table-building to compile time
  (parsers for config DSLs, generated lookup tables, unit checks in the type system) converts
  runtime failure classes into compile errors - a correctness *and* startup-latency tool, and the
  only clean answer to the initialization order fiasco above. The trade is compile time; spend it
  on invariants, not party tricks.
- Reproducible builds (pinned toolchains, hermetic deps) are a supply-chain and debuggability
  requirement: a crash dump is only as good as the exact binary you can rebuild. The compiler
  side: `-ffile-prefix-map=old=new` removes the build directory from the output, and the
  `SOURCE_DATE_EPOCH` environment variable fixes `__DATE__` and `__TIME__` (GCC).

## Review checklist (toolchain)

- Are hot paths inside one optimization domain (static+LTO), or does a `.so`/virtual boundary cut
  them? Was "zero-cost" verified or assumed?
- LTO/PGO evaluated before code got uglier? Profile workload representative and maintained?
- Sanitizer/fuzzer gates in CI on the right targets? UB assumptions (overflow, aliasing) explicit?
- Any STL types, inline functions, or exceptions crossing an ABI edge that must stay stable?
- Build-time budget stated? Header/module strategy for the top offenders?
- Which globals exist, and which initialization phase is each in? Does any phase-2 global read
  another TU's phase-2 or phase-3 state? Any namespace-scope `constexpr` in a header missing
  `inline`? Any `constinit` object carrying a non-trivial destructor?
