# Catch2 v3 (and doctest in brief)

Holds for Catch2 3.16.1 (October 2026) and its documentation in the `docs/` folder of
github.com/catchorg/Catch2 as of 2026-11-26; the version notes below were re-read in
`docs/release-notes.md` and the release feed on 2026-11-30. Each example is a complete file, compiled with
`-std=c++17 -Wall -Wextra -Wpedantic -Werror` and run on GCC 16.2 and Clang 23.1 against Catch2
3.16.1, linked with the library that provides `main`.

## What v3 is

- **A compiled library.** Catch2 v3 is built as a static library with many headers. It is not
  header-only. Catch2 v2 was a single header (`<catch2/catch.hpp>`), with one translation unit
  defining `CATCH_CONFIG_MAIN`.
- **Minimum standard: C++14.**
- **CMake targets:** `Catch2::Catch2` (the framework) and `Catch2::Catch2WithMain` (the framework plus
  a `main`). Link `Catch2WithMain` unless the tests need their own `main`; then link `Catch2` only.
  With pkg-config the names are `catch2` and `catch2-with-main`.
- **Includes are piecemeal.** `<catch2/catch_test_macros.hpp>` has `TEST_CASE`, `SECTION` and the
  assertion macros. Matchers, generators, benchmarks and templated test cases each have their own
  headers (below). `<catch2/catch_all.hpp>` includes everything and costs the compile time v3 was
  designed to save.
- **An amalgamated form exists** (`extras/catch_amalgamated.hpp` and `.cpp`): one header and one
  source file to compile yourself. The project does not treat it as the primary way to use v3.

### Coming from v2

| v2 | v3 |
|---|---|
| `#include <catch2/catch.hpp>` | `<catch2/catch_test_macros.hpp>` plus the specific headers needed |
| a source file with `#define CATCH_CONFIG_MAIN` | delete it; link `Catch2::Catch2WithMain` |
| matchers in nested namespaces | all in `Catch::Matchers` |
| string matcher `Contains` | `ContainsSubstring` (`Contains` is now a range matcher) |
| custom reporters and listeners | interfaces changed; they must be ported |

## Test cases and sections

`TEST_CASE("name", "[tag][other]")` registers a test. The name is free text and must be unique
together with its tags. Tags select and group tests on the command line.

`SECTION("name")` opens a nested block. The rule that makes sections work, and that surprises people:

> For each leaf section, the whole `TEST_CASE` is executed again **from the top**. One run executes
> exactly one leaf section, together with the sections that enclose it.

So code before, between and after sections is per-run setup and teardown, not code that runs once.
Objects declared at the top are constructed afresh for every leaf. This replaces most fixtures: the
setup is ordinary local code, and its scope is visible.

```cpp
#include <catch2/catch_test_macros.hpp>

#include <vector>

TEST_CASE("vector operations start from the same three elements", "[vector]") {
    std::vector<int> v{1, 2, 3};                 // constructed once per leaf section: three times here
    REQUIRE(v.size() == 3);                      // checked on every run, before the section

    SECTION("push_back appends") {               // leaf 1
        v.push_back(4);
        CHECK(v.back() == 4);
    }
    SECTION("clear empties it") {                // entered twice, once for each leaf inside it
        v.clear();
        REQUIRE(v.empty());

        SECTION("and it can be refilled") {      // leaf 2
            v.push_back(9);
            CHECK(v.size() == 1);
        }
        SECTION("and stays empty otherwise") {   // leaf 3
            CHECK(v.empty());
        }
    }
}
```

Consequences to keep in mind:

- Expensive setup at the top is paid once per leaf.
- A side effect outside the test case (a file, a global counter) happens once per leaf, too.
- Sections must not be entered from threads other than the one running the test.

