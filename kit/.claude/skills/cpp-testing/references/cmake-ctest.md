# CMake and CTest

Holds for CMake 4.5 (current release, November 2026); each statement that depends on a version says
which. Checked against cmake.org/cmake/help/latest on 2026-11-26 and again on 2026-11-30 (the two
tag hashes below were re-read from the release archives that day). **Nothing in this file was
executed:** no CMake is installed where the kit is maintained. Every command, keyword, option and
version was read from the CMake manual, the GoogleTest quickstart or the Catch2 CMake documentation.

## The parts

- **`enable_testing()`** turns test generation on for the current directory and below. Call it in the
  top-level `CMakeLists.txt`, at file scope (not inside a function or a `block()`), because `ctest`
  looks for its test file at the top of the build tree. Without it, `add_test` does nothing.
- **`include(CTest)`** calls `enable_testing()` for you unless `BUILD_TESTING` is `OFF`. It defines
  the `BUILD_TESTING` option (default `ON`) and adds dashboard targets (`Experimental`, `Nightly`,
  `Continuous`) for submitting to CDash. Use it when you want the standard option; use plain
  `enable_testing()` when you do not want the dashboard targets.
- **`add_test(NAME <name> COMMAND <target-or-command> [args...])`** registers one CTest test: one
  process whose exit code decides pass (0) or fail (anything else). With the `NAME` signature a
  target name in `COMMAND` is replaced by the built executable's path, and generator expressions
  work. The older `add_test(<name> <command>)` signature supports neither.
- **`ctest`** runs registered tests. It does not build them: build first. (The `test` build target
  does not depend on `all` either, unless `CMAKE_SKIP_TEST_ALL_DEPENDENCY` is set to `FALSE`,
  CMake 3.29+.)

A library that others consume should not force its tests on them:

```cmake
cmake_minimum_required(VERSION 3.24)
project(widgets LANGUAGES CXX)

# PROJECT_IS_TOP_LEVEL: CMake 3.21+. Tests are on when this is the main project, off when it was
# pulled in with add_subdirectory or FetchContent, and the user can override either way.
option(WIDGETS_BUILD_TESTS "Build the widgets tests" ${PROJECT_IS_TOP_LEVEL})

add_library(widgets src/widgets.cpp)
target_include_directories(widgets PUBLIC include)
target_compile_features(widgets PUBLIC cxx_std_17)

if(WIDGETS_BUILD_TESTS)
  enable_testing()          # in the top-level file, at file scope
  add_subdirectory(tests)
endif()
```

## Getting the framework

In order of preference: what the repo already does, then a package manager with a pinned version,
then `find_package` for an installed copy, then `FetchContent` pinned by hash.

### `find_package`

```cmake
find_package(GTest 1.17 CONFIG REQUIRED)   # GTest::gtest GTest::gtest_main GTest::gmock GTest::gmock_main
find_package(Catch2 3 REQUIRED)            # Catch2::Catch2 Catch2::Catch2WithMain
find_package(doctest REQUIRED)             # doctest::doctest
```

- `CONFIG` asks for the package configuration file that GoogleTest installs. Without it CMake uses
  its own `FindGTest` module, which defines `GTest::gtest` and `GTest::gtest_main` from CMake 3.20 and
  `GTest::gmock` and `GTest::gmock_main` from 3.23. The older names `GTest::GTest` and `GTest::Main`
  are deprecated.
- Link the `*_main` target only when the framework should supply `main`.
- `find_package(Catch2 3 ...)` refuses a Catch2 v2 installation, whose targets and headers differ.

### FetchContent

`FetchContent` (CMake 3.11; `FetchContent_MakeAvailable` from 3.14) downloads and adds the
dependency at configure time. Pin it:

- **`GIT_TAG` with a full commit hash**, not a branch and not a tag name. The CMake manual advises a
  hash for content from a server you do not control: a tag can be moved, a hash cannot.
- **Or `URL` with `URL_HASH <algo>=<hash>`**, which verifies the archive and lets CMake reuse an
  earlier download without contacting the server.
- **`FIND_PACKAGE_ARGS`** (CMake 3.24+) makes `FetchContent_MakeAvailable` try `find_package` first
  and download only when that fails, so a packaged or user-provided copy wins. Arguments after the
  keyword are passed to `find_package`; `NAMES GTest` is needed because the package is called
  `GTest`, not `googletest`. It must be the last keyword of the declaration.
- **`SYSTEM`** (3.25+) treats the dependency's headers as system headers, so your warning flags do
  not apply to them. **`EXCLUDE_FROM_ALL`** (3.28+) keeps its targets out of the default build unless
  something depends on them.

