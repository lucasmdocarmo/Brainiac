# GoogleTest and GoogleMock

Holds for GoogleTest 1.18.0 (August 2026) and the documentation at google.github.io/googletest as of
2026-11-26, re-checked against the repository's `docs/` and the release feed on 2026-11-30. GoogleMock
ships in the same repository and release. Each example is a complete file,
compiled with `-std=c++17 -Wall -Wextra -Wpedantic -Werror` and run on GCC 16.2 and Clang 23.1
against the current GoogleTest development head, linked with `gmock_main`.

## Requirements and versions

| Release | Minimum C++ | Note |
|---|---|---|
| 1.14.0 to 1.16.0 | C++14 | 1.16.x is the last branch that supports C++14 |
| 1.17.0 (April 2025), 1.18.0 (August 2026) | C++17 | 1.17.0 added `--gtest_fail_if_no_test_linked` and the `DistanceFrom` matcher |

- Release branches receive no new features; the project recommends building from a recent commit and
  follows Google's Foundational C++ Support Policy for compilers.
- **Libraries:** `gtest`, `gmock`, and `gtest_main` / `gmock_main`, which supply `main`. Link one
  `*_main` library, or write `main` yourself:

  ```cpp
  #include <gtest/gtest.h>

  int main(int argc, char** argv) {
      testing::InitGoogleTest(&argc, argv);   // parses and removes the --gtest_* flags
      return RUN_ALL_TESTS();                 // the result must be returned: it is the exit code
  }
  ```

- **Thread safety:** the implementation is thread-safe where the pthreads library is available. On
  other systems (the documentation names Windows) using assertions from two threads at once is unsafe.
- **Exceptions:** GoogleTest works with exceptions enabled or disabled. The `*_THROW` assertions
  need them enabled.

## Tests, suites and names

`TEST(SuiteName, TestName)` defines a test with no fixture. Both names must be valid C++ identifiers
and should contain no underscore: the documentation reserves `_` because the macros join the names
into identifiers. The full name is `SuiteName.TestName`; that is what `--gtest_filter` and CTest see.

`EXPECT_*` records a non-fatal failure and continues. `ASSERT_*` records a fatal failure and
**returns from the current function**. Use `ASSERT_*` only where going on makes no sense, such as
before dereferencing or indexing what was just checked. Any assertion accepts extra context with
`<<`.

```cpp
#include <gtest/gtest.h>

#include <map>
#include <optional>
#include <string>

std::optional<int> find_port(const std::map<std::string, int>& services, const std::string& name) {
    const auto it = services.find(name);
    if (it == services.end()) return std::nullopt;
    return it->second;
}

TEST(FindPort, ReturnsThePortOfAKnownService) {
    const std::map<std::string, int> services{{"http", 80}, {"https", 443}};

    const std::optional<int> port = find_port(services, "https");

    ASSERT_TRUE(port.has_value()) << "https is in the table";   // fatal: the next line dereferences
    EXPECT_EQ(*port, 443);
}

TEST(FindPort, ReturnsNothingForAnUnknownService) {
    const std::map<std::string, int> services{{"http", 80}};

    EXPECT_FALSE(find_port(services, "gopher").has_value());
}
```

Common assertions (each has an `ASSERT_` twin):

| Assertion | Checks |
|---|---|
| `EXPECT_TRUE(c)`, `EXPECT_FALSE(c)` | a condition; prints only the expression, so prefer a comparison form |
| `EXPECT_EQ`, `_NE`, `_LT`, `_LE`, `_GT`, `_GE` | a comparison; prints both values |
| `EXPECT_STREQ`, `EXPECT_STRNE`, `EXPECT_STRCASEEQ` | C strings by content. `EXPECT_EQ` on two `const char*` compares the pointers |
| `EXPECT_FLOAT_EQ`, `EXPECT_DOUBLE_EQ`, `EXPECT_NEAR` | floating point, see below |
| `EXPECT_THROW(stmt, Type)`, `EXPECT_ANY_THROW`, `EXPECT_NO_THROW` | exceptions |
| `EXPECT_THAT(value, matcher)` | anything a matcher can describe (needs `<gmock/gmock.h>`) |
| `SUCCEED()`, `FAIL()`, `ADD_FAILURE()` | explicit outcome; `FAIL()` is fatal, `ADD_FAILURE()` is not |
| `GTEST_SKIP()` | skips the rest of the test, or every test of a fixture when used in `SetUp()` |

