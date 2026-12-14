# Templates and modules as build and codegen matters, and cross compilation

Three subjects that sit between the language and the toolchain: what template instantiation costs in
compile time and code size and how to control it; the state of C++20 modules and `import std` per
compiler; and building for a machine other than the build host, including `zig c++` as a cross
toolchain. Checked on 2026-11-26 and 2026-11-27 against the GCC 16.2 manual and release notes, the
Clang and libc++ documentation, Microsoft Learn, the CMake 4.5 manual, Clang's cross-compilation
document and Zig's download page, overview and 0.17.0 release notes. The example program was compiled
without warnings and run on GCC 16.2, Clang 23.1 (libstdc++ and libc++) and MSVC 19.51, and under
ASan and UBSan. Shell commands were not executed unless a result is quoted.

Template language rules (deduction, SFINAE, concepts) are not this file's subject: see
`.claude/skills/advanced-cpp-engineering/references/templates-and-compile-time.md`. How to set up a
modules build in CMake is in `.claude/skills/cpp-build-tooling/references/build-speed-and-modules.md`;
this file states what each compiler supports and what modules do to generated code.

## 1. Templates: what instantiation costs

How the toolchain handles instances (GCC manual, "Where's the Template?"): each translation unit
that uses a specialisation compiles its own copy, emitted as a COMDAT group with a weak symbol, and
the linker keeps one. Consequences:

- **Compile time is paid per translation unit**, for parsing the template and for instantiating and
  optimising every specialisation used there, even though all but one copy is thrown away at link
  time.
- **Object files and static libraries grow** by the duplicated copies; the final binary does not,
  apart from what follows.
- **Code size in the final binary grows with the number of distinct specialisations.** `sum_of<int>`
  and `sum_of<unsigned>` are two functions even when their machine code is identical, unless the
  linker folds them. The hot path's instruction-cache footprint is the sum of the specialisations it
  really executes.
- **Each copy is optimised with its translation unit's flags.** Two translation units built with
  different `-march`, `-O` level or `-ffast-math` produce different bodies for the same inline
  function or template instance, and the linker picks one of them for the whole program. That is a
  one-definition-rule violation with no diagnostic; keep flags uniform across everything that shares
  headers.

```cpp
// C++17
#include <cstddef>
#include <cstdint>

// The definition is visible, so any translation unit that uses sum_of<T> would instantiate it.
template <typename T>
T sum_of(const T* values, std::size_t count) {
    T total{};
    for (std::size_t i = 0; i < count; ++i) {
        total += values[i];
    }
    return total;
}

// Explicit instantiation declaration (C++11), normally in the header: "this specialisation is
// instantiated somewhere else; do not instantiate it here".
extern template std::int64_t sum_of<std::int64_t>(const std::int64_t*, std::size_t);

// Explicit instantiation definition, in exactly one source file: the one copy.
template std::int64_t sum_of<std::int64_t>(const std::int64_t*, std::size_t);

// Three implicit instantiations with different types; two have identical machine code.
std::int32_t sum_int(const std::int32_t* v, std::size_t n) { return sum_of(v, n); }
std::uint32_t sum_unsigned(const std::uint32_t* v, std::size_t n) { return sum_of(v, n); }
std::int64_t sum_long(const std::int64_t* v, std::size_t n) { return sum_of(v, n); }

int main() {
    const std::int32_t a[3] = {1, 2, 3};
    const std::uint32_t b[3] = {1, 2, 3};
    const std::int64_t c[3] = {1, 2, 3};
    return (sum_int(a, 3) == 6 && sum_unsigned(b, 3) == 6U && sum_long(c, 3) == 6) ? 0 : 1;
}
```

`nm -C --defined-only` on the Clang 23.1 build (`-O1 -fno-inline -fuse-ld=lld`, Compiler Explorer),
without and with `-ffunction-sections -Wl,--icf=all`:

```text
without ICF                                        with --icf=all
18d0 W int sum_of<int>(...)                        1800 W int sum_of<int>(...)
18f0 W unsigned int sum_of<unsigned int>(...)      1800 W unsigned int sum_of<unsigned int>(...)
18b0 W long sum_of<long>(...)                      17d0 W long sum_of<long>(...)
```

The `int` and `unsigned` instances share one address after folding; the `long` one differs in
machine code and stays.

### Controlling it

