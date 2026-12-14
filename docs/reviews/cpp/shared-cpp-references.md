# Review log: shared C++ reference files

Reviewed 2026-11-25 and 2026-11-26. Scope: the reference files that `advanced-cpp-engineering`,
`code-reviewer-cpp` and `low-latency-hpc-engineering` share. Only the copies in
`kit/.claude/skills/advanced-cpp-engineering/references/` were edited; the other two skills still hold
the old text until the corrected files are copied over.

How claims were checked:

- Language and library rules: the working draft at eel.is/c++draft (generated 2026-08-23, so it is the
  C++26 draft; where a rule differs by standard the cppreference page for that feature was used for the
  history) and en.cppreference.com.
- Compiler and tool facts: the GCC 16.2 manual (gcc.gnu.org/onlinedocs/gcc-16.2.0), the libstdc++
  manual, clang.llvm.org/docs, libcxx.llvm.org, learn.microsoft.com, and each tool's own documentation.
- Code: every C++ block was compiled through the Compiler Explorer API on GCC 16.2 (`g162`),
  Clang 23.1.0 (`clang2310`) and MSVC 19.51 (`vcpp_v19_51_VS18_6_x64`) with
  `-std=c++NN -Wall -Wextra -Wpedantic -Werror -pthread` / `/std:c++NN /W4 /WX /permissive- /EHsc`.
  Programs with `main` were run on GCC and Clang (Compiler Explorer does not run MSVC output).
  Fragments were wrapped; the wrapper is described per file.

Status words used below: **full** = every checkable sentence was matched to a source or a compile/run;
**partial** = read line by line, the listed claims checked, the rest not individually sourced.

---

## 1. value-semantics-and-lifetime.md (full)

### Corrections

| # | Was | Now | Source |
|---|---|---|---|
| 1 | The `move_if_noexcept` rule "governs `std::vector::resize`, `insert`, and `std::swap` of containers" | Lists the `vector` operations that reallocate (`reserve`, `resize`, `push_back`/`emplace_back`, `insert`, `shrink_to_fit`); says container swap exchanges buffers and touches no element | https://eel.is/c++draft/vector.capacity , https://eel.is/c++draft/vector.modifiers , https://eel.is/c++draft/container.reqmts (swap: no element moves, 66.5/66.6) |
| 2 | Special-member table, row "any move op": move columns showed `-` | "**not generated**" for the other move operation, plus a sentence explaining how to read a column for the operation you declared; "(rules since C++11)" | https://eel.is/c++draft/class.copy.ctor#8 , https://eel.is/c++draft/depr.impldec |
| 3 | "adding a destructor ... turns a movable type into a copy-only type" (no caveat) | Adds: neither copyable nor movable when a member is not copyable; and that `std::is_move_constructible_v` stays true for a copy-only type | https://en.cppreference.com/w/cpp/types/is_move_constructible (Notes); compiled (`c_claims`) |
| 4 | NRVO: "Compilers do it when the local is a single, non-parameter, non-volatile object of exactly the return type" | States what the standard permits (non-volatile automatic object, not a parameter, same type ignoring cv) and that it is never required | https://eel.is/c++draft/class.copy.elision#1.1 |
| 5 | `return std::move(local)` (no diagnostic named) | Adds `-Wpessimizing-move` under `-Wall` on GCC 16.2 and Clang 23.1 | compiled (`g_return_move_warning`): both reject with `-Werror` |
| 6 | "C++20 (P1825) widened implicit move to cover `return` of a local by rvalue reference, conversion to a base, and `throw` of a local" | `throw` of a local was already an implicit move since C++11; P1825 added rvalue-reference variables, `throw` of a function parameter, and any constructor accepting the rvalue. Adds the C++23 change (P2266: operand is an xvalue, no second overload resolution) | https://en.cppreference.com/w/cpp/language/return (Automatic move), https://en.cppreference.com/w/cpp/language/throw (defect report table, P1825R0) |
| 7 | Implicit-lifetime types: "scalars, arrays, aggregates with trivial destructor and a trivial eligible constructor" | Scalars, arrays, aggregates whose destructor is not user-provided, classes with at least one trivial eligible constructor and a trivial non-deleted destructor; tagged C++20 (P0593); list of object-creating operations completed | https://eel.is/c++draft/class.prop#8 , https://eel.is/c++draft/intro.object , https://en.cppreference.com/w/cpp/named_req/ImplicitLifetimeType |
| 8 | `start_lifetime_as`: "the cast was always UB even where it worked" | Sentence removed (not provable as stated after P0593); library support added: libstdc++ 16 and MSVC 19.51 yes, Clang 23.1 no with libstdc++ or libc++ | compiled (`f_start_lifetime_bitcast_nua`, `sla.cpp`); https://en.cppreference.com/w/cpp/compiler_support/23 |
| 9 | `std::launder` is for objects whose old version "had `const` or reference members" | That was the C++17 rule. Since C++20 (RU007) such members do not matter; `launder` is needed for a `const` complete object, base-class subobjects, or a different type | https://eel.is/c++draft/basic.life#9 , https://en.cppreference.com/w/cpp/language/lifetime (storage reuse; RU007 note), https://en.cppreference.com/w/cpp/utility/launder |
| 10 | `bit_cast`: "`constexpr`-usable, compiles to nothing"; "`reinterpret_cast` between unrelated object types is a strict-aliasing violation"; union read "is legal in C" | `constexpr` limits stated; "compiles to nothing" removed (a code-generation claim with no source); the *access* is the violation and the char/byte exception is named; common-initial-sequence exception added | https://en.cppreference.com/w/cpp/numeric/bit_cast , https://eel.is/c++draft/class.union.general |
| 11 | A reference member initialized from a temporary in a member-init list "dangles the moment the constructor finishes" | That code is ill-formed (CWG 1696). Tested: Clang 23.1 error, GCC 16.2 warning only (`-Wextra`), MSVC 19.51 silent. The real dangling case is a constructor parameter stored in a reference member | https://eel.is/c++draft/class.base.init#8 ; compiled (`d_refmember_temporary`) |
| 12 | Range-`for` lifetime extension "(P2718 fixed the latter)" | Adds compiler versions: GCC 15, Clang 19, MSVC 19.51 | https://en.cppreference.com/w/cpp/compiler_support/23 ; ran (`e_rangefor_p2718`) on GCC 16.2 and Clang 23.1 |
| 13 | `[[no_unique_address]]` (no MSVC note) | MSVC 19.51 ignores the standard spelling silently; `[[msvc::no_unique_address]]` works | compiled (`nua.cpp`: `sizeof` static_asserts on MSVC 19.51) |
| 14 | "Padding bytes are uninitialized even after value-initialization of the members" | Zero-initialization of the whole object clears padding; member-wise initialization and later copies do not preserve it | https://eel.is/c++draft/dcl.init.general (zero-initialization: "padding bits are initialized to zero bits") |
| 15 | `hardware_destructive_interference_size`: "pin to 64 on x86-64 ..., 128 where adjacent-line prefetch or Apple Silicon is in play" | GCC derives the value from `-mtune` and warns with `-Winterference-size`; 64 measured for x86-64 on GCC 16.2; the 128 advice removed | https://gcc.gnu.org/onlinedocs/gcc-16.2.0/gcc/Warning-Options.html (`-Winterference-size`); ran (`hdi.cpp`) |
| 16 | Code block 1 (two `Buffer` members with no class around them) | Sentence added saying the two functions are members of a class `Buffer` with `data_`, `size_` and a `noexcept` `swap` | compiled and run wrapped in that class |

### Checked and found correct

Value-category table and the glvalue/rvalue composites; prvalue materialization and
`T x = T{T{}};` constructing one object with deleted copy and move (compiled); `std::move` and
`std::forward` as casts; reference collapsing; the definition of a forwarding reference; moved-from
`unique_ptr` null and `shared_ptr` empty (run); moved-from and self-move-assigned library objects
"valid but unspecified" ([lib.types.movedfrom]); vector growth copying a type whose move constructor is
not `noexcept` and moving one whose move is (run, 4 copies vs 4 moves); rows 1 to 3 of the
special-member table; rule of zero / five text; mandatory elision since C++17; implicit move of a
by-value parameter; lifetime begin/end; `start_lifetime_as` being C++23; lifetime extension not
passing through a function return; over-aligned `operator new` since C++17; `-Xclang
-fdump-record-layouts` (run on Clang 23.1, prints the layout).

### Removed as unverifiable

- "the cast was always UB even where it worked" (correction 8).
- "compiles to nothing" for `bit_cast` (correction 10).
- "128 where adjacent-line prefetch or Apple Silicon is in play" (correction 15).

### Left as written, not sourced

- "`std::string` and `std::vector` are not guaranteed empty [after a move] even though every
  implementation does that for the non-SSO case": the standard text gives no emptiness guarantee
  (checked), the statement about "every implementation" was not tested.

### Compile results

| Block | Standard | GCC 16.2 | Clang 23.1 | MSVC 19.51 |
|---|---|---|---|---|
| 1 `Buffer` move members (wrapped in a class, self-move test in `main`) | C++23 | ok, ran 0 | ok, ran 0 | ok |
| 2 deducing `this` `Widget::value` (with four `static_assert`s on the return type) | C++23 | ok, ran 0 | ok, ran 0 | ok |

Extra programs written to test claims (not in the file): `c_claims`, `e_rangefor_p2718`, `h_padding`
ok on all three; `d_refmember_temporary` and `g_return_move_warning` fail as the text now says;
`f_start_lifetime_bitcast_nua` ok on GCC and MSVC, fails on Clang (no `start_lifetime_as`).

---

## 2. exception-safety.md (full)

### Corrections

| # | Was | Now | Source |
|---|---|---|---|
| 1 | "single-element `vector::push_back`/`insert` is strong; multi-element `insert` is basic unless the copy/move is `noexcept`; `erase` is nothrow unless a comparison or copy throws; `swap` on standard containers is nothrow except where allocators differ; associative-container `insert` is strong" | `push_back`/`emplace_back` strong when `T` is copy-insertable or nothrow-movable; `vector::insert` elsewhere or of several elements only "no effects" for exceptions not thrown by `T`'s copy/move/assignment; `vector::erase` throws only from `T`'s assignment; `swap` does not throw (comparison-object and `std::array` exceptions named; unequal non-propagating allocators are undefined behaviour, not an exception); single-element insert on `list` and associative containers strong | https://eel.is/c++draft/vector.modifiers#2 , https://eel.is/c++draft/vector.modifiers#5 , https://eel.is/c++draft/container.reqmts (66.1 to 66.6), https://eel.is/c++draft/associative.reqmts.except , https://en.cppreference.com/w/cpp/container/array/swap |
| 2 | "A destructor that throws during stack unwinding terminates the process" | An exception leaving an implicitly `noexcept` destructor terminates whether or not unwinding is in progress; exception for `noexcept(false)` bases/members; the three compilers' warnings named | https://en.cppreference.com/w/cpp/language/noexcept_spec ; compiled (`g_destructor_throw_terminates`: `-Wterminate`, `-Wexceptions`, C4297) |
| 3 | `noexcept` violation: "the compiler is *not* required to unwind first" | "whether the stack is unwound first is implementation-defined" | https://eel.is/c++draft/except.terminate#2 ; ran (`f_noexcept_violation_terminates`, exit 134 on GCC and Clang) |
| 4 | First code block: `std::unique_ptr<FILE, decltype(&std::fclose)> f{std::fopen(p, "r"), &std::fclose};` | A `FileCloser` function object. The original failed on GCC 16.2 with `-Werror` (`-Wignored-attributes`), and forms a pointer to a standard library function, which [namespace.std] does not permit for non-addressable functions. Text now says the block is a fragment and what `ScopeGuard`/`rollback` are, and that MSVC `/W4 /WX` rejects `std::fopen` (C4996) | compiled (`a_original_four_forms` fails on GCC, `b_fixed_four_forms` ok on GCC and Clang); https://eel.is/c++draft/namespace.std#6 |
| 5 | "the C++98 singular `uncaught_exception()` was unusable inside nested destructors" | Says what the singular could not do, and that it was deprecated in C++17 and removed in C++20 | https://en.cppreference.com/w/cpp/error/uncaught_exception |
| 6 | `Transaction` example called an undeclared `rollback()` and had no include | `#include <exception>` and a private `void rollback() noexcept;` declaration added | compiled and run (`c_transaction`) |
| 7 | "`noexcept` on a constructor plus `std::vector` growth is the usual reason a type unexpectedly copies; see the previous file" | "A move constructor without `noexcept` plus `std::vector` growth ...; see `value-semantics-and-lifetime.md`" (the sentence said the opposite of what it meant, and "the previous file" has no meaning in a folder) | same sources as file 1, correction 1 |
| 8 | Copy-and-swap cost: "a move assignment that could have been a pointer steal now allocates for the copy case only" | Copy assignment always acquires fresh resources and cannot reuse the target's storage; move assignment pays one extra move construction | follows from the code shown; compiled and run (`d_copy_and_swap`) |
| 9 | "typically 1-10 µs per throw, plus a global mutex in some libstdc++ paths" | Removed; the text lists what a throw does and says to measure | no primary source reachable (WG21 P2544 could not be fetched) |
| 10 | "Exceptions cannot cross an ABI boundary (`dlopen`, `extern "C"`)" | Must not cross into code not built to unwind (C callers/callbacks, a different C++ runtime, exceptions disabled) | https://gcc.gnu.org/onlinedocs/gcc-16.2.0/gcc/Code-Gen-Options.html (`-fexceptions`: C code that must interoperate with C++ handlers needs it) |
| 11 | `-fno-exceptions`: "`throw` becomes `std::abort`, `try`/`catch` is a compile error, ... code size drops by the unwind tables. It does *not* make the non-throwing path faster in any way you will measure" | `throw` and `try`/`catch` are both compile errors on GCC 16.2 and Clang 23.1; library throwing paths end the program; landing pads and handler tables go; "measure" instead of the unsourced speed claim | compiled (`noexc.cpp`); https://gcc.gnu.org/onlinedocs/libstdc++/manual/using_exceptions.html |
| 12 | `-fno-rtti` "kills `dynamic_cast` and `typeid`, which many exception implementations and some libraries need" | Exception handling keeps working under `-fno-rtti` on GCC and Clang; only `typeid` and RTTI-needing `dynamic_cast` go; MSVC spelling `/GR-` | https://gcc.gnu.org/onlinedocs/gcc-16.2.0/gcc/C_002b_002b-Dialect-Options.html (`-fno-rtti`); ran (`rtti.cpp`); https://learn.microsoft.com/en-us/cpp/build/reference/gr-enable-run-time-type-information |
| 13 | Contracts: "build-time selectable evaluation semantic"; "something the optimizer and the caller can both see"; "check the toolchain actually supports it" | Draft status and the failed first ballot stated; semantic is implementation-defined; "optimizer" removed (the C++26 design has no assume semantic); support named: GCC 16 only | `.claude/skills/cpp-standards/references/cpp26.md` (verified status file) |
| 14 | "The Itanium model is zero-cost on the non-throwing path" | Says which platforms use it and that MSVC x64 is also table-based; "adds no instruction to the non-throwing path" | https://learn.microsoft.com/en-us/cpp/build/exception-handling-x64 |

