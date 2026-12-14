# Build speed, C++20 modules and CI

How to make builds shorter without making them wrong, what a C++20 modules build needs, and how to
lay out CI jobs. Checked against CMake 4.5.1, Ninja 1.13, ccache 4.14, GCC 16.2 and Clang 23.1
documentation, re-checked on 2026-11-30 (ccache 4.14.4 manual, CMake 4.5.1 `cmake-cxxmodules(7)`).
CMake and shell snippets were not executed (see the note at the top of `SKILL.md`); the C++ snippets
were compiled on GCC 16.2, Clang 23.1 and MSVC 19.51, again on 2026-11-30.

No number in this file says how much time a technique saves: that depends on the code base. Measure
a clean build and an incremental build before and after, on the same machine, and keep the change
only if the numbers justify its cost.

## Where the time goes: measure first

| Tool | What it gives |
|---|---|
| Clang `-ftime-trace` | a time profile of the compilation as one JSON file per translation unit, named after the output file; open it in `chrome://tracing` or Speedscope. `-ftime-trace-granularity=<microseconds>` sets the smallest event recorded |
| GCC `-ftime-report` | a table on standard error with the time consumed by each pass and phase (parsing, template instantiation, name lookup and so on) |
| `cmake --build <dir> --verbose` | the full command lines, to check what is really being compiled |

Add the measuring flag from outside the project, for one build:

```bash
cmake -S . -B build/trace -G Ninja -DCMAKE_BUILD_TYPE=Debug -DCMAKE_CXX_FLAGS=-ftime-trace
cmake --build build/trace
```

Typical findings: one heavy header included everywhere, a template instantiated in every translation
unit, or a generated file that changes on every build and triggers recompilation.

## Ninja

Ninja is a build tool whose first design goal is very fast incremental builds; its input files are
meant to be written by a generator such as CMake. It always runs build steps in parallel, by default
according to the number of CPUs.

```bash
cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Debug
cmake --build build                    # Ninja chooses the job count
cmake --build build --parallel 4       # limit it (also: CMAKE_BUILD_PARALLEL_LEVEL)
```

- `Ninja` is single-configuration; `Ninja Multi-Config` builds several configurations from one build
  directory.
- The Ninja and Makefile generators are the ones that write `compile_commands.json` (with
  `CMAKE_EXPORT_COMPILE_COMMANDS`), run compiler launchers such as ccache, and run clang-tidy next
  to the compiler; the CMake documentation names only them for these features.
- `--parallel` without a number leaves the job count to the native build tool's default. Pass a
  number when the tool's default is not what you want.

## ccache

ccache stores the result of a compilation and returns it when the same compilation is done again:
same preprocessed source (or same source and headers), same compiler, same options.

```bash
cmake -S . -B build -G Ninja -DCMAKE_CXX_COMPILER_LAUNCHER=ccache
ccache --show-stats        # hits and misses; -z / --zero-stats resets the counters
```

- `CMAKE_<LANG>_COMPILER_LAUNCHER` (3.4+) prefixes every compiler call with the given command. It is
  honoured by the Makefile and Ninja generators. It can also come from the environment variable of the
  same name. Set it in a user preset or in CI, not in `CMakeLists.txt`: not every machine has ccache.
- The cache lives in the directory named by `cache_dir` / `CCACHE_DIR` and is shared by every
  project of that user. Its size is limited by `max_size`; ccache cleans up by itself. **Never run
  `ccache --clear` (`-C`) as part of a build**: it empties the cache for all projects.
- When debug information is generated (`-g`), ccache by default includes the current working
  directory in what it hashes (`hash_dir`), so two checkouts in different directories do not share
  results. `base_dir` (`CCACHE_BASEDIR`) makes ccache rewrite absolute paths under it to relative
  ones; the manual's section "Compiling in different directories" describes what sharing needs.
- **Precompiled headers**: support is limited (GCC and Clang) and needs extra configuration:
  `sloppiness = pch_defines,time_macros`, plus `-fno-pch-timestamp` for Clang or `-fpch-preprocess`
  for GCC. Without it ccache falls back to compiling normally.
- **C++20 modules**: the ccache 4.14 manual states that standard C++20 modules are not supported.
- A cache hit depends on identical inputs. Anything that puts a changing value on the command line
  or in a common header (a timestamp, a build number, a commit id) turns every compilation into a
  miss. Keep such values in one small source file.

## Precompiled headers

```cmake
target_precompile_headers(geometry PRIVATE
  <string>
  <vector>
  <unordered_map>
  src/pch.hpp
)

# A second target with the same compile options can reuse the first one's PCH:
target_precompile_headers(geometry_tests REUSE_FROM geometry)
```