| Technique | Effect | Cost |
|---|---|---|
| `extern template` in the header + one explicit instantiation definition | other translation units do not instantiate that specialisation: less compile time, smaller objects | the listed specialisations must be maintained; an inline function inside an `extern template` class may still be inlined by the compiler (the declaration suppresses the out-of-line copy, not inlining) |
| move type-independent work into a non-template function (a base class or helper taking `void*`/size, a `std::span<const std::byte>`) | one copy of the heavy code; thin typed wrappers | one extra call unless inlined; less type information for the optimiser |
| identical-code folding at link time (`--icf=safe` in lld and mold, `/OPT:ICF` in MSVC) and inside GCC (`-fipa-icf`, `-O2`) | byte-identical instances become one | `--icf=all` makes distinct functions compare equal by address (`references/lto-pgo-bolt.md`, section 6) |
| fewer distinct specialisations on the hot path (one integer width, one policy) | smaller hot text | less generality |
| `-fno-implicit-templates` (GCC) | nothing is instantiated implicitly; every instance needs an explicit instantiation | a whole-project discipline; rarely worth it today |

The GCC manual's own advice for avoiding duplicate instances is the first row: an explicit
instantiation in one object file and `extern template` declarations elsewhere.

### Measuring

| Question | Tool |
|---|---|
| where does the compile time of this file go | Clang `-ftime-trace` (a JSON trace per translation unit with `InstantiateFunction`, `InstantiateClass` and optimiser events; open in a trace viewer); GCC `-ftime-report` (a table per phase, including template instantiation) |
| which instantiations are the expensive ones across the build | ClangBuildAnalyzer over the `-ftime-trace` files (github.com/aras-p/ClangBuildAnalyzer; per its README it aggregates the traces of a whole build with `--start`, `--stop` and `--analyze` and lists the slowest files to parse and generate code for, the templates that took longest to instantiate and the most expensive headers; latest release 1.6.0, January 2025) |
| what did the template turn into | `nm -C -S --size-sort app \| tail -40`; `bloaty app -d symbols`; with debug information `bloaty app -d compileunits` |
| how many copies of one template | `nm -C app \| grep -c 'sum_of<'` |
| is recursion depth the limit | `-ftemplate-depth=<n>` (GCC and Clang) raises the instantiation-depth limit; hitting it usually means the metaprogram should use a fold expression, a pack expansion or a `constexpr` function instead of recursion |

Rules for hot-path code:

- A template parameter instead of a virtual call or a `std::function` gives the optimiser the
  callee's body: that is the reason to pay for templates on the hot path. Verify the inlining
  (`references/source-level-codegen.md`, section 2); a template that is instantiated but not inlined
  has cost code size and bought nothing.
- Heavy headers (`<regex>`, `<algorithm>` with ranges, big expression-template libraries) cost
  compile time in every includer whether or not anything is instantiated. Keep them out of widely
  included headers; forward-declare; use the standard `<iosfwd>`.
- Compile-time programming (`constexpr`, `consteval`, concepts) moves cost from run time to compile
  time. Budget the build like any other resource and measure it with the tools above.

## 2. C++20 modules: state on 2026-11-26

What a named module changes for the build and the generated code:

- The interface is compiled once into a binary module interface (BMI); importers read the BMI
  instead of re-parsing text. Templates and inline functions exported from a module are still
  instantiated and optimised in each importer that uses them: a module does not remove the cost in
  section 1, it removes repeated parsing.
- A BMI is not a distribution format. Clang's documentation says BMIs depend on the compiler and the
  flags; GCC's CMIs and MSVC's `.ifc` files are likewise tied to the compiler version and options.
  Ship the interface source, build the BMI in the consumer's build.
- Macros do not cross a named module's boundary. Names not exported are not visible to importers but
  still have linkage unless given internal linkage; non-inline functions defined in a module
  interface are emitted once, in the object of the interface unit, so importers call them. Without
  LTO that is an inlining boundary that a header-only library would not have: mark small hot
  functions `inline` in the interface, or use LTO.
- Build order now depends on source content (who imports what), so the build system must scan
  sources first; a compile cache must understand modules (the ccache 4.14 manual says it does not).

| Compiler | Named modules | `import std;` | Notes |
|---|---|---|---|
| GCC 16.2 | supported behind **`-fmodules`**; the GCC 16 release notes still call modules support "experimental". Not enabled by `-std=c++20`, although GCC 16 made `-std=gnu++20` the default language mode | `std` and `std.compat` since GCC 15 (also in C++20 mode); GCC 16 adds `--compile-std-module` to build them before the listed sources | GCC calls its BMIs compiled module interfaces (CMIs) and locates them through a module mapper; header units with `-fmodule-header` |
| Clang 23.1 | supported: `--precompile` (two-phase) or `-fmodule-output` (one-phase); importers find BMIs with `-fmodule-file=<name>=<file.pcm>` or `-fprebuilt-module-path=`; Clang's status page lists the old Modules TS option `-fmodules-ts` as superseded | with libc++: the `std` and `std.compat` module sources are shipped and built by the user's build system; libc++'s page calls its modules "an experimental feature" | the "reduced BMI" (`--precompile-reduced-bmi`, `-fmodules-reduced-bmi`) leaves out what importers do not need |
| MSVC 19.51 | supported since Visual Studio 2019 16.8 (`/std:c++20` or later; `.ixx` interfaces, `.ifc` BMIs) | `std` and `std.compat` since Visual Studio 2022 17.5; the modules are built from `std.ixx` and `std.compat.ixx` shipped with the toolset | Microsoft's conformance table still lists the paper for the standard-library modules (P2465R3) as "no" although the feature ships; the tutorial is the document to follow |
| CMake 4.5 | `FILE_SET CXX_MODULES` since 3.28; needs MSVC toolset 14.34+, Clang 16+ or GCC 14+, with the Ninja or Visual Studio generators | `import std` support "added in version 4.5": Clang 18.1.2+ (libc++ or libstdc++), MSVC toolset 14.36+, GCC 15+ (16+ on macOS); Ninja generators only | cmake-cxxmodules(7) |

