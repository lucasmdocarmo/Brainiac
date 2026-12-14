# Testable, Maintainable, Provably-Correct C++

Correctness in C++ is a build-system property as much as a coding property: the same source is
correct or not depending on which sanitizers, warnings, and gates surround it. This file covers how
to make code testable by construction and how to assemble the gates that catch what review misses.

## Design for testability (the seams come first)

A test you cannot write cheaply is a design defect, not a testing problem. The seams, in order of
preference:

1. **Pure functions over values.** Anything that takes data and returns data needs no seam at all.
   Push I/O, clocks, randomness, and globals to the edges; the core stays dependency-free (this is
   doctrine 7 of `.claude/skills/advanced-cpp-engineering/SKILL.md`, restated as a testing
   consequence).
2. **Constructor injection of interfaces.** The dependency arrives as a parameter, in a type the
   test can substitute. No framework, no service locator, no singleton.
3. **Template (policy) injection.** Zero-cost substitution for hot paths: the test instantiates
   with a fake policy, production with the real one. Costs compile time and error legibility.
4. **Link-time substitution.** A test binary links a different implementation of the same symbol.
   Use for legacy code with no seams; it is the last resort because it is invisible at the call
   site.

Things that destroy testability, all of which are named elsewhere in this skill as design smells:
singletons and global state, `new` inside business logic, direct `std::chrono::system_clock::now()`
calls, direct syscalls, and constructors that do work.

**Inject the clock.** A `Clock` concept or interface with a `now()` is the single highest-value
seam in most systems: it converts every timeout, retry, and expiry test from a `sleep` into a
deterministic function call, and removes the flakiest class of test in the codebase.

## The test pyramid, in C++ terms

| Layer | Tool | What it catches | Budget |
|---|---|---|---|
| `static_assert`, concepts, strong types | compiler | whole error classes, at zero runtime cost | free |
| Unit tests | GoogleTest, Catch2, doctest | logic, edge cases, regressions | ms each |
| Property-based tests | RapidCheck (random inputs with shrinking), Catch2 generators (value generation only) | invariants over input spaces you did not enumerate | ms-s |
| Fuzzing | libFuzzer, AFL++ | memory safety and parser bugs on hostile input | continuous |
| Sanitizer runs of the above | ASan/UBSan/TSan/MSan | UB that unit tests execute but do not observe | typical slowdown per the Clang manual: ASan 2×, MSan 3×, TSan 5-15× |
| Benchmarks as tests | Google Benchmark + a threshold | performance regressions | seconds |

Framework selection, briefly: **GoogleTest** for large projects that want fixtures, parameterized
tests, death tests, and GMock; **Catch2** for expressive assertions and generators with less
ceremony; **doctest** when test code lives beside production code and compile time matters (its
own README and published benchmarks claim the lowest compile times of the three; measure in your
build before relying on that).

## The techniques that repay themselves

- **Property-based testing.** Instead of asserting `reverse({1,2,3}) == {3,2,1}`, assert
  `reverse(reverse(v)) == v` for all `v`. Round-trip (serialize/parse), invariant (sorted stays
  sorted), and oracle (fast implementation matches slow reference) are the three shapes that cover
  most numeric and container code.
- **Fuzzing every parser.** Any code that reads untrusted bytes gets a
  `LLVMFuzzerTestOneInput` harness built with `-fsanitize=fuzzer,address,undefined` (Clang). Seed
  the corpus from real inputs, run it in CI with a time budget, and keep the crash corpus as
  regression tests. The LLVM documentation states that libFuzzer's original authors have stopped
  active work on it and that it still receives fixes for important bugs, but no major new features.
- **Death tests** for the contracts you enforce with `assert`/`std::terminate`
  (`EXPECT_DEATH(f(bad), "precondition")`). They document that the failure is intended.
- **Golden/approval tests** for output whose full specification is the output itself (generated
  code, reports, serialized formats). Cheap to write, brittle if overused - keep them at
  boundaries.
- **Mutation testing** (`mull`) answers "do my tests actually assert anything" when coverage is
  high but confidence is not. Run it occasionally on critical modules, not in CI.
- **Testing templates** requires explicit instantiation in the test TU
  (`template class RingBuffer<int>;`) - otherwise member functions that no test calls are never
  instantiated, so they are neither compiled nor counted, and coverage lies.

## Coverage, correctly interpreted