- `target_precompile_headers` (3.16+) makes CMake generate a header that includes the listed ones,
  precompile it, and force-include it into every source of the target (`-include` for GCC and Clang,
  `/FI` for MSVC). Sources do not need to include anything special.
- Use `PRIVATE`. CMake's documentation advises against `PUBLIC` or `INTERFACE` precompiled headers
  on exported targets: consumers should decide their own.
- Names in angle brackets are used as written; plain names are relative to the current source
  directory.
- Put in the list only headers that are **stable and used by most sources of the target**: standard
  library and third-party headers. Every change to a precompiled header recompiles the whole target.
- Because the header is force-included, a source file may compile only thanks to the PCH and fail
  without it. Each source must still include what it uses. Check with a build that has
  `CMAKE_DISABLE_PRECOMPILE_HEADERS=ON`; CI should have one such job.
- `REUSE_FROM` requires the same compiler options, flags and definitions on both targets; otherwise
  the precompiled header cannot be used (GCC can warn about that with `-Winvalid-pch`).
- The source file property `SKIP_PRECOMPILE_HEADERS` excludes one file.

## Unity builds

A unity build compiles several source files as one translation unit, by generating a file that
includes them.

```bash
cmake -S . -B build/unity -G Ninja -DCMAKE_UNITY_BUILD=ON -DCMAKE_UNITY_BUILD_BATCH_SIZE=8
```

- `UNITY_BUILD` (target property, 3.16+) is initialised from `CMAKE_UNITY_BUILD`. CMake's
  documentation is explicit that **projects should not set it to true themselves**: it is a switch
  for the developer or the CI job. A project may set it to `OFF` on a target known not to work.
- `UNITY_BUILD_BATCH_SIZE` (default 8) limits how many sources go into one unity file.
- **One-definition-rule hazards.** Files that were separate translation units now share one. Things
  that were legal become errors or, worse, silently change meaning:
  - two files each define a `static` function, an unnamed-namespace entity or a macro with the same
    name;
  - a `using namespace` or a `#define` in one file leaks into the files combined after it;
  - a file that forgot an `#include` compiles because an earlier file in the batch had it.
- CMake's own mitigations: a source file with its own compile options or definitions is not
  combined; `SKIP_UNITY_BUILD_INCLUSION` on a source file keeps it separate;
  `UNITY_BUILD_UNIQUE_ID` defines a per-file identifier for making unnamed-namespace names unique;
  sources scanned for C++ modules are never combined.
- A unity build therefore does not replace the normal build: the normal build is what proves each
  file is self-sufficient. Keep both in CI if unity builds are used at all.
- An incremental build can get slower: touching one file recompiles its whole batch.
- CMake's documentation notes that `compile_commands.json` does not work well with unity builds, so
  run clang-tidy from a non-unity build directory.

## Include hygiene and forward declarations

The cheapest compilation is the one that does not happen. A header that includes less causes fewer
recompilations when something changes, and each translation unit has less to parse.

- **Include what you use, in the file that uses it** (`static-analysis-and-format.md` has the tools).
- **Forward-declare instead of including** when a header only needs a type's name: for references,
  pointers, and function parameter and return types in declarations. A full definition is needed to
  create an object, call a member, or know the size.
- **Use the library's forward-declaration headers**: `<iosfwd>` declares the stream types. Do not
  forward-declare standard library types yourself: adding declarations to namespace `std` is
  undefined behaviour except where the standard allows it.
- **Keep implementation details out of headers**: private helpers in the `.cpp` file, and, where a
  stable header matters more than one extra allocation, a pointer to an implementation type.
- **Do not hide a dependency behind a "common" header** that includes everything: it couples every
  file to every change.

```cpp
// C++17
// ---- report.hpp -------------------------------------------------------------
#include <iosfwd>      // declarations of the stream types only; <ostream> is not needed here
#include <memory>

namespace app {

class Database;        // forward declaration: this header only names the type

class Report {
public:
    explicit Report(const Database& source);
    ~Report();                                   // defined where Impl is complete
    Report(const Report&) = delete;
    Report& operator=(const Report&) = delete;

    void write(std::ostream& out) const;

private:
    struct Impl;                                 // details stay out of the header
    std::unique_ptr<Impl> impl_;
};

}  // namespace app

// ---- report.cpp -------------------------------------------------------------
#include <ostream>     // the full definitions, only in the file that uses them
#include <sstream>
#include <string>

namespace app {

class Database {       // in a real project: #include "database.hpp"
public:
    [[nodiscard]] std::string name() const { return "orders"; }
};

struct Report::Impl {
    std::string title;
};

Report::Report(const Database& source) : impl_(std::make_unique<Impl>(Impl{source.name()})) {}
Report::~Report() = default;

void Report::write(std::ostream& out) const { out << "report: " << impl_->title; }

}  // namespace app

int main() {
    const app::Database database;
    const app::Report report{database};
    std::ostringstream out;
    report.write(out);
    return out.str() == "report: orders" ? 0 : 1;
}
```

