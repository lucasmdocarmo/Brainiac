# Sanitizers, coverage and fuzzing

The tools that find what assertions do not: memory errors and undefined behaviour that a test ran
through without failing, code no test reaches, and inputs nobody thought of. Holds for GCC 16.2,
Clang/LLVM 23.1, MSVC 19.5x (Visual Studio 2026) and CMake 4.5; checked on 2026-11-26 against
gcc.gnu.org, clang.llvm.org, llvm.org and learn.microsoft.com. The fuzz target was compiled and run
with Clang 23.1 and libFuzzer. The CMake, JSON and shell snippets were not executed.

## Sanitizers in the test build

A sanitizer is compiler instrumentation plus a runtime library. It checks the executions your tests
perform; it proves nothing about paths they do not take. That makes the test suite the natural place
to run it, and makes good tests more valuable.

| Sanitizer | Flag | Finds | GCC | Clang | MSVC |
|---|---|---|---|---|---|
| AddressSanitizer (ASan) | `-fsanitize=address` | heap, stack and global out-of-bounds access, use after free, use after scope, double free; memory leaks through LeakSanitizer | yes | yes | `/fsanitize=address` (Visual Studio 2019 16.9+, x86 and x64) |
| UndefinedBehaviorSanitizer (UBSan) | `-fsanitize=undefined` | signed overflow, invalid shifts, misaligned or null pointer use, out-of-range conversions and more | yes | yes | no |
| ThreadSanitizer (TSan) | `-fsanitize=thread` | data races | yes | yes | no |
| MemorySanitizer (MSan) | `-fsanitize=memory` | reads of uninitialised memory | no | yes (Linux, FreeBSD, NetBSD) | no |
| LeakSanitizer alone | `-fsanitize=leak` | leaks, without ASan's other checks | yes | yes | no |

MSVC has AddressSanitizer only. Its documentation lists the others as not available, and
`/fsanitize=address` is not compatible with edit-and-continue, incremental linking or `/RTC`.

**What can be combined**

- **ASan and UBSan go together** in one build: `-fsanitize=address,undefined`. This is the default
  sanitizer build for a test suite.
- **TSan gets its own build.** The GCC manual states that `-fsanitize=thread` cannot be combined with
  `-fsanitize=address` or `-fsanitize=leak`.
- **MSan gets its own build,** and needs every piece of code in the process instrumented, the C++
  standard library included; otherwise it reports false errors. Clang's documentation calls full
  instrumentation "very difficult to achieve". Treat MSan as a dedicated project, not a flag.

**Make a finding fail the test**

- **ASan** stops the program at the first error with a non-zero exit code. Nothing to do.
- **UBSan by default prints a report and continues**, and the test exits with 0. Add
  `-fno-sanitize-recover=all` (GCC and Clang; a list such as `=undefined` also works) so the first
  finding ends the program with a non-zero status. `UBSAN_OPTIONS=print_stacktrace=1` adds a stack
  trace to the report.
- **TSan** by default reports, continues, and exits with status 66 at the end, so the test fails.
  `TSAN_OPTIONS=halt_on_error=1` stops at the first report.

**Build settings that matter**

- Pass the `-fsanitize=` flags to **both the compile and the link step**. The compiler driver links
  the runtime; linking with `ld` directly does not.
- Add `-g` for file and line in reports and `-fno-omit-frame-pointer` for complete stack traces.
  Clang's ASan documentation suggests `-O1` or higher for reasonable speed; `-O1` keeps traces
  readable.
- ASan does not support statically linked executables; TSan needs position-independent executables
  (the compiler arranges that) and does not support static linking of libc or libstdc++.
- Expect a cost. The Clang documentation gives a typical slowdown of 2x for ASan and 5x to 15x for
  TSan, with 5x to 10x the memory for TSan. Raise test timeouts for these builds instead of removing
  tests from them.
- Leak detection is on by default with ASan on Linux; on macOS it needs
  `ASAN_OPTIONS=detect_leaks=1`; it is not supported on other platforms.
- Sanitizer builds are for testing. The runtimes are not meant for production executables.

**Your code, not the dependencies, unless the tool needs all of it**

- **ASan and UBSan** work when only part of the program is instrumented: uninstrumented code is
  simply not checked. So instrument your own targets and leave third-party code alone. One caveat
  from Clang's documentation: container-overflow checks can give false positives in a partially
  instrumented binary; `ASAN_OPTIONS=detect_container_overflow=0` turns that one check off.