Compare a pointer against `nullptr`, not `NULL`.

## Fixtures

`TEST_F(Fixture, Name)` runs the test body as a member of a class derived from `Fixture`. For every
test GoogleTest creates a **new** fixture object, calls `SetUp()`, runs the body, calls `TearDown()`
and destroys the object. Nothing a test does to the fixture's members reaches another test.

**Constructor and destructor, or `SetUp` and `TearDown`?** The documentation prefers the constructor
and destructor: members can be `const`, and base classes are handled by the language. Use
`SetUp()`/`TearDown()` when:

- set-up needs a fatal assertion (`ASSERT_*` cannot be used in a constructor or destructor: they are
  not functions returning `void`);
- the code must call a virtual function that a derived fixture overrides;
- tear-down can throw (a destructor must not).

`SetUpTestSuite()` and `TearDownTestSuite()` are `static` member functions that run once per suite,
for a resource that is expensive and that tests do not modify. They must be `public` for `TEST_P`.
Mind the spelling: `SetUp`, with a capital U.

```cpp
#include <gtest/gtest.h>

#include <vector>

class StackTest : public testing::Test {
protected:
    StackTest() : stack_{1, 2, 3} {}       // per-test set-up that cannot fail

    void SetUp() override {                // per-test set-up that may need ASSERT_*
        ASSERT_EQ(stack_.size(), 3u);
    }

    std::vector<int> stack_;
};

TEST_F(StackTest, PopRemovesTheLastElement) {
    stack_.pop_back();

    EXPECT_EQ(stack_.back(), 2);
}

TEST_F(StackTest, EveryTestStartsFromAFreshFixture) {
    EXPECT_EQ(stack_.size(), 3u);          // unaffected by the pop in the other test
}
```

The fixture class must be defined before its first `TEST_F`.

## Assertions in helper functions

A fatal assertion returns from the function it is written in. Three consequences:

1. **A helper that uses `ASSERT_*` must return `void`.** In a function that returns a value the macro
   does not compile.
2. **A failed `ASSERT_*` in a helper does not stop the test.** The helper returns and the test body
   continues, possibly into a crash. Wrap the call in `ASSERT_NO_FATAL_FAILURE(...)`, or check
   `HasFatalFailure()` after it and return.
3. **A fatal assertion in a helper called from a constructor or destructor** only leaves that helper;
   the object is then half set up. Put such checks in `SetUp()`.

`SCOPED_TRACE(message)` adds the file, the line and the message to every failure reported until the
end of the enclosing scope. Use it in helpers and loops so a failure says which call or which
iteration it came from.

```cpp
#include <gtest/gtest.h>

#include <cstddef>
#include <string>
#include <vector>

struct Row {
    int id;
    std::string name;
};

void ExpectRow(const std::vector<Row>& rows, std::size_t index, int id, const std::string& name) {
    SCOPED_TRACE("row " + std::to_string(index));   // attached to every failure below
    ASSERT_LT(index, rows.size());                  // returns from ExpectRow only
    EXPECT_EQ(rows[index].id, id);
    EXPECT_EQ(rows[index].name, name);
}

TEST(Rows, AreReturnedInInsertionOrder) {
    const std::vector<Row> rows{{1, "ada"}, {2, "grace"}};

    ASSERT_NO_FATAL_FAILURE(ExpectRow(rows, 0, 1, "ada"));     // stops the test if the helper asserted
    ASSERT_NO_FATAL_FAILURE(ExpectRow(rows, 1, 2, "grace"));
}
```

`ASSERT_NO_FATAL_FAILURE` looks only at failures in the thread that executes it. For a check that is
more than a couple of comparisons, a custom matcher gives a better message than a helper function.

## Value-parameterised tests

One test body, many inputs, each reported as its own test.

- The fixture derives from `testing::TestWithParam<T>`; the body reads the value with `GetParam()`.
- `TEST_P(Fixture, Name)` defines the body.
- `INSTANTIATE_TEST_SUITE_P(Prefix, Fixture, generator [, name_generator])` creates the tests, at
  namespace scope. It applies to every `TEST_P` of the fixture, wherever it appears in the file.