**Fixtures** exist for the cases sections do not cover. `TEST_CASE_METHOD(Fixture, "name", "[tags]")`
makes the test body a member of a class derived from `Fixture`; a new object is created for each run
through the test case, so its constructor and destructor are the setup and teardown.
`TEST_CASE_PERSISTENT_FIXTURE` (3.7.0+) keeps one object for all runs of the test case.

**Special tags:** `[.]` (or any tag starting with a dot, such as `[.integration]`) hides the test from
a default run; `[!benchmark]` hides it and marks it as a benchmark; `[!mayfail]` reports failures
without failing the run; `[!shouldfail]` fails the run if the test passes; `[!throws]` excludes the
test when running with `--nothrow`.

## Assertions

Write a normal C++ comparison. Catch2 decomposes it and prints both sides on failure.

| Macro | On failure |
|---|---|
| `REQUIRE(expr)` | records the failure and stops the test case (by throwing an internal exception) |
| `CHECK(expr)` | records the failure and continues |
| `REQUIRE_FALSE(expr)`, `CHECK_FALSE(expr)` | for a value that should convert to `false`; `!x` cannot be decomposed |
| `REQUIRE_THROWS(expr)`, `REQUIRE_THROWS_AS(expr, Type)`, `REQUIRE_NOTHROW(expr)` | exception checks; give the type without `const&` |
| `REQUIRE_THROWS_WITH(expr, string or string matcher)` | checks the exception's message |
| `REQUIRE_THROWS_MATCHES(expr, Type, matcher)` | checks type and contents |
| `REQUIRE_THAT(value, matcher)`, `CHECK_THAT` | matcher assertions |
| `STATIC_REQUIRE(expr)`, `STATIC_CHECK(expr)` | used like `static_assert`; a success is also reported at run time |
| `SUCCEED()`, `FAIL()`, `FAIL_CHECK()`, `SKIP()` | explicit outcome; `SKIP` exists from 3.3.0 |

Every `*_THROWS*`, `*_THAT` and `STATIC_*` macro has both a `REQUIRE_` and a `CHECK_` form.

- **`REQUIRE` or `CHECK`?** `REQUIRE` where the rest of the test makes no sense after a failure, such
  as before indexing. `CHECK` for independent facts, so that one run reports all of them.
- **`&&` and `||` cannot appear at the top level of an asserted expression**: it does not compile,
  because the operators cannot be overloaded without losing short-circuit evaluation. Split it into
  two assertions, or wrap the whole expression in parentheses and lose the decomposed output.
- **Context:** `INFO("text " << value)` and `CAPTURE(a, b)` attach messages to later failures in the
  same scope. `UNSCOPED_INFO` keeps the message until the next assertion, across scopes.
- **`REQUIRE` works by throwing.** Do not use it in a destructor or in code that must not let an
  exception pass.

```cpp
#include <catch2/catch_test_macros.hpp>
#include <catch2/matchers/catch_matchers_string.hpp>

#include <cstddef>
#include <stdexcept>
#include <string>

int parse_percent(const std::string& text) {
    std::size_t used = 0;
    const int value = std::stoi(text, &used);        // throws std::invalid_argument for non-numbers
    if (used != text.size() || value < 0 || value > 100) {
        throw std::out_of_range("percent out of range: " + text);
    }
    return value;
}

TEST_CASE("parse_percent accepts 0 to 100", "[parse]") {
    CHECK(parse_percent("0") == 0);                  // independent facts: report every failure
    CHECK(parse_percent("100") == 100);
    CHECK(parse_percent("42") == 42);
}

TEST_CASE("parse_percent rejects values outside the range", "[parse]") {
    const std::string input = "101";
    CAPTURE(input);                                  // printed with any failure below

    REQUIRE_THROWS_AS(parse_percent(input), std::out_of_range);
    REQUIRE_THROWS_WITH(parse_percent(input), Catch::Matchers::ContainsSubstring("out of range"));
}

TEST_CASE("parse_percent rejects text that is not a number", "[parse]") {
    REQUIRE_THROWS_AS(parse_percent("abc"), std::invalid_argument);
    REQUIRE_THROWS_AS(parse_percent("7x"), std::out_of_range);
}
```

