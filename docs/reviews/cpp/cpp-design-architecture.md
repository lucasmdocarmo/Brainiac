# Log: cpp-design-architecture (new skill)

Written 2026-11-30 (task C13, round 3). Files: `kit/.claude/skills/cpp-design-architecture/SKILL.md`,
`NOTICE.md` and ten files under `references/`. This log records the sources fetched per file, what
was compiled and where, what could not be compiled or run, errors found in the inputs, and what is
left open.

## 1. How it was checked

- Sources fetched and read, per reference file (each file's own "Sources" section lists them in
  full):
  - `values-and-interfaces.md`: C++ Core Guidelines (I.3, I.25, C.67, C.120 to C.122, C.129, C.132,
    C.139; titles read from isocpp.github.io); cppreference (default comparisons, aggregates,
    trivially copyable).
  - `api-abi-boundaries.md`: GCC manual (Code Gen Options `-fvisibility` with the exception
    `type_info` note; C++ Dialect Options `-fvisibility-inlines-hidden`; Optimize Options
    `-fsemantic-interposition`); Microsoft Learn (C4251; "Potential errors passing CRT objects across
    DLL boundaries"; "Overview of modules in C++"); CMake 4.5.1 (`GenerateExportHeader`,
    `SOVERSION`); cppreference (Modules; C++26 compiler support for contracts); Clang "Standard C++
    Modules" (BMI consistency, BMIs in libraries). The GCC wiki page on visibility refused automated
    access (bot protection); the GCC manual says the same things and is what the file cites.
  - `error-strategy.md`: cppreference (`std::expected`, `std::error_code`, noexcept specifier,
    `std::thread` constructor, storage duration); GCC manual (`cold`).
  - `patterns.md`: cppreference (structured binding declaration: capture by lambdas only since
    C++20; lambda; `std::exit` destruction order; `std::experimental::scope_exit`); Boost 1.92.0
    documentation (Scope, Signals2 thread-safety) and Boost 1.85.0 release notes; GNU ld manual
    (archive member selection).
  - `functional-techniques.md`: cppreference (`std::optional`, `std::expected`, C++23 compiler
    support, `filter_view`, `std::generator`, Coroutines, `std::allocator::allocate`); the working
    draft [expr.new] paragraph 14 (eel.is); Core Guidelines F.8.
  - `refactoring-legacy.md`: Michael Feathers' InformIT excerpt (2005) for seams; Martin Fowler's
    "Strangler Fig" (2024); clang-tidy 23.1.0 release documentation (check list and the pages of
    `modernize-loop-convert`, `-pass-by-value`, `-use-emplace`, `-use-std-print`, `-use-std-format`,
    `-use-ranges`, `-use-nodiscard`) and the 24.0.0git list for comparison; Google Benchmark
    `docs/tools.md` and `docs/user_guide.md`; GitHub API for the Google Benchmark (v1.10.0,
    2026-10-14) and ApprovalTests.cpp (v.10.14.0, 2026-11-12) releases and the ApprovalTests.cpp
    README.
  - `clean-code-vs-performance.md`: Knuth's 1974 paper (a scan, text extracted with `pdftotext`; the
    passage is on page 268; the ACM page returned HTTP 403); Core Guidelines Per.1 to Per.19 (titles
    and summaries read from the guidelines); GCC manual (inlining options, `always_inline`,
    `flatten`); Microsoft Learn `/O2`; Fowler's refactoring catalogue.
  - `low-latency-architecture.md`: Martin Thompson's "Why Mechanical Sympathy?" (2011); Linux
    man-pages socket(7) (`SO_RXQ_OVFL`) and udp(7); cppreference (`std::thread` synchronisation);
    Microsoft Learn `noinline`.
  - `trading-system-examples.md`: cppreference (`<bit>`, `std::byteswap` support); GCC manual
    "Integer Overflow Builtins".
  - `boost-in-modern-code.md`: Boost release notes 1.81.0, 1.83.0, 1.84.0, 1.85.0, 1.86.0, 1.87.0,
    1.88.0, 1.89.0, 1.90.0, 1.91.0, 1.92.0; Boost 1.92.0 documentation (library list, Container
    non-standard containers, Lockfree introduction, Unordered introduction and compliance, Variant2,
    Variant never-empty design, Coroutine overview, Asio revision history, System, PFR);
    cppreference compiler-support tables for C++17, C++20, C++23 and C++26.
