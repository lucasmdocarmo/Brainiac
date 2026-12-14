---
name: cpp-templates-generic-programming
description: Templates and generic programming in C++11 to the C++26 draft for zero-overhead, latency-critical code - template argument deduction, auto and decltype(auto), forwarding references and perfect forwarding with its failure cases, variadic templates, fold expressions and their nesting limits, pack indexing (C++26 draft), class template argument deduction and deduction guides, auto and class-type non-type template parameters; two-phase lookup, dependent names, ADL, hidden friends and customisation points (CPOs, the status of tag_invoke, member customisation in std::execution); SFINAE, enable_if, void_t detection, concepts and requires with subsumption, ordering and diagnostics; constexpr per standard, consteval, if consteval, type lists and compile-time computation, memoisation, and the C++26 draft's reflection with its real compiler support; CRTP and its replacement by deducing this, policy-based design, tag dispatch, static against virtual dispatch, the measured cost model of std::variant and std::visit on three standard libraries, expression templates; hand-written type erasure (function references, in-place callables with a manual vtable) and std::function, std::move_only_function, std::copyable_function and std::function_ref; instantiation depth, compile-time measurement (-ftime-trace, -ftime-report, ClangBuildAnalyzer, vcperf), code bloat and error-message quality; ODR, specialisation and dangling-reference pitfalls. Every example compiled on GCC 16.2, Clang 23.1 and MSVC 19.51 with the assembly that shows the zero-overhead claims. Use when writing or reviewing a template, choosing between templates, variant, virtual and type erasure on a hot path, constraining an interface, building compile-time tables or type-driven dispatch, reducing build time or code size of generic code, or deciding whether a C++23 or C++26 template feature is usable with the repository's toolchain.
---

# Templates and generic programming

Templates are how C++ gets abstraction without run-time cost: the compiler generates code for the
concrete types, so a generic call can be a direct, inlined call. This skill covers the language rules
that decide what code a template produces, the techniques that keep generic designs as fast as
hand-written code, and what they cost in compile time, code size and clarity. Its position: on a hot
path, prefer static dispatch and prove it in the assembly; everywhere, constrain templates so errors
appear at the call; and count instantiations like any other resource.