```
# GCC
g++ --coverage -O0 -g ... && ./tests && gcovr -r . --html-details cov.html
# Clang (source-based, more accurate for templates and inlining)
clang++ -fprofile-instr-generate -fcoverage-mapping ... && LLVM_PROFILE_FILE=t.profraw ./tests
llvm-profdata merge -sparse t.profraw -o t.profdata
llvm-cov show ./tests -instr-profile=t.profdata
```

Line coverage is a *floor indicator*: low coverage proves a gap, high coverage proves nothing.
Branch and MC/DC coverage (Clang 18 and later: `-fcoverage-mcdc` added to the two flags above;
GCC 14 and later: `-fcondition-coverage`, read with `gcov --conditions`) are the ones worth gating on for
safety-relevant code. Never gate on a coverage percentage alone - it optimizes for tests that
execute code without asserting on it.

## The correctness gate set (this is architecture, not habit)

```
-Wall -Wextra -Wpedantic -Wshadow -Wconversion -Wsign-conversion
-Wnon-virtual-dtor -Wold-style-cast -Wcast-align -Wunused -Woverloaded-virtual
-Wnull-dereference -Wdouble-promotion -Wformat=2 -Wimplicit-fallthrough
-Werror  (in CI; not necessarily in local dev builds)
```

These are GCC and Clang spellings (all accepted by GCC 16.2 and Clang 23.1). MSVC uses
`/W4 /WX /permissive-` and has no one-to-one equivalent for most of them.

- `-Wconversion`/`-Wsign-conversion` are the two that find real bugs and that teams disable first.
  Enable them on new code even if legacy stays exempt via `-isystem` or per-target flags.
- Sanitizer matrix: ASan+UBSan and TSan are separate builds (ASan and TSan cannot be combined);
  MSan is Clang-only and needs all code instrumented, the standard library included, to avoid
  false reports. `.claude/skills/advanced-cpp-engineering/scripts/sanitizer-matrix.sh` runs the
  supported combination.
- `-D_GLIBCXX_ASSERTIONS` (libstdc++) or
  `-D_LIBCPP_HARDENING_MODE=_LIBCPP_HARDENING_MODE_EXTENSIVE` (libc++) turns standard-library
  precondition violations - `vector::operator[]` out of range, `front()` on an empty container
  (both libraries, tested), and with libstdc++ also dereferencing a null `unique_ptr` - into an
  abort or trap instead of silent undefined behaviour. Turn it on in debug and test builds; it
  catches what ASan with libstdc++ does not report by default, an access between `size()` and
  `capacity()`, because that memory is legitimately owned by the vector (defining
  `_GLIBCXX_SANITIZE_VECTOR` makes ASan report it too). Invalidated iterators need the heavier
  libstdc++ debug mode (`-D_GLIBCXX_DEBUG`, which changes the size of the containers, so all code
  linked together must be compiled with it).
- clang-tidy with a curated profile (`bugprone-*`, `cert-*`, `cppcoreguidelines-*`,
  `performance-*`, `modernize-*` as appropriate), run on the diff in CI rather than the whole tree.
- IWYU or `clang-include-cleaner` (also the clang-tidy check `misc-include-cleaner`) for include
  hygiene; it is a build-time lever as much as a
  correctness one.

## Maintainability, stated as testable properties

- **One reason to change per class**; if the test setup needs five collaborators, the class has
  five responsibilities.
- **Functions short enough to have a single exit contract**; a function with four out-parameters
  and a bool return is untestable by construction.
- **Make illegal states unrepresentable**: strong typedefs over `int` for ids and units,
  `enum class` over bare enums, `std::variant` over a tagged struct with a union, `std::optional`
  over a sentinel value. Each one deletes a category of test you would otherwise have to write.
- **Prefer values and algorithms to loops**: `std::ranges` pipelines state intent, avoid off-by-one
  and iterator-invalidation classes entirely, and are individually testable.
- **Document the invariant on the class, the precondition on the function**, and enforce with
  `assert`/contracts so the documentation cannot drift silently.

## Review questions

- Can each unit be constructed in a test without touching the filesystem, the network, or the
  clock?
- Are timeouts and expiries tested through an injected clock, or through `sleep`?
- Does every parser of untrusted input have a fuzz harness?
- Do tests run under ASan+UBSan and (if threaded) TSan in CI?
- Are `-Wconversion` and `_GLIBCXX_ASSERTIONS` on somewhere in the matrix?
- Do templates have explicit instantiations in tests, or is their coverage number fictional?