### Checked and found correct

The four guarantees table; destructors implicitly `noexcept` since C++11; `noexcept` operator versus
specifier; `std::unique_lock` CTAD; `std::uncaught_exceptions()` being C++17; `std::out_ptr` being
C++23 (compiled and run on GCC and Clang, compiled on MSVC); a throwing constructor does not run the
destructor but destroys completed members, and a constructor function-try-block rethrows (run,
`e_ctor_throw_members_destroyed_and_function_try_block`); copy-and-swap operator (run); `operator new`
not returning null under `-fno-exceptions`.

### Removed as unverifiable

- "typically 1-10 µs per throw, plus a global mutex in some libstdc++ paths".
- "It does *not* make the non-throwing path faster in any way you will measure".

### For the maintainer

- The `Transaction` example rolls back only when an exception is in flight; an object that leaves
  scope without `commit()` and without an exception does nothing (run-verified). That is what the text
  describes, so it was kept, but many readers will expect rollback on every non-committed exit.

### Compile results

| Block | Standard | GCC 16.2 | Clang 23.1 | MSVC 19.51 |
|---|---|---|---|---|
| 1 four RAII forms (wrapped in a function template with a `ScopeGuard` and a mutex) | C++20 | ok, ran 0 | ok, ran 0 | fails only on C4996 for `std::fopen`, as the text says |
| 2 `Transaction` (with `rollback` defined, three scenarios in `main`) | C++20 | ok, ran 0 | ok, ran 0 | ok |
| 3 copy-and-swap `operator=` (inside a `Widget` class) | C++20 | ok, ran 0 | ok, ran 0 | ok |

---

## 3. templates-and-compile-time.md (full for language rules; cost-model section partial)

### Corrections

| # | Was | Now | Source |
|---|---|---|---|
| 1 | Two-phase lookup example declared `typename C::value_type v;` and never used it: failed with `-Werror` / `/WX` on all three compilers once instantiated (unused variable) | Function returns the value (`v{}`, `v = c.template get<0>();`, `return v;`) | compiled (`a_two_phase_original` fails on all three; `b_two_phase_fixed` ok and run) |
| 2 | "(C++20 made `typename` optional where only a type is possible ...)" | Adds paper (P0634) and versions (GCC 9, Clang 16, MSVC 19.29), and that the block-scope use in the example still needs it | https://en.cppreference.com/w/cpp/compiler_support/20 ; compiled (`tn.cpp` rejected by all three without `typename`) |
| 3 | "`std::ranges::find` is a function *object*, not a function template, so it is not found by ADL and cannot be hijacked or specialized; it does its own constrained dispatch internally" | States the specified properties: not found by ADL, inhibits ADL when found by unqualified lookup, no explicit template arguments, no specialization; tagged C++20 | https://en.cppreference.com/w/cpp/algorithm/ranges (Algorithm function objects), https://eel.is/c++draft/algorithms.requirements |
| 4 | "`tag_invoke` ...; P2300 dropped it late in favor of member-function customization" | "`std::execution` in the C++26 draft does not use it and customizes through member functions such as `sndr.connect(rcvr)`" (the paper history could not be fetched; the draft text could) | https://eel.is/c++draft/exec.connect#6 ; the string `tag_invoke` does not occur in https://eel.is/c++draft/exec |
| 5 | "Specializing templates in `namespace std` is legal only for the ones the standard names (`std::hash`, `std::formatter`, and a short list); adding overloads to `std` is UB" | The rule is the reverse: any standard class template may be specialized for a program-defined type unless forbidden; `<type_traits>` exceptions named; function-template specializations UB since C++20; other declarations UB | https://en.cppreference.com/w/cpp/language/extending_std , https://eel.is/c++draft/namespace.std |
| 6 | Concept example had no includes | `// C++20`, `<ranges>`, `<type_traits>` added so the block compiles alone | compiled on all three (run-md.js) |
| 7 | "two `requires`-expressions never subsume each other" | Adds the reason (atomic constraints are identical only when formed from the same expression) and the tested outcome | https://eel.is/c++draft/temp.constr.atomic#2 ; compiled (`h_...` ambiguous on all three, `i_...` resolves) |
| 8 | Compile-time table had no standard tags; `consteval`: "every call is a constant expression"; `constinit`: "no destructor guarantee"; `if constexpr (std::is_constant_evaluated())` "a silent bug" | Tags C++11/C++20/C++23; "every call must produce a constant expression"; "says nothing about destruction"; not silent: GCC 16.2 (`-Wtautological-compare`), Clang 23.1 (`-Wconstant-evaluated`) and MSVC 19.51 (C5063) warn | https://en.cppreference.com/w/cpp/language/consteval , https://en.cppreference.com/w/cpp/language/constinit , https://en.cppreference.com/w/cpp/types/is_constant_evaluated ; compiled (`e_...`) |
| 9 | "`try`/`catch` blocks (no throwing)" | Adds that the C++26 draft allows an exception thrown and caught within the evaluation | https://en.cppreference.com/w/cpp/language/constexpr ("uncaught (since C++26)"); cpp26.md |
| 10 | "Alias templates do not instantiate a class ... Prefer `std::remove_cvref_t<T>` shaped code" | The `_t` aliases are specified as `X<T>::type`, so they instantiate `X<T>` unless the library uses a builtin; prefer them and measure | https://en.cppreference.com/w/cpp/types/remove_cvref (Helper types) |
| 11 | "recursion is O(N) instantiations, folds are O(1)" | "one instantiation per element" versus "one for the whole pack"; fold expressions tagged C++17 | reworded to what follows from the language rule; no complexity claim about the compiler |
| 12 | "`std::index_sequence` is compiler-intrinsic-backed" | `std::make_index_sequence`, with the intrinsic names | https://clang.llvm.org/docs/LanguageExtensions.html (`__make_integer_seq`), https://gcc.gnu.org/onlinedocs/gcc-16.2.0/gcc/Type-Traits.html (`__integer_pack`) |
| 13 | C++26 list with no status; reflection "replaces most macro and TMP-based code generation"; `std::execution` "the reason to stop investing in bespoke future/continuation frameworks" | Draft status and per-item compiler support from the verified C++26 file; "can replace much"; `std::execution`: no standard library ships it, so it is a direction, not something to build on | `.claude/skills/cpp-standards/references/cpp26.md` |

### Checked and found correct

Two-phase lookup and the `typename`/`template` disambiguators; ADL and the `using std::swap;` two-step;
overload-resolution steps and tie-breakers ([over.match.best.general]: non-template over template, more
specialized, more constrained); SFINAE limited to the immediate context ([temp.deduct.general]); the
forwarding-constructor hijack and its fix by a constraint (run, `f_forwarding_ctor_hijack`);
`requires requires`; `constexpr` variable implies `const`; C++20 constant evaluation: `new`/`delete`,
virtual calls, `try` blocks, `constexpr` destructors, `std::vector`/`std::string` as locals (compiled as
`static_assert`, `g_constexpr_cxx20`, all three compilers); `if consteval` (C++23, run); `clang
-ftime-trace` (Clang manual) and GCC `-ftime-report` (GCC manual); CRTP example (compiled and run);
`std::hash` specialization for a program-defined type (run).

### Not individually sourced (read-through)

- The build-time cost statements ("cost is roughly number of distinct instantiations × complexity",
  `extern template` reducing repeated instantiation, type erasure versus CRTP trade) are qualitative and
  were left as written. ClangBuildAnalyzer was not checked beyond its existence being common knowledge;
  it is a third-party tool.

### Compile results

| Block | Standard | GCC 16.2 | Clang 23.1 | MSVC 19.51 |
|---|---|---|---|---|
| 1 two-phase lookup (as published; also instantiated and run in a wrapper) | C++20 | ok, ran 0 | ok, ran 0 | ok |
| 2 concept + constrained `sum` declaration (as published; also defined and run in a wrapper) | C++20 | ok, ran 0 | ok, ran 0 | ok |
| 3 CRTP `Comparable` (as published; also run with `Row::key` defined) | C++20 | ok, ran 0 | ok, ran 0 | ok |

---

## 4. testing-and-correctness.md (full for tool and flag facts; design advice read-through)

The file has no C++ code block. Its two fenced blocks are shell commands and a flag list; nothing in
them was run as a build (no local toolchain). The flag list was passed to GCC 16.2 and Clang 23.1 on
Compiler Explorer and accepted by both.

### Corrections

| # | Was | Now | Source |
|---|---|---|---|
| 1 | "`SKILL.md` doctrine 7" | "doctrine 7 of `.claude/skills/advanced-cpp-engineering/SKILL.md`" (the other two skills that share this file have no doctrine 7) | the file itself, line 85 |
| 2 | "Property-based tests: RapidCheck, Catch2 generators" | RapidCheck (random inputs with shrinking), Catch2 generators (value generation only) | https://github.com/emil-e/rapidcheck (README), https://github.com/catchorg/Catch2/blob/devel/docs/generators.md |
| 3 | Sanitizers "2-20× slowdown" | Typical slowdown per the Clang manual: ASan 2×, MSan 3×, TSan 5-15× | https://clang.llvm.org/docs/AddressSanitizer.html , https://clang.llvm.org/docs/MemorySanitizer.html , https://clang.llvm.org/docs/ThreadSanitizer.html |
| 4 | doctest "is the fastest to compile by a wide margin" | Attributed to doctest's own README and benchmarks, with "measure in your build" | https://github.com/doctest/doctest (README, doc/markdown/benchmarks.md) |
| 5 | Fuzzing paragraph (no status) | `-fsanitize=fuzzer` is Clang; LLVM states libFuzzer's authors stopped active work (bug fixes only) | https://llvm.org/docs/LibFuzzer.html (Status) |
| 6 | "otherwise uninstantiated branches are never compiled" | "member functions that no test calls are never instantiated, so they are neither compiled nor counted" | https://eel.is/c++draft/temp.inst#3 (implicit instantiation of a class instantiates member declarations, not their definitions) |
| 7 | MC/DC: "clang `-fcoverage-mcdc`" | Adds GCC `-fcondition-coverage` / `gcov --conditions` | https://clang.llvm.org/docs/SourceBasedCodeCoverage.html , https://gcc.gnu.org/onlinedocs/gcc-16.2.0/gcc/Instrumentation-Options.html |
| 8 | Warning list (no compiler named) | States they are GCC/Clang spellings accepted by GCC 16.2 and Clang 23.1, and the MSVC baseline | compiled with the full list on both |
| 9 | "ASan+UBSan and TSan ... (they are mutually incompatible); MSan requires an instrumented standard library to be useful" | "ASan and TSan cannot be combined"; MSan is Clang-only and needs all code instrumented | https://gcc.gnu.org/onlinedocs/gcc-16.2.0/gcc/Instrumentation-Options.html ("cannot be combined with -fsanitize=thread"), https://clang.llvm.org/docs/MemorySanitizer.html |
| 10 | "`scripts/sanitizer-matrix.sh`" | `.claude/skills/advanced-cpp-engineering/scripts/sanitizer-matrix.sh` (the script exists only in that skill) | directory listing |
| 11 | "`-D_GLIBCXX_ASSERTIONS` (or `-D_LIBCPP_HARDENING_MODE=...`) turns ... `vector::operator[]` out of range, invalid iterators - into diagnostics ... it catches what ASan cannot see because the memory is legitimately owned by the vector" | The libc++ macro value is spelled out (`_LIBCPP_HARDENING_MODE_EXTENSIVE`); checks listed are the ones tested; "invalid iterators" moved to `_GLIBCXX_DEBUG`; the ASan statement is limited to libstdcxx's default and `_GLIBCXX_SANITIZE_VECTOR` is named | https://gcc.gnu.org/onlinedocs/libstdc++/manual/using_macros.html , https://gcc.gnu.org/onlinedocs/libstdc++/manual/debug_mode_using.html , https://libcxx.llvm.org/Hardening.html ; ran `ga.cpp` (see below) |
| 12 | "IWYU or `clang-include-cleaner`" | Adds the clang-tidy check name `misc-include-cleaner` | https://clang.llvm.org/extra/clang-tidy/checks/misc/include-cleaner.html |
| 13 | "(Mistake 85 in the classic catalogue)" | Removed: a pointer to an unnamed book that cannot be checked | - |