```cmake
include(FetchContent)

FetchContent_Declare(
  googletest
  GIT_REPOSITORY https://github.com/google/googletest.git
  GIT_TAG        063de7e9578f82b369302001269680b4b1553359   # v1.18.0
  SYSTEM
  EXCLUDE_FROM_ALL
  FIND_PACKAGE_ARGS 1.17 NAMES GTest
)

FetchContent_Declare(
  Catch2
  GIT_REPOSITORY https://github.com/catchorg/Catch2.git
  GIT_TAG        08092139210881f01a34e60c5f2fd6afa0ea4024   # v3.16.1
  SYSTEM
  EXCLUDE_FROM_ALL
  FIND_PACKAGE_ARGS 3
)

# On Windows: keep GoogleTest from overriding the parent project's compiler and linker settings.
set(gtest_force_shared_crt ON CACHE BOOL "" FORCE)
# GoogleTest installs itself with the project unless told otherwise.
set(INSTALL_GTEST OFF CACHE BOOL "" FORCE)

FetchContent_MakeAvailable(googletest Catch2)
```

The archive form, where `<sha256>` is the hash of the file you reviewed (`cmake -E sha256sum <file>`
prints it):

```cmake
FetchContent_Declare(
  googletest
  URL      https://github.com/google/googletest/archive/063de7e9578f82b369302001269680b4b1553359.tar.gz
  URL_HASH SHA256=<sha256>
)
```

A real project declares one framework, not both; the example shows the two declarations side by
side. When the dependency was built by `FetchContent` it is compiled with your toolchain file and
global flags; see "Sanitizers" in
`.claude/skills/cpp-testing/references/coverage-sanitizers-fuzzing.md` for why that matters.

### vcpkg and Conan

- **vcpkg:** ports `gtest`, `catch2`, `doctest`, `benchmark`. List them in `vcpkg.json` (manifest
  mode) with a `builtin-baseline` so versions are fixed, then `find_package(GTest CONFIG REQUIRED)`
  or `find_package(Catch2 CONFIG REQUIRED)` as above.
- **Conan (Conan Center):** recipes `gtest` and `catch2`. They provide the same CMake package and
  target names as upstream (`GTest::gtest`, `GTest::gmock`, `Catch2::Catch2WithMain`, ...). Commit
  the lock file.

With either, the test framework is a test-only dependency: keep it out of what a consumer of your
library has to install (a vcpkg feature, a Conan `test_requires`).

## Registering tests

### One CTest test per test case

Registering the whole executable as a single test (`add_test(NAME unit COMMAND unit_tests)`) works,
but CTest then sees one pass or fail, one timeout and one unit of parallelism. The discovery
functions register every test case separately.

**GoogleTest** (`include(GoogleTest)`, module added in CMake 3.9):

| | `gtest_discover_tests(target ...)` (3.10+) | `gtest_add_tests(TARGET target ...)` |
|---|---|---|
| How it finds tests | runs the built executable with `--gtest_list_tests` | scans the source files with a regular expression |
| When | after the target is built (default), or just before tests run | at CMake configure time |
| Parameterised and typed tests | every instantiation is listed | cannot be fully split |
| New test added | picked up by the next build | needs CMake to run again (it re-runs when a scanned source changes) |
| Cross-compiling | needs an emulator (`CROSSCOMPILING_EMULATOR`) or `DISCOVERY_MODE PRE_TEST` | always works |
| Properties per test | the same set for all, through `PROPERTIES` | test names are available to `set_tests_properties` |

Use `gtest_discover_tests` unless you cross-compile and cannot run the binary where it is built.

When discovery runs matters:

- **`DISCOVERY_MODE POST_BUILD`** (default): discovery is a post-build step of the test target. The
  executable must be able to run on the build machine, at build time, within `DISCOVERY_TIMEOUT`
  seconds (default 5). A test binary that needs a missing shared library, crashes in a static
  initialiser, or is built for another architecture **breaks the build**.
- **`DISCOVERY_MODE PRE_TEST`** (CMake 3.18+): discovery is delayed until `ctest` runs, in the
  environment where the tests run. Use it for cross-compiling, and where the binary cannot run right
  after linking. `CMAKE_GTEST_DISCOVER_TESTS_DISCOVERY_MODE` (3.18+) sets the default for every call.