The destructor is declared in the class and defined in the source file on purpose:
`std::unique_ptr<Impl>` needs the complete `Impl` where it is destroyed.

## C++20 modules

A module interface unit is compiled once into a binary module interface (BMI) that importers read.
That creates an ordering constraint headers never had: a file that imports a module can be compiled
only after the module's interface. The build system must discover those dependencies by scanning the
sources.

**What a CMake modules build needs** (`cmake-cxxmodules(7)`, CMake 4.5):

| Requirement | Value |
|---|---|
| CMake | 3.28 or later (`FILE_SET ... TYPE CXX_MODULES`) |
| Generator | Ninja or Ninja Multi-Config with **Ninja 1.11 or later**; or Visual Studio 17 2022 / Visual Studio 18 2026. Makefile generators are not in the list |
| Compiler | MSVC toolset 14.34 or later (Visual Studio 17.4); Clang 16 or later; GCC 14 or later; clang-cl 19.1 or later with CMake 4.4+ (not with the Visual Studio generators) |
| Language standard | C++20 or later on the target |
| Not supported | header units (`import <header>;`), in any generator |

```cmake
cmake_minimum_required(VERSION 3.28...4.5)
project(geometry LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

add_library(geometry)
target_sources(geometry
  PUBLIC
    FILE_SET CXX_MODULES
    FILES src/geometry.cppm          # module interface units go in the file set
  PRIVATE
    src/geometry_impl.cpp            # module implementation units are ordinary sources
)

add_executable(app src/main.cpp)     # main.cpp contains: import geometry;
target_link_libraries(app PRIVATE geometry)
```

```cpp
// C++20
// geometry.cppm: a module interface unit
export module geometry;

export namespace geometry {

[[nodiscard]] constexpr double square(double value) noexcept { return value * value; }

}  // namespace geometry
```

The interface unit above was compiled on its own with GCC 16.2 (`-std=c++20 -fmodules`), Clang 23.1
(`-std=c++20 -x c++-module`) and MSVC 19.51 (`/std:c++20 /interface /TP`); in a CMake build the file
set makes CMake pass the right options. A program that imports it needs two translation units and a build system, so the complete
build could not be run on Compiler Explorer.

Rules that follow from the CMake documentation:

- **Every source that declares `export module` (or a partition) must be in a `CXX_MODULES` file
  set.** CMake reports an error otherwise. The file extension is free (`.cppm`, `.ixx`, `.cpp`).
- A `CXX_MODULES` file set cannot have `INTERFACE` scope except on imported targets.
- A module in a `PRIVATE` file set cannot be imported by other targets, nor by the target's own
  `PUBLIC` module interfaces; import it only from implementation units.
- **Scanning has a cost and a switch.** With a policy version of 3.28 or later (policy CMP0155),
  every C++ source of a target built as C++20 or later is scanned for imports, whether the project
  uses modules or not. A project without modules turns it off with
  `set(CMAKE_CXX_SCAN_FOR_MODULES OFF)` near the top of the top-level `CMakeLists.txt` (a normal
  variable, not a cache entry), or per target with the `CXX_SCAN_FOR_MODULES` property.
- Scanned sources are excluded from unity builds, and ccache does not support modules.
- Installing a library with modules uses `install(TARGETS ... FILE_SET CXX_MODULES DESTINATION ...)`
  and, for the BMIs, `CXX_MODULES_BMI`. The Visual Studio generators cannot export or install module
  information.
- The CMake manual describes the compatibility of BMI files as extremely narrow. They are build
  products; a library that offers modules ships its interface sources.

### `import std`

Status in CMake, stated precisely:

- **CMake 3.30 to 4.4: experimental.** It needed the `CMAKE_EXPERIMENTAL_CXX_IMPORT_STD` gate and the
  `CXX_MODULE_STD` target property (added in 3.30); the 4.4
  documentation still describes `CXX_MODULE_STD` as meaningful only behind that gate.
- **CMake 4.5: supported.** The 4.5 release notes say that `import std` is available for all C++20
  and later code that has module scanning enabled (`CXX_SCAN_FOR_MODULES`), and the modules manual
  lists the support as added in 4.5.

Limits in CMake 4.5:

| | |
|---|---|
| Generators | the Ninja generators only; the Visual Studio generators cannot build BMIs for imported targets |
| Clang | 18.1.2 or later, with libc++ or libstdc++ |
| MSVC | toolset 14.36 or later (Visual Studio 17.6) |
| GCC | 15 or later (16 or later on macOS) |
| Known problem | the manual notes that Ubuntu releases before 26.04 ship broken `libstdc++.modules.json` files |
| Language | every standard that supports module scanning, C++20 and later, as far as CMake is concerned |