Decision guidance:

- For a new library that controls its toolchain (one modern compiler, CMake 3.28+, Ninja), named
  modules are usable. For a code base that must build with several compilers and older versions,
  headers remain the common denominator; precompiled headers and include hygiene give most of the
  build-time gain without the tooling risk.
- Header units (`import <vector>;`) have the weakest build-system support: cmake-cxxmodules(7)
  states "Header units are not supported". Do not design around them.
- `import std;` is a C++23 library feature; GCC's release notes say its `std` modules also work in
  C++20 mode, and CMake 4.5 offers `import std` for C++20 and newer. Whether it shortens a given
  build is a measurement.
- Test modules builds with the sanitizers and with LTO early: those combinations get less use than
  header builds.

## 3. Cross compilation

Terms: the **build** machine compiles, the **host** (in GNU terminology; CMake calls it the target
system) runs the result. A **target triple** names it: `<arch>-<vendor>-<os>-<environment>`, for
example `aarch64-linux-gnu`, `x86_64-linux-musl`, `arm-none-eabi`, `x86_64-w64-mingw32`,
`x86_64-pc-windows-msvc`. A **sysroot** is a directory that looks like the target's root file system
as far as headers and libraries go (`usr/include`, `usr/lib`); the compiler and linker resolve
system headers and libraries inside it instead of on the build machine.

### GCC

A GCC binary targets one triple; a cross compiler is a separate build with prefixed tools
(`aarch64-linux-gnu-g++`, `aarch64-linux-gnu-ld`, `-objdump`, `-strip`).

```bash
aarch64-linux-gnu-g++ -std=c++20 -O2 -mcpu=neoverse-n1 --sysroot=/opt/sysroots/aarch64 \
    feed.cpp -o feed
```

### Clang

One Clang binary can generate code for every target it was built with; what it needs from outside is
the target's headers, C and C++ libraries, run-time support library and a linker
(Clang "Cross-compilation using Clang").

```bash
clang++ --target=aarch64-linux-gnu --sysroot=/opt/sysroots/aarch64 -fuse-ld=lld \
    -std=c++20 -O2 -mcpu=neoverse-n1 feed.cpp -o feed
```

- `--target=<triple>` selects the target; without it CPU names do not match and the code is for the
  build machine. The triple also sets defaults: the document's example is `arm-none-eabi` defaulting
  to an ARM7TDMI with software floating point, so give `-mcpu` and the float ABI explicitly.
- `--sysroot=<dir>`, plus `-I`/`-L` for libraries outside it. `--gcc-toolchain=` or
  `--gcc-install-dir=` tells Clang which GCC installation's libstdc++ and `libgcc` to use.
- `-fuse-ld=lld` avoids needing a cross GNU ld; `--rtlib=compiler-rt` and `-stdlib=libc++` select
  LLVM's run-time libraries when the sysroot has them.

### Pitfalls common to both

- The sysroot's C library version is the **minimum** the binary will require. Build against the
  oldest glibc you deploy to; "version `GLIBC_2.38' not found" is the symptom of the opposite.
- Never let the build find host libraries: `pkg-config` must be pointed at the sysroot
  (`PKG_CONFIG_SYSROOT_DIR`, `PKG_CONFIG_LIBDIR`), and CMake's `find_*` commands restricted
  (`CMAKE_FIND_ROOT_PATH_MODE_*`).
