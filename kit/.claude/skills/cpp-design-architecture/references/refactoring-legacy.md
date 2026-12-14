# Refactoring legacy C++ safely

Changing code that has no tests, whose behaviour nobody fully remembers, and whose speed matters.
The order is always the same: pin the behaviour, open a seam, change in small steps behind it,
measure each step, delete the old path last. Test frameworks and their CMake wiring are in
`.claude/skills/cpp-testing/SKILL.md`; running clang-tidy is in
`.claude/skills/cpp-build-tooling/references/static-analysis-and-format.md`; the kit's rule against
modernising code you were not asked to touch is in `.claude/rules/cpp/coding-style.md`.

## Contents

1. Pin the behaviour first: characterisation tests
2. Seams: where behaviour can change without editing there
3. Modernising with clang-tidy, one check at a time
4. Replacing a component: the strangler approach
5. Proving performance did not regress
6. Review questions
7. Sources

## 1. Pin the behaviour first: characterisation tests

A characterisation test records what the code does today, not what anyone thinks it should do.
Its job is to fail when a refactoring changes behaviour, including behaviour that looks like a bug
(callers may depend on it). Write them before touching the code:

```cpp
// C++17
#include <cassert>
#include <cstring>
#include <string_view>

// ---- legacy code, unchanged: the behaviour to preserve, including the odd parts ----
int legacy_fee_bps(const char* venue, int qty, int maker) {
    int bps = 30;
    if (strcmp(venue, "XNAS") == 0) bps = 20;
    else if (strncmp(venue, "XNY", 3) == 0) bps = 25;  // also matches "XNYS", "XNYX", ...
    if (maker) bps -= 10;
    if (qty > 10000) bps = bps / 2;                     // integer division: 15 / 2 == 7
    if (qty < 0) bps = 0;                               // negative quantity silently accepted
    return bps;
}

// ---- the rewrite, behind a new interface ----
enum class Liquidity { taker, maker };

int fee_bps(std::string_view venue, int qty, Liquidity side) {
    int bps = venue == "XNAS" ? 20 : venue.substr(0, 3) == "XNY" ? 25 : 30;
    if (side == Liquidity::maker) bps -= 10;
    if (qty > 10'000) bps /= 2;
    if (qty < 0) bps = 0;
    return bps;
}

int main() {
    // 1. Characterisation: pin what the legacy code does today, surprises included.
    //    These values were observed, not specified; a change to any of them is a decision.
    assert(legacy_fee_bps("XNAS", 100, 0) == 20);
    assert(legacy_fee_bps("XNYX", 100, 0) == 25);    // prefix match
    assert(legacy_fee_bps("XNAS", 20000, 1) == 5);   // (20 - 10) / 2
    assert(legacy_fee_bps("ARCX", 20000, 1) == 10);  // (30 - 10) / 2
    assert(legacy_fee_bps("XNAS", -5, 0) == 0);

    // 2. Differential test: old and new agree on a grid that covers every branch and boundary.
    const char* venues[] = {"XNAS", "XNYS", "XNY", "XN", "ARCX", ""};
    const int quantities[] = {-1, 0, 1, 10'000, 10'001, 2'000'000'000};
    for (const char* v : venues)
        for (int q : quantities)
            for (int m : {0, 1})
                assert(fee_bps(v, q, m ? Liquidity::maker : Liquidity::taker) == legacy_fee_bps(v, q, m));
}
```

How to make them cover what matters:

- **Inputs from every branch and boundary**: the values on either side of each comparison
  (10,000 and 10,001 here), empty and maximum sizes, negative numbers, prefixes. Line or branch
  coverage of the legacy function (`.claude/skills/cpp-testing/references/coverage-sanitizers-fuzzing.md`)
  shows which branches no input reached yet.
- **Keep the old function during the rewrite and compare** on a grid or on generated inputs with a
  fixed seed. A differential test finds differences the characterisation table did not think of.