Every statement was checked on 2026-11-30 against primary sources (cppreference, the working draft at
eel.is, the GCC 16.2 and Clang 23.1 manuals and status pages, Microsoft Learn, the papers and trip
reports that define the C++26 draft's content, and the documentation of the tools named); each
reference file lists its sources. Thirty C++ examples are published. All were compiled with warnings
as errors on GCC 16.2, Clang 23.1 (with libstdc++ and with libc++) and MSVC 19.51, run on GCC and
Clang, and run again under AddressSanitizer and UndefinedBehaviorSanitizer; features of the C++26
draft are guarded by their feature-test macros, with a fallback that the other compilers build. Assembly
and diagnostics quoted were produced on Compiler Explorer. Build-measurement commands that need a
local build are marked "not executed here".

Find the standard the target builds with first (`.claude/rules/cpp/cpp-standard.md`,
`.claude/skills/cpp-standards/SKILL.md`) and write the idiom of that standard: concepts in C++20 code,
`enable_if` below it. C++23 is the current published standard; C++26 is a draft, and its features
(reflection, pack indexing, `std::function_ref`, `std::copyable_function`) are used only where the
repository already builds as C++26, behind feature-test macros.

## Reference files

| File | Read it for |
|---|---|
| `references/deduction-forwarding-variadics.md` | what `T`, `T&` and `T&&` deduce, non-deduced contexts and `std::type_identity`, `decltype(auto)`; perfect forwarding, constraining forwarding constructors, arguments that do not forward; packs, the four fold forms and their empty-pack rules, evaluation order; pack indexing (C++26 draft) with a fallback; CTAD, deduction guides, aggregate and alias CTAD; `auto` and class-type non-type template parameters, structural types |
| `references/lookup-and-customisation.md` | two-phase lookup with MSVC's `/permissive-` and `/Zc:twoPhase-`; `typename`, `template`, `this->` and the C++20 relaxation; ADL and associated namespaces; hidden friends; customisation mechanisms compared (traits, ADL and the two-step, CPOs, `tag_invoke`, member functions as in the C++26 draft's `std::execution`); a complete CPO with a poison pill; specialising in `std` |
| `references/constraints.md` | SFINAE and the immediate context; where to put `enable_if` and the redeclaration trap; `void_t` detection; concepts and the four kinds of requirement; constrained special members (conditionally trivial); subsumption and atomic-constraint identity with the ambiguities confirmed on three compilers; satisfaction that must not change; the diagnostics of unconstrained, SFINAE and concept versions compared |
| `references/compile-time-programming.md` | what a `constexpr` function may do in each standard and the feature-test values; `if consteval` (C++23) for one function with a compile-time path and an intrinsic run-time path, with the assembly; type lists, `index_of` without recursion, run-time identifier to compile-time type dispatch; what the compiler memoises; reflection in the C++26 draft: the seven papers, what is not included, support per compiler, a field-by-field serialiser and its assembly |
| `references/static-dispatch.md` | CRTP and deducing `this` with identical assembly, and when each fits; policy-based design with `[[no_unique_address]]` (and MSVC's `msvc::no_unique_address`); what *Modern C++ Design* built that the standard now provides; tag dispatch, `if constexpr` and concepts; static against dynamic polymorphism; the cost model of `std::variant` and `std::visit` measured on libstdc++, libc++ and the Microsoft STL; expression templates with the fused-loop assembly and their pitfalls |
| `references/type-erasure.md` | what erasure costs and how to see it; a C++17 non-owning function reference with its assembly; an owning, move-only, never-allocating callable with a manual vtable, proved with a counting `operator new`; `std::function`, `std::move_only_function`, `std::copyable_function` and `std::function_ref` compared, with measured sizes and in-place limits and the `nontype` to `constant_wrapper` change |
| `references/compile-cost-and-diagnostics.md` | where template compile time goes; instantiation-depth and constant-evaluation limits per compiler; why a fold over thousands of elements fails and a flat expansion does not; measuring with `-ftime-trace`, `-ftime-report`, ClangBuildAnalyzer and `vcperf`; keeping the hot path's code small; flags for readable diagnostics |
| `references/pitfalls.md` | ODR and `inline` (full specialisations, inline variables, internal-linkage helpers, mixed flags); dependent names and `static_assert(false)`; function template specialisation against overloading; overload-resolution surprises; dangling references in generic code with what ASan and `-Wdangling-reference` caught; code bloat |

Related kit content, which this skill extends and does not repeat: the baseline chapter
`.claude/skills/advanced-cpp-engineering/references/templates-and-compile-time.md` (name lookup,
overload resolution order, constraining, compile-time cost model) and the design-pattern trade-offs in
`.claude/skills/advanced-cpp-engineering/references/design-patterns.md`; instantiation cost,
`extern template`, identical-code folding and modules in
`.claude/skills/cpp-compilers-codegen/references/templates-modules-cross.md`; devirtualisation,
`constexpr`/`consteval`/`constinit` as code-generation tools in
`.claude/skills/cpp-compilers-codegen/references/source-level-codegen.md`; the measured in-place
buffer sizes of `std::function` and the hot-path dispatch checklist in
`.claude/skills/code-reviewer-cpp/references/hot-path-review.md`; per-standard feature tables with
compiler versions in `.claude/skills/cpp-standards/SKILL.md`; idioms in
`.claude/skills/cpp-modern-idioms/SKILL.md`; the Core Guidelines' template rules (T.*) in
`.claude/skills/cpp-coding-standards/SKILL.md`; caches and instruction fetch in
`.claude/skills/cpp-computer-architecture/SKILL.md`.

## 1. Choosing a technique

| Need | First choice | Standard | What it costs |
|---|---|---|---|
| the callee is known at compile time | a template parameter, constrained (`std::invocable`, a named concept) | C++20 (`enable_if` before) | one instantiation per callee type; code in headers |
| customise a base with derived behaviour, no virtual call | deducing `this`; CRTP before C++23 | C++23 / C++98 | the static type decides; no run-time substitution |
| a fixed, closed set of alternatives chosen per message | `std::variant` with `std::visit`, or a `switch` on `index()` | C++17 | adding an alternative recompiles users; dispatch shape depends on the library (`references/static-dispatch.md`, section 5) |
| a compile-time configuration of a component | policies as constrained template parameters held with `[[no_unique_address]]` | C++20 | every combination is a type; keep combinations few |
| a callback called only during the call | a function reference (`std::function_ref`, C++26 draft, or the C++17 one in `references/type-erasure.md`) | C++17 / C++26 draft | one indirect call; must not outlive the callable |
| a stored callback on a hot path | an in-place, move-only wrapper with a fixed capacity | C++20 (the example) | capacity is a limit; one indirect call |
| a stored callback off the hot path | `std::move_only_function` (C++23; not in libc++ 23.1) or `std::function` | C++23 / C++11 | possible allocation; one indirect call |
| an open set of types chosen at run time | `virtual`, `final` where possible | C++98 | indirect call unless devirtualised |
| run-time identifier to type | a fold over a type list, or a `switch` | C++17 / C++20 | compiler chooses compare chain or jump table |
| tables and checks at compile time | `consteval`, `constexpr` variables, `if consteval` for dual paths | C++20 / C++23 | compile time; per translation unit |
| code generated from a type's members | reflection (C++26 draft, GCC 16 with `-freflection` only), or a hand-written member list | C++26 draft | experimental; keep a fallback |

## 2. What costs time on a hot path, and how to see it

| Cost | Generic-code source | See it with |
|---|---|---|
| indirect call, no inlining | `virtual` through a base, `std::function`, function references, `std::visit` on a large variant in libstdc++ and libc++ | assembly (`call` or `jmp` through a register or memory); `perf stat -e branches,branch-misses` |
| allocation | an owning wrapper whose callable does not fit in place (`std::function` keeps in place only trivially copyable callables up to 16 bytes in libstdc++, callables up to 24 bytes in libc++ and 48 in the Microsoft STL); copies of such a wrapper | counting `operator new` in a test; heap profiler |
| instruction-cache and iTLB misses | many instantiations of the same algorithm on the hot path; expression trees; `always_inline` on large templates | `nm -C --size-sort -S`, `bloaty -d symbols`; `perf stat -e L1-icache-load-misses,iTLB-load-misses`; `perf stat --topdown` |
| a branch per element | dispatch inside the loop | move dispatch outside the loop (once per batch); assembly |
| extra passes over memory, temporaries | operators returning new objects per step | expression templates or explicit fused loops; assembly; `perf stat -d` |
| work that could have run in the compiler | run-time initialisation of tables, start-up guards | `consteval`/`constinit`; no `__cxa_guard_acquire` or `_GLOBAL__sub_I_` for it in the binary |

Report latency changes as p50, p99, p99.9, p99.99 and the maximum, from an open-loop load or with a
coordinated-omission correction (HdrHistogram), not as a mean: instruction-cache and predictor effects
of a dispatch or code-size change show in the tail first (`.claude/rules/cpp/hot-path.md`).

## 3. Rules

### Deduction and forwarding

- **`T&&` forwards only when `T` is deduced for this call.** `const T&&`, `T&&` in a member of a class
  template whose `T` is the class's, and constructor parameters seen by CTAD are rvalue references.
- **Forward once, last, with `std::forward<T>`; move rvalue references with `std::move`.**
- **Constrain every forwarding constructor** so it cannot be chosen to copy its own class.
- **Know what does not forward:** braced lists, `0`/`NULL` as a null pointer, overloaded function
  names, bit-fields, non-`inline` `static const` members without a definition.
- **Prefer `std::type_identity_t<T>` to explicit template arguments** to stop one parameter from
  being deduced.
- **Check what CTAD deduced** with a `static_assert` in a test; write a deduction guide where a
  constructor template hides the class's arguments; remember string literals deduce `const char*`.
- **Folds for small packs; flat expansions for large ones.** A fold over thousands of elements is a
  deeply nested expression (Clang 23.1 stops at 2048 by default).

### Lookup and customisation

- **Build with two-phase lookup everywhere** (`/permissive-` on MSVC, implied by `/std:c++20`).
- **Qualify calls you do not intend to customise** (`std::ranges::find`), and make every unqualified
  call in a template a deliberate customisation point.
- **Define operators and customisation overloads as hidden friends.**
- **Offer customisation through a CPO** that tries a member, then an ADL overload; do not invite
  users to specialise function templates; do not build new infrastructure on `tag_invoke`.

### Constraints

- **Constrain every template in an interface** with named concepts built from named concepts, so
  subsumption works and the diagnostic names the requirement.
- **Never repeat a raw trait expression in two overloads**: atomic constraints are compared by source
  location, so the overloads become ambiguous.
- **Declare customisations before any concept checks them**; a satisfaction result that changes is
  ill-formed with no diagnostic.
- **Below C++20, put `enable_if` in a non-type template parameter** (`std::enable_if_t<C, int> = 0`).

### Compile-time programming

- **`constexpr` permits, `consteval` and constant contexts force.** Initialise a `constexpr` or
  `constinit` variable to be sure a value is computed by the compiler.
- **Keep one test per `if consteval` function** that checks the compile-time and run-time branches
  agree.
- **Compute type-level results without recursion**: arrays of booleans and loops in `consteval`
  functions, folds, pack indexing where available.
- **Store expensive compile-time results in variables** (variable templates); function calls are not
  memoised by the standard.
- **Reflection is experimental**: GCC 16 with `-freflection` only; guard it and keep a fallback with a
  test that compares both.

### Dispatch and erasure

- **On a hot path, the call should be direct.** Read the assembly of the hot function after every
  change to a generic layer.
- **Prefer deducing `this` to CRTP in C++23 code; guard CRTP against the wrong derived type.**
- **Visit large variants with care**: libstdc++ and libc++ dispatch through a table of function
  pointers at 12 alternatives; a `switch` on `index()` keeps cases visible to the optimiser.
- **Function references are parameters**, never members, return values or container elements.
- **An owning callback on a hot path has a fixed in-place capacity checked at compile time**; it
  never allocates.
- **Expression templates: constrain the operators, hold temporaries by value, never store results
  with `auto`, and evaluate aliasing operations into a temporary.**

### Build cost and code size

- **Measure before optimising the build** (`-ftime-trace` with ClangBuildAnalyzer, `-ftime-report`,
  `vcperf /level3` and `/templates`); a few headers and instantiations usually dominate.
- **Keep templates thin over type-independent cores**, and normalise types at the boundary
  (`std::span`, `std::string_view`, one integer width).
- **Templates on the hot path are paid for by inlining**; an instance that is not inlined costs code
  size and buys nothing (`.claude/skills/cpp-compilers-codegen/SKILL.md`).

## 4. Review checklist for generic code

- [ ] Does every template in an interface have a constraint that names what it requires, and does a
      `static_assert(Concept<T>)` in a test cover the types meant to model it?
- [ ] Is any forwarding constructor or `T&&` overload unconstrained, so it can win over a copy
      constructor or a `const std::string&` overload?
- [ ] Is each argument forwarded at most once, and is nothing used after it is forwarded or moved?
- [ ] Does any function return a reference that may refer to a temporary argument (`std::max`
      pattern, `decltype(auto)` through a temporary), or does any class store a reference it was
      given?
- [ ] Is every full specialisation of a function template in a header `inline`, and does no template
      in a header use an internal-linkage helper?
- [ ] Is any function template specialised where an overload was meant?
- [ ] Is every unqualified call in a template either a deliberate customisation point or qualified?
- [ ] On the hot path: is each call direct in the assembly (no `call`/`jmp` through a register or
      memory), and does an owning callback avoid allocation by construction?
- [ ] For `std::variant`: how many alternatives, which library, and what did `std::visit` compile to?
- [ ] For C++23/C++26 features: is the feature-test macro checked with its value, is there a fallback,
      and does the repository's toolchain (including libc++, which lacks `std::move_only_function` in
      23.1) have it?