- Code generators and tests built for the target cannot run on the build machine. Build generators
  for the build machine in a separate step; run tests under an emulator (QEMU user mode: `qemu-aarch64 -L <sysroot>
  ./test`, where `-L` sets the prefix under which the target's loader and libraries are found;
  CMake's `CMAKE_CROSSCOMPILING_EMULATOR`) or on the target. An emulator checks
  correctness, not performance: timings, cache behaviour and even the set of supported instructions
  differ from the real CPU.
- `-march=native` means the build machine. In a cross build it is always wrong.
- Profiles for PGO come from the target: gather them there (or on identical hardware) and copy them
  back; a sampling profile needs the exact binary.

### CMake

A toolchain file sets `CMAKE_SYSTEM_NAME`, `CMAKE_SYSTEM_PROCESSOR`, the compilers (with
`CMAKE_CXX_COMPILER_TARGET` for Clang), `CMAKE_SYSROOT` and the `CMAKE_FIND_ROOT_PATH_MODE_*`
variables (cmake-toolchains(7)). How the kit expects toolchain files and presets to be organised is
in `.claude/skills/cpp-build-tooling/references/presets.md`.

### `zig c++` as a cross toolchain

Zig's distribution contains Clang, lld, libc++, compiler-rt and the sources or stubs of the C
libraries for its targets, and builds what a target needs on first use, caching the result
(ziglang.org, "Zig ships with libc", "Cross-compiling is a first-class use case"). `zig cc` and
`zig c++` are Clang-compatible drivers on top of that, so one download cross-compiles C and C++
without a separately installed cross toolchain or sysroot.

```bash
zig c++ -target aarch64-linux-gnu      -std=c++20 -O2 feed.cpp -o feed-arm64
zig c++ -target x86_64-linux-gnu.2.28  -std=c++20 -O2 feed.cpp -o feed-old-glibc
zig c++ -target x86_64-linux-musl      -std=c++20 -O2 feed.cpp -o feed-static-musl
zig c++ -target x86_64-windows-gnu     -std=c++20 -O2 feed.cpp -o feed.exe
```

Facts checked:

- Current stable Zig is **0.17.1** (2 November 2026). The 0.17.0 release notes state that `zig cc`
  and `zig c++` are based on **Clang 22.1.8** (LLVM 22), with musl 1.2.5 and glibc versions up to
  2.44 available for cross compilation. So `zig c++` is one LLVM release behind Clang 23.1: check
  the C++ features you need against Clang 22.
- The suffix on a glibc target selects the glibc version to link against. Verified on Compiler
  Explorer: `zig c++ -target x86_64-linux-gnu.2.28 --version` (Zig 0.17.0) reports
  `Target: x86_64-unknown-linux5.10.0-gnu2.28.0`. Compiling for `-target aarch64-linux-gnu`
  produced AArch64 assembly there. Linking could not be tested: building the C library exceeded the
  service's time limit.
- The C++ standard library is LLVM's libc++, shipped as source and built by Zig. Objects compiled
  by `zig c++` do not mix with objects that use libstdc++ where standard-library types cross the
  boundary.
- Zig is pre-1.0 and changes between releases; pin the exact version in the build environment.
- In CMake, `zig c++` is used as the compiler with a toolchain file like any other; because the
  command is two words it is usually wrapped in a small launcher script. `build.zig` is Zig's own
  build system and can compile C and C++ sources; a C++ project that already uses CMake gains
  nothing by adding it.
- What it does not give you: the target's other libraries. Anything beyond libc and libc++ still has
  to be built for the target or supplied in a sysroot.

When it fits: producing Linux binaries for several architectures or for an old glibc baseline from
one build machine, and Windows (MinGW ABI) binaries from Linux. When it does not: when the product
must be built with GCC or with a specific Clang release, with libstdc++, or with the MSVC ABI.

## Sources

- GCC 16.2 manual: "Where's the Template?" (Template Instantiation), "C++ Modules", C++ Dialect
  Options (`-ftemplate-depth`, `-fno-implicit-templates`), Developer Options (`-ftime-report`); GCC
  15 and GCC 16 release notes (`std` and `std.compat` modules, `--compile-std-module`, C++20 as the
  default, "modules support is still experimental and must be enabled by `-fmodules`").
- Clang: "Standard C++ Modules" (clang.llvm.org/docs/StandardCPlusPlusModules.html), "Cross-compilation
  using Clang"; libc++ "Modules in libc++" (libcxx.llvm.org/Modules.html).
- Microsoft Learn: "Tutorial: Import the C++ standard library using modules from the command line"
  (Visual Studio 2022 17.5 or later), "Overview of modules in C++", "Microsoft C/C++ language
  conformance".
- CMake 4.5.1: cmake-cxxmodules(7), cmake-toolchains(7).
- ziglang.org: download page (0.17.1, 2026-11-02), "Overview", 0.17.0 release notes ("zig cc",
  "LLVM 22", "glibc 2.44", "musl 1.2.5").
- cppreference: `language/class_template` and `language/function_template` (explicit instantiation).
- Compiler Explorer runs (Clang 23.1 with lld, `nm`; `zig c++` 0.17.0), 2026-11-26 and 2026-11-27.