- **For outputs too big to assert by hand** (a message stream, a report, a book snapshot), record
  them once to a file and compare later runs against it: approval or "golden master" testing.
  ApprovalTests.cpp (v.10.14.0, released 2026-11-12, Apache-2.0; its README lists GoogleTest,
  Catch2, CppUTest, doctest, Boost.Test and Boost.UT as supported frameworks) does the recording,
  comparing and diff display.
- **Remove what makes runs differ** before recording: time, random seeds, addresses, iteration order
  of unordered containers. That usually means opening a seam first (section 2).
- **Run them under AddressSanitizer and UndefinedBehaviorSanitizer** as well. Legacy code that
  "works" may depend on undefined behaviour that a refactoring (or a new compiler) changes.

## 2. Seams: where behaviour can change without editing there

Michael Feathers defines a seam as a place where you can alter behaviour without editing in that
place, and an enabling point as the place where you choose which behaviour is used
(*Working Effectively with Legacy Code*, excerpted on InformIT, 2005). He names three kinds and
says object seams are the best choice in object-oriented languages. In C++ a fourth kind, the
template parameter, gives the same testability with no run-time cost:

| Seam | C++ mechanism | Enabling point | Cost on the hot path |
|---|---|---|---|
| preprocessing | a macro or an `#include` path chosen by the build | a `-D` flag, an include directory | none, but every configuration is a different program to test |
| link | a different `.cpp` (or library) providing the same function | the CMake target that links the test | none at run time; only free functions, one choice per binary |
| object | a virtual interface passed in | the composition root or the test | an indirect call per use |
| template | a type parameter, with a default that keeps old call sites compiling | the call site or the test | none: the production instantiation calls the real type directly |

The usual first step on a function that reads a global (the clock, a configuration singleton, a
socket) is a parameter with a default that preserves every existing call:

```cpp
// C++20
#include <cassert>
#include <chrono>
#include <cstdint>

// Before: `bool market_open()` read the system clock inside, so no test could choose the time.

// After, step 1 (template seam): the clock becomes a parameter with a default. Every existing
// call site still compiles unchanged, the production path still calls the real clock directly
// (nothing virtual), and a test passes a fake.
struct SystemClock {
    std::chrono::sys_seconds now() const {
        return std::chrono::time_point_cast<std::chrono::seconds>(std::chrono::system_clock::now());
    }
};

template <class Clock = SystemClock>
bool market_open(const Clock& clock = Clock{}) {
    using namespace std::chrono;
    const sys_seconds t = clock.now();
    const auto since_midnight = t - floor<days>(t);
    const weekday wd{floor<days>(t)};
    const bool weekday_ok = wd != Saturday && wd != Sunday;
    return weekday_ok && since_midnight >= hours{14} + minutes{30} && since_midnight < hours{21};  // example session, UTC
}

struct FakeClock {
    std::chrono::sys_seconds t;
    std::chrono::sys_seconds now() const { return t; }
};

int main() {
    using namespace std::chrono;
    const sys_days monday = year{2026} / November / 30;  // a Monday
    assert(market_open(FakeClock{monday + hours{15}}));
    assert(!market_open(FakeClock{monday + hours{21}}));
    assert(!market_open(FakeClock{sys_days{year{2026} / November / 29} + hours{15}}));  // Sunday
    (void)market_open();  // the old call still compiles and uses the real clock
}
```

Notes on choosing:

- **The template seam moves the function into a header** (or needs explicit instantiation); for a
  large function, extract the part that depends on the clock and template only that.
- **The object seam is right where the choice is made at run time anyway** (a simulated and a real
  venue, a recorded and a live feed); keep it at a coarse boundary (`values-and-interfaces.md`,
  section 3).
- **Link seams fit C-style code** that calls free functions you cannot change (a vendor API): the
  test target links a fake implementation of the same functions. They cannot coexist with the real
  one in the same binary.
- **Each seam is an extract-and-inject step on its own**, with the characterisation tests run before
  and after it.

## 3. Modernising with clang-tidy, one check at a time

clang-tidy applies many modernisations mechanically. The checks whose name starts with
`modernize-` in clang-tidy 23.1 (release documentation, 2026-11-30), with the standard their fix
needs where it matters:

| Group | Checks |
|---|---|
| ownership and resources | `modernize-make-unique` (C++14), `modernize-make-shared`, `modernize-replace-auto-ptr`, `modernize-avoid-c-arrays` (no fix-it) |
| class definitions | `modernize-use-override`, `modernize-use-equals-default`, `modernize-use-equals-delete`, `modernize-use-default-member-init`, `modernize-replace-disallow-copy-and-assign-macro`, `modernize-use-noexcept`, `modernize-use-nodiscard` (C++17) |
| expressions and types | `modernize-use-nullptr`, `modernize-use-bool-literals`, `modernize-use-auto`, `modernize-use-using`, `modernize-avoid-c-style-cast`, `modernize-use-integer-sign-comparison` (C++20), `modernize-use-std-numbers` (C++20), `modernize-use-std-bit` (C++20), `modernize-type-traits`, `modernize-macro-to-enum` |
| loops and algorithms | `modernize-loop-convert`, `modernize-use-ranges` (C++20), `modernize-use-starts-ends-with`, `modernize-min-max-use-initializer-list`, `modernize-replace-random-shuffle`, `modernize-shrink-to-fit` |
| construction and calls | `modernize-pass-by-value`, `modernize-use-emplace`, `modernize-return-braced-init-list`, `modernize-use-designated-initializers` (C++20), `modernize-use-structured-binding`, `modernize-use-scoped-lock`, `modernize-avoid-bind`, `modernize-use-transparent-functors` |
| strings and output | `modernize-raw-string-literal`, `modernize-use-string-view`, `modernize-use-std-format` (C++20; converts `absl::StrFormat` by default), `modernize-use-std-print` (C++23; converts `printf` and `fprintf`) |
| headers, namespaces, legacy | `modernize-deprecated-headers`, `modernize-deprecated-ios-base-aliases`, `modernize-concat-nested-namespaces` (C++17), `modernize-redundant-void-arg`, `modernize-unary-static-assert`, `modernize-use-uncaught-exceptions`, `modernize-avoid-setjmp-longjmp`, `modernize-avoid-variadic-functions`, `modernize-use-constraints` (C++20) |
| style only | `modernize-use-trailing-return-type` |

These are the 49 `modernize-` checks of the 23.1.0 list. (The documentation of the version in
development, 24.0.0git, adds `modernize-use-if-consteval` and `modernize-use-to-underlying`; check
names against `clang-tidy --list-checks -checks='modernize-*'` of the version the repository
uses.)

How to use them on a legacy code base:

- **Never enable `modernize-*` as a group.** It includes `modernize-use-trailing-return-type`, which
  rewrites every function signature for style only. Run on a ten-line legacy file with
  `--checks=-*,modernize-*` (clang-tidy 24.0.0git on Compiler Explorer, 2026-11-30), it produced 10
  warnings, 3 of them trailing-return-type rewrites, alongside the useful `modernize-use-using`,
  `modernize-use-override`, `modernize-loop-convert` and `modernize-use-nullptr` findings.
- **One check per change.** Apply it (`run-clang-tidy -p build -checks=-*,modernize-use-nullptr
  -fix`, not executed here), build with warnings as errors, run the characterisation tests and the
  sanitizer builds, review the diff, and only then take the next check. A reviewer can then read a
  change as "nullptr only".
- **Read each check's documentation for its limits.** Examples from the 23.1 documentation:
  - `modernize-loop-convert` labels transformations by confidence (`MinConfidence`, default
    `reasonable`); a range-based `for` evaluates `end()` once, so a loop that modifies its container
    changes meaning if converted. The check treats such loops as risky and does not convert them at
    the default level.
  - `modernize-pass-by-value` transforms only constructors; for an lvalue argument the result is a
    copy plus a move instead of one copy, so it is not automatically faster for a caller that keeps
    its argument.
  - `modernize-use-std-print` assumes the format strings are correct for their arguments (the
    documentation suggests checking `-Wformat` first) and, with its default options, runs only with
    `-std=c++23` or later.
  - `modernize-use-nodiscard` only marks `const` member functions that meet a list of conditions; it
    does not find the free functions that return error codes, which matter more.