- Generators: `Values(...)`, `ValuesIn(container)`, `Range(begin, end[, step])` (excludes `end`),
  `Bool()`, `Combine(g1, g2, ...)` (the Cartesian product, as a `std::tuple`).
- Names are `Prefix/Fixture.Name/N`, with `N` the index, unless a name generator is given. Generated
  names must be non-empty, unique and ASCII alphanumeric.
- A `TEST_P` suite that is never instantiated produces a failing test in the suite
  `GoogleTestVerification`. `GTEST_ALLOW_UNINSTANTIATED_PARAMETERIZED_TEST(Fixture)` permits it.

```cpp
#include <gtest/gtest.h>

#include <string>

bool is_leap_year(int year) { return (year % 4 == 0 && year % 100 != 0) || year % 400 == 0; }

struct LeapCase {
    int year;
    bool leap;
};

class LeapYearTest : public testing::TestWithParam<LeapCase> {};

TEST_P(LeapYearTest, FollowsTheGregorianRule) {
    const LeapCase& c = GetParam();

    EXPECT_EQ(is_leap_year(c.year), c.leap);
}

INSTANTIATE_TEST_SUITE_P(
    Gregorian, LeapYearTest,
    testing::Values(LeapCase{1900, false}, LeapCase{2000, true}, LeapCase{2023, false}, LeapCase{2024, true}),
    [](const testing::TestParamInfo<LeapCase>& info) { return "Year" + std::to_string(info.param.year); });
```

This registers `Gregorian/LeapYearTest.FollowsTheGregorianRule/Year1900` and three more.

## Typed tests

The same test body for a list of types.

- **Typed tests** (`TYPED_TEST_SUITE`, `TYPED_TEST`): the type list is known where the tests are
  written. The list must be given through an alias, because the macro cannot parse the commas.
- **Type-parameterised tests** (`TYPED_TEST_SUITE_P`, `TYPED_TEST_P`, `REGISTER_TYPED_TEST_SUITE_P`,
  `INSTANTIATE_TYPED_TEST_SUITE_P`): the tests are written first, for example in a header, and each
  user instantiates them with a type list. This is how an interface ships a conformance suite.

Inside the body, `TypeParam` is the current type. The fixture is a template, so its members are
reached through `this->`, and its static members and type aliases through `TestFixture::`.

```cpp
#include <gtest/gtest.h>

#include <deque>
#include <list>
#include <string>
#include <type_traits>
#include <vector>

template <typename Container>
class SequenceTest : public testing::Test {
protected:
    Container sequence_;
};

using SequenceTypes = testing::Types<std::vector<int>, std::deque<int>, std::list<int>>;

// Optional third argument: readable test names instead of the indices 0, 1, 2.
struct SequenceNames {
    template <typename T>
    static std::string GetName(int) {
        if (std::is_same_v<T, std::vector<int>>) return "vector";
        if (std::is_same_v<T, std::deque<int>>) return "deque";
        return "list";
    }
};

TYPED_TEST_SUITE(SequenceTest, SequenceTypes, SequenceNames);

TYPED_TEST(SequenceTest, PushBackAppendsAtTheEnd) {
    this->sequence_.push_back(7);
    this->sequence_.push_back(9);

    const TypeParam expected{7, 9};
    EXPECT_EQ(this->sequence_, expected);
}
```

The tests are named `SequenceTest/vector.PushBackAppendsAtTheEnd` and so on. Observed with Clang 23.1:
the two-argument form `TYPED_TEST_SUITE(Suite, Types)` is rejected under `-std=c++17 -Wpedantic
-Werror` (`-Wvariadic-macro-arguments-omitted`: the macro's trailing `...` receives no argument,
which is allowed only from C++20). Passing the name generator avoids the warning; GCC 16.2 accepts
both forms.

## Death tests

A death test checks that a statement ends the process: an `abort`, a failed precondition check, a
call to `std::exit`. An exception is not a death.

