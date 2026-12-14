---
name: cpp-testing
description: Testing C++ - choosing between GoogleTest/GoogleMock, Catch2 v3 and doctest, designing tests that are deterministic and survive refactoring, writing them in each framework, registering and running them with CMake and CTest, and backing them with sanitizers, coverage, fuzzing and microbenchmarks. Use when adding or reviewing tests, wiring a test target into CMake or presets, picking a test framework, mocking a dependency, testing code that uses time, randomness, files or threads, hunting a flaky test, setting up a sanitizer or coverage build, writing a fuzz target, or reviewing a test suite.
---

# Testing C++

How to decide what to test, write the test in the framework the repo already uses, register it with
CTest, and run it under the tools that find what assertions cannot. Facts were checked on 2026-11-26
against each tool's own documentation and release notes, and re-checked on 2026-11-30; every reference file lists its sources and the
versions its statements hold for. The C++ examples were compiled and run on GCC 16.2 and Clang 23.1
with the library attached. The CMake, JSON and shell snippets were checked against the manuals but
not executed.

## 1. Find out what the repo uses

Never add a second framework to a repo that has one. Look before writing:

- **The framework:** `find_package(GTest`, `find_package(Catch2`, `FetchContent_Declare(`, a
  `vcpkg.json` or `conanfile` entry, and the includes in existing tests (`<gtest/gtest.h>`,
  `<catch2/catch_test_macros.hpp>`, `<catch2/catch.hpp>` for Catch2 v2, `doctest.h`).
- **Its version:** the pinned tag or commit, the package manifest, or the lock file. Catch2 v2 and v3
  differ in headers, targets and matcher names; GoogleTest has raised its minimum standard over time.
- **How tests are registered:** `gtest_discover_tests`, `catch_discover_tests` or plain `add_test`,
  and which labels and properties the existing tests carry.
- **How they are run:** test presets in `CMakePresets.json`, the CI configuration, and the commands in
  `.claude/brainiac/BRAINIAC.md`.
- **The C++ standard of the test targets** (see `.claude/skills/cpp-standards/SKILL.md`). A test
  framework sets a floor of its own, in the table below.

## 2. Choosing a framework (new repos only)

| | GoogleTest + GoogleMock | Catch2 v3 | doctest |
|---|---|---|---|
| Current release | 1.18.0 (August 2026) | 3.16.1 (October 2026) | 2.5.3 (July 2026) |
| Minimum C++ | C++17 (since 1.17.0; 1.16.x was the last branch to accept C++14) | C++14 | C++11 |
| Form | Compiled libraries: `gtest`, `gmock`, and `gtest_main` / `gmock_main` | Compiled static library plus an optional main library. Not header-only: v2 was a single header | One header; one translation unit defines the implementation |
| CMake targets | `GTest::gtest`, `GTest::gtest_main`, `GTest::gmock`, `GTest::gmock_main` | `Catch2::Catch2`, `Catch2::Catch2WithMain` | `doctest::doctest` |
| Test shape | `TEST`, fixtures with `TEST_F`, value- and type-parameterised suites | `TEST_CASE` with nested `SECTION`s, generators, templated test cases | `TEST_CASE` with nested `SUBCASE`s |
| Mocking | GoogleMock, included | none included | none included |
| Death tests | yes | no | no |
| Microbenchmarks | no (use Google Benchmark) | `BENCHMARK` macro | no |
| Assertions from several threads | thread-safe where pthreads is available; unsafe on other systems such as Windows | opt-in build option since 3.9.0; `REQUIRE` must stay on the test's own thread | assertion macros are thread-safe; subcases are not |

How to decide:

- **You need mocks or death tests, or the organisation already uses it:** GoogleTest.
- **You want setup shared by nesting instead of fixture classes, or free-form test names:** Catch2 v3.
- **Tests live next to the code in the same source files and a single header is a requirement:**
  doctest.
- **The floor matters:** a library that must build as C++14 cannot use GoogleTest 1.17 or later.
- **Build time is the argument:** measure it in the repo. None of the projects' claims is a
  guarantee for your code.

Details: `references/googletest.md`, `references/catch2.md` (which also covers doctest).

## 3. Workflow for adding or changing a test

1. **Name the behaviour.** One sentence: given this state, this call, that observable result. If you
   cannot say it, read the code and its callers again before writing anything.