- **Add the checks that protect the refactoring itself**: `bugprone-use-after-move`,
  `performance-move-const-arg`, `performance-unnecessary-value-param`,
  `performance-noexcept-move-constructor`, `cppcoreguidelines-special-member-functions` and
  `bugprone-exception-escape` (all present in clang-tidy 23.1).
- **Modernisation is not the goal.** Changing working code costs review time and risks behaviour;
  modernise the code you are changing for a reason, and leave the rest
  (`.claude/rules/cpp/coding-style.md`, "Scope of a change").

## 4. Replacing a component: the strangler approach

Martin Fowler's "Strangler Fig" (martinfowler.com, updated 22 August 2024) replaces a legacy system
by growing the new one around its edges until the old one can be removed, instead of a big-bang
rewrite; among its practices are finding seams to split the system and building transitional
architecture that is removed later. Inside one C++ program the same idea is a router behind a seam:

```cpp
// C++17
#include <cstdint>
#include <cstdio>
#include <functional>
#include <utility>

struct Quote { std::int64_t bid, ask; };

// The seam every caller already goes through (introduced first, with no change in behaviour).
class MidPricer {
public:
    virtual ~MidPricer() = default;
    virtual std::int64_t mid(const Quote& q) = 0;
};

class LegacyPricer final : public MidPricer {
public:
    std::int64_t mid(const Quote& q) override { return (q.bid + q.ask) / 2; }
};

class NewPricer final : public MidPricer {
public:
    // Same result for valid quotes; also avoids overflow of bid + ask.
    std::int64_t mid(const Quote& q) override { return q.bid + (q.ask - q.bid) / 2; }
};

// Strangler router: legacy answers, the new code runs beside it and is compared ("shadow"),
// then the new code answers alone. The mode changes by configuration, per call site if needed.
enum class Mode { legacy, shadow, replaced };

class StranglerPricer final : public MidPricer {
public:
    StranglerPricer(MidPricer& old_impl, MidPricer& new_impl, Mode mode,
                    std::function<void(const Quote&, std::int64_t, std::int64_t)> on_mismatch)
        : old_(old_impl), new_(new_impl), mode_(mode), on_mismatch_(std::move(on_mismatch)) {}

    std::int64_t mid(const Quote& q) override {
        switch (mode_) {
        case Mode::legacy: return old_.mid(q);
        case Mode::replaced: return new_.mid(q);
        case Mode::shadow: break;
        }
        const std::int64_t a = old_.mid(q);
        const std::int64_t b = new_.mid(q);  // shadow mode does the work twice: keep it off the hot path
        if (a != b) on_mismatch_(q, a, b);
        return a;  // callers still get the legacy answer
    }

private:
    MidPricer& old_;
    MidPricer& new_;
    Mode mode_;
    std::function<void(const Quote&, std::int64_t, std::int64_t)> on_mismatch_;
};

int main() {
    LegacyPricer legacy;
    NewPricer rewrite;
    int mismatches = 0;
    StranglerPricer router{legacy, rewrite, Mode::shadow,
                           [&](const Quote& q, std::int64_t a, std::int64_t b) {
                               ++mismatches;
                               std::printf("mismatch bid=%lld ask=%lld legacy=%lld new=%lld\n",
                                           static_cast<long long>(q.bid), static_cast<long long>(q.ask),
                                           static_cast<long long>(a), static_cast<long long>(b));
                           }};
    // The calls stay outside assert: they run the shadow comparison, which NDEBUG must not remove.
    const std::int64_t positive = router.mid(Quote{100, 102});
    const std::int64_t negative = router.mid(Quote{-3, 0});  // legacy: -3 / 2 == -1; new: -3 + 3 / 2 == -2
    std::printf("mid %lld and %lld, %d mismatch(es)\n", static_cast<long long>(positive),
                static_cast<long long>(negative), mismatches);
    // One mismatch, found before any caller depended on the new code.
    return positive == 101 && negative == -1 && mismatches == 1 ? 0 : 1;
}
```