Measured for correction 11 (GCC 16.2, `-O1`, a vector with size 4 and capacity 64 indexed at 7; `front()`
on an empty vector with capacity 8; `*p` on a null `unique_ptr`):

| Build | index past size | `front()` on empty | null `unique_ptr` |
|---|---|---|---|
| plain | runs, no report | runs, no report | SIGSEGV |
| `-D_GLIBCXX_ASSERTIONS` | abort with message | abort with message | abort with message |
| `-fsanitize=address` | runs, **no report** | runs, **no report** | ASan SEGV report |
| `-fsanitize=address -D_GLIBCXX_SANITIZE_VECTOR` | container-overflow report | container-overflow report | ASan SEGV report |
| Clang 23.1, libc++, `_LIBCPP_HARDENING_MODE_EXTENSIVE` | trap (SIGILL) | trap (SIGILL) | not caught |

### Checked and found correct

GoogleTest `EXPECT_DEATH(statement, matcher)` (GoogleTest assertions reference); `LLVMFuzzerTestOneInput`
and `-fsanitize=fuzzer` (LibFuzzer docs); mull is a mutation-testing tool for C and C++ (its README);
`--coverage` plus `gcovr --html-details <file>` (gcovr docs); `-fprofile-instr-generate
-fcoverage-mapping`, `LLVM_PROFILE_FILE`, `llvm-profdata merge -sparse`, `llvm-cov show -instr-profile`
(Clang source-based coverage docs); every flag in the warning list exists on GCC 16.2 and Clang 23.1.

### Not sourced (read-through only)

The design-for-testability advice, the "inject the clock" paragraph, the maintainability list and the
review questions are engineering judgement with nothing to check against a reference. The statement
that AFL++ can run the same harness was not written into the file because it was not confirmed.

### Compile results

No C++ blocks. Flag list: accepted by GCC 16.2 and Clang 23.1 (`-std=c++20 -Werror` plus the list, empty
`main`).

---

## 5. benchmarking-and-statistics.md (full for tool commands, flags and the C++ block; statistics partial)

### Corrections

| # | Was | Now | Source |
|---|---|---|---|
| 1 | C++ block: `BM_Hash` only, with an undefined `make_key()`, no includes, never registered | Complete program: includes, `make_key`, `BENCHMARK(BM_Hash)`, `BENCHMARK_MAIN()`; tagged C++17 | compiled and run with Google Benchmark (Compiler Explorer library `benchmark`, trunk) on GCC 16.2 and Clang 23.1 |
| 2 | Rust block presented without context | One sentence: it is a fragment from inside a Criterion benchmark function and was not compiled in this review (the Rust Playground has no `criterion` crate) | https://play.rust-lang.org/meta/crates |
| 3 | Google Benchmark "de facto standard; `--benchmark_repetitions`, `--benchmark_min_time` ... `Counters`" | "widely used"; `--benchmark_min_time=<t>s` or `<n>x` (the flag now takes a suffix); "user counters" | https://github.com/google/benchmark/blob/main/docs/user_guide.md |
| 4 | Load generators: "`wrk2`, `k6`, `oha`" | `wrk2` (constant throughput) and `oha` with `-q` and `--latency-correction`; `k6` removed (its documentation page could not be read, so its open-model claim was not confirmed) | https://github.com/giltene/wrk2 (README), https://github.com/hatoo/oha (README) |
| 5 | "p99 understated by 10-100x" | "p99 understated" (no source for the factor) | - |
| 6 | Correction rule "down to `i`"; "`scripts/latency_stats.py --correct-co --interval-us N`" | "for as long as the value stays above `i`", naming HdrHistogram's `recordValueWithExpectedInterval`; the script's real option is `--interval N` and its in-repo path is given | https://github.com/HdrHistogram/HdrHistogram (README, "Corrected vs. Raw value recording"); `kit/.claude/skills/low-latency-hpc-engineering/scripts/latency_stats.py` lines 308 to 316 |
| 7 | "Bootstrap is assumption-free" | No normality assumption, but independent values are assumed; 95% named; 5 runs give only 126 distinct resamples (C(9,5)); script default is 2,000 resamples | arithmetic; the script, line 315 |
| 8 | Mann-Whitney U "is robust" | Does not assume normality but assumes independent samples; apply to per-run summaries or thinned samples | https://docs.scipy.org/doc/scipy/reference/generated/scipy.stats.mannwhitneyu.html ("two independent samples") |
| 9 | Quiescing commands with no warning | Says they are Linux, need root, change machine-wide state and are run by the host's owner; `no_turbo` is for the `intel_pstate` driver; path to the kernel-tuning reference | https://docs.kernel.org/admin-guide/pm/intel_pstate.html ; kit safety rules |
| 10 | "the highest-yield 'free' optimizations ... typically 5-20%" | Number removed; points to the sourced figures | - |
| 11 | Magnitude table: LTO 0-10%, instrumented PGO 5-20%, sampling PGO 3-12%, BOLT/Propeller 5-15% | Only published figures: AutoFDO paper (10.5% geomean, 85% of instrumented), BOLT paper (up to 8.0% on data-center applications, up to 20.4% on GCC/Clang binaries); LTO and instrumented PGO rows say "measure" | https://research.google/pubs/autofdo-automatic-feedback-directed-optimization-for-warehouse-scale-applications/ , https://arxiv.org/abs/1807.06735 |
| 12 | "Instrumented PGO costs 2-5× runtime ...; sampling ... at ~1% overhead"; "expect roughly half to two-thirds of the instrumented gain"; "they never go stale against the wrong workload" | Numbers removed; 85% from the AutoFDO paper; the "never go stale" claim removed (the paper itself calls the profile "stale by design") | same AutoFDO page |
| 13 | AutoFDO commands without debug-info flags | Adds `-gline-tables-only -fdebug-info-for-profiling -funique-internal-linkage-names`, which the Clang manual uses for sampling profiles | https://clang.llvm.org/docs/UsersManual.html (Using Sampling Profilers) |
| 14 | "Context-sensitive sampling (`-fcs-profile-generate` for the instrumented flavor)" | Sampling: pseudo-probe mode (`-fpseudo-probe-for-profiling`); instrumentation: second stage with `-fcs-profile-generate` | same Clang manual section and `-fcs-profile-generate` entry |
| 15 | "`-fprofile-correction` ...; without it the build errors out" | GCC reports an inconsistent profile as an error; `-fprofile-update=atomic` named | https://gcc.gnu.org/onlinedocs/gcc-16.2.0/gcc/Optimize-Options.html , https://gcc.gnu.org/onlinedocs/gcc-16.2.0/gcc/Instrumentation-Options.html |
| 16 | "`-flto=thin` plus `-Wl,--thinlto-cache-dir=` ...; fat LTO with `codegen-units=1`" under the GCC heading | Tagged Clang with lld; `codegen-units` (a Cargo setting) dropped from the C++ sentence | https://clang.llvm.org/docs/ThinLTO.html |
| 17 | `-fno-semantic-interposition`: "without it every exported symbol is called through the PLT" | Tagged GCC and reworded to what the manual says (no inlining or interprocedural optimization across interposable symbols) | https://gcc.gnu.org/onlinedocs/gcc-16.2.0/gcc/Optimize-Options.html (`-fsemantic-interposition`) |
| 18 | BOLT block did not say the binary needs relocations | Comment added: link with `-Wl,--emit-relocs` | https://github.com/llvm/llvm-project/blob/main/bolt/README.md |
| 19 | "`assets/optimization-report-template.md`"; example report with realistic-looking numbers | In-repo path of the asset; the example is labelled as invented numbers | directory listing |

### Checked and found correct

`benchmark::DoNotOptimize`, `benchmark::ClobberMemory`, `--benchmark_repetitions`,
`--benchmark_report_aggregates_only`, `--benchmark_out`, `--benchmark_out_format=json` (Google Benchmark
user guide); Criterion `--save-baseline` / `--baseline` (Criterion book); the definition of coordinated
omission and the constant-throughput remedy (wrk2 README); "p99 of the union is not the mean of the
p99s" (arithmetic); `-fprofile-generate=<dir>`, `llvm-profdata merge -output=`, `-fprofile-use=`,
`llvm-profgen --binary --perfdata --output`, `-fprofile-sample-use=` (Clang manual); rustc
`-Cprofile-generate` / `-Cprofile-use` and the `llvm-profdata merge -o` line (rustc book); `perf record
-e cycles:u -j any,u`, `perf2bolt -p ... -o ...`, `llvm-bolt ... -data= -reorder-blocks=ext-tsp
-reorder-functions= -split-functions -split-all-cold -icf=1` (BOLT README and OptimizingClang.md; the
README's current example uses `-reorder-functions=cdsort`, `hfsort` and `hfsort+` appear in
OptimizingClang.md); GCC `-fprofile-partial-training`, `-fauto-profile`, `gcc-ar`/`gcc-ranlib` (GCC
manual); `CMAKE_INTERPROCEDURAL_OPTIMIZATION` with `check_ipo_supported()` (CMake docs);
`/sys/kernel/mm/transparent_hugepage/enabled` with `madvise` (kernel docs); `-march=x86-64-v3` (GCC x86
options); Cargo profile keys `lto`, `codegen-units`, `panic`, `debug` (Cargo book).

### Not individually sourced (read-through)

- §2 hazards (dead-code elimination, constant folding, cache warming, predictor training, hoisting,
  timer granularity): standard methodology, no single primary source; the "25 ns clock read" and
  "1.2 ns hash" figures are illustrations in the text, not claims.
- §5: "run each configuration ≥5 times", "median of run medians", "minimum is defensible for pure
  compute": methodological advice, left as written.
- §6: the claim that instruction counts from callgrind or `perf stat` have "near-zero variance" was not
  measured.
- §7: `cpupower`, `taskset`, `chrt`, `setarch -R`, `drop_caches`, `thread_siblings_list` are standard
  Linux tools and files; only `no_turbo` and the THP file were checked against kernel documentation.
- nanobench "single header" and Divan's description were read from their READMEs only in part.
- `create_gcov` for GCC AutoFDO, `-Wl,-Bsymbolic-functions`, `-gsplit-dwarf`/`--gdb-index`,
  `target_clones`: exist in the respective manuals (grep), semantics not examined further.

### Removed as unverifiable

Corrections 4 (k6), 5, 10, 11 (four percentage ranges), 12 (three figures and one claim).

### Compile results

| Block | Standard | GCC 16.2 | Clang 23.1 | MSVC 19.51 |
|---|---|---|---|---|
| 1 `BM_Hash` (as published, with Google Benchmark trunk) | C++17 | ok, ran 0 | ok, ran 0 | not compiled: Compiler Explorer has no Google Benchmark build for MSVC |
| Rust Criterion fragment | - | not compiled (no `criterion` on the Rust Playground) | | |

---

## 6. defect-taxonomy.md (partial: every row read; the rows below checked against a source or a compile, the rest read-through)

The file has no code block. 15 small programs were written to test individual rows (`t6/tax.cpp`).

### Corrections