```cmake
# tests/CMakeLists.txt
add_executable(widgets_tests
  parser_test.cpp
  layout_test.cpp
)
target_link_libraries(widgets_tests PRIVATE widgets GTest::gmock GTest::gmock_main)

include(GoogleTest)
gtest_discover_tests(widgets_tests
  TEST_PREFIX       widgets.
  DISCOVERY_TIMEOUT 30
  PROPERTIES        LABELS "unit" TIMEOUT 10
)
```

Other options: `EXTRA_ARGS` (arguments for every test run), `WORKING_DIRECTORY`, `TEST_SUFFIX`,
`TEST_FILTER` (3.22+, a `--gtest_filter` expression applied at discovery), `NO_PRETTY_TYPES` and
`NO_PRETTY_VALUES` (keep the index instead of the type or value in parameterised test names),
`XML_OUTPUT_DIR` (3.18+, one XML report per test without the races of passing `--gtest_output`
through `EXTRA_ARGS`), `TEST_LIST`, `DISCOVERY_EXTRA_ARGS` (3.31+). Each discovered test runs as a
process of its own (the binary with a `--gtest_filter` for that one test), so suite-level set-up
(`SetUpTestSuite`) runs once per test case, not once per suite.

**Catch2** ships its own module, `Catch.cmake`, with the same design:

```cmake
add_executable(widgets_tests parser_test.cpp layout_test.cpp)
target_link_libraries(widgets_tests PRIVATE widgets Catch2::Catch2WithMain)

# Needed only when Catch2 came from FetchContent or add_subdirectory; an installed Catch2 already
# has its modules on the search path after find_package.
list(APPEND CMAKE_MODULE_PATH ${catch2_SOURCE_DIR}/extras)

include(Catch)
catch_discover_tests(widgets_tests
  TEST_PREFIX widgets.
  ADD_TAGS_AS_LABELS
  PROPERTIES  TIMEOUT 10
)
```

`catch_discover_tests` also runs the executable to list its tests. Options include `TEST_SPEC`,
`EXTRA_ARGS`, `WORKING_DIRECTORY`, `TEST_PREFIX`, `TEST_SUFFIX`, `PROPERTIES`, `TEST_LIST`,
`REPORTER`, `OUTPUT_DIR`, `OUTPUT_PREFIX`, `OUTPUT_SUFFIX`, `DISCOVERY_MODE <POST_BUILD|PRE_TEST>`
(Catch2 3.4.0+, default `POST_BUILD`, global default `CMAKE_CATCH_DISCOVER_TESTS_DISCOVERY_MODE`),
`SKIP_IS_FAILURE`, and `ADD_TAGS_AS_LABELS` (3.8.0+), which turns each Catch2 tag into a CTest label.
The older `ParseAndAddCatchTests` script is deprecated. The Catch2 documentation notes that on Apple
Silicon with the Xcode generator `PRE_TEST` is required, for both Catch2 and GoogleTest discovery,
because the binary is signed only after the post-build step.

**doctest** ships `scripts/cmake/doctest.cmake` with `doctest_discover_tests(target)`.

### Test properties

Set with `set_tests_properties(<test>... PROPERTIES <name> <value>...)` in the directory that created
the test, or through the `PROPERTIES` option of a discovery function.

| Property | Effect |
|---|---|
| `TIMEOUT` | seconds before CTest kills the test and counts it as failed; `0` means no timeout |
| `LABELS` | list of labels for `ctest -L` / `-LE` and for the summary |
| `ENVIRONMENT` | `NAME=value` entries set for this test only |
| `ENVIRONMENT_MODIFICATION` (3.22+) | modify variables (`NAME=OP:value`), for example to prepend to `PATH` |
| `WORKING_DIRECTORY` | where the test runs; the default is the current binary directory |
| `RESOURCE_LOCK` | names of resources; tests that share a name never run at the same time |
| `RUN_SERIAL` | this test never runs in parallel with any other |
| `PROCESSORS` | how many of the `-j` slots this test occupies (default 1) |
| `FIXTURES_SETUP`, `FIXTURES_CLEANUP`, `FIXTURES_REQUIRED` | make other tests run before and after the tests that need them |
| `WILL_FAIL` | invert pass and fail; a timeout still fails, and crashes may still fail |
| `SKIP_RETURN_CODE`, `SKIP_REGULAR_EXPRESSION` (3.16+) | report the test as skipped instead of failed |
| `DISABLED` (3.9+) | do not run; reported as "Not Run" and not counted |

Give every test a `TIMEOUT`: a deadlocked test then fails in seconds instead of holding the job
until CI kills it. Prefer `RESOURCE_LOCK` to `RUN_SERIAL`: it serialises only the tests that share
the resource.

