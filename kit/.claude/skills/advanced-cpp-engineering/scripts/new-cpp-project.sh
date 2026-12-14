#!/usr/bin/env bash
# new-cpp-project.sh - scaffold a C++20 project that already carries this skill's
# doctrine: the flag set, the sanitizer configurations as build presets, a
# benchmark target, and the tooling configs.
#
# The point is that the defaults are decisions. A project that starts with
# sanitizer presets and a benchmark target keeps them; a project that adds them
# in month six never quite does.
#
# Usage: ./new-cpp-project.sh <project-name> [target-dir]
#
# Creates one new directory and writes files into it. It refuses to touch an
# existing path, deletes nothing, installs nothing, uses no sudo and runs no
# git command (the .gitignore it writes is only a file). The flags are for GCC
# and Clang; on MSVC the generated CMakeLists.txt uses /W4 /permissive-.
set -euo pipefail

NAME="${1:-}"
[ -n "$NAME" ] || { echo "usage: $0 <project-name> [target-dir]" >&2; exit 1; }
# The name becomes a C++ namespace and part of CMake target names.
case "$NAME" in
  [A-Za-z_]*) ;;
  *) echo "project name must start with a letter or underscore" >&2; exit 1 ;;
esac
case "$NAME" in
  *[!A-Za-z0-9_]*) echo "project name may contain only letters, digits and underscores" >&2; exit 1 ;;
esac
DIR="${2:-./$NAME}"
[ ! -e "$DIR" ] || { echo "$DIR already exists" >&2; exit 1; }

mkdir -p "$DIR/src" "$DIR/include/$NAME" "$DIR/tests" "$DIR/bench"

cat > "$DIR/CMakeLists.txt" <<EOF
cmake_minimum_required(VERSION 3.21)             # CMakePresets.json schema version 3 needs CMake 3.21
project($NAME LANGUAGES CXX)                     # C++ only; add C here if you link a C dependency

set(CMAKE_CXX_STANDARD 20)                       # C++20 is the doctrine default
set(CMAKE_CXX_STANDARD_REQUIRED ON)              # fail the configure rather than silently downgrading
set(CMAKE_CXX_EXTENSIONS OFF)                    # -std=c++20, not -std=gnu++20: portability by default
set(CMAKE_EXPORT_COMPILE_COMMANDS ON)            # compile_commands.json feeds clang-tidy and editors

# Warnings are the cheapest static analysis that exists; -Wall -Wextra -Wpedantic
# is the floor, and the extra warnings below each catch a real bug class.
add_library(${NAME}_flags INTERFACE)
if(MSVC)
  target_compile_options(${NAME}_flags INTERFACE /W4 /permissive-)   # MSVC spelling of the warning floor
else()
target_compile_options(${NAME}_flags INTERFACE
    -Wall -Wextra -Wpedantic                     # the baseline three
    -Wshadow                                     # a shadowed variable is a future logic bug
    -Wnon-virtual-dtor                           # deleting through a base without a virtual dtor is UB
    -Wcast-align                                 # misaligned access is UB and slow where it is legal
    -Wold-style-cast                             # forces the intent of every cast to be spelled out
    -Woverloaded-virtual                         # silently hiding a base overload is a classic defect
    -Wdouble-promotion                           # accidental float->double widens the arithmetic
    -fno-omit-frame-pointer                      # lets profilers walk stacks; costs one register
)
endif()

# The domain library: no I/O, no framework, no globals. Dependencies point inward.
add_library(${NAME}_core src/${NAME}.cpp)
target_include_directories(${NAME}_core PUBLIC include)
target_link_libraries(${NAME}_core PRIVATE ${NAME}_flags)

add_executable(${NAME}_app src/main.cpp)
target_link_libraries(${NAME}_app PRIVATE ${NAME}_core ${NAME}_flags)

# --- tests -------------------------------------------------------------------
include(CTest)                                   # defines BUILD_TESTING (ON by default)
if(BUILD_TESTING)
    add_executable(${NAME}_tests tests/test_main.cpp)
    target_link_libraries(${NAME}_tests PRIVATE ${NAME}_core ${NAME}_flags)
    add_test(NAME ${NAME}_tests COMMAND ${NAME}_tests)
endif()