| # | Row | Was | Now | Source |
|---|---|---|---|---|
| 1 | header | "`code-smell-catalog.md`", "`assets/code-review-checklist.md`" | In-repo paths into `code-reviewer-cpp` (the files exist only there); a note that flags are GCC/Clang spellings and behaviour is C++23 unless tagged | directory listing |
| 2 | Destructor suppresses moves | Detection: `static_assert(std::is_move_constructible_v<T>)` | That trait is true for a copy-only type and detects nothing; `is_nothrow_move_constructible_v` named instead | https://en.cppreference.com/w/cpp/types/is_move_constructible (Notes); compiled (file 1, `c_claims`) |
| 3 | `string_view`/`span` outliving owner | `-Wdangling-gsl` | Tagged (Clang) | https://clang.llvm.org/docs/DiagnosticsReference.html |
| 4 | Reference member bound to a temporary | "Dangles the instant the constructor returns"; detection "member-init list binding a `const T&` member to a prvalue" | The dangling case is a stored constructor parameter; the direct binding is ill-formed, with the three compilers' actual behaviour | https://eel.is/c++draft/class.base.init#8 ; compiled (file 1, `d_refmember_temporary`) |
| 5 | Returning reference to a local | `-Wreturn-local-addr` | Tagged (GCC); Clang's `-Wreturn-stack-address` added; ASan use-after-return already on by default on Linux | GCC warning options; Clang diagnostics reference; https://clang.llvm.org/docs/AddressSanitizer.html |
| 6 | Iterator invalidation | "`_GLIBCXX_DEBUG` or `_LIBCPP_HARDENING_MODE=debug`" | `-D_GLIBCXX_DEBUG` only (`debug` is not a valid value of the libc++ macro, and the libc++ hardening page describes no general invalidation tracking) | https://libcxx.llvm.org/Hardening.html , https://gcc.gnu.org/onlinedocs/libstdc++/manual/debug_mode_using.html |
| 7 | `shared_ptr` cycle | "LSan will not report it" | LeakSanitizer reports an unreachable cycle; one still reachable is not reported | ran `lsan.cpp` with `-fsanitize=address` on GCC 16.2: "LeakSanitizer: detected memory leaks ... Indirect leak"; the same program on Clang 23.1 in the Compiler Explorer sandbox exited 0 without a report |
| 8 | `enable_shared_from_this` misuse | "`bad_weak_ptr` or double management" | "`shared_from_this()` throws `std::bad_weak_ptr`" | https://en.cppreference.com/w/cpp/memory/enable_shared_from_this/shared_from_this ; ran (`g_bad_weak_ptr`) |
| 9 | `new[]`/`delete` mix | "Heap corruption" | "UB; typically heap corruption"; GCC `-Wmismatched-new-delete` added | GCC warning options |
| 10 | Object slicing | "`-Wobject-size` will not catch it" | No such flag exists in GCC 16.2 or Clang documentation; replaced by clang-tidy `cppcoreguidelines-slicing` | https://clang.llvm.org/extra/clang-tidy/checks/list.html ; Clang diagnostics reference (no `-Wobject-size`) |
| 11 | Virtual call in constructor | "Calls the base version"; "clang-tidy `bugprone-virtual-near-miss` catches only the typo case" | Calls the version of the class under construction; pure virtual is UB; the checks that do find it are the analyzer's `optin.cplusplus.VirtualCall` and `cplusplus.PureVirtualCall` | https://clang.llvm.org/docs/analyzer/checkers.html |
| 12 | Override without `override` | both flags unqualified | `-Winconsistent-missing-override` tagged (Clang) | Clang diagnostics reference |
| 13 | Destructor that can throw | "`std::terminate` during unwinding" | Terminates because destructors are `noexcept` by default since C++11 | https://en.cppreference.com/w/cpp/language/noexcept_spec |
| 14 | `catch` by value | `-Wcatch-value` | Tagged GCC; Clang 23.1 did not warn | compiled (`f_catch_by_value`) |
| 15 | `throw new E{}` | "Ownership of the exception is undefined" | Nobody deletes the object; `E&` handlers do not match | language rule (the thrown type is `E*`) |
| 16 | `noexcept` function that throws | "Terminate with no unwinding" | Unwinding is implementation-defined | https://eel.is/c++draft/except.terminate#2 |
| 17 | Dynamic exception specification | "`throw(...)` Removed in C++17" | `throw(X)` removed in C++17; `throw()` removed in C++20 but still accepted by all three compilers | https://en.cppreference.com/w/cpp/language/noexcept_spec ; compiled (`l_...`, `m_...`) |
| 18 | Shifts | "Shift by >= width, or shift of a negative: UB" | Count negative or >= width is UB; shifting a negative value is defined since C++20 | https://eel.is/c++draft/expr.shift ; compiled (`k_shift_negative_cxx20`, `static_assert`s on all three) |
| 19 | `char` signedness | "Differs on ARM vs x86" | Implementation-defined, differs between ABIs; `-funsigned-char`/`-fsigned-char` as a test | https://gcc.gnu.org/onlinedocs/gcc-16.2.0/gcc/C-Dialect-Options.html |
| 20 | Argument evaluation order | "Unspecified before C++17 and still unsequenced between arguments" | Unsequenced before C++17, indeterminately sequenced since; order unspecified throughout | https://en.cppreference.com/w/cpp/language/eval_order (rule 14 and "Undefined behavior") |
| 21 | Unsequenced modification | "`i = i++`, `a[i] = i++`: UB"; detection "`-Wsequence-point`; UBSan" | Those two are defined since C++17; examples replaced by ones that are still UB; UBSan removed (it has no such check); Clang's `-Wunsequenced` added | same cppreference page; https://clang.llvm.org/docs/UndefinedBehaviorSanitizer.html ; compiled (`c_unsequenced`, `d_...`) |
| 22 | Type punning | "breaks at `-O2` only" | GCC enables `-fstrict-aliasing` at `-O2`, `-O3`, `-Os` | https://gcc.gnu.org/onlinedocs/gcc-16.2.0/gcc/Optimize-Options.html |
| 23 | Non-`const` global | "see `advanced-cpp-engineering/compiler-internals.md`" | "`compiler-internals.md`" (same folder in every skill that has the file) | - |
| 24 | `operator[]` out of range | "ASan only catches past-capacity" | Limited to libstdc++ without `_GLIBCXX_SANITIZE_VECTOR` | libstdc++ manual (macros); ran (file 4 table) |
| 25 | `push_back` without `reserve` | "O(n) reallocations, O(n) copies" | Repeated reallocation, each moving every element; total work amortized linear | https://eel.is/c++draft/vector.modifiers#1 |
| 26 | String concatenation | "Quadratic allocation" for both forms | Only `s = s + x` in a loop is quadratic | reasoning from `basic_string` `operator+` and `append` complexity; not separately sourced |
| 27 | `std::sort` comparator | "reads out of bounds in libstdc++"; "`_GLIBCXX_DEBUG` checks it" | Debug mode aborts on a non-irreflexive comparator (catches `<=`), not every violation | ran (`i_sort_le_debug`: abort in `std::sort` under `-D_GLIBCXX_DEBUG`) |
| 28 | `memset` on non-trivial type | "Destroys the object model"; `-Wclass-memaccess` | UB; GCC flag tagged; Clang's `-Wnontrivial-memcall` added | compiled (`n_memset_nontrivial`) |
| 29 | ODR violation | "`-Wodr` with LTO; gold/lld duplicate-symbol diagnostics" | Ill-formed NDR; `-Wodr` is GCC, on by default, reports during LTO; linker duplicate-symbol errors cover only non-inline entities; gold removed from the text | GCC warning options (`-Wno-odr`) |
| 30 | `-ffast-math` | "Checks are optimized away ... it also sets FTZ/DAZ process-wide via crtfastmath" | Names `-ffinite-math-only`; FTZ/DAZ startup code on x86 except for `-shared` (GCC 13), `-mno-daz-ftz` | https://gcc.gnu.org/onlinedocs/gcc-16.2.0/gcc/x86-Options.html (`-mdaz-ftz`), https://gcc.gnu.org/gcc-13/changes.html |

### Checked and found correct

All 12 clang-tidy check names in the file exist in the current check list (`performance-noexcept-move-constructor`,
`cppcoreguidelines-special-member-functions`, `bugprone-use-after-move`,
`performance-unnecessary-value-param`, `cppcoreguidelines-virtual-class-destructor`,
`google-explicit-constructor`, `cppcoreguidelines-pro-type-cstyle-cast`, `performance-move-const-arg`,
`cppcoreguidelines-owning-memory`, `bugprone-exception-escape`, plus the two added). GCC flags
`-Wdeprecated-copy`, `-Wnon-virtual-dtor`, `-Wsuggest-override`, `-Woverloaded-virtual`, `-Wcatch-value`,
`-Wunused-result`, `-Wsign-compare`, `-Wconversion`, `-Wstrict-overflow`, `-Wfloat-equal`,
`-Wsequence-point`, `-Wvexing-parse`, `-Wold-style-cast`, `-Wstrict-aliasing=n`, `-Wclass-memaccess` exist
in the GCC 16.2 manual. `-1 < 1u` false and `std::cmp_less` (C++20) correct (run); `-Wsign-compare` fires on
all three compilers; brace-init rejects narrowing on all three; `std::move` of a `const` string copies
(run); TSan has deadlock detection (`detect_deadlocks`, Clang TSan docs); UBSan
`signed-integer-overflow` and `float-cast-overflow` exist; `-Wnon-virtual-dtor` fires on GCC and Clang.

### Not individually sourced (read-through)

Section 5 (concurrency) rows other than the TSan mention; the severity column throughout; rows whose
content is review advice (protected data, inheritance for reuse, `#define`, `using namespace`, `endl`,
raw `new`); "Mixed debug/release standard library (MSVC): heap corruption" was not checked against
Microsoft documentation.

---

## 7. compiler-internals.md (partial: static-initialization section and flags full; the rest read-through with the listed checks)

### The two variants

`low-latency-hpc-engineering/references/compiler-internals.md` differed from the copy in
`advanced-cpp-engineering` and `code-reviewer-cpp` in exactly one place: it lacked lines 34 to 88 of the
longer file, that is

- the "Expected magnitudes" bullet (LTO 0-10%, PGO 5-20%, BOLT 5-15%),
- the whole subsection "The runnable workflow" (Clang instrumented PGO + ThinLTO, Clang sampling PGO,
  GCC PGO, BOLT commands),
- the CMake paragraph, and
- the list "The failure modes, which matter more than the flags" (stale profile, `gcc-ar`,
  `-fno-semantic-interposition`, `-march=native`, debuggability, reproducibility).

Every other line was byte-identical (`diff` shows one hunk, `34,88d33`). The short variant contains
nothing the long one lacks, so the union is the long variant. The corrected file keeps all of it except
the unsourced percentages (correction 2). Copy it over all three skills.

### Corrections

| # | Was | Now | Source |
|---|---|---|---|
| 1 | "check Compiler Explorer or `-Rpass=inline` remarks" | Names the remark options per compiler: Clang `-Rpass=inline`, `-Rpass-missed=loop-vectorize`; GCC `-fopt-info-inline`, `-fopt-info-vec-missed`; MSVC `/Qvec-report:2` | https://clang.llvm.org/docs/UsersManual.html (`-Rpass`), https://gcc.gnu.org/onlinedocs/gcc-16.2.0/gcc/Developer-Options.html (`-fopt-info`), https://learn.microsoft.com/en-us/cpp/build/reference/qvec-report-auto-vectorizer-reporting-level |
| 2 | "A lambda passed to a template inlines to a loop; the same logic behind a virtual ABI boundary never does" | "can be inlined" / "cannot" across a shared-library boundary | wording only: inlining is never guaranteed |
| 3 | Optimization boundaries: "shared-library calls (PLT, ever) ... and anything `noinline`/`extern "C"`" | `extern "C"` removed from the list with a sentence saying why (linkage only) | language rule: a linkage specification does not prevent inlining of a visible definition; compiled in file 2 (`h_out_ptr` defines and calls an `extern "C"` function) |
| 4 | PGO "Typically 5-15% on branchy server code"; "Expected magnitudes ... LTO 0-10%, PGO 5-20%, BOLT a further 5-15%" (the two PGO ranges also disagreed) | Percentages removed; pointer to the sourced figures in `benchmarking-and-statistics.md` §8 | see file 5, correction 11 |
| 5 | Sampling-PGO commands without debug-info flags | `-gline-tables-only -fdebug-info-for-profiling -funique-internal-linkage-names` added | https://clang.llvm.org/docs/UsersManual.html (Using Sampling Profilers) |
| 6 | "`set(CMAKE_INTERPROCEDURAL_OPTIMIZATION ON)` per target, or `check_ipo_supported()` first" | The variable applies to all targets created after it; the per-target form is the `INTERPROCEDURAL_OPTIMIZATION` property; `check_ipo_supported()` comes first in both cases | https://cmake.org/cmake/help/latest/module/CheckIPOSupported.html |
| 7 | "`-fno-semantic-interposition` (GCC/Clang) ...; without it every exported symbol goes through the PLT" | Tagged GCC, reworded to the manual's statement | https://gcc.gnu.org/onlinedocs/gcc-16.2.0/gcc/Optimize-Options.html |
| 8 | "MSan or hardened allocators", "libFuzzer/AFL" | "MSan (Clang only)", "AFL++" | https://clang.llvm.org/docs/MemorySanitizer.html |
| 9 | "The Itanium C++ ABI governs name mangling ..." (as if universal) | Says where it applies and that MSVC has its own ABI | https://learn.microsoft.com/en-us/cpp/build/exception-handling-x64 (MSVC's own conventions) |
| 10 | "The 2011 `std::string` COW→SSO transition" | C++11 forbade copy-on-write; libstdc++ changed in GCC 5.1 with `_GLIBCXX_USE_CXX11_ABI` | https://gcc.gnu.org/onlinedocs/libstdc++/manual/using_dual_abi.html |
| 11 | "(architecture-patterns.md)" | In-repo path (the file exists only in `advanced-cpp-engineering`) | directory listing |
| 12 | "Exceptions across `dlopen`/C boundaries: undefined in practice" | "through C frames, or between modules built with different C++ runtimes: not something to rely on" | same reasoning as file 2, correction 10 |
| 13 | Phase 1: "zero-initialization, then constant-initialization" | Constant initialization where the initializer is constant, zero-initialization otherwise; section names tagged ELF | https://eel.is/c++draft/basic.start.static#2 |
| 14 | Phase 2: "inline variables, static data members of class templates, and variable template specializations are **unordered** even within one TU" | Instantiated specializations are unordered; inline variables are partially ordered; explicit specializations stay ordered. Adds that the standard lets an implementation defer dynamic initialization | https://eel.is/c++draft/basic.start.dynamic#1 , #3, #5 |
| 15 | Phase 3: "in reverse order of *registration*" | Reverse order of completion of construction; the `__cxa_atexit` description kept as the Itanium-ABI mechanism | https://eel.is/c++draft/basic.start.term |
| 16 | "work that moves to phase 0" | "to compile time" (the text defines phases 1 to 3 only) | - |
| 17 | `inline constexpr`: "no destructor" | "constant destruction" (a `constexpr` variable may have a `constexpr` destructor since C++20); tagged C++17 | https://eel.is/c++draft/dcl.constexpr ("shall have constant destruction") |
| 18 | "Since C++11 the Itanium ABI emits `__cxa_guard_acquire`...; the steady-state cost is one well-predicted branch" | The standard requires the waiting; Itanium compilers use guards; MSVC since Visual Studio 2015 (`/Zc:threadSafeInit`); "a guard check per call" | https://eel.is/c++draft/stmt.dcl , https://learn.microsoft.com/en-us/cpp/build/reference/zc-threadsafeinit-thread-safe-local-static-initialization |
| 19 | "the Schwarz counter (`<iostream>`'s own mechanism)" | Classic mechanism; libstdc++ since GCC 13 constructs the standard streams inside the library | https://gcc.gnu.org/gcc-13/changes.html (Caveats) |