2. **Find the seam.** Can the test reach the behaviour through the public interface with real
   collaborators? If a collaborator is slow, non-deterministic or outside the process, it needs a
   substitute, and the code needs a way to receive one (`references/test-design.md`).
3. **See the test fail first.** Run it against the unfixed code, or break the code on purpose, and
   read the failure message. A test that has never failed has not been shown to test anything.
4. **Register it.** A test that CTest does not know about is not run by CI
   (`references/cmake-ctest.md`).
5. **Run the narrow set, then everything:**

   ```bash
   ctest --test-dir build -R '^OrderBook\.' --output-on-failure   # --test-dir: CMake 3.20+
   ctest --test-dir build --output-on-failure --no-tests=error -j 8
   ```

6. **Run it under the sanitizer presets the repo has.** A passing test in a plain build says nothing
   about memory errors, data races or undefined behaviour it happened not to trip over
   (`references/coverage-sanitizers-fuzzing.md`).
7. **Run it many times, in a different order,** when it touches threads, time, files or shared state
   (section 6).

## 4. The rules

**What a test checks**

- Test behaviour through the public interface. A test that pins private structure breaks on every
  refactoring and protects nothing.
- One behaviour per test. Several assertions are fine when they describe one outcome. Two behaviours
  in one test hide the second failure behind the first.
- Name the test after the behaviour and the condition: `RejectsAnOrderWithZeroQuantity`, not `Test3`
  or `OrderTest`. The name is the first line of the failure report.
- Arrange, act, assert, in that order, visibly separated. Keep logic out of the test: a branch or a
  hand-rolled loop in a test is code that nothing tests.
- Test the error paths: every documented failure, the boundaries on both sides, the empty input.
  For code that promises an exception guarantee, test the guarantee, not only that it throws.
- A bug fix comes with the test that fails without it.

**Determinism**

- A test's result depends only on the code. Not on wall-clock time, the order of tests, the machine's
  load, the locale, the time zone, the current directory, the network or leftover files.
- Never sleep to wait for another thread. Wait for the event (a future, a latch, a condition variable
  with a predicate) with a generous timeout that only a failing run ever reaches.
- Inject the clock and the random source. Print the seed of anything random so a failure reproduces.
- Every test creates what it needs and removes it. Tests must pass alone, together, in any order and
  in parallel processes.

**Substitutes**

- Prefer the real collaborator when it is fast and deterministic, then a fake (a small working
  implementation), then a stub (canned answers), then a mock (verifies calls). Verify calls only when
  the call is the behaviour: a message sent, a transaction committed.
- Do not mock types you do not own, value types, or standard containers. Wrap the outside API in a
  narrow interface of your own and substitute that.
- In GoogleMock, stub with `ON_CALL` and reserve `EXPECT_CALL` for calls the test is about. Every
  `EXPECT_CALL` is a constraint on the implementation.

**Framework traps** (each is explained in the reference files)

- GoogleTest `ASSERT_*` returns from the current function only. In a helper it does not stop the test.
- GoogleMock expectations are set before the code under test runs. Setting one after the mock has
  been called is undefined behaviour.
- A Catch2 `TEST_CASE` body runs once per leaf `SECTION`, from the top. Code outside the sections is
  setup that is repeated, not something that happens once.
- `gtest_discover_tests` runs the test executable at build time by default. That fails when
  cross-compiling without an emulator.
- `ctest` treats "no tests found" as success unless `--no-tests=error` is given (CMake 3.17+).

**The build**

- Tests build with the same warnings as the code, and the test run is part of the definition of done.
- Sanitizer and coverage flags are applied to the repo's own targets, per target or through a preset,
  on the compile and the link step alike. They are not pushed onto third-party dependencies through
  global flags. ThreadSanitizer and MemorySanitizer are the exception: they need the whole program
  instrumented, so they get a build of their own.
- A dependency fetched at configure time is pinned to a commit hash or to an archive with `URL_HASH`.

**Hot paths** (`.claude/rules/cpp/hot-path.md`)

- A steady-state property of a hot path is a test, not a hope: count `operator new` calls around the
  warmed-up loop and assert zero (`.claude/skills/cpp-memory-allocators/references/allocation-cost-and-detection.md`);
  with Clang 20 or later, run the hot-path tests under RealtimeSanitizer as well
  (`.claude/skills/cpp-debugging/references/sanitizers-ub-threads-realtime.md`, section 4).