| Assertion | Passes when the statement |
|---|---|
| `EXPECT_DEATH(stmt, matcher)` | ends the process with a non-zero status and the stderr output matches |
| `EXPECT_EXIT(stmt, predicate, matcher)` | ends it with a status the predicate accepts: `testing::ExitedWithCode(n)` or `testing::KilledBySignal(sig)` (the latter is not available on Windows) |
| `EXPECT_DEBUG_DEATH(stmt, matcher)` | as `EXPECT_DEATH` in debug builds; with `NDEBUG` defined it just executes the statement |
| `EXPECT_DEATH_IF_SUPPORTED(stmt, matcher)` | as `EXPECT_DEATH` where death tests exist, otherwise nothing |

A string given as the matcher is a regular expression that must match somewhere in stderr
(`ContainsRegex`), not the whole text. The regular-expression engine depends on the build: POSIX
extended on Linux and macOS, `std::regex` (ECMAScript) on Windows, RE2 in Bazel builds with Abseil.
Keep the patterns simple enough for all of them.

**How it runs, and why threads matter.** The statement runs in a child process. On POSIX systems the
child comes from `fork()` (`clone()` on Linux), and the documentation warns of the well-known
problems of forking a process that has several threads: the child can hang. So:

- Name the **suite** `SomethingDeathTest`. Suites whose names end in `DeathTest` run before all
  others, before other tests have started threads.
- The flag `death_test_style` selects how the child proceeds. `"fast"`, the default, runs the
  statement right after the fork. `"threadsafe"` re-executes the test binary to run just that one
  death test, which is safer with threads and slower. On Windows the child is always created with
  `CreateProcess()` and re-executes the binary.
- GoogleTest prints a warning when a death test starts while several threads are running.
- Threads started inside the statement are fine: they live in the child.
- Even the thread-safe style can deadlock if handlers were registered with `pthread_atfork`.

Other caveats: side effects of the statement happen in the child and are invisible to the test; the
statement must not `return` or throw; two death assertions cannot share a source line; a GoogleTest
assertion failing inside the statement does not count as death.

```cpp
#include <gtest/gtest.h>

#include <cstdio>
#include <cstdlib>

void require_positive(int n) {
    if (n <= 0) {
        std::fputs("require_positive: n must be positive\n", stderr);
        std::abort();
    }
}

TEST(RequirePositiveDeathTest, AbortsOnZero) {
    GTEST_FLAG_SET(death_test_style, "threadsafe");   // flags are restored after each test

    EXPECT_DEATH(require_positive(0), "n must be positive");
}

TEST(RequirePositiveDeathTest, ExitStatusCanBeChecked) {
    EXPECT_EXIT(std::exit(3), testing::ExitedWithCode(3), "");
}
```

## Matchers and floating point

`EXPECT_THAT(value, matcher)` reads as a sentence and prints a description of what was expected and
what was found. Matchers come from `<gmock/gmock.h>` and live in namespace `testing`. They are the
same objects used as argument constraints in `EXPECT_CALL`.

| Group | Examples |
|---|---|
| Comparison | `Eq`, `Ne`, `Lt`, `Le`, `Gt`, `Ge`, `IsNull`, `NotNull`, `Optional(m)`, `VariantWith<T>(m)` |
| Strings | `HasSubstr`, `StartsWith`, `EndsWith`, `ContainsRegex`, `MatchesRegex`, `StrCaseEq` |
| Containers | `ElementsAre`, `UnorderedElementsAre`, `Contains`, `Each`, `IsEmpty`, `SizeIs`, `IsSupersetOf`, `Pointwise`, `WhenSorted` |
| Members | `Field(&T::member, m)`, `Property(&T::getter, m)`, `Pair(m1, m2)`, `Key(m)` |
| Floating point | `DoubleEq`, `FloatEq`, `DoubleNear(v, abs_error)`, `NanSensitiveDoubleEq`, `DistanceFrom(target, m)` (1.17+) |
| Combining | `AllOf`, `AnyOf`, `Not` |
| Exceptions | `Throws<E>()`, `ThrowsMessage<E>(m)`: the value is a callable |

**Floating point.** `EXPECT_EQ` on computed floating-point values fails on rounding differences.