## Generators

`GENERATE(...)` makes the test case run once for each value. Header:
`<catch2/generators/catch_generators.hpp>`.

- A `GENERATE` behaves like a section that starts where it is written and extends to the end of the
  enclosing scope. Everything after it in that scope runs once per value.
- Two `GENERATE`s in the same scope give the Cartesian product.
- A `GENERATE` inside a `SECTION` multiplies only that section. Mixed with sections, the flow becomes
  hard to predict; keep generators at the top of the test case or of one section.

| Header | Provides |
|---|---|
| `catch_generators.hpp` | `GENERATE`, `value`, `values`, `table` |
| `catch_generators_range.hpp` | `range(start, end[, step])` (excludes `end`), `from_range(container or iterators)` |
| `catch_generators_adapters.hpp` | `take(n, g)`, `filter(pred, g)`, `map(f, g)`, `repeat(n, g)`, `chunk(n, g)` |
| `catch_generators_random.hpp` | `random(a, b)`: uniform in the closed interval [a, b] |

All are under `<catch2/generators/>`. `random` draws from Catch2's seeded generator: the seed is
printed at the start of a run and `--rng-seed N` replays it. Since 3.5.0 the integer sequences are
reproducible across platforms for the same seed; floating-point ones only between binaries that do
floating-point arithmetic the same way.

```cpp
#include <catch2/catch_test_macros.hpp>
#include <catch2/generators/catch_generators.hpp>
#include <catch2/generators/catch_generators_adapters.hpp>
#include <catch2/generators/catch_generators_random.hpp>
#include <catch2/generators/catch_generators_range.hpp>

static int clamp_percent(int value) { return value < 0 ? 0 : (value > 100 ? 100 : value); }

struct ClampCase {
    int input;
    int expected;
};

TEST_CASE("clamp_percent: known cases", "[clamp]") {
    const ClampCase c = GENERATE(ClampCase{-5, 0}, ClampCase{0, 0}, ClampCase{55, 55},
                                 ClampCase{100, 100}, ClampCase{250, 100});
    CAPTURE(c.input);

    REQUIRE(clamp_percent(c.input) == c.expected);
}

TEST_CASE("clamp_percent: the result is always within 0 to 100", "[clamp]") {
    const int input = GENERATE(range(-200, 300, 25));                 // -200, -175, ..., 275
    CAPTURE(input);

    const int result = clamp_percent(input);

    CHECK(result >= 0);
    CHECK(result <= 100);
}

TEST_CASE("clamp_percent: values inside the range are unchanged", "[clamp]") {
    const int input = GENERATE(take(50, random(0, 100)));             // replay with --rng-seed
    CAPTURE(input);

    REQUIRE(clamp_percent(input) == input);
}
```

**Type-parameterised test cases** are a separate feature:
`TEMPLATE_TEST_CASE("name", "[tags]", T1, T2, ...)` from `<catch2/catch_template_test_macros.hpp>`
runs the body once per type, available as `TestType`. A type that contains a comma is written in
parentheses.

```cpp
#include <catch2/catch_template_test_macros.hpp>
#include <catch2/catch_test_macros.hpp>

#include <deque>
#include <list>
#include <vector>

TEMPLATE_TEST_CASE("sequence containers append at the end", "[containers][template]",
                   std::vector<int>, std::deque<int>, std::list<int>) {
    TestType sequence;

    sequence.push_back(7);
    sequence.push_back(9);

    REQUIRE(sequence.size() == 2);
    CHECK(sequence.back() == 9);
}
```

## Matchers

`REQUIRE_THAT(value, matcher)`. Matchers live in `Catch::Matchers`, combine with `&&`, `||` and `!`,
and each family has its own header under `<catch2/matchers/>`:

| Header | Matchers |
|---|---|
| `catch_matchers.hpp` | the `*_THAT` and `*_THROWS_MATCHES` macros, base classes for old-style custom matchers |
| `catch_matchers_string.hpp` | `StartsWith`, `EndsWith`, `ContainsSubstring`, `Equals`, `Matches` (ECMAScript regex against the whole string) |
| `catch_matchers_floating_point.hpp` | `WithinAbs`, `WithinRel`, `WithinULP`, `IsNaN` (3.3.2+) |
| `catch_matchers_container_properties.hpp` | `IsEmpty`, `SizeIs` |
| `catch_matchers_contains.hpp` | `Contains(element)`, `Contains(matcher)` for ranges |
| `catch_matchers_quantifiers.hpp` | `AllMatch`, `AnyMatch`, `NoneMatch`, `AllTrue`, `AnyTrue`, `NoneTrue` |
| `catch_matchers_range_equals.hpp` | `RangeEquals`, `UnorderedRangeEquals` (3.3.0+) |
| `catch_matchers_exception.hpp` | `Message`, `MessageMatches` for `*_THROWS_MATCHES` |
| `catch_matchers_predicate.hpp` | `Predicate<T>(callable, description)` |
| `catch_matchers_vector.hpp` | the older `std::vector`-only matchers, deprecated in favour of the range matchers |
| `catch_matchers_templated.hpp` | base class for new-style custom matchers |
| `catch_matchers_all.hpp` | all of the above |

**Lifetime trap.** The combining operators do not take ownership of their operands. Combining inside
the assertion is safe. Storing a combined matcher in a variable is a use-after-free when one of its
operands was a temporary, including the temporary that `!` creates.

**Floating point.** Use the matchers, with a tolerance that has a reason:

- `WithinAbs(target, margin)`: `|x - target| <= margin`. For values near zero.
- `WithinRel(target, eps)`: `|x - target| <= eps * max(|x|, |target|)`. Without `eps`, the default is
  100 times the type's machine epsilon. For values away from zero.
- `WithinULP(target, n)`: at most `n` representable values apart. For results that should be exact up
  to rounding. Requires IEEE-754 floating point.
- A value that may be near zero or large usually needs `WithinRel(...) || WithinAbs(...)`.
- `Catch::Approx` (`<catch2/catch_approx.hpp>`) is the older mechanism. Its comparison is not
  symmetric; the documentation "strongly recommends against" it in new code, considers it
  deprecated, and recommends the matchers.

```cpp
#include <catch2/catch_test_macros.hpp>
#include <catch2/matchers/catch_matchers_container_properties.hpp>
#include <catch2/matchers/catch_matchers_contains.hpp>
#include <catch2/matchers/catch_matchers_floating_point.hpp>
#include <catch2/matchers/catch_matchers_range_equals.hpp>
#include <catch2/matchers/catch_matchers_string.hpp>

#include <cmath>
#include <string>
#include <vector>

using Catch::Matchers::Contains;
using Catch::Matchers::ContainsSubstring;
using Catch::Matchers::SizeIs;
using Catch::Matchers::StartsWith;
using Catch::Matchers::UnorderedRangeEquals;
using Catch::Matchers::WithinAbs;
using Catch::Matchers::WithinRel;
using Catch::Matchers::WithinULP;

TEST_CASE("floating-point results are compared with a stated tolerance", "[matchers]") {
    CHECK_THAT(std::sqrt(2.0), WithinAbs(1.41421, 1e-5));       // five decimals were given
    CHECK_THAT(0.1 + 0.2, WithinULP(0.3, 1));                   // equal up to one rounding step
    CHECK_THAT(1.0e9 + 1.0, WithinRel(1.0e9, 1e-8));            // relative to the magnitude
    CHECK_THAT(std::sin(0.0), WithinRel(0.0, 1e-9) || WithinAbs(0.0, 1e-12));
}

TEST_CASE("ranges and strings are described, not looped over", "[matchers]") {
    const std::vector<int> values{3, 1, 2};
    CHECK_THAT(values, SizeIs(3) && Contains(2));
    CHECK_THAT(values, UnorderedRangeEquals(std::vector<int>{1, 2, 3}));

    const std::string message = "connection refused: 10.0.0.1";
    CHECK_THAT(message, StartsWith("connection") && !ContainsSubstring("timeout"));
}
```