`import std` is a C++23 library feature (`.claude/skills/cpp-standards/SKILL.md`); whether a
toolchain also accepts it in C++20 mode is that toolchain's decision, so check its documentation. The
standard library must ship its module sources, and CMake finds them through a metadata file provided
by the toolchain (`CMAKE_CXX_STDLIB_MODULES_JSON`, new in 4.5, overrides its location). Treat it as
new: use it only where the repo already does or the user asks, and with the exact tool versions the
repo's CI has.

## CI

The CI system's file format is its own matter; these are the jobs and what each runs. Every job is
a preset, so a developer can run the same thing locally.

| Job | Purpose | Commands |
|---|---|---|
| **Build and test matrix** | the code builds and passes on everything the repo supports | for each cell: `cmake --preset <p>`, `cmake --build --preset <p>`, `ctest --preset <p>` (or `cmake --workflow --preset <p>`), with warnings as errors |
| **Sanitizers** | memory errors, undefined behaviour, data races | the `asan` preset (AddressSanitizer + UndefinedBehaviorSanitizer) and, for threaded code, the `tsan` preset; full test suite under each |
| **Static analysis** | clang-tidy findings | configure a Ninja build with `CMAKE_EXPORT_COMPILE_COMMANDS=ON`, build it (generated headers), then `run-clang-tidy -p <build-dir>` |
| **Format** | formatting gate | `clang-format --dry-run --Werror <files>` with the pinned clang-format version |
| **Install and consume** (libraries) | the installed package can be found and linked | `cmake --install <build-dir> --prefix <dir inside the workspace>`, then configure and build a small consumer project with `-DCMAKE_PREFIX_PATH=<that dir>` |

**The matrix.** Its axes are compiler, language standard and build type:

- **Compiler:** every compiler the repo claims to support, at the oldest supported version and at a
  current one. The oldest catches use of features it lacks; the newest catches new warnings and
  stricter conformance. GCC with libstdc++, Clang with libc++ and MSVC are three different standard
  libraries.
- **Standard:** the lowest standard the project supports and, for a library whose headers are
  compiled by consumers, the newer ones consumers use. Things removed or changed in newer standards
  only show up there.
- **Build type:** `Debug` and `Release`. They differ in more than speed: assertions are compiled out
  with `NDEBUG`, optimisation-dependent warnings appear only in optimised builds, and libstdc++
  defines `_GLIBCXX_ASSERTIONS` by default only without optimisation (GCC 15 and later).
- A full cross product is rarely needed. Cover each value of each axis at least once, and the
  combinations users actually run.

**Caching.** Cache what is expensive and safe to reuse, keyed on what it depends on:

- the package manager's binary cache (vcpkg's binary cache, the Conan cache), keyed on the manifest
  and lockfile, the compiler and the operating system image;
- the ccache directory, keyed on compiler and job;
- not the build directory across compiler or CMake changes: a stale `CMakeCache.txt` causes failures
  that look like code problems (`troubleshooting.md`).

A cache is restored and saved by the CI system; a job never empties a shared cache.

**Other rules.**

- CI installs nothing system-wide during the build and publishes nothing unless the pipeline's
  release step, owned by the user, says so.
- Secrets (registry tokens, signing keys) come from the CI system's secret store, never from the
  repo or the presets.
- Pin tool versions (compiler, CMake, Ninja, clang-format, clang-tidy), preferably through a
  container image or an explicit version in the job, so a tool update is a visible change.
- Make an empty test run a failure (`--no-tests=error`, or `noTestsAction: error` in the test
  preset).

## Sources

- CMake 4.5.1: `cmake-cxxmodules(7)`, release notes 4.5, `CXX_SCAN_FOR_MODULES`, policy CMP0155,
  `CMAKE_CXX_STDLIB_MODULES_JSON`, `target_precompile_headers`, `PRECOMPILE_HEADERS_REUSE_FROM`,
  `UNITY_BUILD`, `UNITY_BUILD_BATCH_SIZE`, `UNITY_BUILD_UNIQUE_ID`, `CMAKE_UNITY_BUILD`,
  `<LANG>_COMPILER_LAUNCHER`, `CMAKE_EXPORT_COMPILE_COMMANDS`, `install`;
  https://cmake.org/cmake/help/latest/ ; CMake 4.4 documentation of `CXX_MODULE_STD`.
- Ninja manual (1.13), https://ninja-build.org/manual.html
- ccache manual (4.14), https://ccache.dev/manual/latest.html
- Clang 23.1 command line reference (`-ftime-trace`); GCC 16.2 manual, "GCC Developer Options"
  (`-ftime-report`).
- C++ working draft, [namespace.std] (declarations added to namespace `std`),
  https://eel.is/c++draft/namespace.std