- `EXPECT_DOUBLE_EQ(a, b)` and `EXPECT_FLOAT_EQ(a, b)` accept values within 4 units in the last place
  (ULPs) of each other. Suitable for results that should be equal up to rounding of a few operations.
- `EXPECT_NEAR(a, b, abs_error)` accepts an absolute difference up to `abs_error`. You choose the
  bound, and it should follow from the algorithm's error, not from what makes the test pass. An
  absolute bound is meaningless across magnitudes: 1e-9 is loose near 1e-12 and impossible near 1e12.
- A NaN is not equal to anything under `DoubleEq`; the `NanSensitive*` matchers treat two NaNs as
  equal.

```cpp
#include <gmock/gmock.h>
#include <gtest/gtest.h>

#include <cmath>
#include <map>
#include <stdexcept>
#include <string>
#include <vector>

using testing::AllOf;
using testing::Contains;
using testing::DoubleEq;
using testing::DoubleNear;
using testing::Each;
using testing::ElementsAre;
using testing::Gt;
using testing::HasSubstr;
using testing::Pair;
using testing::Pointwise;
using testing::SizeIs;
using testing::StartsWith;
using testing::ThrowsMessage;
using testing::UnorderedElementsAre;

TEST(Matchers, DescribeContainersAndStrings) {
    const std::vector<int> primes{2, 3, 5, 7};
    EXPECT_THAT(primes, ElementsAre(2, 3, 5, 7));
    EXPECT_THAT(primes, AllOf(SizeIs(4), Each(Gt(1)), Contains(5)));

    const std::map<std::string, int> ports{{"http", 80}, {"https", 443}};
    EXPECT_THAT(ports, UnorderedElementsAre(Pair("https", 443), Pair("http", 80)));

    const std::string message = "connection refused: 10.0.0.1";
    EXPECT_THAT(message, AllOf(StartsWith("connection"), HasSubstr("10.0.0.1")));
}

TEST(Matchers, CompareFloatingPointWithAStatedTolerance) {
    EXPECT_DOUBLE_EQ(0.1 + 0.2, 0.3);                    // not equal with ==, but within 4 ULPs
    EXPECT_NEAR(std::sqrt(2.0), 1.41421, 1e-5);          // absolute bound: five decimals were given
    EXPECT_THAT(std::sin(0.0), DoubleNear(0.0, 1e-12));

    const std::vector<double> computed{0.1 + 0.2, 1.0};
    EXPECT_THAT(computed, Pointwise(DoubleEq(), std::vector<double>{0.3, 1.0}));
}

TEST(Matchers, CheckTheExceptionTypeAndItsMessage) {
    const std::vector<int> empty;
    EXPECT_THROW(static_cast<void>(empty.at(0)), std::out_of_range);

    EXPECT_THAT([] { throw std::runtime_error("disk full"); },
                ThrowsMessage<std::runtime_error>(HasSubstr("full")));
}
```

A matcher must have no side effects: GoogleMock does not guarantee when or how many times it is
invoked.

## GoogleMock

### Defining a mock

`MOCK_METHOD(ReturnType, Name, (Parameters...), (Qualifiers...))`. The first three arguments are the
pieces of the declaration. The optional fourth is a parenthesised list:

| Qualifier | Meaning |
|---|---|
| `const` | the mocked function is `const`; required to override a `const` function |
| `override` | marks it `override`; use it whenever the mock overrides a virtual function |
| `noexcept` | required to override a `noexcept` function |
| `ref(&)`, `ref(&&)` | reference qualifier |
| `Calltype(...)` | calling convention, for Windows |

A return or parameter type that contains a comma not inside parentheses (`std::map<int, int>`) must
be wrapped in parentheses or given through an alias. `MOCK_METHOD` always goes in the `public:`
section of the mock, whatever the access of the function it overrides. The older `MOCK_METHODn` and `MOCK_CONST_METHODn` macros still
exist; new code uses `MOCK_METHOD`.

### `ON_CALL` and `EXPECT_CALL`

- `ON_CALL(mock, Method(matchers)).WillByDefault(action)` says **what the method does** when called.
  It expects nothing.
- `EXPECT_CALL(mock, Method(matchers))` says what it does **and requires the call**: with these
  arguments, this many times, optionally in this order. Verification happens when the mock is
  destroyed.