- Part of the fetching was done with WebFetch and, after its quota ran out mid-task, with `curl` and
  a local HTML-to-text conversion; the pages were read the same way.
- Examples were compiled and run through the Compiler Explorer API with the configurations of the
  earlier round-3 logs:

  | Name | Compiler | Flags |
  |---|---|---|
  | gcc | GCC 16.2 (libstdc++ 16) | `-std=c++NN -Wall -Wextra -Wpedantic -Werror -pthread -O2` |
  | clang | Clang 23.1 (Compiler Explorer pairs it with libstdc++ 15) | the same |
  | libcxx | Clang 23.1 (libc++ 23) | the same, `-stdlib=libc++` |
  | msvc | MSVC 19.51 | `/std:c++NN` (`c++latest` for C++23) `/W4 /WX /permissive- /EHsc /O2` |
  | gccsan | GCC 16.2 | `-O1 -g -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer` |
  | clangsan | Clang 23.1 | the same |
  | gcctsan, clangtsan | GCC 16.2, Clang 23.1 | `-O1 -g -fsanitize=thread` (the threaded example only) |

- The final pass extracted every block from the finished files in the kit and compiled it again, so
  what is published is what was compiled.

## 2. Examples: 28 published C++ blocks, all passing

| File | Blocks | Standards | Configurations |
|---|---|---|---|
| values-and-interfaces.md | 2 | C++20 | all six |
| api-abi-boundaries.md | 4 | C++17 | all six; the C header part also compiled as C11 with GCC 16.2 (`-std=c11 -Wall -Wextra -Wpedantic -Werror`) |
| error-strategy.md | 2 | C++17 | all six |
| patterns.md | 6 | C++17, C++20 | all six |
| functional-techniques.md | 5 | C++17, C++20, C++23 | all six; the `std::generator` branch runs where `__cpp_lib_generator` is defined (not libc++ 23) |
| refactoring-legacy.md | 3 | C++17, C++20 | all six |
| clean-code-vs-performance.md | 1 | C++20 | all six |
| low-latency-architecture.md | 1 | C++20 | all six plus gcctsan and clangtsan |
| trading-system-examples.md | 3 | C++20 | all six |
| boost-in-modern-code.md | 1 | C++20 | gcc, clang, libcxx, gccsan, clangsan with Boost 1.92.0; not MSVC (Compiler Explorer offers no Boost for MSVC: `boost/version.hpp` not found) |

Every block has `main` and exited with code 0 on every configuration that runs programs (MSVC builds
were also executed by Compiler Explorer).

Runs that back statements but are not published as examples:

- Assembly at `-O2`: template strategy against `std::function` (GCC); strong type against raw
  integer (GCC, MSVC); `final` devirtualisation in three call shapes (GCC, Clang, MSVC); virtual call
  per element against column arrays (GCC, Clang, MSVC); raw loop against `filter | transform`
  pipeline (GCC at `-O2` and `-O3`, Clang at `-O2`); the cold function's section placement (GCC,
  Clang); the function-local static guard (GCC); the `memcpy` load (GCC, Clang, MSVC).
- `sizeof` on three libraries: the message variant with and without a 256-byte alternative;
  `std::expected<int64_t, E>` for a one-byte enum, `std::error_code` and `std::string`;
  `std::error_code`.
- Counts: allocation calls on the copy path (GCC `-O0` 2, `-O1` 0, `-O2` 1; Clang with both
  libraries and MSVC 2); transform-before-filter calls; `filter | take(3)` inspections (7 of 7, and
  1,000,000 of 1,000,000 with three matches); `ranges::to` predicate evaluations (12, three
  libraries).
- Compile time: `-ftime-report` on GCC 16.2 for a loop (0.15 s), the loop with `<ranges>` included
  (0.35 s) and the pipeline (0.51 s); one run each on Compiler Explorer, reported as such.