### Checked and found correct

All static initialization happens before any dynamic initialization ([basic.start.static]); cross-TU order
of dynamic initialization unspecified; `constinit` (C++20) does not imply `const` and says nothing about
destruction; `constinit` on a `thread_local` removes the guard check (cppreference `constinit`, Notes);
namespace-scope `const` non-inline variables have internal linkage ([basic.link]); `inline constexpr`
(compiled in `f_design_snippets`); `__attribute__((init_priority))` (GCC C++ attributes); `-ftrapv` /
`-fwrapv` exist; all PGO, ThinLTO, AutoFDO and BOLT commands as in file 5 (`-reorder-functions=hfsort+`
appears in BOLT's OptimizingClang.md); `gcc-ar`/`gcc-ranlib`; `-march=x86-64-v3`.

### Not individually sourced (read-through)

The optimization-pipeline paragraph (inlining, devirtualization, SROA, vectorization) and "Builds at
scale" are descriptive and were not matched sentence by sentence to compiler documentation. "Real
incident classes: deleted null checks, deleted overflow guards, time-travel reordering" was left as
written. The crash-signature description of the initialization-order fiasco is the author's.

### Compile results

No C++ blocks in this file (one shell block, not executed: no local toolchain).

---

## 8. cpp-hot-path-semantics.md (partial: language and library facts full; timings unverifiable)

### Corrections

| # | Was | Now | Source |
|---|---|---|---|
| 1 | Cost table presented with a one-line caveat in the introduction | A paragraph directly above the table marks every timing **unconfirmed** (no source, not measured) | brief rule: no performance figure without a source or a method |
| 2 | `std::function`: "heap allocation if the callable exceeds the SBO buffer (16 bytes in libstdc++)" | Measured: libstdc++ 16 keeps a callable inline only if it is at most 16 bytes and trivially copyable; libc++ 23 keeps up to 24 bytes | ran `c_function_sbo` (counting `operator new`) on GCC 16.2 and on Clang 23.1 with `-stdlib=libc++` |
| 3 | `shared_ptr` copy: "Two atomic RMWs" | One atomic increment on copy, one decrement when the copy is destroyed | language/library semantics of `shared_ptr` copy and destruction |
| 4 | Exception row: "*zero* on the non-throwing path" | "no added instructions on the non-throwing path" | consistent with file 2 |
| 5 | "`const` return values or `const` members, which make a type unmovable" | A `const` member is copied by the implicit move constructor and deletes move assignment; the type still "moves" by copying | compiled (`e_const_member_copies`, three `static_assert`s on all compilers) |
| 6 | pmr block had no context | Sentence: C++17, fragment, `Quote` is the reader's type, headers named | compiled and run (`a_pmr_block`: overflow throws `std::bad_alloc`) |
| 7 | "`std::string` under ~15 chars and `std::function` under 16 bytes are allocation-free" | 15 in libstdc++ and MSVC STL, 22 in 64-bit libc++ (measured); none guaranteed | ran `b_sso_capacity` (GCC 16.2: 15; Clang 23.1 + libc++: 22); `static_assert(std::string().capacity() == 15)` on MSVC 19.51 |
| 8 | "`allocate_at_least` (C++23) ... removing a class of wasted growth" | Library versions added; "a container benefits only if its implementation calls it" | https://en.cppreference.com/w/cpp/compiler_support/23 (P0401R6) |
| 9 | "getting these [propagation traits] wrong turns a `swap` or a move-assign into a full element-wise copy. `std::pmr` sidesteps the problem" | Move-assign with unequal non-propagating allocators is element-wise; `swap` in that case is undefined behaviour; pmr containers never propagate, so both cases apply to them | https://en.cppreference.com/w/cpp/named_req/AllocatorAwareContainer , https://en.cppreference.com/w/cpp/memory/polymorphic_allocator |
| 10 | "`std::function_ref` (C++26)" | Draft; libstdc++ 16 only | `.claude/skills/cpp-standards/references/cpp26.md` |
| 11 | "see `profiling-methodology.md`" | In-repo path (file exists only in `low-latency-hpc-engineering`) | directory listing |
| 12 | "binary size (unwind tables, typically 10-15%) and the µs-scale throw"; "`-fno-exceptions` therefore does not speed up the happy path"; "`throw` aborts" | Percentage removed; "should not be expected to ... measure"; `throw`/`try` are compile errors | file 2, corrections 9 and 11 |
| 13 | "`-fno-rtti` ... removes `dynamic_cast` and `typeid`" | Only the `dynamic_cast`s that need RTTI; exceptions still work | file 2, correction 12 |
| 14 | "`noexcept` ... lets the compiler omit unwind bookkeeping" | Callers need no cleanup code for that call; reminder that a throwing `noexcept` function terminates | https://en.cppreference.com/w/cpp/language/noexcept_spec |
| 15 | `[[assume]]`, `assume_aligned`, `__restrict`, `-fno-semantic-interposition`, `inline`, `register` without tags | `[[assume]]`: GCC 13, Clang 19, MSVC 19.51; `assume_aligned`: use the returned pointer; `__restrict` is an extension on all three; the GCC flag tagged; `inline` is the ODR rule; `register` removed in C++17 | https://en.cppreference.com/w/cpp/compiler_support/23 , https://en.cppreference.com/w/cpp/memory/assume_aligned , https://en.cppreference.com/w/cpp/language/inline , https://en.cppreference.com/w/cpp/compiler_support/17 ; compiled (`d_hints`, all three) |

### Checked and found correct

Guaranteed elision for `return T{...}` and `f(T{...})` (C++17); NRVO and `return std::move`; vector
growth and `move_if_noexcept`; user-declared destructor suppressing moves (file 1);
`monotonic_buffer_resource` with `null_memory_resource()` upstream throws on overflow (run);
`[[likely]]`/`[[unlikely]]` C++20; `__builtin_expect_with_probability` (GCC manual).

### Unconfirmed and left in the file (marked there)

Every timing in the cost table (direct call, virtual call, `std::function`, `shared_ptr`, `malloc`,
mutex, atomics, `compare_exchange`, exception). The dispatch table's qualitative costs. The statement
that batching by concrete type "is usually a bigger win than removing `virtual`".

### Compile results

| Block | Standard | GCC 16.2 | Clang 23.1 | MSVC 19.51 |
|---|---|---|---|---|
| 1 pmr arena (wrapped in `main` with a `Quote` struct and the four headers) | C++23 | ok, ran 0 | ok, ran 0 | ok |

---

## 9. design-patterns.md (read-through with spot checks)

### Corrections

| # | Was | Now | Source |
|---|---|---|---|
| 1 | "name the classic form (interviews and legacy code speak it), and always state the cost after the optimizer" | "legacy code and the literature"; "measured, or checked in the generated code, not assumed" | brief: persona framing; performance claims need a method |
| 2 | "Virtual strategy costs a heap object + indirect call; a template strategy inlines to zero" | "an indirect call and usually a separately allocated object"; "resolved at compile time and can be inlined" | wording: neither the allocation nor the inlining is guaranteed |
| 3 | "`std::move_only_function`" | Tagged C++23; libstdc++ 12 and MSVC 19.32, not in libc++ 23 | https://en.cppreference.com/w/cpp/compiler_support/23 (P0288R9); compiled (`f_design_snippets` fails on Clang 23.1 with `-stdlib=libc++` only for this type) |
| 4 | Meyers singleton "thread-safe since C++11, at the cost of a guard branch" | "initialization is thread-safe since C++11, at the cost of a guard check per call"; `inline constexpr` tagged C++17 | https://eel.is/c++draft/stmt.dcl |
| 5 | "`std::variant` + `std::visit` (with `overloaded` lambda set) ... exhaustive at compile time, cache-friendly" | Tagged C++17; `overloaded` is hand-written (not in the standard library); "cache-friendly" replaced by the checkable fact that alternatives are stored inside the variant | compiled and run (`f_design_snippets`) |

### Spot-checked and correct

The PIMPL declaration (compiled with out-of-line constructor and destructor); the CRTP `Base<Derived>::run`
one-liner (compiled and run); Meyers singleton and `inline constexpr` (compiled and run);
`std::visit` with an `overloaded` set (run).

### Not checked (design judgement, nothing to source)

The remaining rows of the substitution table, the PIMPL/type-erasure/CRTP/policy/DI/observer verdicts,
the SOLID translation and the over-engineering checklist. Phrases such as "zero-cost customization"
and "one indirect call and possibly one allocation" are the author's characterisations and were left.

### Compile results

No fenced C++ block. The three inline snippets were compiled inside `f_design_snippets` (C++23): ok and
run on GCC 16.2 and Clang 23.1 (libstdc++), ok on MSVC 19.51.

---

## Summary

### Depth per file

| File | Depth |
|---|---|
| value-semantics-and-lifetime.md | full claim-by-claim |
| exception-safety.md | full claim-by-claim |
| templates-and-compile-time.md | full for language rules; build-cost section read-through |
| testing-and-correctness.md | full for tools and flags; design advice read-through |
| benchmarking-and-statistics.md | full for commands, flags and code; methodology paragraphs read-through |
| defect-taxonomy.md | every row read; about 45 of its 80 rows checked against a source or a compile |
| compiler-internals.md | static-initialization section and flags full; pipeline/ABI/build prose read-through with spot checks |
| cpp-hot-path-semantics.md | language and library facts full; timings could not be verified and are marked unconfirmed |
| design-patterns.md | read-through with spot checks |

### Compile totals

Published C++ blocks: 10 (value 2, exception 3, templates 3, hot-path 1, benchmarking 1).

- 6 are self-contained. Five compile as published on GCC 16.2, Clang 23.1 and MSVC 19.51 (templates 1 to 3,
  exception block 2, value block 2, which gained its two includes in this review). The benchmark block was compiled and run on GCC and
  Clang with Google Benchmark and could not be built on MSVC there (no library).
- 4 are fragments by design (value block 1, exception blocks 1 and 3, hot-path block 1); each is now
  introduced by a sentence that says so, and each compiled and ran inside a wrapper on GCC and Clang and
  compiled on MSVC, with one exception: exception block 1 on MSVC `/W4 /WX` stops at C4996 for
  `std::fopen`, which the text states.
- About 60 additional small programs were written to test individual statements; their outcomes are
  quoted in the tables above. Scratch sources are not part of the kit.

### "Unconfirmed" left in the kit

- The timings in the cost table of `cpp-hot-path-semantics.md` (marked in the file).
- The LTO and instrumented-PGO rows of the magnitude table in `benchmarking-and-statistics.md` say that
  no figure is quoted.

### For the maintainer to decide

1. The other two skills still hold the uncorrected copies; `low-latency-hpc-engineering` also holds the
   short `compiler-internals.md`.
2. Several shared files referred to files that exist in only one skill (`code-smell-catalog.md`,
   `assets/code-review-checklist.md`, `scripts/sanitizer-matrix.sh`, `scripts/latency_stats.py`,
   `assets/optimization-report-template.md`, `profiling-methodology.md`, `os-and-kernel-tuning.md`,
   `architecture-patterns.md`, "SKILL.md doctrine 7"). They are now full in-repo paths, which
   `eng/check-kit.sh` verifies. A repository that installs only one of the three skills will still have
   dangling references.
3. Whether to keep the hot-path cost table at all, given that none of its timings has a source.
4. The `Transaction` example in `exception-safety.md` does not roll back on a normal exit without
   `commit()`.
5. `latency_stats.py` describes the bootstrap as "assumption-free" in a docstring (line 129); the
   reference file no longer says so. The script was outside this task.
6. The Rust fragment and the Rust/Cargo commands in `benchmarking-and-statistics.md` were checked against
   documentation only, not compiled.

`bash eng/check-kit.sh` after the edits: OK.

---

## Round 3 (2026-11-26)

Purpose: close every open item above. The source abbreviations (Fog-M, Fog-C, Intel-ORM, uops,
Dean, FlexSC, Li, Mallacc, P2544) are defined at the top of the round-3 section of
`docs/reviews/advanced-cpp-engineering.md`. All sources were fetched on 2026-11-26.

### R3.8 cpp-hot-path-semantics.md: the cost table (was "unconfirmed", maintainer item 3)

The table stays, rebuilt so that every row has a published figure, its hardware and year, and the
source. Rows that had no source were removed and are named in the file.

| Row | Was | Now | Source |
|---|---|---|---|
| Cache levels | not in this table | L1 4 cycles, L2 14 (12 Skylake client, 13 Ice Lake client), L3 34-85 / 47 / about 55 | Fog-M tables 11.2 (Skylake), 24.1 (Zen 4), 25.1 (Zen 5); Intel-ORM tables 2-16, 2-9 |
| Main memory reference | not in this table | 100 ns (2009, machine not named); 250 cycles (2.3 GHz Core i7, 2010) | Dean; FlexSC ("a memory access that misses the processor caches (250 cycles on our machine)") |
| Branch misprediction | "~15-20 cycle pipeline flush" inside the virtual-call row | 15-20 (Haswell to Skylake family), 15-18 (Zen 4), 15-25 (Zen 5) | Fog-M 3.8 ("It was measured to 15 - 20 clock cycles"), 3.13 |
| Virtual call | "~1-3 ns" predicted, "~10-20 ns" polymorphic | "a few clock cycles more" when predicted; 10-20 cycles penalty when the target changes; no machine named | Fog-C 7.22, 7.7 |
| Direct call inlined / not inlined | "0", "~1-3 ns" | Removed (no source) | - |
| `std::function` call | "~2-5 ns + possible allocation" | Timing removed; the measured small-buffer facts moved to the allocation section | round-2 measurement (`c_function_sbo`) |
| `shared_ptr` copy, relaxed atomics, `compare_exchange` | "~5-20 ns contended", "~0-1 ns", "~50-500 ns" | One row for a locked read-modify-write: latency 18 cycles (Skylake), 18-19 (Alder Lake P-core), 8-9 (Zen 4), uncontended; the contended case has no figure and is measured with `perf c2c` | uops `XADD_LOCK_M64_R64`, `CMPXCHG_LOCK_M64_R64` |
| `seq_cst` store | "~20-30 cycles" | `XCHG m64,r64` latency 18 (Skylake), 17 (Alder Lake P-core); `MFENCE` one per 33 / 38 / 58 cycles (Skylake / Alder Lake P-core / Zen 4) | uops `XCHG_M64_R64`, `MFENCE` |
| `PAUSE` | not present | one per 9 / 141 / 40 / 165 / 65 cycles (Haswell / Skylake / Cascade Lake / Alder Lake P-core / Zen 4) | uops `PAUSE` |
| `RDTSC`, `RDTSCP` | not present | 25 / 32 (Skylake), 26 / 33 (Alder Lake P-core), 35 / 65 (Zen 4) | uops |
| `malloc` fast path | "~15-30 ns" | 18-20 cycles, TCMalloc built with GCC 6.1, Haswell, cache hits; more than 60% of allocator time in calls under 100 cycles in four SPEC CPU2006 programs | Mallacc section 3 |
| `malloc` slow path | "µs, occasionally ms" | Removed as a figure; described as unbounded | no source |
| Mutex | "~15-25 ns" uncontended, "µs+" contended | 25 ns (Dean, 2009, machine not named) with the futex(7) mechanism; contended row removed | Dean; futex(7) |
| System call | not present | 150 cycles round trip (79 + 71), up to 14,000 cycles of reduced IPC; KPTI adds CR3 writes "on the order of a hundred cycles" | FlexSC sections 1 and 2.1; https://docs.kernel.org/arch/x86/pti.html |
| Context switch | not present | 3.8 µs direct; several µs to more than 1,000 µs in total; dual 2.0 GHz Xeon, Linux 2.6.17 | Li |
| Exception thrown | "1-10 µs" | The P2544 experiment: 19 ms to 23 ms for 100,000 calls at 10% failures on one thread (about 0.4 µs per throw, stated as derived), 247 ms on 12 threads; Ryzen 9 5900X, GCC 11.2 | P2544 |
| Page walk | not present | Variable; "hundreds of cycles" when the page tables left the LLC; the event ratio that measures it | Intel-ORM |
| Store forwarding | not present | 4 cycles (Skylake, 32/64-bit); about 11 extra on a failed forward | Fog-M 11.13 |

Under the table: a command block (`perf stat -d -d`, the software events, `lat_mem_rd`,
`perf c2c`, `perf trace -s`, `perf bench syscall basic`, `perf bench sched pipe`, `perf lock`,
`perf record -g`) and the Google Benchmark `--benchmark_perf_counters` flag. Each option and event
name was checked: perf-stat(1) (`-d`: "detailed events, L1 and LLC data cache"; `-d -d` adds dTLB
and iTLB), perf-trace(1) (`-s, --summary`), perf-bench(1), perf-c2c(1), perf-lock(1),
perf-record(1), the kernel's `tools/perf/pmu-events/arch/common/common/software.json` (event names
`page-faults`, `minor-faults`, `major-faults`, `context-switches`, `cpu-migrations`),
https://lmbench.sourceforge.net/man/lat_mem_rd.8.html (synopsis `size_in_megabytes stride`),
https://github.com/google/benchmark/blob/main/docs/perf_counters.md .

