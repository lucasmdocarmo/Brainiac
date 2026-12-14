---
name: cpp-design-architecture
description: Software design and architecture in modern C++ for performance-driven and low-latency systems - value semantics first, strong types at no run-time cost, dependency inversion through concepts, abstract classes, type-erased values or function references chosen per seam, final and what devirtualisation really does on three compilers; API design rules, PIMPL and in-place PIMPL with their costs, ABI promises for shared libraries (visibility, export macros, sonames, inline-namespace versioning, C facades, ownership across DLL boundaries), C++20 module boundaries; error-strategy design per layer (exceptions, std::expected, std::error_code domains, noexcept and vector growth, builds without exceptions); design patterns as modern C++ writes them, each compiled with a performance note (strategy as a callable, visitor with std::variant, observer with its lifetime hazards solved, type erasure, factory with unique_ptr and explicit registration, RAII guards and rollback, singletons and the dead-reference problem); functional techniques and their measured cost (pure functions, immutability, persistent structures, optional and expected monadic operations in C++23, ranges pipelines' run and compile cost, lazy evaluation, std::generator, memoisation); refactoring legacy code safely (characterisation and differential tests, seams, clang-tidy modernize checks verified for clang-tidy 23.1, the strangler approach with shadow comparison, proving no performance regression); clean-code rules that survive performance work and the ones that conflict; low-latency service architecture (single-owner state, thread per core, pipelines with SPSC hand-offs, back-pressure policies, hot and cold path separation, deterministic replay, configuration without hot-path cost, mechanical sympathy); compiled trading-style examples (price-level order book, feed handler with sequence-gap handling, pre-trade risk check); and which Boost 1.92 libraries are still the right choice and which the standard superseded. Use when designing or reviewing a component, an interface, a library boundary or a service's threading and data flow; choosing between virtual, templates, variant and type erasure for a seam; deciding an error strategy; applying or questioning a design pattern; refactoring or modernising legacy C++; weighing a clean-code rule against a latency budget; or deciding whether to use a Boost library.
---

# Design and architecture in modern C++

Design decides most of a C++ system's performance before any function is optimised: which data is
owned by which thread, which interfaces are crossed per message, how failures travel, where the
binary boundaries are. This skill covers those decisions for code with latency budgets. Its
position: values before objects, compile-time seams before virtual ones on the hot path, one owner
per piece of mutable state, failures as values where they are frequent, and no design claim without
the generated code or a measurement behind it.

Every statement was checked on 2026-11-30 against primary sources (cppreference, the working draft
at eel.is, the C++ Core Guidelines, the GCC, Clang and clang-tidy 23.1 documentation, Microsoft
Learn, the CMake 4.5 documentation, the Boost 1.92.0 documentation and release notes, the Linux
man-pages, and the papers and articles named in each reference file's sources). Twenty-eight C++
examples are published. All were compiled with warnings as errors on GCC 16.2, Clang 23.1 (with
libstdc++ and with libc++) and MSVC 19.51, and run, also under AddressSanitizer and
UndefinedBehaviorSanitizer; the threaded example also ran under ThreadSanitizer. The one Boost
example was built on GCC and Clang only, because Compiler Explorer has no Boost for MSVC. The
programs check their results with `assert` and are meant to be built with assertions on; no call
with an effect sits inside an `assert`, so with `NDEBUG` they still do the same work (checked on the
three compilers). Assembly quoted was read on Compiler Explorer. Commands that need a local build or
a running system are marked "not executed here".

Find the repository's constraints first: the standard it builds with
(`.claude/rules/cpp/cpp-standard.md`), its error strategy (`.claude/rules/cpp/error-handling.md`), whether it
ships a shared library with an ABI promise, and which code is on the hot path
(`.claude/rules/cpp/hot-path.md`). Its own architecture and conventions win over the defaults here
(`.claude/rules/00-brainiac.md`).

## Reference files

| File | Read it for |
|---|---|
| `references/values-and-interfaces.md` | value types and identity types; strong types with the assembly that shows they cost nothing; the four port mechanisms (concept, abstract class, type-erased value, function reference) and when each fits; a domain port written once for compile-time and run-time implementations; what `final` devirtualises on GCC, Clang and MSVC and what it does not; the composition root as the lifetime root |
| `references/api-abi-boundaries.md` | API design rules (types, ownership, `[[nodiscard]]`, contracts, batching, no hidden allocation); PIMPL with the special-member rules and its cost; in-place PIMPL and the ABI it fixes; promising an ABI (visibility, `-fvisibility-inlines-hidden`, exceptions across shared objects, exporting functions on Windows, freeing memory in the allocating module, sonames, inline-namespace versions, interface versions); a C facade over C++; what C++20 modules hide and why they are not an ABI boundary |
| `references/error-strategy.md` | the mechanisms with their cost on success and on failure; sizes of `std::expected` results on three libraries; one strategy per layer and the translation points; a library error domain with `std::error_code`; failure on the hot path; `noexcept` and `std::vector` growth, measured; builds without exceptions |
| `references/patterns.md` | strategy as a constrained callable and as a stored `std::function`, with the assembly of each; visitor and state machines with `std::variant`, coverage checking and element size; observer with the five lifetime hazards and a design that closes them; type erasure as a value type; factory with `std::unique_ptr`, owned keys and explicit registration; RAII guards and rollback, the structured-binding capture trap, `<experimental/scope>` and Boost.Scope; command, template method, decorator and singletons in short |
| `references/functional-techniques.md` | pure functions and the measured cost of immutability (including why allocation counts differ by optimisation level); persistent structures and their recursive destruction; `std::optional` and `std::expected` monadic operations (C++23) with support versions; ranges pipelines: double evaluation, `filter` with `take`, `const` iteration, dangling views, `ranges::to`, generated code and compile time; lazy evaluation with views and `std::generator`; memoisation |
| `references/refactoring-legacy.md` | characterisation and differential tests, approval testing; seams (preprocessing, link, object, template) with their run-time cost; the `modernize-*` checks of clang-tidy 23.1 grouped, why never all of them, one check per change, documented limits of key checks, checks that protect a refactoring; the strangler approach with a shadow comparison; proving no performance regression |
| `references/clean-code-vs-performance.md` | what Knuth's 1974 sentence actually says; rules that cost nothing; rules that conflict (small functions, polymorphism over conditionals, per-object encapsulation, DRY, layers, exceptions, immutability, logging) with the resolution; a measured comparison of a virtual call per element against data grouped by kind |
| `references/low-latency-architecture.md` | single-owner state, run to completion, pipeline and sharded shapes; a compiled pipeline with an SPSC hand-off, events and configuration in one stream, a cold reject path and a journal that replays to the same state hash; back-pressure policies; hot and cold separation with the assembly; deterministic replay rules; configuration in three tiers; mechanical sympathy and per-stage measurement |
| `references/trading-system-examples.md` | a market-by-price order book in flat arrays with an occupancy bitmap; a feed handler that decodes with `memcpy`, checks every length, arbitrates duplicates and stops on gaps; a pre-trade risk check with overflow-safe notional, reserved exposure and an injected clock; how to measure each |
| `references/boost-in-modern-code.md` | Boost 1.92 libraries that remain the right choice and the standard version that would replace each; libraries the standard superseded, with the version that has the replacement; Asio names removed in Boost 1.87; migrations that change semantics; Boost on a hot path |

Related kit content, which this skill extends and does not repeat: the baseline chapters
`.claude/skills/advanced-cpp-engineering/references/design-patterns.md`,
`architecture-patterns.md` and `concurrency-architecture.md` in the same folder; template mechanics,
static dispatch, the `std::visit` cost model and type-erasure internals in
`.claude/skills/cpp-templates-generic-programming/SKILL.md`; the table of ABI-breaking changes, the
libstdc++ dual ABI and calling conventions in
`.claude/skills/cpp-computer-architecture/references/abi-and-calling-conventions.md`; queues,
memory orders and reclamation in `.claude/skills/cpp-lock-free-concurrency/SKILL.md`; allocation
detection in `.claude/skills/cpp-memory-allocators/SKILL.md`; event loops, Asio and Seastar in
`.claude/skills/cpp-low-latency-networking/SKILL.md`; measurement method and latency histograms in
`.claude/skills/cpp-profiling-observability/SKILL.md`; tests and frameworks in
`.claude/skills/cpp-testing/SKILL.md`; idioms per standard in
`.claude/skills/cpp-modern-idioms/SKILL.md`; the Core Guidelines rules in
`.claude/skills/cpp-coding-standards/SKILL.md`; the review procedure in
`.claude/skills/code-reviewer-cpp/SKILL.md`. Wire formats and messaging systems are in
`.claude/skills/cpp-data-messaging/SKILL.md`.

## 1. Choosing a design

| Need | First choice | Standard | What it costs |
|---|---|---|---|
| data passed around, stored, compared | a value type with the rule of zero; strong types for units and identifiers | C++11 (C++20 for defaulted `<=>`) | copies of large values; pass by `const&` or move |
| a dependency chosen at build time, called on the hot path | a concept-constrained template parameter | C++20 (`enable_if` before) | one instantiation per implementation; code in headers |
| a dependency chosen at run time, or behind a binary boundary | an abstract class, held by the concrete type where the caller is hot (`final`) | C++98 | an indirect call unless the static type is the final class |
| a stored callback or strategy chosen from configuration | `std::function` / `std::move_only_function` (C++23, not in libc++ 23.1), chosen once per batch | C++11 / C++23 | an indirect call; may allocate when assigned |
| a closed set of message or state types | `std::variant` and an overload set or a `switch` on `index()` | C++17 | every element is as large as the largest alternative |
| notification to many listeners | a signal with RAII connection tokens, single-threaded; a queue to other threads | C++17 (the example) | an indirect call per slot; allocation at connect |
| a polymorphic object built from configuration | a factory returning `std::unique_ptr<Base>`, registered in `main` | C++14 | an allocation at creation (cold) |
| expected, frequent failure on the hot path | a small error enum, `std::expected<T, Enum>`, or a status code | C++23 / C++11 | one branch per check; result size |
| rare failure far from its handler | an exception | C++98 | none until thrown; then unbounded |
| a stable binary interface for other people's binaries | a C facade, or PIMPL plus exported functions, hidden visibility, a soname | C / C++11 | no inlining across the boundary; an allocation per PIMPL object |
| faster builds for a heavy header | PIMPL, forward declarations, modules where the toolchain has them | C++11 / C++20 | an indirection per call (PIMPL); toolchain constraints (modules) |
| several threads on one data flow | single-owner stages joined by bounded SPSC queues, configuration as events | C++11 | a cache-line transfer per hand-off; a core per busy-polling stage |
| reproducing a production run exactly | a deterministic engine fed by a journal of consumed events | any | a copy per event into the journal |
| replacing a legacy component | characterisation tests, a seam, a strangler router with a shadow phase | any | the shadow phase runs both implementations |

## 2. What design choices cost on a hot path, and how to see it

| Cost | Design source | See it with |
|---|---|---|
| indirect call, lost inlining and vectorisation | virtual interfaces crossed per element; `std::function` in a loop; a call into a shared library | the assembly of the hot function (`call` through a register or memory); `perf stat -e branches,branch-misses` |
| allocation | PIMPL objects created per message; a factory per message; `std::function` assignment; immutable containers copied per update; coroutine frames | a counting `operator new` asserting zero, built with production flags |
| cache misses | one heap object per entity; fields the loop does not read; variants with one large alternative; a persistent structure | `perf stat -d`; `sizeof` of the hot types |
| cross-core cache traffic | shared mutable state; queue indices; a reference count copied per message | `perf c2c record` / `perf c2c report` |
| unbounded waits | a mutex, a system call or a log write on the hot thread; exceptions thrown in normal flow | `perf trace -s`, `strace -c`, off-CPU profiles |
| repeated work | a transform before a filter; `filter` followed by `take` on a large source; materialising a pipeline with `ranges::to` | a counter in a test; the assembly |
| build time and code size | templates everywhere a seam was needed; heavy headers; many strategy instantiations | `-ftime-trace`, `-ftime-report`, `nm --size-sort`, `bloaty` |

Report latency as p50, p99, p99.9, p99.99 and the maximum from an open-loop load or with
coordinated-omission correction, never as a mean (`.claude/rules/cpp/hot-path.md`). Commands in this
table were checked against their manuals and are not executed here.

## 3. Rules

### Values and interfaces

- **Data is a value; identity objects delete their copies.** Polymorphic bases keep copy and move
  non-public (C.67).
- **Wrap primitives that mean different things in strong types**, and `static_assert` that each
  wrapper stays trivially copyable and the size of what it wraps.
- **A virtual interface needs a run-time reason.** With one production implementation, use a
  concept or the concrete type; a test fake satisfies a concept without inheritance.
- **Keep run-time ports coarse**: cross them per batch, not per element.
- **Mark leaf implementations `final` and let hot callers hold the concrete type**; `final` does
  nothing for a call made through a base reference.
- **Build the object graph in one place**; declaration order there is the lifetime order.

### Boundaries and ABI

- **Ownership, failure and units are in the signature**; flags are enumerations, not `bool`.
- **No per-call allocation behind an interface used in loops**; accept output buffers.
- **PIMPL: declare the destructor and moves in the header, define them after `Impl`, and decide what
  a moved-from object allows.** Keep PIMPL types off the per-message path.
- **Promise an ABI only on purpose.** Then: hidden visibility and an export macro, no exceptions or
  standard-library types across the boundary, create and destroy in the same module, an inline
  namespace or a new interface for layout changes, a soname bumped on breaks, an ABI comparison in CI.
- **A C facade catches everything in every entry point** and uses a named opaque handle type.
- **Put binary boundaries where calls are rare**; the per-message loop stays on one side.

### Errors

- **One strategy per layer, written down, translated in exactly one adapter per boundary.**
- **On the hot path, failures are small values** (an enumeration, `std::expected` with a small error
  type), counted, and formatted later on a cold path.
- **Every hand-written move constructor is `noexcept`**; check with
  `std::is_nothrow_move_constructible` where the type lives in a vector.
- **Thread entry functions and C entry points catch everything.**

### Patterns

- **Strategy: a template parameter on the hot path; a stored callable only where it is chosen at run
  time, selected once per batch.**
- **Visitor: name every alternative in the overload set**; a catch-all disables the coverage check.
- **Observer: solve the lifetimes** (RAII tokens, weak state, deferred removal during emission); do
  not call observers on other threads, send them events.
- **Factory: owned keys, explicit registration in `main`**, `std::unique_ptr` for polymorphic
  results.
- **Guards: the exit action is `noexcept`**; below C++20, do not capture structured bindings.
- **No new singletons**; replace existing ones by parameters with defaults, moved outward step by
  step.

### Functional techniques

- **Pure interfaces, in-place implementations**: take by value so callers can move; mutate in place
  inside hot loops.
- **Long linked structures need an iterative destructor.**
- **Chain fallible steps with `and_then`/`transform` where C++23 is available**; keep the error type
  small.
- **In pipelines: filter before transform; never `filter | take(n)` over an unbounded source; no
  side effects in predicates; compare the hot pipeline's assembly with a loop.**
- **Generators allocate frames unless elided**; create them off the hot path.

### Refactoring

- **Pin behaviour before changing it**, including odd behaviour; keep the old code for a
  differential test until the switch.
- **Prefer template seams on the hot path**, object seams where the choice is made at run time anyway.
- **One clang-tidy check per change**, never `modernize-*` as a group; read each check's limits.
- **Replace components through a strangler router with a shadow phase off the hot path.**
- **Measure a baseline before the first change** and compare on the same machine, flags and input.

### Architecture

- **Every piece of mutable hot-path state has one owning thread.**
- **Every queue is bounded and has a written full policy** (wait, drop and count, conflate, shed by
  age).
- **Error and logging paths are out of line and cold**; hot and cold fields live apart.
- **The engine is a deterministic function of a journal of consumed events**, with an injected clock
  and a replay test comparing state hashes.
- **Configuration that changes at run time arrives as an event** in the owning thread's stream.

### Boost

- **Keep Boost for what the standard lacks** (Asio, Container's fixed and small vectors, open-address
  maps, Lockfree, Intrusive, Multi-Index, Interprocess); move absorbed utilities to the standard when
  the repository's standard has them; test migrations whose semantics differ.

## 4. Review checklist for a design

- [ ] Which mutable state is on the hot path, who owns each piece, and how does data cross threads?
- [ ] Is every queue bounded, with a named full policy and a depth metric?
- [ ] Which interfaces are crossed per message? Is each crossing a direct call in the assembly, or
      justified as virtual or type-erased with a run-time reason?
- [ ] Are units and identifiers strong types? Can any call swap arguments and still compile?
- [ ] Is the error strategy written per layer, with one translation point per boundary and no
      exceptions or strings on the hot path?
- [ ] Do PIMPL classes, factories, `std::function` assignments or generators run per message?
- [ ] For a shared library: is an ABI promised, and if so are visibility, ownership across the
      boundary, versioning and an ABI check in place?
- [ ] For an observer or callback: what happens if either side is destroyed first, or a callback
      subscribes or unsubscribes during notification?
- [ ] Can the engine's run be replayed from a journal to the same state, and is that tested?
- [ ] For a refactoring: were characterisation tests and a performance baseline in place before the
      first change, and is each step a single kind of change?
- [ ] Are latency results percentiles up to p99.99 and the maximum, from the same machine, flags and
      input before and after?

## 5. Tools named by this skill

Compilers: GCC 16.2, Clang 23.1, MSVC 19.51; compiler options and attributes `-fvisibility=hidden`,
`-fvisibility-inlines-hidden`, `-fno-semantic-interposition`, `-ftime-report`, `-ftime-trace`,
`[[gnu::cold]]`, `[[gnu::noinline]]`, `[[gnu::always_inline]]`, `[[gnu::flatten]]`,
`__declspec(noinline)`, `__declspec(dllexport)`, `__builtin_mul_overflow`. Static analysis:
clang-tidy 23.1 (`modernize-*`, `bugprone-use-after-move`, `performance-*`,
`cppcoreguidelines-special-member-functions`, `bugprone-exception-escape`) and `run-clang-tidy`.
Build: CMake 4.5 (`generate_export_header`, `CXX_VISIBILITY_PRESET`, `VISIBILITY_INLINES_HIDDEN`,
`SOVERSION`). ABI: `abidiff` (libabigail), `nm -D`. Testing and measurement: ApprovalTests.cpp
v.10.14.0, Google Benchmark v1.10.0 with `compare.py`, HdrHistogram, `perf stat`, `perf c2c`,
`perf trace`, `bloaty`, `rr`. Sanitizers: AddressSanitizer, UndefinedBehaviorSanitizer,
ThreadSanitizer. Libraries: Boost 1.92.0 (Asio, Container, Unordered, Lockfree, Intrusive,
Multi-Index, Signals2, Scope, Variant2, Outcome, LEAF, PFR, Describe, Mp11 and the others listed in
`references/boost-in-modern-code.md`); Seastar is covered in the networking skill.