- Diagnostics: a visitor missing one handler (fails on three compilers); PIMPL with an implicit
  destructor (fails on three compilers); `std::unordered_map<std::tuple<int,int>, int>` (fails on
  libstdc++ 16, libc++ 23 and MSVC 19.51 in C++26 mode); `boost::asio::io_service` and
  `io_context::work` against Boost 1.92.0 (not members); `make_work_guard` (compiles and runs).
- Crash: a 1,000,000-node `shared_ptr` list with the default destructor (`SIGSEGV` on GCC and Clang,
  AddressSanitizer `stack-overflow` on GCC).
- Feature probes on GCC 16.2, Clang 23.1 (both libraries) and MSVC 19.51 in C++26 mode:
  `<experimental/scope>`, `__cpp_lib_expected`, `__cpp_lib_optional`, `__cpp_lib_generator`,
  `__cpp_lib_ranges_to_container`, `__cpp_lib_move_only_function`, `__cpp_lib_flat_map`,
  `__cpp_lib_inplace_vector`, `__cpp_lib_span`, `__cpp_lib_function_ref`, `__cpp_contracts`.
- clang-tidy 24.0.0git (Compiler Explorer's trunk tool) with `-checks=-*,modernize-*` on a ten-line
  legacy file: 10 warnings, 3 of them `modernize-use-trailing-return-type`.
- *Clean C++*'s PIMPL'd `Customer`: `static_assert`s on three compilers that the class before the
  change is copyable and movable and after it is neither.

Not executed: `run-clang-tidy`, `compare.py`, `perf`, `nm`, `abidiff`; they are checked against their
documentation and marked "not executed here". No C++20 named-module example is published, because a
module needs a multi-file build that the compile service does not offer; the file says so.

## 3. Errors and dated statements found in the inputs

Books (read for topics; nothing copied):

- *Software Architecture with C++* (Ostrowski, Gaczkowski, Packt 2021):
  - Chapter 5, "Writing declarative code": the nested loop compares every pair of days while the
    `std::ranges::adjacent_find` version compares neighbours only, so the two "equivalent" snippets
    differ; both snippets have an extra closing parenthesis (`> 5);`, `return std::nullopt);`), and
    the text says they return the last stable day while both return the first index whose
    difference exceeds 5.
  - Chapter 5, "Writing modular C++": says that after `module;` "everything will be private in this
    module". `module;` begins the global module fragment, which may contain only preprocessing
    directives, and what it includes is attached to the global module (cppreference, Modules); the
    private module fragment is `module :private;`. The partition example
    `export template<typename T> foo() {}` has no return type.
  - Chapter 6, "Using factory methods" and "Using factory functions": `fromRgba(char r, char b,
    char g, char a)` and `makePixelFromRgba(char r, char b, char g, char a)` take blue before green
    although the name says RGBA, the very mistake the pattern is presented as preventing.
  - Chapter 6, "Using factory classes": the `open` function tests `name == ".html"` with an
    undeclared `name`; `DocumentOpener` keys its map by `std::string_view`, which dangles for keys
    that did not come from string literals; and it suggests `function_ref` for stored openers,
    although a function reference owns nothing and must not be stored (`patterns.md`, section 5, uses
    owned keys).
  - Chapter 6: the variant state machine is called "much more performant than dynamic
    polymorphism-based ones" with no measurement; type erasure is said to make `std::function` and
    `std::any` "bad to use in performance-oriented use cases" because it needs pointers and virtual
    dispatch, which ignores the in-place storage of small callables. The skill states measured costs
    instead.
- *Clean C++* (Roth, Apress 2017):
  - Chapter 9, PIMPL: the `Customer` class gains a user-declared destructor and a `std::unique_ptr`
    member, so it is no longer copyable or movable (checked with `static_assert` on three
    compilers), while the original was copyable; the text does not mention it, nor the allocation
    and indirection costs.
  - Chapter 9, Observer: the subject owns its observers through `std::shared_ptr` (closed views stay
    alive), `notifyAllObservers` iterates the vector while an `update()` could call `removeObserver`
    (iterator invalidation, not discussed), and `addObserver` takes a non-`const` reference to the
    `shared_ptr`, rejecting temporaries.
  - Chapter 3, "Be Careful with Optimizations": quotes the first half of Knuth's sentence only; the
    paper continues with the critical 3 percent identified by measurement (page 268).
  - Chapter 4, "But the Call Time Overhead!": argues from the instructions per second of a 2011
    processor that a call costs a few nanoseconds, without a primary source and without the main
    cost of a call that is not inlined: the optimisations it prevents. `clean-code-vs-performance.md`
    gives the conditions under which small functions cost nothing.
- *Clean Code in C++* (Alheraki, December 2025):
  - Rule 2 presents `using Port = std::uint16_t;` as making invalid states unrepresentable; an alias
    creates no new type, and `-1` converts silently to 65535.
  - Chapter 2 says `std::span<T>` "communicates a non-owning, bounds-checked view"; `operator[]` is
    not checked by the standard, and `at()` exists only from the C++26 draft (cppreference).
  - Rule 21's "correct practice" makes a member `private` and calls it "hidden behind PIMPL"; a
    private member is still part of the layout, so changing it is still an ABI break.
  - Rule 23's "bad example" claims a local `int` may dangle across `co_await`; local variables whose
    lifetime spans a suspension point live in the coroutine state (cppreference, Coroutines). The
    real hazards, reference parameters and lambda captures, are not mentioned; the `shared_ptr`
    "fix" adds an allocation for nothing.
  - Rule 4 says shared mutable state without locking is undefined behaviour; only a data race is,
    and atomic operations need no lock.
  - Chapter 9 gives cycle counts (misprediction, cache miss) without source or hardware.
- *Refactoring with C++* (Danilov, Packt 2024), chapter 8, C wrapper: `new (std::nothrow)` is
  presented as keeping exceptions out of the C interface, but it only makes the allocation
  non-throwing; the `MessageSender` constructor (a `std::string` copy and stream output) can still
  throw through an `extern "C"` function. The handle is `void*`, so handles of different types are
  interchangeable; the file names do not match the includes (`MessageSender.h` versus `.hpp`,
  `MessageSenderC.h` versus `MessageSender.h`); `uint8_t` and `size_t` are used without their
  headers; and the destroy function asserts on null instead of accepting it like `free`.
  `api-abi-boundaries.md`, section 5, shows the corrected design.
- *Functional Programming Using Modern C++* (Alheraki, January 2025), chapter 14:
  - `memoize` declares `std::unordered_map<std::tuple<Args...>, Result>`, which does not compile:
    `std::hash` has no `std::tuple` specialisation in libstdc++ 16, libc++ 23 or MSVC 19.51, even in
    C++26 mode. The lambda also captures the cache by copy, so copies of the memoised function do
    not share it.
  - `return std::move(data);` for a by-value parameter is redundant: a by-value parameter is moved on
    return without it (the kit's F.48 rule).
  - `PersistentList` uses the default destructor, which recurses once per node; a 1,000,000-node list
    crashed with a stack overflow on GCC 16.2 and Clang 23.1. The skill gives an iterative destructor.
- *Modern C++ Design* (Alexandrescu, 2001), chapter 6: the dead-reference listing declares
  `Singleton& Instance()` as a non-static member and returns `pInstance_`, a pointer, where a
  reference is required; section 6.9 recommends at least a `volatile` pointer for double-checked
  locking. `volatile` gives no ordering between threads, and under the C++11 memory model the
  unsynchronised read is a data race; the skill gives the function-local static, `std::call_once` or
  an atomic with acquire and release. (Dated rather than wrong: the book predates C++11.)
- *Learning Boost C++ Libraries* (Mukherjee, Packt 2015): its Asio chapter uses `io_service` and
  `io_service::work`, removed in Asio 1.33.0 (Boost 1.87; compile failures confirmed with Boost
  1.92.0), and its concurrency chapter uses Boost.Coroutine, which its documentation now marks
  deprecated in favour of Coroutine2.
- *Introduction to C++ for Financial Engineers* (Duffy, Wiley 2006), chapter 8: `PayoffStrategy` is a
  polymorphic base without a virtual destructor (C.35); `Payoff` stores a pointer to a strategy
  passed by reference, tying its validity to an object the caller owns; and the strategy version is
  called more efficient than the inheritance version although it adds an indirection and keeps the
  virtual call.
- *Effective Modern C++* (Meyers, 2015), Item 22: correct; the incomplete-type error it explains was
  reproduced on GCC 16.2, Clang 23.1 and MSVC 19.51.

Compiler behaviour found while compiling (recorded because it is easy to repeat):

- Capturing a structured binding in a lambda is valid only from C++20. In C++17 mode Clang 23.1
  rejects it under `-Werror` (`-Wc++20-extensions`); GCC 16.2 accepted it with
  `-Wall -Wextra -Wpedantic` and no diagnostic. The published example avoids the construct and says
  why.
- Reopening an inline namespace without `inline` is diagnosed by Clang 23.1
  (`-Winline-namespace-reopened-noninline`) and accepted silently by GCC 16.2 and MSVC 19.51.
- GCC 16.2 merges or removes `std::allocator` calls to a replaced `operator new` under optimisation
  (permitted by the "unspecified when and how" wording of `allocator::allocate` and by [expr.new]),
  so a counting `operator new` reports different numbers at `-O0`, `-O1` and `-O2`.

Errors caught in this skill's own drafts before publication: the `take(3)` example first asserted 5
inspections (the loop's final increment searches for a fourth match: 7); the lazy example first
built its vector from an iterator pair, which does not compile for a non-common range; a comment
first said `final` devirtualises calls made through the base interface (the assembly shows it does
not on Clang and MSVC, and GCC only speculates); the clang-tidy warning count was first given as 4
trailing-return-type rewrites (3); `modernize-use-std-format` was first described as converting
`printf` (it converts `absl::StrFormat` by default).

## 4. Left open

Nothing is marked "unconfirmed" in the skill. Points the maintainer may want to know:

- The release dates of Boost 1.91.0 and 1.92.0 could not be read from the release pages; the skill
  says only "the current release on 2026-11-30" for 1.92.0.
- Seastar has no numbered GitHub releases (the networking skill already says projects pin a
  commit); this skill names it only by reference to that skill.

## 5. For the coordinator

- `cpp-memory-allocators/references/allocation-cost-and-detection.md` publishes exact allocation
  counts measured with a counting `operator new` and does not state the optimisation level or warn
  that GCC may remove or merge allocator calls under optimisation (seen here: 2, 0 and 1 calls at
  `-O0`, `-O1` and `-O2` for the same copy). Its owner may want to state the flags its table used and
  add the caveat; this skill's `functional-techniques.md`, section 1, explains it.
- No change is needed in `THIRD-PARTY-NOTICES.md` (no skill-pack content; books are listed in the
  skill's `NOTICE.md`), and no `eng/check-kit.sh` exception is needed.
- The skill names the C++ data-and-messaging skill in prose only, as instructed; once that skill is
  finished, a path reference can replace the prose in `SKILL.md` and
  `references/trading-system-examples.md`.

## Final revision (2026-11-30)

A second, independent pass over `SKILL.md`, `NOTICE.md` and the ten reference files, read start to
end, against `REVISE.md`, `FACTS.md` and the kit's rules.

### Changes

| File and place | Was | Is now | Source |
|---|---|---|---|
| `boost-in-modern-code.md`, example | `assert(q.push(...))`, `assert(q.pop(out) && ...)`: with `NDEBUG` the push and the pop were compiled out | the calls run outside `assert`; a full or empty queue returns 1 | `.claude/rules/error-handling.md` ("Assertions are compiled out when `NDEBUG` is defined") |
| `api-abi-boundaries.md`, C facade client | `assert(fh_open(...) == FH_OK ...)`, `assert(fh_send(...) == ...)` | every status is checked with `if` in every build; the results are printed and decide the exit status | the same rule |
| `error-strategy.md`, `noexcept` growth example | `assert(copies_during_growth<Risky>() > 0)`: the whole experiment vanished under `NDEBUG` | the experiment runs outside `assert`, prints both counts and sets the exit status | the same rule |
| `patterns.md`, factory example | `factory.add(...)`, `v->connect()` and `factory.make("fix", ...)` inside `assert` | registration and connection checked with `if`; `make` called before the `assert` | the same rule |
| `refactoring-legacy.md`, strangler example | `router.mid(...)`, which runs the shadow comparison and counts mismatches, inside `assert` | the calls run first; results printed; exit status from the three values; unused `<cassert>` removed | the same rule |
| `trading-system-examples.md`, order book | `book.set(...)` (writes the book) inside `assert`; `book.best_bid()->price` dereferenced an `optional` without a check | `set` called outside `assert` with `if`; reads through `value_or(Level{})` | error-handling rule; "DON'T dereference a `std::optional` ... without checking it" |
| `trading-system-examples.md`, risk check | twelve `risk.check(...)` calls (they reserve exposure and count the rate window) inside `assert` | a small `expect` lambda calls `check` in every build and counts wrong verdicts; exit status from the count; unused `<cassert>` removed | error-handling rule |
| `values-and-interfaces.md`, `LimitCheck` | a `const Positions&` data member | a `const Positions*` member (never null, set from the reference), text updated | `.claude/rules/coding-style.md` (C.12: no reference members in a type that is copied or moved) |
| `refactoring-legacy.md`, section 3 table | `modernize-use-to-underlying (C++23)` listed among clang-tidy 23.1's checks | removed: it is in the 24.0.0git list only; the note now says the 23.1.0 list has 49 `modernize-` checks and that 24.0.0git adds `modernize-use-if-consteval` and `modernize-use-to-underlying` | releases.llvm.org/23.1.0 clang-tidy check list (49 entries, no such page: HTTP 404 for `modernize/use-to-underlying.html`); clang.llvm.org/extra (24.0.0git) list |
| `boost-in-modern-code.md`, opening | "Boost 1.92.0 (the current release on 2026-11-30)" | adds "released 2026-08-12; 1.93.0 is in beta" (closes section 4's open item on release dates) | github.com/boostorg/boost releases (boost-1.92.0 of 12 August, boost-1.93.0.beta1 of 11 November; boost-1.91.0-1 of 23 April) |
| `SKILL.md`, opening | nothing on how the programs use `assert` | they are built with assertions on, no call with an effect is inside an `assert`, and `NDEBUG` builds do the same work | this pass (below) |
| `NOTICE.md` | "(and run, and run under sanitizers, on GCC and Clang)" | "(run on all three, and under sanitizers on GCC and Clang)": the MSVC builds were executed too | this pass (below) |

### Re-verified and found correct (no change)

- Boost 1.92.0 release notes: `mpsc_weak_queue` and `bounded_ticket_queue` added to Lockfree; Heap and
  Lockfree "last to support C++14"; no new libraries; Filesystem deprecations. Boost 1.91.0's only
  new library is Decimal. `static_vector` throws `bad_alloc` on overflow by default, and
  `std::flat_map` keeps keys and values in two containers (Boost 1.92 "Non-standard containers").
- cppreference C++23 table: `<flat_map>` libstdc++ 15, libc++ 20, MSVC 19.51; `std::expected` 12 / 16
  / 19.33; monadic `expected` 13 / 17 / 19.36; monadic `optional` 12 / 14 / 19.32; `std::generator`
  14 / none / 19.43; `move_only_function` 12 / none / 19.32; `<stacktrace>` 12 partial and 14 /
  none / 19.34. C++20 table: `jthread` libstdc++ 10, libc++ 20 (17 partial), MSVC 19.28; `std::format`
  13 / 17 / 19.29. C++26 table: contracts GCC 16 only; reflection GCC 16 (`-freflection`, GCC 16
  release notes); `std::inplace_vector` libstdc++ 16 only.
- Feature probes run today on four configurations: `<experimental/scope>` (libstdc++ only),
  `__cpp_lib_move_only_function` (absent on libc++ 23), `__cpp_lib_flat_map`, `__cpp_lib_generator`
  (absent on libc++ 23).
- Sizes on three libraries: `std::expected<int64_t, uint8_t>` 16, with `std::error_code` 24, with
  `std::string` 40 / 32 / 40; `std::error_code` 16; the message variant 32, and 264 with a 256-byte
  alternative. MSVC 19.51's `std::list` and `std::map` move constructors are not `noexcept`
  (`is_nothrow_move_constructible` 0; 1 on libstdc++ and libc++).
- Assembly, re-read today at `-O2` (`/O2`): strong-type and raw multiply are the same three
  instructions on GCC (`mov`, `imul`, `ret`) and MSVC (`imul`, `mov`, `ret`); the `final`
  devirtualisation table of `values-and-interfaces.md` on all three compilers (final: inlined;
  non-final: GCC speculative compare, Clang and MSVC `jmp` through the vtable); `total_columns`
  scalar on GCC and Clang, vectorised on MSVC, and `total_oo` speculative on GCC, indirect `call`
  on Clang and MSVC; the cold function in `.text.unlikely` (Clang: a `.text.unlikely.`-prefixed
  COMDAT section) with GCC's `(.cold)` caller fragment.
- Microsoft Learn C4251 ("almost always not the right choice", exporting member functions instead);
  CMake 4.5.1 `SOVERSION` ("A common convention ... SOVERSION matches the first component of
  VERSION"); Clang "Standard C++ Modules" (inconsistent macro definitions such as `NDEBUG` accepted;
  "BMIs cannot be shipped in an archive"); Boost.Signals2 thread-safety page (a slot may still run
  after a concurrent `disconnect`; slots connected during an invocation are not run in it;
  disconnected ones are skipped).
- clang-tidy 23.1 pages: `modernize-use-std-print` (C++23 by default, assumes correct format
  strings, `printf`/`absl::PrintF` and `fprintf`/`absl::FPrintF` by default),
  `modernize-loop-convert` (`MinConfidence` default `reasonable`, risky loops not converted),
  `modernize-pass-by-value` (constructors only).
- Google Benchmark v1.10.0 (14 October) and `docs/tools.md` (U test needs "no less than 9"
  repetitions, scipy); ApprovalTests.cpp v.10.14.0 (12 November); Fowler's "Strangler Fig" (22
  August 2024, seams and transitional architecture).
- `FACTS.md` items used here agree: `std::function` in-place limits, `move_only_function` absent
  from libc++ 23.1, the 15 / 22 / 15 small-string capacities, GCC's 2 / 0 / 1 allocation counts,
  `std::stacktrace` absent from libc++ 23.

### Compiled and run

- All 28 published blocks with the runner `final-rev-4/rr.js` (scratch): GCC 16.2, Clang 23.1
  (libstdc++), Clang 23.1 with libc++ and MSVC 19.51, warnings as errors, every program run,
  MSVC included (Compiler Explorer executes MSVC builds): 111 runs, 0 failures (the Boost example
  on GCC, Clang and libc++ with Boost 1.92; MSVC has no Boost there, `boost/lockfree/spsc_queue.hpp`
  not found, re-checked today).
- The changed blocks and the Boost example under AddressSanitizer with UndefinedBehaviorSanitizer
  (`-O1 -g -fno-sanitize-recover=all`) on GCC and Clang: 0 failures.
- `-DNDEBUG` (`/DNDEBUG`) at `-O2` on GCC, Clang and MSVC: every program compiles and exits with 0, so no checked behaviour depends on an `assert` any more. Several programs keep a variable that only an `assert` reads, so this run adds `-Wno-unused-variable -Wno-unused-but-set-variable` (`/wd4189 /wd4101`); the six changed programs (`api-abi-boundaries.md` 4, `error-strategy.md` 2, `patterns.md` 5, `refactoring-legacy.md` 3, `trading-system-examples.md` 1 and 3) and the Boost example also compile with the full warning set and `-DNDEBUG`, and run. `SKILL.md` now says the programs are built with assertions on and that none puts a call with an effect inside an `assert`.
- Assembly and probe programs listed above.

### Left open

Nothing is marked unconfirmed. Section 4's note on Boost release dates is closed (above). Section
5's note on naming the data-messaging skill by path is closed: `SKILL.md` and
`trading-system-examples.md` already use `.claude/skills/cpp-data-messaging/SKILL.md`.