```cmake
add_test(NAME widgets.cli.help COMMAND widgets_cli --help)
set_tests_properties(widgets.cli.help PROPERTIES
  LABELS  "cli;smoke"
  TIMEOUT 5
  ENVIRONMENT "WIDGETS_CONFIG_DIR=${CMAKE_CURRENT_BINARY_DIR}/config"
)
```

## Running tests with `ctest`

| Option | Since | Effect |
|---|---|---|
| `--test-dir <dir>` | 3.20 | the build directory to test; otherwise the current directory |
| `--preset <name>` | 3.20 | use a test preset |
| `-C <cfg>` | | configuration to test; needed with multi-config generators (Visual Studio, Xcode, Ninja Multi-Config) |
| `--output-on-failure` | | print a test's output when it fails; also `CTEST_OUTPUT_ON_FAILURE=1` |
| `-V`, `-VV` | | print all test output |
| `-R <regex>`, `-E <regex>` | | run only, or exclude, tests whose **name** matches |
| `-L <regex>`, `-LE <regex>` | | run only, or exclude, tests with a matching **label**. Several `-L` options must all match |
| `-N` | | list the selected tests without running them |
| `-j [<n>]`, `--parallel [<n>]` | | run up to n tests at once; also `CTEST_PARALLEL_LEVEL`. From 3.29 the number may be omitted (a default based on the processor count) and `0` means unbounded |
| `--timeout <seconds>` | | default timeout for tests without a `TIMEOUT` property |
| `--stop-on-failure` | 3.18 | stop at the first failing test |
| `--repeat until-fail:<n>` | 3.17 | each test must pass n times in a row; for finding flaky tests |
| `--repeat until-pass:<n>` | 3.17 | a test may be retried up to n times; tolerates flakiness |
| `--repeat after-timeout:<n>` | 3.17 | retry only tests that timed out |
| `--no-tests=error` | 3.17 | fail when no test was run; also `CTEST_NO_TESTS_ACTION=error` (3.26+). Without it, `ctest` prints "No tests were found!!!" and, outside script mode, still exits with 0 |
| `--rerun-failed` | | run only the tests that failed in the previous run |
| `--schedule-random` | | run in random order; `--schedule-random-seed <n>` (4.1+) replays an order |
| `--output-junit <file>` | 3.21 | write results as JUnit XML |

`--repeat-until-fail <n>` is the older spelling of `--repeat until-fail:<n>`.

`--no-tests=error` belongs in every automated run. A filter that matches nothing, a test target that
was never registered, or a wrong build directory otherwise report success.

`-R` and `-E` are regular expressions over CTest names, which for discovered tests are
`<prefix><Suite>.<Test>`. A dot matches any character; anchor and escape when it matters:
`-R '^widgets\.Parser\.'`.

```bash
ctest --test-dir build --output-on-failure --no-tests=error -j 8
ctest --test-dir build -L unit -LE slow --output-on-failure --no-tests=error
ctest --test-dir build -R '^widgets\.Parser\.' --repeat until-fail:100 --stop-on-failure
ctest --test-dir build -C Debug --rerun-failed --output-on-failure      # multi-config generator
```

Parallel runs start each test as its own process. Tests must therefore not share files, ports or
other machine-wide state without a `RESOURCE_LOCK`.

## Test presets

`CMakePresets.json` can hold test presets from schema version 2 (CMake 3.20). A test preset names the
configure preset whose build directory it tests, and carries the `ctest` options, so everyone and CI
run the same command: `ctest --preset <name>`.

```json
{
  "version": 6,
  "cmakeMinimumRequired": { "major": 3, "minor": 25, "patch": 0 },
  "configurePresets": [
    {
      "name": "dev",
      "generator": "Ninja",
      "binaryDir": "${sourceDir}/build/dev",
      "cacheVariables": { "CMAKE_BUILD_TYPE": "Debug" }
    }
  ],
  "buildPresets": [
    { "name": "dev", "configurePreset": "dev" }
  ],
  "testPresets": [
    {
      "name": "dev",
      "configurePreset": "dev",
      "output": { "outputOnFailure": true },
      "execution": { "noTestsAction": "error", "jobs": 8, "timeout": 60 }
    },
    {
      "name": "dev-unit",
      "inherits": "dev",
      "filter": {
        "include": { "label": "unit" },
        "exclude": { "label": "slow" }
      }
    },
    {
      "name": "dev-flaky-hunt",
      "inherits": "dev",
      "execution": {
        "noTestsAction": "error",
        "stopOnFailure": true,
        "repeat": { "mode": "until-fail", "count": 100 }
      }
    }
  ]
}
```

