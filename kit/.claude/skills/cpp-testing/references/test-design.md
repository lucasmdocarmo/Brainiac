# Test design

What to test and how to shape the test, independent of the framework. The examples use GoogleTest
(1.17 or later, C++17); the same designs work in Catch2 and doctest. Each example is a complete file
that was compiled with `-Wall -Wextra -Wpedantic -Werror` and run on GCC 16.2 and Clang 23.1.

## What to test

- **Behaviour that a caller can observe:** return values, state reachable through the public
  interface, errors reported, calls made to a collaborator when the call is the point.
- **Every documented failure.** Each precondition violation that is reported, each error code, each
  exception type. Error handling is the least executed code in a program, so it is the code a test
  suite is most likely to have missed.
- **Boundaries, on both sides:** empty, one element, the last valid value and the first invalid one,
  the maximum size, zero, negative, the value that overflows.
- **Invariants and guarantees:** an exception guarantee, a complexity-relevant count (number of
  copies, number of calls to a collaborator), thread safety that the interface promises.
- **Every fixed bug.** The test fails without the fix and names the behaviour, not the ticket.

What not to test: private functions directly (test them through what uses them, or move them to a
unit of their own with its own interface), the standard library, a third-party library's behaviour
(except in a small "contract test" that pins what you rely on), and getters that cannot be wrong.

## Structure

**Arrange, act, assert.** Three blocks, in that order, separated by a blank line. One act per test.
If the arrange block is long, the code under test probably has too many dependencies, or the test
needs a builder function with defaults.

**One behaviour per test.** Several assertions that describe one outcome belong together. Two acts in
one test are two tests: when the first fails, the second is not reported.

**Names state behaviour and condition.** `ReturnsNothingForAnUnknownService`,
`"parse_percent rejects values above 100"`. A reader of the CI log should know what broke without
opening the file. GoogleTest suite and test names must be valid identifiers and should not contain
underscores (its documentation reserves them); Catch2 and doctest names are free-form strings.

**Keep logic out.** No branches, no computed expectations that repeat the implementation's formula.
Write the expected value as a literal. A table of cases belongs in a parameterised test or a
generator, where each row is reported separately.

