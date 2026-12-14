# Warnings, optimisation, hardening and sanitizers

Compiler-specific settings and where to put them in a CMake project. Checked against the GCC 16.2
manual, the Clang 23.1 documentation, the Microsoft C++ documentation, the libstdc++ and libc++
manuals and CMake 4.5.1. Every flag set shown here was accepted, together with `-Werror` or `/WX`,
by GCC 16.2, Clang 23.1 or MSVC 19.51 on Compiler Explorer. The warning function, the export-header
and position-independent-code snippets were configured and built with Compiler Explorer's CMake 4.4.2
on 2026-11-30 (GCC 16.2 and Clang 23.1, warnings as errors); the other CMake snippets were not
executed.

## Warnings

### The flags

| Flag | GCC 16 | Clang 23 | What it reports |
|---|---|---|---|
| `-Wall` | yes | yes | the common set; despite the name, not all warnings |
| `-Wextra` | yes | yes | a second set: unused parameters, missing field initialisers, sign comparison and more |
| `-Wpedantic` | yes | yes | language extensions not allowed by the selected ISO standard |
| `-Wshadow` | yes | yes | a declaration hiding another one (Clang has `-Wshadow-all` for more cases) |
| `-Wconversion` | yes | yes | implicit conversions that may change a value |
| `-Wsign-conversion` | yes | yes | implicit signed/unsigned conversions. In C++, GCC's `-Wconversion` does not include it; Clang's does |
| `-Wold-style-cast` | yes | yes | C-style casts |
| `-Wnon-virtual-dtor` | yes | yes | a class with virtual functions and an accessible non-virtual destructor |
| `-Woverloaded-virtual` | yes, already in `-Wall` | yes, already in `-Wall` | a function that hides a base-class virtual function |
| `-Wnull-dereference` | yes, effective only with optimisation | yes, on by default | null pointer dereference the compiler can see |
| `-Wimplicit-fallthrough` | yes, already in `-Wextra` | yes, **not** in `-Wall` or `-Wextra` | a `case` that falls through without `[[fallthrough]]` |
| `-Wcast-align` | yes | yes | a pointer cast that increases the required alignment |
| `-Wcast-qual` | yes | yes | a cast that removes `const` or `volatile` |
| `-Wformat=2` | yes | yes | `-Wformat` plus stricter format-string checks (non-literal formats, format security) |
| `-Wdouble-promotion` | yes | yes | `float` silently promoted to `double` |
| `-Wextra-semi` | yes | yes | redundant semicolons |
| `-Wundef` | yes | yes | an undefined identifier evaluated in `#if` |
| `-Wduplicated-cond` | yes | **no** | the same condition twice in an `if`/`else if` chain |
| `-Wduplicated-branches` | yes | **no** | `if` and `else` with identical bodies |
| `-Wlogical-op` | yes | **no** | suspicious use of logical operators |
| `-Wuseless-cast` | yes | **no** | a cast to the type the expression already has |

"No" means Clang 23.1 rejects the option as unknown; with `-Werror` that is an error
(`-Wunknown-warning-option`). GCC-only flags must therefore be guarded by compiler.

Notes that prevent surprises:

- GCC's own documentation says `-Wdelete-non-virtual-dtor` (in `-Wall`) should be preferred to
  `-Wnon-virtual-dtor`, because it reports only the unsafe `delete` and has no false positives. Keep
  `-Wnon-virtual-dtor` only if the repo wants the stricter rule.
- `-Wnull-dereference` on GCC depends on optimisation passes, so a Debug build reports less than a
  Release build. Build both in CI.
- `-Wconversion` and `-Wsign-conversion` are noisy on old code. Turning them on is a decision for
  the repo; fix findings with a checked conversion or an explicit `static_cast`, never with a
  C-style cast.
- Clang's `-Weverything` turns on every diagnostic, including ones that contradict each other; the
  Clang manual does not recommend it and names `-Wall -Wextra` as the better choice for most projects.