Prefer `ON_CALL` for everything the test is not about. The GoogleMock documentation is explicit:
every `EXPECT_CALL` constrains the implementation, and a test with more constraints than its purpose
needs breaks when the code is refactored without changing behaviour. The usual shape is `ON_CALL`s in
the fixture for common behaviour, and one or two `EXPECT_CALL`s in the test that is about a call.

Rules that follow from how expectations work:

- **Set expectations before the mock is used.** The documentation states that setting an expectation
  after the mock function has been called is undefined behaviour. Do not interleave `EXPECT_CALL`s
  with calls to the code under test.
- **Later expectations take precedence.** A call is matched against expectations in reverse order of
  definition. Put the general one first and the specific one after it.
- **Expectations are sticky.** One that has reached its call count stays active and turns the next
  matching call into an error, unless it says `.RetiresOnSaturation()`.
- **Once a method has any `EXPECT_CALL`, every call to it must match one.** A call with other
  arguments is an *unexpected* call, which is always an error.
- **A mock that is never destroyed is never verified.** A leaked mock passes silently.
- **Without an action,** a mock method returns a default: nothing for `void`, `false`, zero, a null
  pointer, or a default-constructed value for a default-constructible type.

Cardinality, in `.Times(...)`: `Exactly(n)` or just `n`, `AtLeast(n)`, `AtMost(n)`,
`Between(m, n)`, `AnyNumber()`. `Times(0)` forbids the call. Without `.Times`:

| Clauses present | Inferred cardinality |
|---|---|
| no `WillOnce`, no `WillRepeatedly` | `Times(1)` |
| *n* `WillOnce`, no `WillRepeatedly` | `Times(n)` |
| *n* `WillOnce` and a `WillRepeatedly` | `Times(AtLeast(n))` |

### Nice, naggy, strict

A call to a mock method that has no `EXPECT_CALL` at all is an *uninteresting* call. What happens
then depends on how the mock object is declared:

| Declaration | Uninteresting call |
|---|---|
| `MockFoo mock;` (naggy, the default) | performs the default action and prints a warning |
| `testing::NiceMock<MockFoo> mock;` | performs the default action, silently |
| `testing::StrictMock<MockFoo> mock;` | is a test failure |

None of the three changes the handling of *unexpected* calls, which always fail. The documentation
recommends nice mocks most of the time, naggy while developing a test, and strict mocks only as a
last resort, because a strict mock fails whenever the code under test starts using its dependency in
any new way. `NiceMock` and `StrictMock` apply to methods defined with `MOCK_METHOD` directly in the
mock class, cannot be nested, and may not work correctly if the mock's destructor is not virtual.

```cpp
#include <gmock/gmock.h>
#include <gtest/gtest.h>

#include <string>

class Mailer {
public:
    virtual ~Mailer() = default;
    virtual bool send(const std::string& to, const std::string& body) = 0;
    virtual int queued() const = 0;
};

class MockMailer : public Mailer {
public:
    MOCK_METHOD(bool, send, (const std::string& to, const std::string& body), (override));
    MOCK_METHOD(int, queued, (), (const, override));
};

// Code under test: receives its dependency.
class Signup {
public:
    explicit Signup(Mailer& mailer) : mailer_(mailer) {}

    bool register_user(const std::string& email) {
        if (email.find('@') == std::string::npos) return false;
        return mailer_.send(email, "welcome");
    }

private:
    Mailer& mailer_;
};

using testing::_;
using testing::NiceMock;
using testing::Return;

class SignupTest : public testing::Test {
protected:
    SignupTest() {
        ON_CALL(mailer_, send(_, _)).WillByDefault(Return(true));   // behaviour, not an expectation
    }

    NiceMock<MockMailer> mailer_;      // declared first: signup_ refers to it
    Signup signup_{mailer_};
};

TEST_F(SignupTest, SendsOneWelcomeMailToTheNewAddress) {
    EXPECT_CALL(mailer_, send("ada@example.org", "welcome")).WillOnce(Return(true));   // before the call

    EXPECT_TRUE(signup_.register_user("ada@example.org"));
}

TEST_F(SignupTest, SendsNothingForAnAddressWithoutAtSign) {
    EXPECT_CALL(mailer_, send).Times(0);

    EXPECT_FALSE(signup_.register_user("not-an-address"));
}

TEST_F(SignupTest, ReportsFailureWhenTheMailerFails) {
    ON_CALL(mailer_, send).WillByDefault(Return(false));   // a stub: no call is required

    EXPECT_FALSE(signup_.register_user("ada@example.org"));
}
```