- Feed the tests with the inputs that reach the slow cases: the message that fills the last reserved
  slot, the burst after a gap, the first message after start-up.
- Timing is not a pass/fail check on shared CI machines. Latency goes in a benchmark that reports
  percentiles, run on a controlled machine (`references/benchmarks.md`).

## 5. The same test in two frameworks

```cpp
// GoogleTest (link GTest::gtest_main)
#include <gtest/gtest.h>

#include <string>
#include <vector>

std::vector<std::string> split(const std::string& text, char sep) {
    std::vector<std::string> parts;
    std::string::size_type start = 0;
    for (;;) {
        const std::string::size_type end = text.find(sep, start);
        parts.push_back(text.substr(start, end - start));
        if (end == std::string::npos) return parts;
        start = end + 1;
    }
}

TEST(Split, KeepsEmptyFieldsBetweenAdjacentSeparators) {
    const std::vector<std::string> parts = split("a,,b", ',');

    ASSERT_EQ(parts.size(), 3u);      // fatal: the lines below index into parts
    EXPECT_EQ(parts[0], "a");
    EXPECT_EQ(parts[1], "");
    EXPECT_EQ(parts[2], "b");
}

TEST(Split, ReturnsOneEmptyFieldForEmptyInput) {
    EXPECT_EQ(split("", ','), std::vector<std::string>{""});
}
```

```cpp
// Catch2 v3 (link Catch2::Catch2WithMain)
#include <catch2/catch_test_macros.hpp>

#include <string>
#include <vector>

std::vector<std::string> split(const std::string& text, char sep) {
    std::vector<std::string> parts;
    std::string::size_type start = 0;
    for (;;) {
        const std::string::size_type end = text.find(sep, start);
        parts.push_back(text.substr(start, end - start));
        if (end == std::string::npos) return parts;
        start = end + 1;
    }
}

TEST_CASE("split keeps empty fields between adjacent separators", "[split]") {
    const std::vector<std::string> parts = split("a,,b", ',');

    REQUIRE(parts.size() == 3);       // stops the test case: the lines below index into parts
    CHECK(parts[0] == "a");
    CHECK(parts[1] == "");
    CHECK(parts[2] == "b");
}

TEST_CASE("split returns one empty field for empty input", "[split]") {
    CHECK(split("", ',') == std::vector<std::string>{""});
}
```

## 6. Flaky tests

A test that sometimes fails has a cause. Retrying it until it passes hides a defect in the test or in
the code. Find the cause:

| Cause | How it shows | How to expose it |
|---|---|---|
| Shared state between tests (globals, singletons, files, ports) | Passes alone, fails in the suite, or the reverse | `--gtest_shuffle` (prints the seed; replay with `--gtest_random_seed=N`), Catch2 `--order rand --rng-seed N`, `ctest --schedule-random` |
| Data race or other thread timing | Fails rarely, more often under load | A ThreadSanitizer build; `--gtest_repeat=1000`; `ctest --repeat until-fail:200` (CMake 3.17+) together with `-j` |
| Sleeping instead of synchronising | Fails on a slow or busy machine | Search the tests for `sleep_for`; replace each with a wait for the event |
| Real time, time zone, locale, random seed | Fails at midnight, on another machine, once in N runs | Inject the clock and the seed; log the seed |
| Uninitialised memory, use after free, iterator invalidation | Result changes with build type or allocator | AddressSanitizer + UndefinedBehaviorSanitizer; MemorySanitizer (Clang) for uninitialised reads |
| Parallel test processes sharing a path or port | Fails only with `ctest -j` | Unique temporary directories; the `RESOURCE_LOCK` test property for what cannot be made unique |
| Iteration order of an unordered container, or order of pointer values | Differs between standard libraries or runs | Compare as sets, or sort before comparing |