**Make failures readable.** Compare whole values so the framework prints both sides. Add context
(`SCOPED_TRACE` in GoogleTest, `INFO`/`CAPTURE` in Catch2) inside loops and helpers. Give your own
types a way to print (`operator<<`, or the framework's printer hook).

**Shared setup is fine; shared mutable state is not.** A fixture or a section gives every test a
fresh copy. A static object that tests modify couples them through their order.

## Test doubles

The terms as GoogleMock's own documentation uses them: a **fake** has a working implementation that
takes a shortcut unsuitable for production (an in-memory file system); a **mock** is programmed with
expectations about the calls it will receive. A **stub**, in common usage, returns canned answers and
verifies nothing.

Choose in this order:

1. **The real thing**, when it is fast, deterministic and in-process. A real `std::vector`, a real
   parser, a real in-memory repository.
2. **A fake**, for a dependency that is slow, external or non-deterministic: a clock you can advance,
   a file system in memory, a transport that records what was sent. A fake has behaviour, so tests
   that use it keep passing when the code under test calls the dependency differently.
3. **A stub**, when the test needs one specific answer, usually a failure that is hard to cause for
   real (disk full, connection reset).
4. **A mock**, when the call itself is the required behaviour and there is no state to check
   afterwards: exactly one e-mail sent, commit called after the writes, nothing written on failure.

A test that mocks every collaborator and verifies every call restates the implementation. It passes
when the code is wrong in the way the test expects and fails when the code is refactored correctly.

**What not to mock**

- **Types you do not own.** A mock of a third-party client encodes your belief about how it behaves.
  Wrap it in an interface that speaks your domain, mock or fake that, and cover the wrapper with a
  few tests against the real thing.
- **Value types and containers.** Use them.
- **The class under test,** in part. A need to mock one member function to test another says the
  class has two responsibilities.
- **Everything, by reflex.** Each substitute removes real behaviour from the test.

## Dependency injection

Code is testable when it receives its dependencies instead of reaching for them.

| Seam | How | Cost | Use when |
|---|---|---|---|
| Pure function | Take data, return data; do the I/O in the caller | none | always the first choice |
| Constructor parameter of an interface type | Abstract base class, passed by reference or smart pointer | a virtual call | the default for services |
| `std::function` or a callable parameter | Pass the one operation needed | type erasure | a single operation such as "now" or "send" |
| Template parameter | The dependency type is a template argument | compile time; code moves to headers | the call is on a measured hot path, or the type has no virtual functions |
| Link-time substitution | The test links another definition of the same functions | invisible at the call site | legacy code with no other seam |

Things that remove the seam: singletons, global objects, `new` of a concrete collaborator inside the
logic, direct calls to `std::chrono::system_clock::now()`, `std::random_device`, `getenv`, or the
file system from the middle of a computation.

## Time

Do not read a real clock in code you want to test, and do not sleep in a test. Pass the clock in.
The test owns a clock it can advance, so a 30-second expiry is tested in microseconds and at the
exact boundary.

```cpp
#include <gtest/gtest.h>

#include <chrono>
#include <map>
#include <optional>
#include <string>

// Production passes this.
struct SteadyClock {
    std::chrono::steady_clock::time_point now() const { return std::chrono::steady_clock::now(); }
};

// Tests pass this: time moves only when the test says so.
class ManualClock {
public:
    std::chrono::steady_clock::time_point now() const { return now_; }
    void advance(std::chrono::steady_clock::duration by) { now_ += by; }

private:
    std::chrono::steady_clock::time_point now_{};
};

template <typename Clock>
class TtlCache {
public:
    TtlCache(const Clock& clock, std::chrono::seconds ttl) : clock_(clock), ttl_(ttl) {}

    void put(const std::string& key, int value) { entries_[key] = Entry{value, clock_.now() + ttl_}; }

    std::optional<int> get(const std::string& key) const {
        const auto it = entries_.find(key);
        if (it == entries_.end() || clock_.now() >= it->second.expires) return std::nullopt;
        return it->second.value;
    }

private:
    struct Entry {
        int value{};
        std::chrono::steady_clock::time_point expires{};
    };
    const Clock& clock_;
    std::chrono::seconds ttl_;
    std::map<std::string, Entry> entries_;
};

TEST(TtlCache, ReturnsAValueJustBeforeItExpires) {
    ManualClock clock;
    TtlCache<ManualClock> cache(clock, std::chrono::seconds(30));
    cache.put("k", 7);

    clock.advance(std::chrono::seconds(29));

    EXPECT_EQ(cache.get("k"), 7);
}

TEST(TtlCache, DropsAValueAtItsExpiryTime) {
    ManualClock clock;
    TtlCache<ManualClock> cache(clock, std::chrono::seconds(30));
    cache.put("k", 7);

    clock.advance(std::chrono::seconds(30));

    EXPECT_EQ(cache.get("k"), std::nullopt);
}

TEST(TtlCache, WorksWithTheRealClockToo) {
    const SteadyClock clock;
    TtlCache<SteadyClock> cache(clock, std::chrono::seconds(3600));
    cache.put("k", 7);

    EXPECT_EQ(cache.get("k"), 7);
}
```

The same seam with an abstract `Clock` base class costs a virtual call and keeps `TtlCache` out of
the headers. Choose by the table above.

Also inject, never read ambiently: the time zone, the locale, and "today".

## Randomness

- **Take the engine as a parameter.** Code that seeds its own engine from `std::random_device` cannot
  be replayed.
- **Seed it from a value the test prints.** A failure then names the seed that reproduces it.
- **Assert properties, not exact sequences,** when the values pass through a distribution or
  `std::shuffle`. The standard specifies the engines exactly (it fixes the 10000th output of a
  default-constructed `std::mt19937`), but it leaves the algorithms of the distributions
  implementation-defined and does not prescribe how `std::shuffle` uses its generator. The same seed
  can give different results with different standard libraries.

```cpp
#include <gtest/gtest.h>

#include <algorithm>
#include <cstddef>
#include <cstdint>
#include <random>
#include <string>
#include <vector>

// The caller supplies the generator.
template <typename Urbg>
std::vector<int> sample_without_replacement(std::vector<int> pool, std::size_t count, Urbg& rng) {
    std::shuffle(pool.begin(), pool.end(), rng);
    pool.resize(std::min(count, pool.size()));
    return pool;
}

TEST(Sample, ReturnsDistinctElementsOfThePoolForEverySeed) {
    const std::vector<int> pool{1, 2, 3, 4, 5, 6, 7, 8};   // sorted, as std::includes requires
    for (std::uint32_t seed = 0; seed < 200; ++seed) {
        SCOPED_TRACE("seed " + std::to_string(seed));      // a failure names the seed to replay
        std::mt19937 rng(seed);

        std::vector<int> picked = sample_without_replacement(pool, 3, rng);

        ASSERT_EQ(picked.size(), 3u);
        std::sort(picked.begin(), picked.end());
        EXPECT_EQ(std::adjacent_find(picked.begin(), picked.end()), picked.end()) << "duplicate";
        EXPECT_TRUE(std::includes(pool.begin(), pool.end(), picked.begin(), picked.end()));
    }
}

TEST(Mt19937, IsSpecifiedExactlyByTheStandard) {
    std::mt19937 rng;                  // default-constructed
    rng.discard(9999);
    EXPECT_EQ(rng(), 4123659995u);     // the value the standard requires for the 10000th call
}
```

A loop over seeds is a small property-based test; see
`.claude/skills/cpp-testing/references/coverage-sanitizers-fuzzing.md` for the general idea.

## Files

- **Prefer not to touch the file system.** Split the code into a function that reads bytes and a
  function that interprets them; test the second with strings.
- **When a test must use files, it gets a directory of its own** under the system temporary
  directory, created in set-up and removed in tear-down. Never write into the source tree or the
  current directory: CTest can run tests as parallel processes, and the working directory is whatever
  the registration set (by default the build directory of the `CMakeLists.txt` that added the test).
- **Make the name unique** per test, and per process when the same test can run concurrently (two
  build trees, `ctest --repeat` with `-j`): add the process id or a random suffix.
- **Close a file before reading it back,** and before removing its directory.
- **Input data files** are found through a path passed in by the build (a compile definition or an
  environment variable set as a test property), not through a relative path.

```cpp
#include <gtest/gtest.h>

#include <cstddef>
#include <filesystem>
#include <fstream>
#include <string>
#include <system_error>

std::size_t count_lines(const std::filesystem::path& file) {
    std::ifstream in(file);
    std::size_t lines = 0;
    for (std::string line; std::getline(in, line);) ++lines;
    return lines;
}

class TempDirTest : public testing::Test {
protected:
    void SetUp() override {
        const testing::TestInfo* info = testing::UnitTest::GetInstance()->current_test_info();
        dir_ = std::filesystem::temp_directory_path() /
               (std::string("brainiac_") + info->test_suite_name() + "_" + info->name());
        std::filesystem::remove_all(dir_);                     // left over from a crashed run
        ASSERT_TRUE(std::filesystem::create_directories(dir_));
    }

    void TearDown() override {
        std::error_code ignored;
        std::filesystem::remove_all(dir_, ignored);            // report nothing, throw nothing
    }

    std::filesystem::path dir_;
};

TEST_F(TempDirTest, CountsTheLinesOfAFile) {
    const std::filesystem::path file = dir_ / "three.txt";
    {
        std::ofstream out(file);
        out << "a\nb\nc\n";
    }   // closed here, before it is read

    EXPECT_EQ(count_lines(file), 3u);
}

TEST_F(TempDirTest, CountsZeroLinesForAMissingFile) {
    EXPECT_EQ(count_lines(dir_ / "absent.txt"), 0u);
}
```

## Threads

- **Test the logic single-threaded first.** Most of a concurrent component is ordinary code that
  should be reachable without starting a thread.
- **Never sleep to "let the other thread run".** A sleep is too short on a loaded machine and a waste
  on an idle one. Wait for the event: `std::future`, `std::promise`, a condition variable with a
  predicate, `std::latch` or `std::barrier` (C++20).
- **Bound every wait.** A wait with a generous timeout turns a deadlock into a failure instead of a
  hung CI job. The timeout is not the synchronisation: a passing run never reaches it.
- **Join every thread before the test ends,** on the failure path too. Own threads with an object
  whose destructor joins (`std::jthread` in C++20).
- **Keep fatal assertions on the test's thread.** In GoogleTest a failed `ASSERT_*` returns only from
  the function it is in; in Catch2 a failed `REQUIRE` on another thread terminates the process.
  Collect results from workers and assert on the test's own thread.
- **A passing stress test proves little.** Run concurrent tests under ThreadSanitizer, which reports
  races that happened not to corrupt anything in this run.

```cpp
#include <gtest/gtest.h>

#include <chrono>
#include <future>
#include <thread>
#include <utility>

// Minimal code under test: runs one task on a thread of its own and joins on destruction.
class Worker {
public:
    Worker() = default;
    Worker(const Worker&) = delete;
    Worker& operator=(const Worker&) = delete;
    ~Worker() {
        if (thread_.joinable()) thread_.join();
    }

    template <typename Task>
    void run(Task task) { thread_ = std::thread(std::move(task)); }

private:
    std::thread thread_;
};

TEST(Worker, RunsTheTaskOnAnotherThread) {
    std::promise<std::thread::id> ran_on;
    std::future<std::thread::id> result = ran_on.get_future();
    Worker worker;

    worker.run([&ran_on] { ran_on.set_value(std::this_thread::get_id()); });

    // Wait for the event. The timeout only bounds a failing run.
    ASSERT_EQ(result.wait_for(std::chrono::seconds(30)), std::future_status::ready);
    EXPECT_NE(result.get(), std::this_thread::get_id());
}   // ~Worker joins, on the failure path as well
```

## Error paths and exception safety

- **Assert the specific error:** the exception type and, where callers depend on it, the message or
  code. "Something was thrown" passes for the wrong reason.
- **Assert the state afterwards.** For the strong guarantee the object is unchanged; for the basic
  guarantee it is valid and nothing leaked (the leak part is what AddressSanitizer's leak detection
  checks).
- **Inject the failure at every point.** A type that throws on its Nth copy, or an allocator that
  fails on its Nth allocation, lets a loop make the operation fail at each step in turn until it
  finally succeeds. This finds the one step where state was modified before the last thing that can
  throw.
- **`noexcept` is checked at compile time:** `static_assert(noexcept(a.swap(b)))` and
  `static_assert(std::is_nothrow_move_constructible_v<T>)` belong next to the tests.
- **Code built without exceptions** is tested the same way through its error results: every
  error-returning branch has a test that reaches it.

```cpp
#include <gtest/gtest.h>

#include <stdexcept>
#include <string>
#include <type_traits>
#include <vector>

// Test helper: a value whose copy constructor throws when the countdown reaches zero.
struct ThrowingValue {
    static int copies_until_throw;     // negative: never throw

    int payload = 0;

    ThrowingValue() = default;
    explicit ThrowingValue(int p) : payload(p) {}
    ThrowingValue(const ThrowingValue& other) : payload(other.payload) {
        if (copies_until_throw == 0) throw std::runtime_error("copy failed");
        if (copies_until_throw > 0) --copies_until_throw;
    }
    ThrowingValue& operator=(const ThrowingValue&) = default;
};
int ThrowingValue::copies_until_throw = -1;

// Code under test. Promise: if it throws, 'out' is unchanged (strong guarantee).
template <typename T>
void append_all(std::vector<T>& out, const std::vector<T>& in) {
    std::vector<T> result(out);
    result.insert(result.end(), in.begin(), in.end());
    out.swap(result);                  // cannot throw
}

static_assert(std::is_nothrow_swappable_v<std::vector<ThrowingValue>>);

TEST(AppendAll, LeavesTheTargetUnchangedWhicheverCopyThrows) {
    const std::vector<ThrowingValue> in{ThrowingValue{3}, ThrowingValue{4}};

    int failures_injected = 0;
    for (int fail_at = 0;; ++fail_at) {
        SCOPED_TRACE("throwing at copy number " + std::to_string(fail_at));
        std::vector<ThrowingValue> out{ThrowingValue{1}, ThrowingValue{2}};

        bool threw = false;
        ThrowingValue::copies_until_throw = fail_at;
        try {
            append_all(out, in);
        } catch (const std::runtime_error&) {
            threw = true;
        }
        ThrowingValue::copies_until_throw = -1;

        if (!threw) {                  // every earlier step has now been made to fail once
            ASSERT_EQ(out.size(), 4u);
            EXPECT_EQ(out[3].payload, 4);
            break;
        }
        ++failures_injected;
        ASSERT_EQ(out.size(), 2u);
        EXPECT_EQ(out[0].payload, 1);
        EXPECT_EQ(out[1].payload, 2);
    }
    EXPECT_GT(failures_injected, 0);   // the loop did exercise failure paths
}
```

The loop does not assume how many copies the operation makes: that number depends on the standard
library's growth policy. It stops at the first run that succeeds.

## Tests that are hard to write

Difficulty writing a test is information about the design:

| Symptom | Usual cause | Change |
|---|---|---|
| Long arrange block | Too many dependencies, or a constructor that does work | Split the class; pass in fewer, narrower interfaces |
| Need to reach private state | The interesting behaviour has no public result | Expose the result, or extract the logic into its own unit |
| Need to mock a concrete class | No seam | Introduce an interface or a template parameter at the boundary |
| Test needs a sleep | The code reads a real clock or hides its threads | Inject the clock; expose a completion signal |
| Tests break on every refactoring | They verify calls, not outcomes | Replace mocks with fakes; assert state |
| One change breaks dozens of tests | Tests overlap | One behaviour per test; shared setup in one place |

## Sources

- GoogleTest documentation, google.github.io/googletest: primer (fixtures, assertions), FAQ
  (underscores in names), gMock for Dummies (fake and mock definitions), gMock Cookbook
  ("Knowing When to Expect", "Using gMock and Threads"), advanced guide (`current_test_info`).
- Catch2 documentation, github.com/catchorg/Catch2 `docs/thread-safety.md` (a failed `REQUIRE` on a
  spawned thread terminates the process).
- C++ working draft, eel.is/c++draft: [rand.predef] (required 10000th values of the predefined
  engines), [rand.dist.general] (distribution algorithms are implementation-defined).
- cppreference, en.cppreference.com/w/cpp/algorithm/random_shuffle (the implementation of
  `std::shuffle` is not dictated by the standard).
- CMake documentation, cmake.org: `add_test` (default working directory), `ctest(1)`.