`EXPECT_CALL(mock, send)` without an argument list matches any arguments.

### Order of calls

By default, calls may arrive in any order. To require an order:

- **`testing::InSequence`**: while an object of this type is alive, every `EXPECT_CALL` is added to
  one chain and must be satisfied in the order written.
- **`testing::Sequence` objects with `.InSequence(s1, s2)`**, or **`.After(expectation)`**: a partial
  order, for "A before B and C, which may come in either order".

Require only the order that matters. A fully ordered test fails when independent calls are
rearranged.

```cpp
#include <gmock/gmock.h>
#include <gtest/gtest.h>

class Transaction {
public:
    virtual ~Transaction() = default;
    virtual void begin() = 0;
    virtual void write(int key) = 0;
    virtual void commit() = 0;
};

class MockTransaction : public Transaction {
public:
    MOCK_METHOD(void, begin, (), (override));
    MOCK_METHOD(void, write, (int key), (override));
    MOCK_METHOD(void, commit, (), (override));
};

void store_all(Transaction& tx, int count) {
    tx.begin();
    for (int key = 0; key < count; ++key) tx.write(key);
    tx.commit();
}

TEST(StoreAll, WritesEveryKeyBetweenBeginAndCommit) {
    MockTransaction tx;
    {
        testing::InSequence in_order;
        EXPECT_CALL(tx, begin());
        EXPECT_CALL(tx, write(testing::Ge(0))).Times(3);
        EXPECT_CALL(tx, commit());
    }

    store_all(tx, 3);
}
```

### Mocking without virtual functions

A mock does not have to derive from anything. When the code under test takes its dependency as a
template parameter, the mock is an unrelated class with member functions of the same signatures,
declared with `MOCK_METHOD` and no `override`. Production code instantiates the template with the
real type, the test with the mock. The choice is made at compile time, so there is no virtual call.

```cpp
#include <gmock/gmock.h>
#include <gtest/gtest.h>

#include <cstddef>

// Production type: no virtual functions. Defined in production code.
class Socket {
public:
    std::size_t write(const char* data, std::size_t size);
};

// Code under test: generic over the socket type.
template <typename SocketT>
bool send_all(SocketT& socket, const char* data, std::size_t size) {
    std::size_t sent = 0;
    while (sent < size) {
        const std::size_t written = socket.write(data + sent, size - sent);
        if (written == 0) return false;
        sent += written;
    }
    return true;
}

// Unrelated to Socket: same member signature, no base class, no override.
class MockSocket {
public:
    MOCK_METHOD(std::size_t, write, (const char* data, std::size_t size));
};

using testing::_;
using testing::Return;

TEST(SendAll, ContinuesAfterAPartialWrite) {
    MockSocket socket;
    EXPECT_CALL(socket, write(_, 5u)).WillOnce(Return(2u));
    EXPECT_CALL(socket, write(_, 3u)).WillOnce(Return(3u));

    EXPECT_TRUE(send_all(socket, "hello", 5));
}

TEST(SendAll, FailsWhenNothingCanBeWritten) {
    MockSocket socket;
    EXPECT_CALL(socket, write).WillOnce(Return(0u));

    EXPECT_FALSE(send_all(socket, "hello", 5));
}
```

A free function cannot be mocked directly. Put it behind an interface, or let the code take a
`std::function` and pass `testing::MockFunction<Signature>`:

```cpp
#include <gmock/gmock.h>
#include <gtest/gtest.h>

#include <functional>
#include <vector>

void for_each_even(const std::vector<int>& values, const std::function<void(int)>& visit) {
    for (const int value : values) {
        if (value % 2 == 0) visit(value);
    }
}

TEST(ForEachEven, CallsTheCallbackOncePerEvenValue) {
    testing::MockFunction<void(int)> visit;
    EXPECT_CALL(visit, Call(2));
    EXPECT_CALL(visit, Call(4));

    for_each_even({1, 2, 3, 4}, visit.AsStdFunction());
}
```