## Benchmarks

`BENCHMARK("name") { ... };` inside a test case measures the block. Header:
`<catch2/benchmark/catch_benchmark.hpp>`. Note the semicolon: the macro expands to a lambda.

- **Return the result.** A value returned from the block is guaranteed to be computed. A block whose
  result is unused may be optimised to nothing.
- **The block runs many times,** an unknown number: Catch2 first estimates how many runs fill a
  sample, then collects samples. The code must be repeatable and must not consume its input.
- **Setup goes outside the block.** For setup that must not be measured but depends on the run, use
  `BENCHMARK_ADVANCED` with `Catch::Benchmark::Chronometer`.
- **Tag the test case `[!benchmark]`** so a normal test run does not execute it. Run benchmarks by
  naming the tag: `./tests "[!benchmark]"`. `--skip-benchmarks` runs a test case's assertions and
  skips its `BENCHMARK` blocks.
- Catch2 gives you the timing harness and nothing more. Everything in
  `.claude/skills/cpp-testing/references/benchmarks.md` about invalid benchmarks applies.

```cpp
#include <catch2/benchmark/catch_benchmark.hpp>
#include <catch2/catch_test_macros.hpp>

#include <cstdint>
#include <vector>

static std::uint32_t checksum(const std::vector<std::uint8_t>& data) {
    std::uint32_t sum = 0;
    for (const std::uint8_t byte : data) sum = sum * 31u + byte;
    return sum;
}

TEST_CASE("checksum of an empty buffer is zero", "[checksum]") {
    REQUIRE(checksum({}) == 0u);
}

TEST_CASE("checksum throughput", "[!benchmark]") {
    const std::vector<std::uint8_t> data(4096, 0x5a);     // setup: not measured

    BENCHMARK("checksum of 4 KiB") {
        return checksum(data);                            // returned, so it cannot be optimised away
    };
}
```

## Threads

By default Catch2's assertions are not thread-safe. Since 3.9.0 a build option makes them so:
the CMake option and macro `CATCH_CONFIG_THREAD_SAFE_ASSERTIONS` (the name since 3.12.0, when the
feature stopped being experimental). It is off by default because it costs single-threaded tests
too. With it on:

- Assertion macros can be used from threads the test started; message macros (`INFO`, `CAPTURE`,
  `WARN`) from 3.10.0. Messages are per thread.
- **`REQUIRE`, `FAIL` and `SKIP` must stay on the thread that runs the test.** They stop the test by
  throwing, and a spawned thread has no handler: the process terminates. Use `CHECK` in spawned
  threads, or pass results back and assert on the test's thread.
- Sections, generators, benchmarks and test-case macros are never thread-safe.

Without the option, collect results in the worker threads and assert after joining them.

## Running a Catch2 binary

Arguments that are not options form the test specification.

| Argument | Effect |
|---|---|
| `"exact name"`, `"prefix*"`, `"*part*"` | select by name; a wildcard is allowed at the start or the end only |
| `[tag]`, `[a][b]` (both), `[a],[b]` (either), `~[tag]` (exclude) | select by tag |
| `--list-tests`, `--list-tags` | list and run nothing |
| `-s`, `--success` | also report passing assertions |
| `-a`, `--abort`; `-x N`, `--abortx N` | stop the whole run after the first, or the Nth, failed assertion |
| `-d yes`, `--durations yes` | report how long each test case took |
| `--order decl`, `lex` or `rand` | order of test cases. `rand` is the default since 3.9.0, and is stable for a given seed |
| `--rng-seed N`, `time` or `random-device` | the seed for ordering and for random generators; `random-device` is the default |
| `-c "section name"` | run only that section of the selected test case |
| `-r reporter`, `-o file` | choose the reporter (the console reporter is the default; `--list-reporters` shows the others) and the output file |
| `--skip-benchmarks` | do not run `BENCHMARK` blocks |
| `--allow-running-no-tests` | exit with 0 when no test ran |