- **TSan** "generally requires all code to be compiled with `-fsanitize=thread`"; uninstrumented
  libraries can cause missed races or false reports. **MSan** requires all code. For these two, build
  the dependencies with the same flag, which means one build tree where the flag is global.

### CMake: flags per target

An interface library carries the flags; each of the project's own targets links it. Dependencies
that do not link it are not instrumented.

```cmake
# Value: empty (off), "address,undefined", "thread", ...  Set from the command line or a preset.
set(WIDGETS_SANITIZE "" CACHE STRING "Sanitizers for this project's own targets")

add_library(widgets_sanitize INTERFACE)
if(WIDGETS_SANITIZE)
  if(MSVC)
    # MSVC has AddressSanitizer only, and takes one sanitizer per option (no comma-separated list).
    target_compile_options(widgets_sanitize INTERFACE /fsanitize=address)
  else()
    target_compile_options(widgets_sanitize INTERFACE
      -fsanitize=${WIDGETS_SANITIZE} -fno-sanitize-recover=all -fno-omit-frame-pointer -g)
    target_link_options(widgets_sanitize INTERFACE -fsanitize=${WIDGETS_SANITIZE})   # CMake 3.13+
  endif()
endif()

# Every target of this project, libraries and test executables alike:
target_link_libraries(widgets       PRIVATE widgets_sanitize)
target_link_libraries(widgets_tests PRIVATE widgets_sanitize)
```

### CMake: presets

A preset per sanitizer build keeps the settings in one reviewed place and gives each its own build
directory. The test preset carries the runtime options.

```json
{
  "version": 6,
  "configurePresets": [
    {
      "name": "asan-ubsan",
      "generator": "Ninja",
      "binaryDir": "${sourceDir}/build/asan-ubsan",
      "cacheVariables": {
        "CMAKE_BUILD_TYPE": "RelWithDebInfo",
        "WIDGETS_SANITIZE": "address,undefined"
      }
    },
    {
      "name": "tsan",
      "generator": "Ninja",
      "binaryDir": "${sourceDir}/build/tsan",
      "cacheVariables": {
        "CMAKE_BUILD_TYPE": "RelWithDebInfo",
        "CMAKE_CXX_FLAGS": "-fsanitize=thread -g",
        "CMAKE_EXE_LINKER_FLAGS": "-fsanitize=thread",
        "CMAKE_SHARED_LINKER_FLAGS": "-fsanitize=thread"
      }
    }
  ],
  "testPresets": [
    {
      "name": "asan-ubsan",
      "configurePreset": "asan-ubsan",
      "output": { "outputOnFailure": true },
      "execution": { "noTestsAction": "error", "timeout": 300 },
      "environment": {
        "UBSAN_OPTIONS": "print_stacktrace=1",
        "ASAN_OPTIONS": "check_initialization_order=1"
      }
    },
    {
      "name": "tsan",
      "configurePreset": "tsan",
      "output": { "outputOnFailure": true },
      "execution": { "noTestsAction": "error", "timeout": 600 },
      "environment": { "TSAN_OPTIONS": "halt_on_error=1" }
    }
  ]
}
```

The `tsan` preset sets the flag globally on purpose: dependencies built inside this tree (for
example through `FetchContent`) are instrumented too, as TSan requires. Dependencies that arrive as
prebuilt binaries are not; a package manager needs its own configuration (a triplet or a profile)
to build them with the flag.

A sanitizer report in a third-party library that you cannot fix is silenced with a suppressions
file named in the options variable (`TSAN_OPTIONS=suppressions=<file>`,
`UBSAN_OPTIONS=suppressions=<file>`, `ASAN_OPTIONS=suppressions=<file>`), kept in the repo with a
comment per entry. Never by removing the test.

## Coverage

Coverage records which code ran while the tests ran. There are two mechanisms, and their files are
not interchangeable.

### GCC: `--coverage` and gcov

`--coverage` is shorthand for `-fprofile-arcs -ftest-coverage` when compiling and for linking the
gcov runtime when linking. Pass it to both steps.

- Compiling writes a notes file (`.gcno`) next to each object file.
- Running the program writes a data file (`.gcda`) per object file **when the program exits**. Do
  not expect data from a process that was killed before it could exit.
- Counts **accumulate** across runs into the same `.gcda` files. Concurrent processes are handled
  correctly "provided that the file system supports locking". Delete the `.gcda` files before a
  measurement that should start from zero, and after any rebuild that changed the code.