Commands (run in the repo's own build tree):

```bash
./build/tests/unit_tests --gtest_filter='Cache.*' --gtest_repeat=1000 --gtest_shuffle --gtest_break_on_failure
ctest --test-dir build -R '^Cache\.' --repeat until-fail:200 -j 8 --output-on-failure
```

`ctest --repeat until-pass:N` exists to keep a pipeline moving while a flaky test is being fixed. It
is a quarantine with a ticket attached, not a fix. A disabled test (`DISABLED_` prefix in GoogleTest,
the `[.]` tag in Catch2, the `DISABLED` test property in CTest) needs the same ticket.

## 7. Review checklist for a test suite

**Each test**

- [ ] The name states the behaviour and the condition.
- [ ] It fails when the behaviour is broken (seen once, by breaking the code or reverting the fix).
- [ ] It checks an observable result, not that some lines ran. It has an assertion that can fail.
- [ ] Fatal and non-fatal assertions are used on purpose: fatal where continuing would crash or mean
      nothing, non-fatal otherwise.
- [ ] No sleeps, no real clock, no unseeded randomness, no network, no dependence on test order.
- [ ] Files go to a unique temporary directory that the test removes.
- [ ] Floating-point results are compared with a stated tolerance, and the tolerance has a reason.
- [ ] Mocks verify only calls that are the behaviour under test; everything else is stubbed.
- [ ] Failure output is enough to diagnose without a debugger (values printed, context traced).

**The suite**

- [ ] Error paths and boundaries are covered, not only the main path.
- [ ] Every test is registered with CTest; CI runs with `--no-tests=error`.
- [ ] Tests have a timeout, and slow or external tests carry a label so they can be selected or
      excluded.
- [ ] The suite passes shuffled, repeated and with `ctest -j`.
- [ ] CI runs it under AddressSanitizer + UndefinedBehaviorSanitizer, and under ThreadSanitizer if
      the code has threads, with reports made fatal.
- [ ] Code that parses untrusted input has a fuzz target, and its saved crash inputs run as regression
      tests.
- [ ] Coverage is used to find untested code, not as a target to reach.
- [ ] Nothing is disabled, skipped or retried without a recorded reason.
- [ ] The framework version is pinned, and fetched sources are pinned by hash.

## Reference files

| File | Read it for |
|---|---|
| `references/test-design.md` | what to test, structure and naming, test doubles and what not to mock, dependency injection, error paths and exception safety, testing code that uses time, randomness, files and threads |
| `references/googletest.md` | `TEST`/`TEST_F`, fixtures, `EXPECT_*` vs `ASSERT_*`, parameterised and typed tests, death tests, matchers, floating point, `SCOPED_TRACE`, command-line flags; GoogleMock: `MOCK_METHOD`, `ON_CALL` vs `EXPECT_CALL`, nice/naggy/strict, cardinalities, sequences, mocking without virtual functions |
| `references/catch2.md` | Catch2 v3: `TEST_CASE`/`SECTION`, `REQUIRE` vs `CHECK`, generators, matchers and their headers, templated test cases, `BENCHMARK`, thread safety, the command line, v2 to v3; doctest in brief |
| `references/cmake-ctest.md` | `enable_testing`, `add_test`, `gtest_discover_tests` vs `gtest_add_tests`, `catch_discover_tests`, labels, timeouts and other test properties, `ctest` options with their versions, test presets, getting the framework with `find_package`, FetchContent, vcpkg or Conan |
| `references/coverage-sanitizers-fuzzing.md` | sanitizer builds for tests and a per-target CMake pattern, GCC `--coverage` with gcov/gcovr/lcov, Clang source-based coverage, what coverage does and does not tell you, libFuzzer targets and corpora, property-based testing |
| `references/benchmarks.md` | Google Benchmark: the timed loop, `DoNotOptimize`, `ClobberMemory`, ranges, and what makes a microbenchmark invalid |

## Related skills

- `.claude/skills/cpp-standards/SKILL.md`: which standard the repo builds with and what it offers.
- `.claude/skills/advanced-cpp-engineering/SKILL.md`: design for testability, exception safety, and
  measuring methodology in its `references/benchmarking-and-statistics.md`.
- `.claude/skills/code-reviewer-cpp/SKILL.md`: reviewing the code the tests cover.
- `.claude/skills/cpp-build-tooling/SKILL.md`: presets, warning sets and sanitizer flags per compiler.
- `.claude/skills/cpp-debugging/SKILL.md`: reading sanitizer reports, debugging a failing test, fuzzing
  in depth.
- `.claude/skills/cpp-profiling-observability/SKILL.md`: latency percentiles, coordinated omission and
  profiling the code a benchmark points at.