Fields used here, all from the `cmake-presets(7)` manual: `output.outputOnFailure`
(`--output-on-failure`), `execution.noTestsAction` (`default`, `error` or `ignore`), `execution.jobs`
(`--parallel`), `execution.timeout` (`--timeout`), `execution.stopOnFailure`, `execution.repeat` with
`mode` (`until-fail`, `until-pass`, `after-timeout`) and `count`, `filter.include.name` and
`filter.include.label`, `filter.exclude.name` and `filter.exclude.label`, and `environment` (a map of
variables for the test run, for example sanitizer options). Schema version 6 is CMake 3.25;
`output.outputJUnitFile` needs version 6, `output.testOutputTruncation` version 5 (3.24).

`configuration` selects the build configuration for multi-config generators (the preset form of
`-C`). Environment variables can override preset fields: `CTEST_NO_TESTS_ACTION` takes precedence
over `noTestsAction`, while `execution.jobs` takes precedence over `CTEST_PARALLEL_LEVEL`.

## Cross-compiling and launchers

- A target named in `add_test(NAME ... COMMAND <target>)` is run through the target's
  `CROSSCOMPILING_EMULATOR` when one is set (CMake 3.3+; from 3.29 only when cross-compiling), and
  through its `TEST_LAUNCHER` (3.29+) when one is set. `gtest_discover_tests` honours both for
  discovery and for running.
- Without an emulator, a cross-compiled test cannot run at build time: use
  `DISCOVERY_MODE PRE_TEST` and run `ctest` on the target, or use `gtest_add_tests`.

## Checklist

- [ ] `enable_testing()` or `include(CTest)` is in the top-level `CMakeLists.txt`.
- [ ] Tests are optional for consumers of a library (`BUILD_TESTING` or a project option).
- [ ] The framework version is pinned; a fetched source is pinned by commit hash or `URL_HASH`.
- [ ] Each test case is its own CTest test (`gtest_discover_tests`, `catch_discover_tests`).
- [ ] Discovery mode suits the build: `PRE_TEST` when the binary cannot run on the build machine.
- [ ] Every test has a `TIMEOUT` and at least one label.
- [ ] Automated runs use `--output-on-failure --no-tests=error`, through a test preset where the repo
      has presets.
- [ ] Tests that share a machine-wide resource declare a `RESOURCE_LOCK`.

## Sources

cmake.org/cmake/help/latest, read 2026-11-26:

- Commands: `enable_testing`, `add_test`, `set_tests_properties`.
- Modules: `CTest`, `GoogleTest`, `FindGTest`, `FetchContent`, `ExternalProject` (`URL_HASH`).
- Manuals: `ctest(1)`, `cmake-presets(7)` (test preset fields and schema versions).
- Test properties: `TIMEOUT`, `LABELS`, `ENVIRONMENT`, `ENVIRONMENT_MODIFICATION`, `RESOURCE_LOCK`,
  `RUN_SERIAL`, `PROCESSORS`, `FIXTURES_REQUIRED`, `WILL_FAIL`, `SKIP_RETURN_CODE`, `DISABLED`.
- Variables: `BUILD_TESTING`, `PROJECT_IS_TOP_LEVEL`, `CMAKE_SKIP_TEST_ALL_DEPENDENCY`,
  `CMAKE_GTEST_DISCOVER_TESTS_DISCOVERY_MODE`; environment variables `CTEST_OUTPUT_ON_FAILURE`,
  `CTEST_PARALLEL_LEVEL`, `CTEST_NO_TESTS_ACTION`.
- Release notes 3.11, 3.14, 3.17, 3.18, 3.20, 3.24 (when options were added).

Others:

- GoogleTest: google.github.io/googletest/quickstart-cmake.html; the repository's top-level
  `CMakeLists.txt` (`INSTALL_GTEST`, `BUILD_GMOCK`); tag `v1.18.0` commit hash from the GitHub API.
- Catch2: `docs/cmake-integration.md`, `docs/release-notes.md`; tag `v3.16.1` commit hash from the
  GitHub API.
- doctest: `doc/markdown/build-systems.md`.
- vcpkg: `ports/gtest`, `ports/catch2`, `ports/doctest`, `ports/benchmark` in github.com/microsoft/vcpkg.
- Conan Center: `recipes/gtest`, `recipes/catch2` in github.com/conan-io/conan-center-index.