- For multi-threaded programs, `-fprofile-update=atomic` keeps the counters consistent. GCC selects
  `prefer-atomic` by itself when `-pthread` is on the command line; otherwise the default is
  `single`.
- **Build without optimisation** for coverage. The GCC manual says so directly: optimisation merges
  lines, and gcov then cannot give separate counts for them.
- `gcov` works only on code compiled with GCC. Clang accepts `--coverage` too and has its own
  reader, `llvm-cov gcov`, which its manual describes as compatible with the gcov of GCC 4.2 and
  possibly later versions. For Clang, prefer the source-based mechanism below.

`gcov` itself writes annotated text per source file. For reports use one of:

- **gcovr**: finds the `.gcno`/`.gcda` files, runs gcov, and prints a summary or writes HTML, JSON,
  Cobertura and other formats. Useful options: `--root`, `--filter`, `--exclude`, `--html-details`,
  `--fail-under-line`, and `--gcov-executable` to select the gcov that matches the compiler.
- **lcov** with **genhtml**: `lcov --capture --directory <build> --output-file app.info`, then
  `genhtml app.info --output-directory <dir>`. `lcov --zerocounters` resets the counts.

```bash
cmake -S . -B build/cov -DCMAKE_BUILD_TYPE=Debug -DCMAKE_CXX_FLAGS=--coverage -DCMAKE_EXE_LINKER_FLAGS=--coverage
cmake --build build/cov
ctest --test-dir build/cov --no-tests=error --output-on-failure
gcovr --root . --filter src/ --html-details build/cov/coverage.html build/cov
```

Global flags are acceptable here when the dependencies are prebuilt; with dependencies built in the
tree, apply `--coverage` per target the way the sanitizer pattern above does, and filter the report
to your own sources.

### Clang: source-based coverage

Clang's own mechanism maps counters to source regions before optimisation, so its reports show
regions and branches within a line, and (per its documentation) optimisation should not degrade
them.

1. **Compile and link** with `-fprofile-instr-generate -fcoverage-mapping`.
2. **Run.** At exit each process writes a raw profile to the path in the `LLVM_PROFILE_FILE`
   environment variable, or to `default.profraw` in its current directory.
3. **Merge and index:** `llvm-profdata merge -sparse <raw files> -o <file>.profdata`.
4. **Report:** `llvm-cov report <binary> -instr-profile=<file>.profdata` for a table,
   `llvm-cov show ...` for annotated source, `llvm-cov export ...` for JSON.

**Parallel tests overwrite one file unless told otherwise.** With CTest every test case can be its
own process, all writing `default.profraw`. Give `LLVM_PROFILE_FILE` a pattern:

| Pattern | Expands to |
|---|---|
| `%p` | the process ID: one raw profile per process |
| `%m` | the binary's signature; the runtime then merges into that file under a lock, so processes running the same binary share one profile. `%Nm` uses a pool of N files |
| `%h` | the host name |
| `%t` | the value of `TMPDIR` |
| `%c` | continuous mode: counters are synced to the file while running, so a crash does not lose them. Supported on Darwin only at present |

`%m` keeps the number of files small (one per test executable); `%p` keeps every process separate
and can produce thousands of files. Missing directories in the path are created.

```bash
cmake -S . -B build/cov -DCMAKE_BUILD_TYPE=Debug -DCMAKE_CXX_COMPILER=clang++ \
      "-DCMAKE_CXX_FLAGS=-fprofile-instr-generate -fcoverage-mapping" \
      -DCMAKE_EXE_LINKER_FLAGS=-fprofile-instr-generate
cmake --build build/cov
LLVM_PROFILE_FILE="$PWD/build/cov/profiles/%m.profraw" \
    ctest --test-dir build/cov --no-tests=error --output-on-failure -j 8
llvm-profdata merge -sparse build/cov/profiles/*.profraw -o build/cov/tests.profdata
llvm-cov report build/cov/tests/widgets_tests -instr-profile=build/cov/tests.profdata \
    -ignore-filename-regex='(tests|_deps)/'
llvm-cov show build/cov/tests/widgets_tests -instr-profile=build/cov/tests.profdata \
    -format=html -output-dir=build/cov/html -ignore-filename-regex='(tests|_deps)/'
```

- With several test executables, name the first as the positional argument and each further one with
  `-object <binary>`.
- In a preset, `LLVM_PROFILE_FILE` goes in the test preset's `environment`.
- Use the `llvm-profdata` and `llvm-cov` that belong to the compiler that built the code: the raw
  profile format has no compatibility guarantee between versions.