Without `--allow-running-no-tests`, a v3 binary returns non-zero when no test was run: no tests
compiled in, a specification that matched nothing, or every test skipped (3.0.1+).

Because test cases run in random order by default from 3.9.0, a suite with hidden dependencies
between test cases fails intermittently until they are removed. The seed printed at the top of the
output reproduces the order.

## doctest in brief

Holds for doctest 2.5.3 (July 2026); documentation in `doc/markdown/` of github.com/doctest/doctest.

- **One header, C++11.** One source file defines `DOCTEST_CONFIG_IMPLEMENT_WITH_MAIN` before
  including it, which supplies the implementation and `main`; `DOCTEST_CONFIG_IMPLEMENT` supplies the
  implementation only, for a hand-written `main`.
- **The model is Catch2's:** `TEST_CASE`, nested `SUBCASE`s with the same rule (the test case is
  re-run from the start for each leaf subcase), and `REQUIRE` / `CHECK` / `WARN` levels of
  decomposing assertions. `REQUIRE` ends the test case by throwing.
- **Meant to live beside production code.** Tests can be written in the source files they test and
  compiled out of a build with `DOCTEST_CONFIG_DISABLE`.
- **Threads:** assertion and logging macros may be used from threads started by a test case. Subcases
  belong to the test runner's thread, and threads started in a subcase must be joined before it ends.
- **No mocking, no matchers on the scale of Catch2's, no benchmarks.**
- **CMake:** target `doctest::doctest`; the repository ships `scripts/cmake/doctest.cmake` with
  `doctest_discover_tests(target)`, which registers each test case with CTest.

```cpp
#define DOCTEST_CONFIG_IMPLEMENT_WITH_MAIN
#include "doctest.h"

static int gcd(int a, int b) { return b == 0 ? a : gcd(b, a % b); }

TEST_CASE("gcd of two integers") {
    CHECK(gcd(12, 18) == 6);

    SUBCASE("with zero it is the other argument") {
        CHECK(gcd(0, 5) == 5);
        CHECK(gcd(5, 0) == 5);
    }
    SUBCASE("coprime numbers give one") {
        CHECK(gcd(9, 28) == 1);
    }
}
```

The include path depends on how doctest was obtained (in its repository the header is
`doctest/doctest.h`). Follow the repo's existing tests.

## Sources

Catch2, github.com/catchorg/Catch2 at `devel`, read 2026-11-26:

- Releases page and `docs/release-notes.md` (3.3.0 `SKIP`, 3.5.0 random generators, 3.7.0 persistent
  fixtures, 3.9.0 thread-safe assertions and random order by default, 3.10.0, 3.12.0, 3.16.1).
- `docs/migrate-v2-to-v3.md`, `docs/why-catch.md` (C++14), `docs/cmake-integration.md` (targets).
- `docs/tutorial.md`, `docs/test-cases-and-sections.md`, `docs/test-fixtures.md`.
- `docs/assertions.md`, `docs/logging.md`, `docs/skipping-passing-failing.md`.
- `docs/generators.md`, `docs/matchers.md`, `docs/comparing-floating-point-numbers.md`.
- `docs/benchmarks.md`, `docs/thread-safety.md`, `docs/configuration.md`, `docs/command-line.md`.

doctest, github.com/doctest/doctest at `master`: `README.md`, `doc/markdown/tutorial.md`,
`main.md`, `assertions.md`, `configuration.md`, `faq.md` (thread awareness), `build-systems.md`.