- [ ] Did compile time or binary size of the affected targets change, and by how much?
- [ ] Are latency results reported as percentiles up to p99.99 and the maximum, not a mean?

## 5. Tools named by this skill

Compilers: GCC 16.2, Clang/LLVM 23.1, MSVC 19.51, and in outline Compiler Explorer's experimental
`clang-p2996` branch and EDG 7.0 (reflection) builds. Compiler options: `-ftemplate-depth`,
`-ftemplate-backtrace-limit`, `-fconstexpr-depth`, `-fconstexpr-loop-limit`, `-fconstexpr-ops-limit`,
`-fconstexpr-steps`, `-fbracket-depth`, `-fconcepts-diagnostics-depth`,
`-fdiagnostics-show-template-tree`, `-fno-elide-type`, `-fno-diagnostics-show-nesting`,
`-ftime-trace`, `-ftime-report`, `-freflection`, `-Wdangling-reference`, `-Wctad-maybe-unsupported`,
MSVC `/permissive-` and `/Zc:twoPhase-`. Build analysis: ClangBuildAnalyzer, C++ Build Insights
(`vcperf`, Windows Performance Analyzer). Inspection: `nm`, `bloaty`, `perf stat`. Libraries named
for comparison: Eigen and Blaze (expression templates). Sanitizers: AddressSanitizer and
UndefinedBehaviorSanitizer for the dangling-reference cases.