The shadow run found a real difference (integer division rounds towards zero, so the two formulas
disagree for negative sums) before any caller depended on the new code. That is the point of the
shadow phase; then decide which answer is right, write it into the characterisation tests, and
switch.

**Performance note.** Shadow mode does the work twice and adds a comparison, so on a latency-critical
path run it on a sample of calls, or better, off the path: replay recorded production input through
both implementations (`low-latency-architecture.md`, section 5). The router itself is a virtual
call and a `switch`; once the new code answers alone, remove the router and call the new code
directly.

## 5. Proving performance did not regress

Measure the baseline before the first change, with the same machine, build flags and input that
every later measurement uses (`.claude/rules/cpp/hot-path.md`):

- **Microbenchmarks of the changed functions.** Google Benchmark (v1.10.0, released 2026-10-14)
  ships `compare.py`, which compares two binaries or two JSON result files
  (`compare.py benchmarks <baseline> <contender>`) and runs a Mann-Whitney U test on the repetitions;
  its documentation says the test needs at least 9 repetitions to be meaningful
  (`--benchmark_repetitions=9` or more). The tool needs scipy. Not executed here.
- **End-to-end latency from a replay of recorded input**, reported as p50, p99, p99.9, p99.99 and the
  maximum with HdrHistogram
  (`.claude/skills/cpp-profiling-observability/references/latency-measurement.md`). A refactoring
  that moves an allocation or a branch shows in the tail first.
- **Counters that explain a difference**: `perf stat -e cycles,instructions,branch-misses,cache-misses`
  before and after (`.claude/skills/cpp-profiling-observability/references/linux-perf.md`).
- **The assembly of the hot function**, diffed before and after: a new `call`, a lost
  vectorisation or a new guard variable is visible there before any benchmark is noisy enough to
  hide it.
- **Binary size and build time** of the affected targets, since refactorings into templates or
  headers move cost there (`.claude/skills/cpp-templates-generic-programming/references/compile-cost-and-diagnostics.md`).

In CI, a benchmark gate is only as good as its machine: a shared runner's noise is often larger than
the regression. Run the gate on a dedicated, pinned machine, or keep it as a report that a person
reads.

## 6. Review questions

- Were characterisation tests written and passing before the first change, including the odd
  behaviours? Do they run under the sanitizers?
- Is each step a single kind of change (one seam, one clang-tidy check, one move of code), with the
  tests run in between?
- Does any seam add a virtual call on the hot path where a template parameter would do?
- During a replacement, is there a shadow comparison, and where does it run?
- Is there a baseline measurement from before the first change, and a comparison with the same
  machine, flags and input after the last one?

## 7. Sources

Checked on 2026-11-30:

- Michael Feathers, "Testing Effectively With Legacy Code", InformIT, 21 January 2005 (excerpt of
  *Working Effectively with Legacy Code*): definitions of seam and enabling point, the three seam
  types.
- Martin Fowler, "Strangler Fig", martinfowler.com/bliki/StranglerFigApplication.html, 22 August
  2024.
- clang-tidy 23.1.0 release documentation (releases.llvm.org): list of checks; pages of
  `modernize-loop-convert`, `modernize-pass-by-value`, `modernize-use-emplace`,
  `modernize-use-std-print`, `modernize-use-ranges`, `modernize-use-nodiscard`. The 24.0.0git
  development list for comparison. clang-tidy 24.0.0git on Compiler Explorer for the run quoted in
  section 3.
- Google Benchmark `docs/tools.md` (compare.py) and its GitHub release v1.10.0; ApprovalTests.cpp
  README and GitHub release v.10.14.0.
- The three examples were compiled with warnings as errors on GCC 16.2, Clang 23.1 (libstdc++ and
  libc++) and MSVC 19.51, and run, also under AddressSanitizer and UndefinedBehaviorSanitizer.
- Books consulted for topics: *Refactoring with C++* (chapters 4, 8, 12), *Clean C++* (chapters 2
  and 8). Errors found in them are listed in the kit's review log for this skill.