Also in this file:

| Was | Now | Source |
|---|---|---|
| Dispatch table costs "Zero, fully inlinable", "Predictable jump table ... cache-friendly" | "No dispatch at run time; the call can be inlined"; "a compare-and-branch or a jump table on the index; the alternatives are stored in place" | wording: nothing is guaranteed to be free |
| Batching by type "is usually a bigger win than removing `virtual`" (listed as unconfirmed) | Stated as a measurement to make (`branch-misses` and time of both variants) | Fog-C 7.22 for the mechanism |
| No overview of hot-path costs | New section "What costs time on a hot path, and how to see it": allocation, system call, page fault, lock and futex wait, cache and TLB miss, misprediction, dispatch, false sharing, copies, each with the command and the change; and a paragraph on reporting p50 to p99.99 and the maximum | commands as above; mmap(2) `MAP_POPULATE`, mlock(2) |

No "unconfirmed" marker is left in the file.

### R3.5 benchmarking-and-statistics.md: statistics part, tools, LTO/PGO rows

| Was | Now | Source |
|---|---|---|
| LTO and instrumented-PGO rows "none quoted here" | Seven sourced rows: ThinLTO (CGO 2017: no average; "in many cases matching" full LTO; +6% povray, +5% xalancbmk from indirect-call promotion; Xeon E5-2689), Chrome M85 PGO (up to 10% faster page loads; Speedometer 2.0 +7.7% Mac, +11.4% Windows), LLVM's own doc ("decrease overall compile time by 20%", user-reported), rustc PGO (10-16% build time, Ryzen 1700X), AutoFDO, BOLT, Propeller (1.1% to 8% beyond PGO and ThinLTO) | https://storage.googleapis.com/gweb-research2023-media/pubtools/4743.pdf ; https://blog.chromium.org/2020/08/chrome-just-got-faster-with-profile.html ; https://llvm.org/docs/HowToBuildWithPGO.html ; https://blog.rust-lang.org/inside-rust/2020/11/11/exploring-pgo-for-the-rust-compiler/ ; https://research.google/pubs/autofdo-automatic-feedback-directed-optimization-for-warehouse-scale-applications/ ; https://arxiv.org/abs/1807.06735 ; https://research.google/pubs/propeller-a-profile-guided-relinking-optimizer-for-warehouse-scale-applications/ |
| BOLT "up to 8.0%" | Both versions of the abstract are named: 8.0% (arXiv v2), 7.0% (CGO 2019); hardware of the compiler test (20-core Xeon E5-2680 v2, GCC 8.2) | arXiv page and https://research.facebook.com/publications/bolt-a-practical-binary-optimizer-for-data-centers-and-beyond/ |
| No measuring method under the table | `perf stat -r 10` on both builds and `perf stat --topdown` | perf-stat(1) (`-r`: "repeat command and print average + stddev"; `--topdown`) |
| "Run each configuration ≥5 times" (read-through) | Repeat at every level that varies (builds, executions, iterations), with the two papers; five runs called a floor, not a result | Kalibera and Jones, ISMM 2013 (https://kar.kent.ac.uk/33611/); Georges, Buytaert and Eeckhout, OOPSLA 2007 |
| "Minimum is defensible for pure compute" (read-through) | Kept, with its source and the reason | Chen and Revels, arXiv:1608.04295, section IV-B ("the minimum is a unimodal, robust estimator for the location parameter") |
| Bootstrap "resample ... 10,000 times" | Reference added (Efron and Tibshirani 1993); SciPy's defaults (9,999 resamples, `BCa`); the assumption worded as SciPy words it (values drawn at random) | https://docs.scipy.org/doc/scipy/reference/generated/scipy.stats.bootstrap.html |
| Mann-Whitney U | Added: its null hypothesis is equality of the two distributions; it is not a test of medians | https://docs.scipy.org/doc/scipy/reference/generated/scipy.stats.mannwhitneyu.html |
| Instruction counts "have near-zero variance" (not measured) | Cachegrind "measures the exact number of instructions executed"; SQLite: "repeatable to 7 or more significant digits"; `perf stat` counts vary a little more; a count is a proxy | https://valgrind.org/docs/manual/cg-manual.html ; https://sqlite.org/cpu.html |
| §2 "25 ns clock read" (illustration) | `RDTSC` 25 cycles on Skylake, 35 on Zen 4 | uops |
| §2 had nothing on layout effects | New hazard "Layout is a hidden variable" | Mytkowicz et al., ASPLOS 2009 (link order, environment size); Curtsinger and Berger, ASPLOS 2013 ("indistinguishable from random noise") |
| `setarch -R` with no caveat | Says it fixes one layout | setarch(8) ("Disables randomization of the virtual address space") |
| `thread_siblings_list` | `core_cpus_list` (the former is the deprecated name) | https://www.kernel.org/doc/Documentation/ABI/stable/sysfs-devices-system-cpu |
| `cpupower`, `taskset`, `chrt`, `drop_caches` (not checked) | Checked, unchanged | cpupower-frequency-set(1) (`-g`), taskset(1) (`-c`), chrt(1) (`-f`), https://docs.kernel.org/admin-guide/sysctl/vm.html (`drop_caches`: 3 = page cache and slab) |
| nanobench, Divan, Criterion, `#[bench]` (read in part) | Each line reworded to what its own page says; Criterion's move to the `criterion-rs` organisation noted | https://github.com/martinus/nanobench ; https://nanobench.ankerl.com/reference.html ; https://github.com/nvzqz/divan ; https://github.com/bheisler/criterion.rs ; https://doc.rust-lang.org/unstable-book/library-features/test.html |
| k6 removed in round 2 (page unreadable) | Restored with its two open-model executors | https://grafana.com/docs/k6/latest/using-k6/scenarios/concepts/open-vs-closed/ |
| Coordinated omission "makes most published latency numbers wrong" | "(the name is Gil Tene's, 2013) is a measurement defect that understates tail latency"; `hdr_record_corrected_value` named | https://groups.google.com/g/mechanical-sympathy/c/icNZJejUHfE/m/BfDekfBEs_sJ ; `hdr_histogram.h` in HdrHistogram_c |
| HdrHistogram "keeps full precision ... at fixed memory" | "a configured number of significant digits ... in a fixed memory footprint"; report up to p99.99 and the maximum | http://hdrhistogram.github.io/HdrHistogram/ |
| GCC AutoFDO one-liner (`create_gcov`, semantics not examined) | The three commands as the GCC manual gives them | https://gcc.gnu.org/onlinedocs/gcc/Optimize-Options.html (`-fauto-profile`) |
| `-gsplit-dwarf`/`--gdb-index`, `-Bsymbolic-functions`, `target_clones` (grep only) | Checked; `--gdb-index` attributed to lld | GCC Debugging Options; `ld.lld.1`; https://sourceware.org/binutils/docs/ld/Options.html ; https://gcc.gnu.org/onlinedocs/gcc/Function-Multiversioning.html |
| Rust Criterion fragment "not compiled in this review" | `bench_function`, `Bencher::iter` and `std::hint::black_box` checked against docs.rs and the standard library documentation; still not compiled (see the closing list) | https://docs.rs/criterion/latest/criterion/struct.Criterion.html ; https://doc.rust-lang.org/std/hint/fn.black_box.html |

The C++ block is unchanged from round 2.

### R3.2 exception-safety.md: the `Transaction` example (maintainer item 4)

| Was | Now | Source |
|---|---|---|
| Destructor rolled back only when `std::uncaught_exceptions() > depth_`, so an early `return` without `commit()` kept the uncommitted work | Destructor is `if (!committed_) rollback();`; copy operations deleted; a paragraph says why the rollback must not depend on an exception being in flight. `std::uncaught_exceptions()` moved to a separate `ScopeFail` guard, which is the use it fits | compiled and run (`tx_test.cpp`: commit, early return, throw, quiet scope, and a guard created inside a destructor during unwinding) on GCC 16.2 and Clang 23.1, exit 0; compiled on MSVC 19.51 |

Blocks 2 and 3 of the file (the two guards) compile as published on GCC 16.2 and Clang 23.1.
Blocks 1 and 4 remain fragments, introduced as such.

### R3.1 value-semantics-and-lifetime.md

| Item | Result | Source |
|---|---|---|
| "`std::string` and `std::vector` are not guaranteed empty [after a move] even though every implementation does that for the non-SSO case" (the "every implementation" part was not tested) | No change to the file in round 3: the sentence there already states only the guarantee (valid but unspecified). Nothing in the published text depends on the untested part | https://eel.is/c++draft/lib.types.movedfrom |

The two C++ blocks are unchanged; block 2 recompiled on GCC 16.2 and Clang 23.1 as C++23.

### R3.3 templates-and-compile-time.md: the cost-model section (was "read-through")

| Was | Now | Source |
|---|---|---|
| "Cost is roughly number of distinct instantiations × complexity of each ... 40 bodies to parse, instantiate, optimize, and then discard as duplicates" | What the language fixes: every distinct argument set is a separate instantiation, each translation unit that uses it instantiates it again, one copy is kept. The text says the standard gives no timing and points to the measuring tools | https://eel.is/c++draft/temp.inst ; https://eel.is/c++draft/basic.def.odr |
| "`extern template` ... stops N translation units from instantiating the same heavy template" | Kept, tagged C++11, with the exception: inline member functions are still instantiated where used | https://en.cppreference.com/w/cpp/language/class_template ("skips implicit instantiation step") ; https://eel.is/c++draft/temp.inst (note: an inline function subject to an explicit instantiation declaration "still be implicitly instantiated when odr-used") |
| "Type erasure trades compile time for runtime dispatch; policy/CRTP trades runtime for compile time and code size. Neither is free" | The mechanism behind the trade: one instantiation behind an indirect call, against one per type that can be inlined | follows from the language rules above |
| "`clang -ftime-trace` plus ClangBuildAnalyzer ...; `-ftime-report` on GCC gives the phase breakdown" (ClangBuildAnalyzer not checked) | Each tool described by its own documentation; ClangBuildAnalyzer named as third-party, Clang 9 or later | https://clang.llvm.org/docs/UsersManual.html (`-ftime-trace`: "Write a Chrome tracing-format JSON time trace") ; https://github.com/aras-p/ClangBuildAnalyzer ; https://gcc.gnu.org/onlinedocs/gcc/Developer-Options.html (`-ftime-report`) |

The three C++ blocks are unchanged and were recompiled on all three compilers (C++20): ok.

### R3.4 testing-and-correctness.md (design advice was "read-through only")

No change to the file in round 3. The design-for-testability advice, the "inject the clock"
paragraph, the maintainability list and the review questions were re-read against the kit's own
testing rule (`kit/.claude/rules/testing.md`: deterministic tests, dependencies passed in, fakes
over mocks, no sleeping) and say the same thing; they are guidance and contain no claim about a
tool, a flag or the language. The AFL++ remark that round 2 chose not to write stays out.

### R3.6 defect-taxonomy.md (rows that were "read-through")

| Row | Was | Now | Source |
|---|---|---|---|
| Inheritance for reuse; protected data; `#define`; `using namespace` in a header; `std::endl`; raw `new` (review advice with no source) | unsourced | Each row now carries the Core Guidelines rule that states it: C.120, C.133, ES.31, SF.7, SL.io.50, R.11 | https://isocpp.github.io/CppCoreGuidelines/CppCoreGuidelines (titles checked on the page) |
| `volatile` for synchronization | "a C-era myth" | "(Core Guidelines CP.8)" | same |
| Lock order | "Deadlock under load only"; "TSan's deadlock detector" | "only when the two paths interleave"; the option name, its default in current compiler-rt (on for C and C++) and its wiki's "experimental" label; `std::scoped_lock` (C++17) | `sanitizer_flags.inc` in compiler-rt (`detect_deadlocks`, true); https://github.com/google/sanitizers/wiki/ThreadSanitizerDeadlockDetector ; https://en.cppreference.com/w/cpp/thread/scoped_lock |
| `condition_variable::wait` without a predicate | unsourced | Quotes the reference; CP.42 | https://en.cppreference.com/w/cpp/thread/condition_variable/wait ("It may also be unblocked spuriously") |
| Double-checked locking | "Classic UB" | "Data race, so UB"; CP.110 | https://en.cppreference.com/w/cpp/thread/call_once ; Meyers and Alexandrescu, "C++ and the Perils of Double-Checked Locking", 2004 |
| `std::thread` not joined | "`std::terminate`"; detection "prefer `std::jthread`; clang-tidy" | The destructor rule stated; `std::jthread` (C++20) requests stop and joins; "clang-tidy" removed: its check list has no check for an unjoined thread | https://en.cppreference.com/w/cpp/thread/thread/~thread ; https://en.cppreference.com/w/cpp/thread/jthread/~jthread ; https://clang.llvm.org/extra/clang-tidy/checks/list.html |
| Detached thread | unsourced | CP.26 | Core Guidelines |
| `shared_ptr` control block | "Refcount is atomic, the object is not" | Adds that one `shared_ptr` object written by two threads is also a race, and the C++20 remedy | https://en.cppreference.com/w/cpp/memory/shared_ptr |
| Default `seq_cst` | "Unnecessary fences" | What differs on x86-64 (`xchg` or `mov`+`mfence` for a store; loads the same), with a pointer to the sourced figures | Compiler Explorer output recorded in round 1; uops |
| ODR violation | `-Wodr` only | Adds ASan's `detect_odr_violation` (level 2 by default in current compiler-rt) | `asan_flags.inc` in compiler-rt; https://github.com/google/sanitizers/wiki/AddressSanitizerOneDefinitionRuleViolation |
| Mixed debug/release standard library (MSVC) | "Heap corruption" (not checked) | Link error LNK2038 for mismatched `_ITERATOR_DEBUG_LEVEL` or runtime library; heap corruption when memory crosses a DLL boundary between different CRTs | https://learn.microsoft.com/en-us/cpp/error-messages/tool-errors/linker-tools-error-lnk2038 ; https://learn.microsoft.com/en-us/cpp/c-runtime-library/potential-errors-passing-crt-objects-across-dll-boundaries |
| Remaining rows of sections 1 to 8 not individually sourced in round 2 | - | Checked against the reference, no change: `map::operator[]` inserts a value-initialized element; `vector<bool>` has proxy references and no `data()`; `std::remove` needs `erase`, `std::erase_if` is C++20; `std::sort` requires a strict weak ordering (undefined behaviour through the library-wide rule on violated requirements); unsigned arithmetic is modulo 2^N; an out-of-range float-to-integer conversion is undefined; modifying a `const` object through `const_cast` is undefined; `std::endl` flushes; `std::format` is C++20; `-Wstrict-overflow` concerns signed overflow only and still exists in GCC 16 | cppreference pages `map/operator_at`, `vector_bool`, `algorithm/remove`, `container/vector/erase2`, `io/manip/endl`, `utility/format/format`; https://eel.is/c++draft/alg.sorting ; https://eel.is/c++draft/res.on.functions ; https://eel.is/c++draft/basic.fundamental ; https://eel.is/c++draft/conv.fpint ; https://eel.is/c++draft/dcl.type.cv ; https://gcc.gnu.org/onlinedocs/gcc-16.1.0/gcc/Warning-Options.html |
| Severity column | "not individually sourced" | Unchanged. It is the author's default ranking, which the file's first paragraph says and tells the reader to adjust; it is not a factual claim | - |
| String concatenation row ("not separately sourced") | - | Kept: `operator+` returns a new string holding both operands, so `s = s + x` copies `s` each time | https://en.cppreference.com/w/cpp/string/basic_string/operator%2B |

### R3.7 compiler-internals.md (pipeline, UB and build prose were "read-through")

The two variants: `low-latency-hpc-engineering` held the shorter file (without the runnable
workflow, the CMake paragraph and the failure-mode list). As round 2 established, the short file
contained nothing the long one lacks, so the files were **unified on the long variant**: the
corrected file from `advanced-cpp-engineering` now replaces the copy in both other skills.

| Was | Now | Source |
|---|---|---|
| Optimization-pipeline paragraph (not matched to compiler documentation) | Kept, with the documented switches added: GCC `-fdevirtualize` and `-fdevirtualize-speculatively` at `-O2`, `-Wsuggest-final-types` / `-Wsuggest-final-methods`; Clang `-fwhole-program-vtables` (requires `-flto`); SROA and mem2reg named as LLVM's passes | https://gcc.gnu.org/onlinedocs/gcc-16.2.0/gcc/Optimize-Options.html ; https://gcc.gnu.org/onlinedocs/gcc-16.2.0/gcc/C_002b_002b-Dialect-Options.html ; https://clang.llvm.org/docs/UsersManual.html ; https://llvm.org/docs/Passes.html |
| "Real incident classes: deleted null checks, deleted overflow guards, time-travel reordering" (left as written) | The documented mechanisms: `-fdelete-null-pointer-checks` (on by default on most targets), `-faggressive-loop-optimizations`, and the C++23 wording on operations preceding the undefined one; the C++26 draft's observable checkpoints noted | https://gcc.gnu.org/onlinedocs/gcc/Optimize-Options.html ; https://timsong-cpp.github.io/cppwp/n4950/intro.abstract ; https://devblogs.microsoft.com/oldnewthing/20140627-00/?p=633 ; https://eel.is/c++draft/intro.abstract |
| ABI breaks: "differing standard libraries (libstdc++ vs libc++), mixing debug/release STL (MSVC)" | What libc++ documents as compatible; the MSVC failure modes (LNK2038, heap corruption across CRTs); Core Guidelines I.26 | https://libcxx.llvm.org/ ; the two Microsoft pages cited in R3.6; Core Guidelines |
| Itanium ABI "governs name mangling, vtable layout, object layout, exception tables" | Kept | https://itanium-cxx-abi.github.io/cxx-abi/abi.html (chapters 2, 4, 5) |
| "their wins often exceed months of hand-tuning" | Removed; pointer to the published figures | no source |
| "`--gdb-index`" | "with lld" | `ld.lld.1` |
| Crash signature of the initialization-order fiasco (the author's) | Kept, with its reason: static objects are zero-initialized before any dynamic initialization | https://eel.is/c++draft/basic.start.static |
| "Builds at scale" levers (not matched) | Kept, each lever with its tool: `target_precompile_headers` (CMake 3.16), named modules not exporting macros, ccache/sccache, distcc/Icecream, `-ftime-trace`, `-ftime-report` | https://cmake.org/cmake/help/latest/command/target_precompile_headers.html ; https://eel.is/c++draft/cpp.import ; https://ccache.dev/ ; https://github.com/mozilla/sccache ; https://www.distcc.org/ ; https://github.com/icecc/icecream |
| Reproducible builds (not matched) | Kept; `-ffile-prefix-map` and `SOURCE_DATE_EPOCH` added | https://reproducible-builds.org/docs/definition/ ; https://gcc.gnu.org/onlinedocs/gcc/Overall-Options.html ; https://gcc.gnu.org/onlinedocs/cpp/Environment-Variables.html |

### R3.9 design-patterns.md (was "read-through with spot checks")

| Was | Now | Source |
|---|---|---|
| "The GoF catalog was written for 1994 C++" | Kept | Addison-Wesley's page for the book: published 31 October 1994 |
| Singleton verdict | Kept, with the Core Guidelines rule | Core Guidelines I.3 ("Avoid singletons") |
| NVI | Kept, attributed | H. Sutter, "Virtuality", C/C++ Users Journal 19(9), 2001 (http://www.gotw.ca/publications/mill18.htm) |
| PIMPL costs | Kept: they are the ones cppreference lists (allocation, indirection, compilation firewall, ABI stability) | https://en.cppreference.com/w/cpp/language/pimpl |
| Type erasure "one indirect call and possibly one allocation (SBO removes it for small types)" | What the standard says: avoiding allocation for small objects is a recommendation; only a function pointer or a `reference_wrapper` target is guaranteed not to throw on construction | https://eel.is/c++draft/func.wrap.func.con ; https://eel.is/c++draft/any.class |
| CRTP "Zero-cost customization" | "resolved at compile time ...: no dispatch, and the call can be inlined (check the generated code)" | https://en.cppreference.com/w/cpp/language/crtp (also shows the C++23 deducing-`this` form) |
| Policy-based design "swappable at zero cost"; "Keep policy count ≤ 2-3" | "swappable at compile time"; the count called a rule of thumb, with its reason | wording |
| DI: "C++ needs no DI container - a container hides the object graph and adds runtime failure modes" | The checkable part only: a composition root shows the graph in code and a missing dependency is a compile error | follows from the language |
| Observer options | Kept; Boost.Signals2 named as an implementation of the first two | https://www.boost.org/doc/libs/release/doc/html/signals2/tutorial.html (slot tracking, `scoped_connection`) |
| SOLID "L" | Kept, with the paper's exception rule | Liskov and Wing, "A Behavioral Notion of Subtyping", ACM TOPLAS 16(6), 1994 |
| Over-engineering checklist, last item "show the numbers" | "with a measurement of both", pointing to the sourced costs | - |
| Substitution table, remaining rows | Checked, no change: `std::ranges`, `std::variant`/`std::visit`, `std::move_only_function` facts were verified in round 2 | round-2 log |

### Copies in the other two skills

The nine corrected files were copied over
`kit/.claude/skills/code-reviewer-cpp/references/` and
`kit/.claude/skills/low-latency-hpc-engineering/references/` (byte-identical, checked with `cmp`):
value-semantics-and-lifetime, exception-safety, templates-and-compile-time,
testing-and-correctness, benchmarking-and-statistics, defect-taxonomy, compiler-internals,
cpp-hot-path-semantics, design-patterns. Nothing else in those two skills was touched.

### Round-2 "For the maintainer to decide", closed

| # | Item | Outcome |
|---|---|---|
| 1 | The other two skills held the uncorrected copies and the short `compiler-internals.md` | Copied; unified on the long variant |
| 2 | Shared files refer to files that exist in one skill only | Kept as full in-repo paths, which `eng/check-kit.sh` verifies. All three skills ship in the same kit, so the paths resolve wherever the kit is installed whole. A partial install is outside what a file can fix |
| 3 | Whether to keep the hot-path cost table | Kept, with every row sourced (R3.8) |
| 4 | `Transaction` does not roll back on a normal exit | Fixed (R3.2) |
| 5 | `latency_stats.py` calls the bootstrap "assumption-free" in a docstring | The script belongs to `low-latency-hpc-engineering` and to another reviewer in this round; the reference file states the assumption correctly. Reported to the coordinator |
| 6 | Rust fragment and Cargo commands checked against documentation only | The fragment's three calls were checked against docs.rs and the standard library documentation (R3.5); compiling it is in the list below |

### Status at the end of round 3

No "unconfirmed", "read-through", "spot-checked" or "partial" item is left in the nine files:
each was verified and kept with its source, corrected, or removed. `bash eng/check-kit.sh`: OK.

What cannot be done without hardware or a local toolchain, and why:

1. **No figure was measured for the kit.** Each row of the cost table and of the PGO/LTO table is
   a published measurement with its hardware and year; the commands under the tables obtain the
   target's own numbers and need a Linux machine with `perf` access.
2. **The Rust Criterion fragment in benchmarking-and-statistics.md is not compiled.** The Rust
   Playground does not carry the `criterion` crate and no Rust toolchain is installed here; the
   file says so next to the fragment.
3. **The Google Benchmark block was not built with MSVC.** Compiler Explorer has no Google
   Benchmark build for MSVC; it was compiled and run on GCC 16.2 and Clang 23.1 in round 2.
4. **The shell blocks (PGO, AutoFDO, BOLT, machine quiescing) were not executed.** They need a
   Linux host, root for some lines, and a real workload. Every option in them was checked against
   the tool's manual.

### Addendum (2026-11-27), compiler-internals.md

The BOLT block now says that a GCC build needs `-fno-reorder-blocks-and-partition`, and uses
`-reorder-functions=cdsort` in place of `hfsort+`. Source: the BOLT README in llvm-project
(`bolt/README.md`, the incompatibility note and the recommended `llvm-bolt` command). The three copies
were updated together.

### Addendum (2026-11-30), `cpp-standards/references/cpp20.md` and `cpp23.md`

The volatile compound-assignment row said which operators P2327R1 de-deprecated was unconfirmed. It is
now settled: P2327R1 proposed the bitwise ones only, and the adopted text allows every compound
assignment to a volatile object whose result is not used. Sources: the working draft's
[depr.volatile.type] example (`brachiosaur += neck; // OK`) read on eel.is on 2026-11-30, and N4950
[expr.ass] as reported by the `cpp-embedded-baremetal` review, which also compiled the forms on GCC 16.2
and Clang 23.1 in C++20, C++23 and C++26 mode without a warning. `cpp23.md` now says the same.

### Addendum (2026-11-30), markers left from earlier phases, now settled

- `cpp-standards/references/cpp26.md`, structured binding as a condition: feature-test macro
  `__cpp_structured_bindings` 202403L (GCC 15.1 reports it; GCC 16.2 and Clang 23.1 report 202411L,
  the draft's value, which adds packs in structured bindings); GCC 14.2 rejects the form, 15.1 accepts
  it (Compiler Explorer, `-std=c++26 -pedantic-errors`).
- `cpp-standards/references/cpp20.md`, MSVC: `<format>`, chrono formatting and range views are
  available under `/std:c++20` from VS 2022 17.2 and VS 2019 16.11.14 (Microsoft STL issue 1814,
  maintainer comments). On Compiler Explorer 17.0 and 17.1 reject them under `/std:c++20` with a
  message citing that issue; 17.2 accepts.
- `cpp-standards/references/cpp11.md`: `__has_cpp_attribute(carries_dependency)` is non-zero on MSVC
  19.51 (tested with `#if`); the C++11 memory model is in VS 2015 per Microsoft's conformance table
  ("C++03/11 core language features: everything else VS 2015", memory model not among the exceptions).
- `cpp-build-tooling/references/warnings-hardening-sanitizers.md`: a static library's `PRIVATE` link
  to an unexported target makes `install(EXPORT)` fail at generate time; tested with Compiler
  Explorer's CMake build (static fails, shared succeeds).
- Left as written, because the sources cannot be read or disagree, and each file says so: AMD uProf
  (amd.com returns only navigation), the Propeller pipeline (its three source documents give different
  tool flags).

## Final revision (2026-11-30)

Second, independent pass over the nine shared files, read in full in
`advanced-cpp-engineering/references/`, edited there and copied over the `code-reviewer-cpp` and
`low-latency-hpc-engineering` copies; all three copies of each file were then checked
byte-identical with `cmp`.

### Correction to the method note at the top of this log

The note in "How claims were checked" says programs were run on GCC and Clang because "Compiler
Explorer does not run MSVC output". That is no longer true: on 2026-11-30 a program built with
`vcpp_v19_51_VS18_6_x64` and `filters.execute` ran on Compiler Explorer (`execResult.didExecute`
true, its exit code 3 and its output `_MSC_VER=1951` returned), and the allocation-count program of
`code-reviewer-cpp/references/hot-path-review.md` ran there with the Microsoft STL. The historical
text above is left as written; results recorded before today simply did not use that ability.

### Changes

| File | Was | Now | Source |
|---|---|---|---|
| `value-semantics-and-lifetime.md` | padding: "Only zero-initialization of the whole object (`T t{};` for a class without a user-provided constructor) clears them" | zero-initialization sets padding to zero bits: static and thread storage duration, and value-initialization of a class whose default constructor is not user-provided (`T t = T();`, or `T t{};` for a non-aggregate); `T t{};` on an aggregate is aggregate initialization, which initializes the members and says nothing about padding | eel.is/c++draft [dcl.init.general] (zero-initialization: "its padding bits are initialized to zero bits"; value-initialization), [dcl.init.list]/3.4 (an aggregate is aggregate-initialized before 3.5's value-initialization for an empty list) |
| `value-semantics-and-lifetime.md` | `launder` still needed when "either object is a base-class subobject" | in C++20 and C++23: a potentially-overlapping subobject (base class or `[[no_unique_address]]` member); the C++26 draft rewrites the conditions in terms of "corresponding direct subobjects" | N4950 [basic.life]/8 (8.4, potentially-overlapping); eel.is/c++draft/basic.life/9 and [intro.object]/2 |
| `exception-safety.md` | `FileCloser` called `std::fclose(f)` and dropped its result silently | the deleter discards the result explicitly (`static_cast<void>`) and the comment says why (read-only files: a failed close loses no data) | error-handling rule; the "ignored return value" pattern; wrapped and run on GCC 16.2, Clang 23.1 and MSVC 19.51 (with `_CRT_SECURE_NO_WARNINGS` defined, as the text says) |
| `testing-and-correctness.md` | MC/DC flags with no version | Clang 18 and later (`-fcoverage-mcdc`), GCC 14 and later (`-fcondition-coverage`) | Compiler Explorer: rejected by Clang 17.0.1 and GCC 13.2, accepted by Clang 18.1.0 and GCC 14.1 |
| `benchmarking-and-statistics.md` §8 | BOLT: `-reorder-functions=hfsort ... -icf=1`, no word on GCC's `-freorder-blocks-and-partition` | the README's command (`-reorder-functions=cdsort -split-functions -split-all-cold -split-eh -dyno-stats`) and the GCC 8+ `-fno-reorder-blocks-and-partition` requirement, as `compiler-internals.md` already said | `bolt/README.md` (llvm-project main); FACTS.md (BOLT) |
| `benchmarking-and-statistics.md` §4 | coordinated-omission correction "for as long as the value stays above `i`" | "is still at least `i`" | HdrHistogram_c `hdr_record_corrected_values` (`missing_value >= expected_interval`); the Java `recordValueWithExpectedInterval` has the same test |
| `cpp-hot-path-semantics.md` | measuring block and cost table used `perf lock record` / `perf lock report` for lock contention | user-space mutex waits are measured with `perf trace -s -e futex` and an off-CPU profile (`perf record --off-cpu`, perf 5.19 and later, built with BPF); `perf lock` reports the kernel's lock types | perf-lock(1) v7.3 (its `--type-filter` values are kernel lock types); perf-record(1) `--off-cpu` (absent at v5.18, present at v5.19); FACTS.md |
| `defect-taxonomy.md` | clang-tidy `google-explicit-constructor` | `misc-explicit-constructor`, with `google-explicit-constructor` named as its alias | clang-tidy 23.1 check list (primary name and alias table) |

### Re-verified and found correct (in bulk)

- `value-semantics-and-lifetime.md`: deducing-this example (all four value categories asserted on
  GCC 16.2, Clang 23.1 and MSVC 19.51); P2718 support GCC 15, Clang 19, MSVC 19.51 (cppreference);
  container move-construction postcondition (the draft states only that `u` equals the old value
  of `rv`, so "not guaranteed empty" stands).
- `exception-safety.md`: the container exception guarantees; contracts status as in
  `cpp-standards/references/cpp26.md` (GCC 16 only; cppreference lists P2900R14 for GCC 16).
- `templates-and-compile-time.md`: P0634 in GCC 9, Clang 16, MSVC 19.29; expansion statements GCC 16;
  pack indexing GCC 15 and Clang 19; all three blocks compile on the three compilers.
- `testing-and-correctness.md`: the warning set is accepted by GCC 16.2 and Clang 23.1; libstdc++
  `_GLIBCXX_ASSERTIONS` aborts on a null `unique_ptr` dereference, libc++ 23.1's extensive hardening
  mode does not trap it (segmentation fault) - the text's "with libstdc++ also" is right.
- `benchmarking-and-statistics.md`: Divan 0.1.21 with `rust_version` 1.80.0 and Criterion 0.8.2
  under `criterion-rs` (crates.io API); GCC 16.2 manual on `-fauto-profile` and
  `-fprofile-partial-training`; SQLite's "repeatable to 7 or more significant digits" and
  Cachegrind's "exact number of instructions" (re-fetched).
- `defect-taxonomy.md`: `-Wnontrivial-memcall` on Clang 23.1 and `-Wclass-memaccess` on GCC 16.2
  (compiled); every clang-tidy name in the file is in the 23.1 list.
- `compiler-internals.md`, `design-patterns.md`: read against the sources listed earlier in this
  log; `std::move_only_function` support (libstdc++ 12, MSVC 19.32, not libc++ 23.1) re-checked.
- No `assert` with a side effect (the one `assert` is next to `[[assume]]` and has none), no conflict
  marker, no repeated paragraph in any of the nine files (scripted scan).

### Compiled on 2026-11-30

| File | GCC 16.2 | Clang 23.1 | MSVC 19.51 |
|---|---|---|---|
| `templates-and-compile-time.md` (3 blocks) | ok | ok | ok |
| `exception-safety.md`: `Transaction`, `ScopeFail`; the changed RAII fragment wrapped into a program | ok; wrapper ran, exit 0 | ok; wrapper ran, exit 0 | wrapper compiled and ran |
| `value-semantics-and-lifetime.md`: deducing-this example with value-category asserts | ran, exit 0 | ran, exit 0 | ran, exit 0 |
| `testing-and-correctness.md`: hardening probe (null `unique_ptr`) | aborts with the assertion, as stated | `-stdlib=libc++` extensive mode: SIGSEGV, no trap | |

The other fragments (the move operations of `Buffer`, copy-and-swap, the `pmr` buffer) are member
or function bodies that the text presents as fragments; they are unchanged since round 3.