- A profile is written at normal exit. A test that crashes or is killed by a timeout contributes
  nothing unless continuous mode is available.
- `-fcoverage-mcdc` adds Modified Condition/Decision Coverage, shown with `--show-mcdc`.

### What coverage tells you

- **Uncovered code is untested.** That is the reliable half, and the reason to measure: read the
  report for error paths, branches and whole functions no test reaches.
- **Covered code is not thereby tested.** A line counts as covered when it ran, whether or not any
  assertion looked at its result. A test with no assertions produces coverage.
- **Line coverage hides branches.** `if (a || b) f();` is one covered line when only `a` was ever
  true. Read branch or region coverage for conditions.
- **Coverage says nothing about inputs.** Full coverage of a parser by three well-formed inputs
  leaves every malformed input untried. That gap is what fuzzing is for.
- **Templates and inline functions** are counted per function, and a function counts as executed when
  any of its instantiations ran. Unused instantiations of a template do not appear at all.
- **A percentage as a gate** invites tests written to move the number. A gate that holds up better:
  no change may add uncovered lines without a stated reason.
- Numbers from GCC's gcov and from Clang's source-based coverage are not comparable with each other,
  nor across optimisation levels.

## Fuzzing with libFuzzer

A fuzzer calls one function with generated inputs, keeps the inputs that reach new code, mutates
them, and repeats, while sanitizers watch each call. It is the tool for code that consumes bytes it
does not control: parsers, decoders, deserialisers, protocol handlers.

**Where it is available.** libFuzzer ships with Clang (6.0 and later) and needs the matching Clang.
It is built by default on Linux and macOS. On Windows it works with Clang only together with ASan,
and MSVC offers `/fsanitize=fuzzer` as experimental (Visual Studio 2022 17.0+). GCC has no libFuzzer. The LLVM documentation
also states that its original authors have stopped active development: it is maintained for bug
fixes, with no major new features planned.

**The target.** One function with a fixed signature. libFuzzer supplies `main`.

```cpp
#include <cstddef>
#include <cstdint>
#include <cstdlib>
#include <string_view>

// Code under test: splits "key=value". Returns false for input without a key or without '='.
bool parse_key_value(std::string_view line, std::string_view& key, std::string_view& value) {
    const std::size_t eq = line.find('=');
    if (eq == std::string_view::npos || eq == 0) return false;
    key = line.substr(0, eq);
    value = line.substr(eq + 1);
    return true;
}

extern "C" int LLVMFuzzerTestOneInput(const std::uint8_t* data, std::size_t size) {
    const std::string_view input(reinterpret_cast<const char*>(data), size);

    std::string_view key;
    std::string_view value;
    if (parse_key_value(input, key, value)) {
        // Properties that must hold for every accepted input. A violation aborts, and the fuzzer
        // saves the input that caused it.
        if (key.empty() || key.find('=') != std::string_view::npos) std::abort();
        if (key.size() + 1 + value.size() != input.size()) std::abort();
    }
    return 0;   // values other than 0 and -1 are reserved; -1 keeps the input out of the corpus
}
```

Rules for a target, from the libFuzzer documentation: it must accept any input (empty, huge,
malformed); it must not call `exit()`; it should be deterministic and fast; it should not keep state
between calls; threads it starts should be joined before it returns. Narrow targets work better than
one target for several formats. Code that seeds a random generator from the clock or verifies
checksums needs a fuzzing mode that disables that, conventionally under the macro
`FUZZING_BUILD_MODE_UNSAFE_FOR_PRODUCTION`.

**Build.** `-fsanitize=fuzzer` on compile and link, together with the sanitizers that should watch:

```bash
clang++ -std=c++17 -g -O1 -fsanitize=fuzzer,address,undefined -fno-sanitize-recover=undefined \
        fuzz_parse.cpp -o fuzz_parse
```

`-fsanitize=fuzzer` links libFuzzer's `main`. For a library whose other executables have their own
`main`, compile the library with `-fsanitize=fuzzer-no-link` (instrumentation only) and link only the
fuzz target with `-fsanitize=fuzzer`.

In CMake, a fuzz target is an executable of its own, built only with Clang:

```cmake
if(CMAKE_CXX_COMPILER_ID MATCHES "Clang" AND WIDGETS_BUILD_FUZZERS)
  add_executable(fuzz_parse fuzz/fuzz_parse.cpp)
  target_link_libraries(fuzz_parse PRIVATE widgets)
  target_compile_options(fuzz_parse PRIVATE -g -O1 -fsanitize=fuzzer,address,undefined -fno-sanitize-recover=undefined)
  target_link_options(fuzz_parse PRIVATE -fsanitize=fuzzer,address,undefined)

  # The saved corpus as a regression test: file arguments are run once each, with no fuzzing.
  # CONFIGURE_DEPENDS (CMake 3.12+) re-checks the glob at build time.
  file(GLOB fuzz_parse_corpus CONFIGURE_DEPENDS ${CMAKE_CURRENT_SOURCE_DIR}/fuzz/corpus/parse/*)
  add_test(NAME fuzz.parse.corpus COMMAND fuzz_parse ${fuzz_parse_corpus})
endif()
```

The library `widgets` needs the same instrumentation for the fuzzer to see coverage inside it:
`-fsanitize=fuzzer-no-link,address,undefined` on its compile options in this build.

**Run.**

```bash
mkdir -p corpus/parse
./fuzz_parse corpus/parse -max_total_time=60          # fuzz for 60 seconds; new inputs go to the corpus
./fuzz_parse corpus/parse -runs=100000 -max_len=256   # or a fixed number of runs
./fuzz_parse crash-<sha1>                             # reproduce: run exactly this input, no fuzzing
./fuzz_parse -minimize_crash=1 -runs=10000 crash-<sha1>          # shrink a crashing input
./fuzz_parse -merge=1 corpus/parse.min corpus/parse   # keep only inputs that add coverage
```

- **Corpus:** a directory of sample inputs. The first directory on the command line receives new
  inputs. Seed it with small valid and invalid examples; a structured format is explored much faster
  from seeds than from nothing. Commit the minimised corpus.
- **Without a limit the fuzzer runs until it finds a bug.** Give CI runs `-max_total_time` or
  `-runs`.
- **A finding** (crash, sanitizer report, timeout, leak) stops the run and writes the input to a file
  named `crash-<sha1>`, `timeout-<sha1>` or `leak-<sha1>` (`-artifact_prefix` sets the directory).
- **Reproduce** by passing that file as the argument: files are executed once, as given. Debug that
  run like any failing test.
- **Keep the crashing input.** After the fix, add it to the corpus directory that the regression
  test runs, so the bug cannot return unnoticed.
- `-seed=N` fixes the random seed; the seed in use is printed at start.

## Property-based testing

A property-based test states something that must hold for all inputs of a kind (decoding what was
encoded gives back the original; sorting twice equals sorting once; the result never exceeds the
limit) and lets a generator produce many inputs, shrinking a failing one to a small example. The
C++ standard library has no such facility, and neither GoogleTest nor Catch2 implements shrinking.
What they do offer is enough for the core idea: Catch2's `GENERATE(take(n, random(a, b)))` with a
printed seed, or a loop over seeds with `SCOPED_TRACE` in GoogleTest (both shown in the other
reference files), with the property as the assertion. A fuzz target is the same idea driven by
coverage feedback instead of blind generation; the example above asserts properties, not expected
values. Dedicated libraries exist (RapidCheck is one); they are outside what this file verified.

## Sources

Read 2026-11-26.

- GCC manual, gcc.gnu.org/onlinedocs/gcc: "Program Instrumentation Options" (`-fsanitize=...`,
  `-fsanitize-recover`, `--coverage`, `-fprofile-arcs`, `-fprofile-update`), "gcov - a Test Coverage
  Program" (introduction; "Using gcov with GCC Optimization").
- Clang documentation, clang.llvm.org/docs (release 23.x): `AddressSanitizer`, `LeakSanitizer`,
  `UndefinedBehaviorSanitizer`, `ThreadSanitizer`, `MemorySanitizer`, `SourceBasedCodeCoverage`.
- LLVM documentation, llvm.org/docs: `LibFuzzer`, `CommandGuide/llvm-cov`,
  `CommandGuide/llvm-profdata`.
- Microsoft Learn, learn.microsoft.com/cpp: "AddressSanitizer" (`sanitizers/asan`), "/fsanitize
  (Enable sanitizers)" (`build/reference/fsanitize`).
- gcovr, github.com/gcovr/gcovr: README, user guide "Compiling for coverage", option definitions.
- lcov, github.com/linux-test-project/lcov: `README.rst`.
- CMake, cmake.org/cmake/help/latest: `target_compile_options`, `target_link_options`,
  `cmake-presets(7)`, `add_test`.