# --- benchmarks --------------------------------------------------------------
# Optional so a fresh clone builds without fetching Google Benchmark; turn on with
# -D${NAME}_BUILD_BENCH=ON once the dependency is available.
option(${NAME}_BUILD_BENCH "Build microbenchmarks" OFF)
if(${NAME}_BUILD_BENCH)
    find_package(benchmark REQUIRED)
    add_executable(${NAME}_bench bench/bench_main.cpp)
    target_link_libraries(${NAME}_bench PRIVATE ${NAME}_core ${NAME}_flags benchmark::benchmark)
endif()
EOF

cat > "$DIR/CMakePresets.json" <<EOF
{
  "version": 3,
  "configurePresets": [
    {
      "name": "debug",
      "displayName": "Debug (no optimisation, assertions live)",
      "binaryDir": "build/debug",
      "cacheVariables": { "CMAKE_BUILD_TYPE": "Debug" }
    },
    {
      "name": "release",
      "displayName": "Release (-O3 -DNDEBUG with GCC and Clang; what you ship)",
      "binaryDir": "build/release",
      "cacheVariables": { "CMAKE_BUILD_TYPE": "Release" }
    },
    {
      "name": "relwithdebinfo",
      "displayName": "RelWithDebInfo (what you profile: optimised WITH symbols)",
      "binaryDir": "build/relwithdebinfo",
      "cacheVariables": { "CMAKE_BUILD_TYPE": "RelWithDebInfo" }
    },
    {
      "name": "asan",
      "displayName": "ASan+UBSan (memory errors and UB; never benchmark this)",
      "binaryDir": "build/asan",
      "cacheVariables": {
        "CMAKE_BUILD_TYPE": "Debug",
        "CMAKE_CXX_FLAGS": "-O1 -g -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer",
        "CMAKE_EXE_LINKER_FLAGS": "-fsanitize=address,undefined"
      }
    },
    {
      "name": "tsan",
      "displayName": "TSan (data races; mutually exclusive with ASan, hence a separate preset)",
      "binaryDir": "build/tsan",
      "cacheVariables": {
        "CMAKE_BUILD_TYPE": "Debug",
        "CMAKE_CXX_FLAGS": "-O1 -g -fsanitize=thread -fno-omit-frame-pointer",
        "CMAKE_EXE_LINKER_FLAGS": "-fsanitize=thread"
      }
    },
    {
      "name": "native",
      "displayName": "Native+LTO (max performance investigation; binary is not portable)",
      "binaryDir": "build/native",
      "cacheVariables": {
        "CMAKE_BUILD_TYPE": "Release",
        "CMAKE_CXX_FLAGS": "-O3 -march=native -DNDEBUG",
        "CMAKE_INTERPROCEDURAL_OPTIMIZATION": "ON"
      }
    }
  ]
}
EOF

cat > "$DIR/include/$NAME/$NAME.hpp" <<EOF
// C++20.
#pragma once                    // include guard; every header in this project uses it

#include <cstdint>              // fixed-width integers: size is part of the contract
#include <span>                 // non-owning view; the caller keeps ownership

namespace $NAME {

/**
 * @brief Sums a contiguous range of values.
 * @param values Non-owning view; the caller outlives this call (borrowed downward).
 * @return The sum modulo 2^64 (unsigned arithmetic wraps); avoiding overflow is the caller's contract.
 * @pre values.data() is either null with size 0, or points to size() readable elements.
 */
[[nodiscard]] std::uint64_t sum(std::span<std::uint64_t const> values) noexcept;
// [[nodiscard]] because discarding the result means the call had no effect;
// noexcept because there is no allocation and no throwing operation on this path,
// so callers need no unwind path around the call.

}  // namespace $NAME
EOF

cat > "$DIR/src/$NAME.cpp" <<EOF
// C++20.
#include "$NAME/$NAME.hpp"      // our own header first: proves it is self-contained

namespace $NAME {

std::uint64_t sum(std::span<std::uint64_t const> values) noexcept {
    std::uint64_t total = 0;                    // 64-bit to match the element width
    for (std::uint64_t const v : values)
        total += v;                             // sequential access: the prefetcher keeps up
    return total;
}

}  // namespace $NAME
EOF

cat > "$DIR/src/main.cpp" <<EOF
// C++20.
#include "$NAME/$NAME.hpp"      // the library under exercise
#include <array>                // std::array: size known at compile time, lives on the stack
#include <cstdint>
#include <iostream>

int main() {
    std::array<std::uint64_t, 4> const data{1, 2, 3, 4};  // fixed-size stack storage, no heap
    std::cout << $NAME::sum(data) << '\\n';          // '\\n' not std::endl: endl flushes, a flush is a syscall
    return 0;
}
EOF