### Mocks and threads

The code under test may call a mock from several threads; GoogleMock does the locking, and an action
runs on the thread that made the call. Creating the mock, setting `ON_CALL`/`EXPECT_CALL` and
destroying it must happen while no other thread is using it; otherwise the behaviour is undefined.
To wait for a call made on another thread, give the expectation an action that signals (sets a
promise, counts down a latch) and wait for that signal with a timeout. Do not sleep.

## Running a GoogleTest binary

Most flags can also be set through an environment variable (`--gtest_filter` as `GTEST_FILTER`,
`--gtest_repeat` as `GTEST_REPEAT`, and so on). `--gtest_list_tests` has none.

| Flag | Effect |
|---|---|
| `--gtest_list_tests` | list the tests and run none |
| `--gtest_filter=POS[-NEG]` | run tests whose full name matches. `:` separates patterns, `*` and `?` are wildcards, patterns after `-` are excluded: `--gtest_filter=Cache.*:Queue.*-Cache.Slow*` |
| `--gtest_repeat=N` | run the selected tests N times; a negative N repeats forever |
| `--gtest_shuffle` | run in random order; the seed is printed |
| `--gtest_random_seed=N` | the shuffle seed, 0 to 99999; 0 means derive it from the time. With `--gtest_repeat`, each iteration uses a different seed |
| `--gtest_break_on_failure` | trap into the debugger at the first failure |
| `--gtest_fail_fast` | stop at the first failing test |
| `--gtest_catch_exceptions=0` | let an exception escape to the debugger instead of reporting a failure |
| `--gtest_also_run_disabled_tests` | include tests named `DISABLED_*` |
| `--gtest_output=xml:path` or `json:path` | write a report file |
| `--gtest_brief=1` | print only failures |
| `--gtest_death_test_style=fast` or `threadsafe` | see death tests |
| `--gtest_fail_if_no_test_linked` (1.17+) | fail if the binary contains no test at all |
| `--gtest_fail_if_no_test_selected` (1.18+) | fail if no test started running (environment variable `GTEST_FAIL_IF_NO_TEST_SELECTED`) |

No release note names `--gtest_fail_if_no_test_selected`; the version comes from the source:
`googletest/src/gtest.cc` at tag `v1.18.0` defines the flag and at tag `v1.17.0` does not
(checked 2026-11-30).

A test whose name starts with `DISABLED_` (or whose suite name does) is compiled and not run, and
GoogleTest prints a banner when a program contains disabled tests.

Sanitizer runtimes provide hook functions (`__asan_on_error`, `__ubsan_on_report`,
`__tsan_on_report`) that a test binary may define to call `FAIL()`, so that a sanitizer report marks
the running test as failed. Making the reports fatal with compiler and run-time options is the
simpler route; see `.claude/skills/cpp-testing/references/coverage-sanitizers-fuzzing.md`.

## Sources

All under google.github.io/googletest unless noted, read 2026-11-26.

- Release notes: github.com/google/googletest/releases (1.14.0 to 1.18.0); repository `README.md`.
- `primer.html`: assertions, fixtures, `main`, known limitations (thread safety).
- `advanced.html`: assertion placement, skipping, death tests, `SCOPED_TRACE`, propagating fatal
  failures, suite-level set-up, value-parameterised and typed tests, regular expressions, running
  test programs, sanitizer integration.
- `reference/assertions.html`, `reference/testing.html`, `reference/matchers.html`,
  `reference/mocking.html`.
- `faq.html`: underscores in names, constructor/destructor versus `SetUp`/`TearDown`.
- `gmock_for_dummies.html`: expectation ordering, cardinalities, default actions, sticky expectations.
- `gmock_cook_book.html`: `MOCK_METHOD`, non-virtual and free functions, nice/strict/naggy, "Knowing
  When to Expect", uninteresting versus unexpected calls, ordered calls, threads, `MockFunction`.
- CMake `FindGTest` documentation, cmake.org/cmake/help/latest/module/FindGTest.html: the `*_main`
  libraries.