- More warnings appear with a newer compiler. That is the reason not to hard-code `-Werror`.

MSVC:

| Option | Meaning |
|---|---|
| `/W4` | levels 1 to 4, except the warnings that are off by default. Microsoft recommends it for new projects. (`/W1` is the command-line default.) |
| `/Wall` | everything, including the warnings that are off by default |
| `/permissive-` | standards-conforming mode: rejects Microsoft-specific constructs. Implied by `/std:c++20` and later |
| `/w1NNNN` ... `/w4NNNN` | put warning `NNNN` at that level, which enables a warning that is off by default |
| `/wdNNNN`, `/weNNNN` | disable one warning; make one warning an error |
| `/WX` | all warnings are errors |
| `/external:W0` with `/external:I <dir>` or `/external:anglebrackets` | no warnings from headers marked external |

Off-by-default warnings worth enabling on top of `/W4` (numbers from Microsoft's "Compiler warnings
that are off by default"):

| Option | Warning |
|---|---|
| `/w14062` | an enumerator is not handled in a `switch` |
| `/w14242`, `/w14254` | conversion with possible loss of data |
| `/w14263` | member function does not override any base class virtual function |
| `/w14265` | class has virtual functions but a non-virtual destructor |
| `/w14287` | unsigned/negative constant mismatch |
| `/w14296` | expression is always false |
| `/w14545`, `/w14546`, `/w14547`, `/w14549`, `/w14555` | comma-operator and no-effect expression mistakes |
| `/w14619` | `#pragma warning` names a warning number that does not exist |
| `/w14640` | construction of a local static object is not thread-safe |
| `/w14826` | conversion is sign-extended |
| `/w14905`, `/w14906` | string literal cast to `LPSTR` / `LPWSTR` |
| `/w14928` | copy-initialisation with more than one user-defined conversion |
| `/w15038` | data member initialised in a different order than written |

### A warning set that does not leak

The flags go on the project's own targets as `PRIVATE` options. One function, in `cmake/`, called for
each target the project owns:

```cmake
# cmake/ProjectWarnings.cmake
function(geometry_enable_warnings target)
  set(gcc_and_clang
    -Wall -Wextra -Wpedantic
    -Wshadow -Wconversion -Wsign-conversion
    -Wold-style-cast -Wnon-virtual-dtor -Woverloaded-virtual
    -Wnull-dereference -Wimplicit-fallthrough
    -Wcast-align -Wcast-qual -Wformat=2 -Wdouble-promotion
    -Wextra-semi -Wundef
  )
  set(gcc_only
    -Wduplicated-cond -Wduplicated-branches -Wlogical-op -Wuseless-cast
  )
  set(msvc
    /W4 /permissive-
    /w14062 /w14242 /w14254 /w14263 /w14265 /w14287 /w14296
    /w14545 /w14546 /w14547 /w14549 /w14555
    /w14619 /w14640 /w14826 /w14905 /w14906 /w14928 /w15038
  )

  if(CMAKE_CXX_COMPILER_ID STREQUAL "GNU")
    target_compile_options(${target} PRIVATE ${gcc_and_clang} ${gcc_only})
  elseif(CMAKE_CXX_COMPILER_ID MATCHES "^(Clang|AppleClang)$"
         AND NOT CMAKE_CXX_COMPILER_FRONTEND_VARIANT STREQUAL "MSVC")
    target_compile_options(${target} PRIVATE ${gcc_and_clang})
  elseif(CMAKE_CXX_COMPILER_ID STREQUAL "MSVC")
    target_compile_options(${target} PRIVATE ${msvc})
  endif()
endfunction()
```

```cmake
# CMakeLists.txt
include(cmake/ProjectWarnings.cmake)

add_library(geometry src/area.cpp)
geometry_enable_warnings(geometry)

add_executable(geometry_tests tests/area_test.cpp)
geometry_enable_warnings(geometry_tests)
```

- `PRIVATE` is the point: the options are used to compile the target and are not written into its
  `INTERFACE_COMPILE_OPTIONS`, so neither in-tree consumers nor users of the installed package get
  them.
- An unknown compiler gets no flags and the project still configures. Clang with the MSVC-style
  command line (clang-cl) is left out on purpose: it takes MSVC-style options, where `/W4` means
  `-Wall -Wextra`; add a branch for it if the repo builds that way.
- The alternative is an `INTERFACE` library that carries the options and is linked `PRIVATE`:

  ```cmake
  add_library(geometry_warnings INTERFACE)
  target_compile_options(geometry_warnings INTERFACE -Wall -Wextra -Wpedantic)
  target_link_libraries(geometry PRIVATE geometry_warnings)
  ```

  It suits executables and libraries that are never installed. For a static library that is
  installed with `install(EXPORT)`, check the generated targets file: a `PRIVATE` link dependency of
  a static library is recorded in its link interface, and the helper target then has to be exported
  as well. CMake refuses otherwise: configuring a static library that links a warnings target
  `PRIVATE` and is installed with `install(EXPORT)` stops the generate step with "install(EXPORT ...)
  includes target ... which requires target ... that is not in any export set"; the same project with
  a shared library generates (tested with Compiler Explorer's CMake build on 2026-11-30). The
  function has no such side effect, which is why it is the default here.
- Never `add_compile_options(-Wall ...)` or `CMAKE_CXX_FLAGS` for this: both reach the targets of
  dependencies added with `FetchContent` or `add_subdirectory`.

### Warnings as errors

```cmake
# Nothing in CMakeLists.txt. The person or job building decides:
```

```bash
cmake --preset dev                                  # the preset sets CMAKE_COMPILE_WARNING_AS_ERROR=ON
cmake -S . -B build -DCMAKE_COMPILE_WARNING_AS_ERROR=ON
cmake -S . -B build --compile-no-warning-as-error   # ignore the variable and the property
```

- `CMAKE_COMPILE_WARNING_AS_ERROR` (3.24+) initialises the `COMPILE_WARNING_AS_ERROR` property of
  every target created afterwards; CMake adds `-Werror` or `/WX` as the compiler requires.
- `--compile-no-warning-as-error` (3.24+) makes CMake ignore both. That escape hatch is why this
  mechanism is preferred to a hard-coded `-Werror`: someone building your project with a newer
  compiler, which has new warnings, can still build it.
- Because it initialises a property of **all** targets, targets of dependencies built in the same
  tree get it as well. Set the property off on them, or make their headers system headers and build
  them without your warning flags (`dependencies.md`, "Keeping dependency warnings out of your
  build").
- Warnings in a dependency's **headers** are silenced by system include directories: imported
  targets by default, `FetchContent_Declare(... SYSTEM)` (3.25+), or
  `target_include_directories(<t> SYSTEM ...)`.

## Optimisation and debug information

GCC and Clang:

| Flag | Meaning |
|---|---|
| `-O0` | no optimisation; the default |
| `-Og` | GCC: optimise without hurting the debugging experience; GCC recommends it for the edit-compile-debug cycle |
| `-O1`, `-O2`, `-O3` | increasing optimisation; GCC describes `-O2` as nearly all optimisations that involve no space-speed trade-off, and `-O3` as `-O2` plus further ones |
| `-Os` | `-O2` minus what usually grows the code, tuned for size |
| `-g` | debug information (level 2); `-g1` is enough for backtraces, `-g3` adds macro definitions |
| `-gsplit-dwarf` | put most debug information in separate `.dwo` files, so the linker does not have to process it |
| `-fno-omit-frame-pointer` | keep the frame pointer where the target allows it; helps profilers and sanitizer stack traces |

A build can be optimised and have debug information at the same time (`RelWithDebInfo`). Whether `-O3` is faster than `-O2` for a given program is a question for a
benchmark, not for a rule.

MSVC: `/Od` no optimisation, `/O1` minimise size, `/O2` maximise speed; `/Zi` debug information in a
separate PDB, `/Z7` in the object files, `/ZI` PDB with Edit and Continue (incompatible with
`/guard:cf` and with AddressSanitizer).

In CMake these come from the build type (`cmake-targets.md` has the defaults). Change them through
the preset or toolchain, not in `CMakeLists.txt`.

## Link-time optimisation

```cmake
include(CheckIPOSupported)
check_ipo_supported(RESULT ipo_supported OUTPUT ipo_message LANGUAGES CXX)

if(ipo_supported)
  set_property(TARGET geometry PROPERTY INTERPROCEDURAL_OPTIMIZATION_RELEASE ON)
else()
  message(STATUS "IPO/LTO not available: ${ipo_message}")
endif()
```

- `INTERPROCEDURAL_OPTIMIZATION` (per target, with a `_<CONFIG>` variant) makes CMake add the
  compiler's LTO flags to the compile and the link steps. `CMAKE_INTERPROCEDURAL_OPTIMIZATION` (3.9+)
  initialises it for all targets and can simply be set in a release preset.
- `check_ipo_supported` (module `CheckIPOSupported`, 3.9+) tests the toolchain first. It requires
  policy CMP0069 to be `NEW`, which any policy version of 3.9 or later gives. Without `RESULT` it
  stops with an error when IPO is not supported.
- With GCC, `-flto` must be given when compiling and when linking, with the same optimisation
  options; CMake's property takes care of that.
- LTO lengthens the link step and changes inlining across translation units. Enable it for release
  configurations only and measure the result.

## Hardening

These make exploitation of a memory error harder or turn it into a clean abort. They belong to
release builds; they are the repo's decision (`.claude/rules/cpp/security.md`).

GCC and Clang on GNU/Linux:

| Flag | Effect | Condition |
|---|---|---|
| `-D_FORTIFY_SOURCE=2` or `=3` | glibc checks buffer sizes in calls such as `memcpy`, `strcpy`, `sprintf`, at compile time or at run time | **needs optimisation, `-O1` or higher**; level 3 needs GCC 12+ or Clang 9+ and glibc 2.33+ |
| `-fstack-protector-strong` | a guard value on the stack of functions with local arrays or address-taken locals, checked on return | |
| `-fstack-clash-protection` | probes the stack so a large allocation cannot jump over the guard page | |
| `-fcf-protection=full` | control-flow protection for indirect branches and returns | x86 GNU/Linux |
| `-ftrivial-auto-var-init=zero` | automatic variables without an initialiser are zeroed; reading one is still a bug and still warned about | |
| `-fPIE` and `-pie` | position-independent executable, so the load address can be randomised | use `CMAKE_POSITION_INDEPENDENT_CODE`, below |
| `-Wl,-z,relro,-z,now` | linker hardening options; the pair that `-fhardened` passes | GNU-style linkers |
| `-D_GLIBCXX_ASSERTIONS` | libstdc++ precondition assertions, such as bounds checking in strings and null checks when dereferencing smart pointers | libstdc++ only. Since GCC 15 it is defined automatically without optimisation (`-D_GLIBCXX_NO_ASSERTIONS` turns that off) and is not defined with optimisation unless you add it (GCC 15 release notes; measured on GCC 16.2 at `-O0` and `-O2`) |
| `-D_LIBCPP_HARDENING_MODE=_LIBCPP_HARDENING_MODE_FAST` | the same idea for libc++ | libc++ only; other modes are `_NONE`, `_EXTENSIVE` and `_DEBUG` |
| `-fhardened` | one option for the first group: `_FORTIFY_SOURCE=3`, `_GLIBCXX_ASSERTIONS`, `-ftrivial-auto-var-init=zero`, PIE, `-z relro -z now`, `-fstack-protector-strong`, `-fstack-clash-protection`, `-fcf-protection=full` | GCC 14+, GNU/Linux targets only. With a glibc older than 2.35 it uses `_FORTIFY_SOURCE=2`. The set may change between GCC major releases; `gcc --help=hardened` prints it. An option already on the command line is not overridden |

- libc++ hardening modes: **fast** is meant for production (security-critical checks with low
  overhead); **extensive** adds more checks that are not security-critical; **debug** enables
  everything and is not meant for production. The libc++ documentation states that hardening does not
  change the ABI. If the mode is set per translation unit, it must be defined before any header is
  included.
- `_GLIBCXX_DEBUG` (libstdc++ debug mode, with checked iterators) is different: it changes the size
  and behaviour of the containers, so code built with it can be linked with code built without it
  only if no container crosses the boundary. Use it for a whole debug build or not at all.
- `_FORTIFY_SOURCE` without optimisation does nothing useful, so do not put it on a Debug build.

In CMake, hardening options are whole-build settings. Put them in the release preset
(`CMAKE_CXX_FLAGS` plus `CMAKE_EXE_LINKER_FLAGS` and `CMAKE_SHARED_LINKER_FLAGS` for the `-Wl,`
options) or in a toolchain file, so that dependencies built from source get them too. Definitions
that affect library types must be the same for every translation unit in the program.

On a hot path these checks are instructions that run on every call: a bounds check per
`operator[]`, an object-size computation per fortified call with `_FORTIFY_SOURCE=3`, zeroing of
every uninitialised local with `-ftrivial-auto-var-init=zero`, a guard check per protected function.
The cost is a property of your workload: compare the release build with and without the set on the
latency benchmark (p99 and above, not the mean) and `perf stat -e instructions,cycles`, and remove a
check only from the function a profile names. What each check catches, the MSVC STL hardening mode
and published cost figures with their sources are in
`.claude/skills/cpp-security-hardening/references/compiler-linker-hardening.md` and
`hardened-library-and-language.md` in the same folder.

MSVC:

| Option | Effect |
|---|---|
| `/GS` | stack buffer overrun check with a security cookie; on by default |
| `/sdl` | a superset of `/GS`: stricter `/GS`, several warnings promoted to errors (for example C4700, use of an uninitialised local variable), and extra run-time measures such as initialising class member pointers; off by default |
| `/guard:cf` | Control Flow Guard: indirect call targets are verified at run time. Pass it to the compiler and `/GUARD:CF` to the linker (a single `cl` invocation forwards it); needs `/DYNAMICBASE`; incompatible with `/ZI`; off by default |
| `/DYNAMICBASE` | linker option for address space layout randomisation |

## Position-independent code

```cmake
set_target_properties(geometry PROPERTIES POSITION_INDEPENDENT_CODE ON)   # one target

include(CheckPIESupported)        # makes the property take effect at link time for executables
check_pie_supported()
```

- Shared and module libraries are built position-independent by default. A **static** library that will
  be linked into a shared library must be too, and is not by default: set the property on it, or set
  `CMAKE_POSITION_INDEPENDENT_CODE=ON` for the whole build (preset or command line). The usual symptom
  of forgetting it is a linker error about a relocation that "can not be used when making a shared
  object; recompile with -fPIC".
- For executables the property adds the compile option for a position-independent executable;
  `check_pie_supported()` (with policy CMP0083 `NEW`) makes CMake pass the matching link option.
- Do not write `-fPIC` by hand: the property knows the spelling for each compiler.

## Symbol visibility

By default every non-static symbol of a shared library is exported on ELF platforms, and none on
Windows unless marked. Hiding by default and exporting on purpose gives the same interface everywhere
and keeps internal symbols out of the dynamic symbol table.

```cmake
include(GenerateExportHeader)

add_library(geometry SHARED src/area.cpp)

set_target_properties(geometry PROPERTIES
  CXX_VISIBILITY_PRESET hidden
  VISIBILITY_INLINES_HIDDEN ON
)

generate_export_header(geometry)     # writes geometry_export.h into the current binary directory

target_sources(geometry PUBLIC
  FILE_SET HEADERS
  BASE_DIRS include ${CMAKE_CURRENT_BINARY_DIR}
  FILES include/geometry/area.hpp ${CMAKE_CURRENT_BINARY_DIR}/geometry_export.h
)
```

- `CXX_VISIBILITY_PRESET hidden` adds `-fvisibility=hidden` on compilers that have it;
  `VISIBILITY_INLINES_HIDDEN` adds `-fvisibility-inlines-hidden`.
- `generate_export_header` writes a header named `<target-lowercase>_export.h` that defines
  `GEOMETRY_EXPORT` (and `GEOMETRY_NO_EXPORT`, `GEOMETRY_DEPRECATED`): `__declspec(dllexport)` or
  `dllimport` on Windows, a visibility attribute elsewhere, depending on whether the library itself
  is being compiled. CMake defines `<target>_EXPORTS` while compiling a shared library, which is what
  the header tests.
- For a static build of the same library, consumers need the macro defined by the `STATIC_DEFINE`
  argument (by default `<MACRO>_STATIC_DEFINE`, for example `GEOMETRY_STATIC_DEFINE`) to be defined
  wherever the header is used with the static library, so the export macros expand to nothing.
- The generated header is part of the public interface: install it with the other headers.

In the sources:

```cpp
// C++17
// geometry/area.hpp: a public header of a library built with hidden default visibility.
// GEOMETRY_EXPORT comes from the header that generate_export_header() writes; the three
// lines below stand in for it so that this example compiles on its own.
#ifndef GEOMETRY_EXPORT
#  define GEOMETRY_EXPORT
#endif

namespace geometry {

// Part of the library's interface: visible to code that links the shared library.
[[nodiscard]] GEOMETRY_EXPORT double circle_area(double radius) noexcept;

namespace detail {
// Not exported: with CXX_VISIBILITY_PRESET hidden this symbol stays inside the library.
[[nodiscard]] double square(double value) noexcept;
}  // namespace detail

}  // namespace geometry

// area.cpp
namespace geometry {

namespace detail {
double square(double value) noexcept { return value * value; }
}  // namespace detail

double circle_area(double radius) noexcept {
    constexpr double pi = 3.14159265358979323846;
    return pi * detail::square(radius);
}

}  // namespace geometry

int main() {
    const double area = geometry::circle_area(1.0);
    return (area > 3.14 && area < 3.15) ? 0 : 1;
}
```

## Sanitizers

A sanitizer build is a separate configuration with its own build directory. Run the test suite under
it; do not ship it.

| Sanitizer | Flag (GCC, Clang) | Finds | Combines with |
|---|---|---|---|
| AddressSanitizer | `-fsanitize=address` | out-of-bounds access on heap, stack and globals, use after free, use after scope, double free; with LeakSanitizer, leaks | UBSan. **Not** TSan, **not** MSan |
| UndefinedBehaviorSanitizer | `-fsanitize=undefined` | signed overflow, invalid shifts, misaligned or null pointer use, out-of-range conversions and more | ASan, TSan |
| ThreadSanitizer | `-fsanitize=thread` | data races | UBSan. **Not** ASan, **not** LeakSanitizer |
| MemorySanitizer | `-fsanitize=memory` | reads of uninitialised memory | **Clang only** (GCC has no such option); Linux, FreeBSD, NetBSD. Not ASan, not TSan |
| LeakSanitizer | `-fsanitize=leak` | leaks, without the rest of ASan | part of ASan on supported platforms; not with TSan |

```bash
# memory errors and undefined behaviour
-fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer -g
# data races
-fsanitize=thread -fno-omit-frame-pointer -g
```

- **Compile and link with the same `-fsanitize=` option.** The link step adds the run-time library.
  In CMake, `CMAKE_CXX_FLAGS` reaches both (`presets.md` has ready presets). Link through the compiler
  driver, never by calling `ld` directly.
- **MemorySanitizer requires that all code in the program is instrumented**, including the
  libraries it depends on; otherwise it gives false reports. In practice that means a C++ standard
  library built with MemorySanitizer, which makes it the hardest of the sanitizers to set up.
- **`-fno-sanitize-recover=all`**: by default UBSan prints a report and continues, and the process
  can still exit with status 0. With this option the first finding ends the program with a failure.
  ASan stops at the first error by default.
- **Optimisation.** The Clang documentation suggests `-O1` or higher for reasonable speed under
  ASan, and `-fno-omit-frame-pointer` for better stack traces. Add `-g` for file and line numbers.
- **Don't use `-Wl,-z,defs` (`--no-undefined`) for shared libraries in an ASan build**: the ASan
  run-time is not linked into shared libraries, so the option causes link errors.
- **ThreadSanitizer** needs position-independent executables; Clang turns that on by itself.
  The Clang documentation gives a typical slowdown of 5x to 15x for TSan and 2x for ASan; treat
  those as orders of magnitude and plan test timeouts accordingly.
- **ASan and libstdc++ containers**: `-D_GLIBCXX_SANITIZE_VECTOR` lets ASan see accesses to a
  `std::vector`'s unused capacity. It must be defined identically for every translation unit that
  touches vectors.
- Run-time behaviour is tuned with `ASAN_OPTIONS`, `UBSAN_OPTIONS`, `TSAN_OPTIONS`
  (`UBSAN_OPTIONS=print_stacktrace=1` prints a stack trace for each UBSan report).

**MSVC** has AddressSanitizer only: `/fsanitize=address` (Visual Studio 2019 version 16.9 and later,
x86 and x64). There is no undefined-behaviour, thread or memory sanitizer. It works with every
optimisation level and with the static and dynamic run-time libraries, but **not** with `/RTC`
(run-time checks), `/ZI` (Edit and Continue) or incremental linking. CMake's default Debug
configuration for MSVC has `/RTC1` and incremental linking on, so an MSVC ASan configuration must
turn them off: set `CMAKE_MSVC_RUNTIME_CHECKS` to an empty string (CMake 4.0+ with policy CMP0184
`NEW`) and add `/INCREMENTAL:NO` to the linker flags, and use `/Zi` for debug information.

## Sources

- GCC 16.2 manual: "Options to Request or Suppress Warnings", "Options Controlling C++ Dialect",
  "Program Instrumentation Options", "Options That Control Optimization", "Options for Debugging Your
  Program", "Options for Linking"; https://gcc.gnu.org/onlinedocs/gcc-16.2.0/gcc/ ; GCC 14 release
  notes (`-fhardened`).
- libstdc++ manual: "Macros", "Using the Debug Mode"; https://gcc.gnu.org/onlinedocs/libstdc++/manual/
- Clang 23.1: "Diagnostic flags in Clang", "Clang Compiler User's Manual", "AddressSanitizer",
  "ThreadSanitizer", "MemorySanitizer", "UndefinedBehaviorSanitizer", "LeakSanitizer";
  https://releases.llvm.org/23.1.0/tools/clang/docs/
- libc++: "Hardening Modes"; https://libcxx.llvm.org/Hardening.html
- Linux man-pages, `feature_test_macros(7)` (`_FORTIFY_SOURCE`).
- Microsoft C++ documentation: warning level options, "Compiler warnings that are off by default",
  `/permissive-`, `/external`, `/GS`, `/sdl`, `/guard:cf`, `/fsanitize`, "AddressSanitizer",
  `/Z7, /Zi, /ZI`; https://learn.microsoft.com/cpp/
- CMake 4.5.1: `COMPILE_WARNING_AS_ERROR`, `CMAKE_COMPILE_WARNING_AS_ERROR`, `cmake(1)`,
  `CheckIPOSupported`, `INTERPROCEDURAL_OPTIMIZATION`, `POSITION_INDEPENDENT_CODE`,
  `CheckPIESupported`, `<LANG>_VISIBILITY_PRESET`, `VISIBILITY_INLINES_HIDDEN`,
  `GenerateExportHeader`, `CMAKE_MSVC_RUNTIME_CHECKS`, `cmake-buildsystem(7)`.