cat > "$DIR/tests/test_main.cpp" <<EOF
// C++20. Dependency-free test harness so a fresh clone runs \`ctest\` immediately;
// swap in Catch2 or GoogleTest when the suite outgrows this.
#include "$NAME/$NAME.hpp"      // the unit under test
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>

static int failures = 0;

static void check(bool cond, char const* what) {
    if (!cond) { std::printf("FAIL: %s\\n", what); ++failures; }
}

int main() {
    std::array<std::uint64_t, 4> const d{1, 2, 3, 4};
    check($NAME::sum(d) == 10, "sum of 1..4 is 10");
    check($NAME::sum({}) == 0, "sum of an empty span is 0"); // boundary: empty range
    return failures == 0 ? EXIT_SUCCESS : EXIT_FAILURE;      // a non-zero exit is what fails the CTest test
}
EOF

cat > "$DIR/bench/bench_main.cpp" <<EOF
// C++20. Requires Google Benchmark: configure with -D${NAME}_BUILD_BENCH=ON.
#include "$NAME/$NAME.hpp"
#include <benchmark/benchmark.h>
#include <cstddef>
#include <cstdint>
#include <vector>               // heap buffer sized at run time by the benchmark range

static void BM_sum(benchmark::State& state) {
    std::vector<std::uint64_t> data(static_cast<std::size_t>(state.range(0)), 1);  // built outside the timed loop
    for (auto _ : state) {
        auto r = $NAME::sum(data);
        benchmark::DoNotOptimize(r);                        // without it the unused sum may be deleted
    }
    state.SetBytesProcessed(state.iterations() * state.range(0) *
                            static_cast<std::int64_t>(sizeof(std::uint64_t)));
    // reporting bytes/s turns this into a bandwidth number, which is the right
    // metric for a memory-bound sweep - compare it against the socket's roofline
}
BENCHMARK(BM_sum)->Range(1 << 10, 1 << 22);                 // 1 KiB to 4 MiB: crosses L1, L2, LLC
BENCHMARK_MAIN();                                           // generates main()
EOF

cat > "$DIR/.clang-format" <<'EOF'
BasedOnStyle: LLVM
IndentWidth: 4
ColumnLimit: 100
PointerAlignment: Left
AlwaysBreakTemplateDeclarations: Yes
AllowShortFunctionsOnASingleLine: Empty
SortIncludes: CaseSensitive
EOF

cat > "$DIR/.clang-tidy" <<'EOF'
# Fix or justify every diagnostic; do not silence without a written reason.
Checks: >
  bugprone-*,
  cppcoreguidelines-*,
  performance-*,
  modernize-*,
  readability-*,
  -modernize-use-trailing-return-type,
  -readability-magic-numbers,
  -cppcoreguidelines-avoid-magic-numbers
WarningsAsErrors: 'bugprone-*,performance-*'
HeaderFilterRegex: '.*'
EOF

cat > "$DIR/.gitignore" <<'EOF'
build/
.sanitizer-matrix/
.perf-triage/
compile_commands.json
EOF

cat > "$DIR/README.md" <<EOF
# $NAME

## Build and run

\`\`\`
cmake --preset release          # configure
cmake --build build/release --parallel  # compile
./build/release/${NAME}_app     # run
\`\`\`

## The presets are the workflow

| Preset | Use it for |
|---|---|
| \`debug\` | stepping in a debugger, assertions live |
| \`release\` | what you ship |
| \`relwithdebinfo\` | **what you profile** - optimised code with symbols; profiling \`debug\` measures the wrong program |
| \`asan\` | memory errors and UB (GCC and Clang); never benchmark under a sanitizer |
| \`tsan\` | data races; a separate build because TSan and ASan cannot coexist |
| \`native\` | \`-O3 -march=native\` + LTO for performance investigation; the binary is not portable |

## Tests

\`\`\`
cmake --preset debug && cmake --build build/debug --parallel && ctest --test-dir build/debug --output-on-failure --no-tests=error
\`\`\`

## Before claiming correctness or speed

- Correctness: run the ASan+UBSan preset and the TSan preset. A clean ASan run says
  nothing about races.
- Speed: profile the \`relwithdebinfo\` build under representative load, form a
  hypothesis, change one thing, re-measure.
EOF

echo "Scaffolded $DIR"
echo
echo "  cmake --preset release && cmake --build build/release --parallel && ./build/release/${NAME}_app"
echo
echo "  Presets: debug, release, relwithdebinfo (profile this one), asan, tsan, native"
