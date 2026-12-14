# Log: cpp-templates-generic-programming (new skill)

Written 2026-11-30 (task C12, round 3). Files: `kit/.claude/skills/cpp-templates-generic-programming/SKILL.md`,
`NOTICE.md` and eight files under `references/`. This log records the sources fetched per file, what
was compiled and where, what could not be compiled or run, errors found in the inputs, and what is
left open.

## 1. How it was checked

- Pages were fetched and read: cppreference (language pages on deduction, `auto`, `decltype`, folds,
  pack indexing, CTAD, template parameters, dependent names, ADL, constraints, requires-expressions,
  `constexpr`, `consteval`, `if`, `static_assert`, ODR, specialisation; library pages on
  `std::function`, `std::move_only_function`, `std::copyable_function`, `std::function_ref`,
  `std::variant`, `std::visit`, `enable_if`, `void_t`, `is_detected`, CPOs and algorithm function
  objects, `indirectly_readable`; compiler-support pages for C++20 and C++26); the working draft at
  eel.is (`temp.deduct`, `temp.deduct.call`, `temp.constr.atomic`, `temp.explicit`, `variant.visit`,
  `func.wrap.ref`, `func.wrap.move.ctor`, `func.wrap.copy`, `exec.recv`, `meta.syn`,
  `meta.reflection.access.context`); gcc.gnu.org (C++ status page, C++ dialect, developer, warning and
  diagnostic-formatting options of the 16.2 manual, the libstdc++ commit implementing P3948R1);
  clang.llvm.org (C++ status page, user's manual, command-line reference, attribute reference);
  learn.microsoft.com (`/Zc:twoPhase-`, attributes, C++ Build Insights, `vcperf` tutorial and command
  reference); Herb Sutter's report of the June 2025 Sofia meeting (the seven reflection papers);
  WG21 paper P2855R1; the ClangBuildAnalyzer README (raw.githubusercontent.com; github.com itself
  refused automated fetches); the Eigen documentation (now at libeigen.gitlab.io, redirected from
  eigen.tuxfamily.org); the CRC RevEng catalogue (CRC-32/ISCSI check value).
- Web searches were used only to locate pages (P3948R1/P3961R1 and the `nontype` rename; P2855R1's
  adoption; MSVC and `no_unique_address`); every fact kept is from a fetched primary page or from a
  compilation.
- Examples were compiled and run through the Compiler Explorer API, with the configurations of the
  earlier round-3 logs:

  | Name | Compiler | Flags |
  |---|---|---|
  | gcc | GCC 16.2 (libstdc++ 16) | `-std=c++NN -Wall -Wextra -Wpedantic -Werror -pthread -O2` |
  | clang | Clang 23.1 (Compiler Explorer pairs it with libstdc++ 15) | the same |
  | libcxx | Clang 23.1 (libc++ 23) | the same, `-stdlib=libc++` |
  | msvc | MSVC 19.51 | `/std:c++NN` (`c++latest` for C++23 and C++26) `/W4 /WX /permissive- /EHsc /O2` |
  | gccsan | GCC 16.2 | `-O1 -g -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer` |
  | clangsan | Clang 23.1 | the same |

  The reflection block adds `-freflection` on GCC only (Clang 23.1 rejects the flag as unused under
  `-Werror`); GCC was also built without it to exercise the fallback.
- The final pass extracted every block from the finished files in the kit and compiled it again on
  all six configurations, so what is published is what was compiled. One block hit a Compiler
  Explorer rate limit on three configurations in that pass and was rebuilt successfully.

## 2. Examples: 30 published C++ blocks, all passing on all six configurations

| File | Blocks | Standards | Notes |
|---|---|---|---|
| deduction-forwarding-variadics.md | 8 | C++17, C++20, C++26 | the pack-indexing block takes the C++26 branch on GCC 16.2 and Clang 23.1, the fallback on MSVC 19.51 |
| lookup-and-customisation.md | 3 | C++17, C++20 | the CPO was also built in C++23 with `std::bind_back` on the three compilers before the sentence citing it was written |
| constraints.md | 2 | C++17, C++20 | |
| compile-time-programming.md | 3 | C++20, C++23, C++26 | the `if consteval` block was also built and run with `-msse4.2` on GCC and Clang, plain and under the sanitizers, to exercise the intrinsic branch; the reflection block also compiled on Compiler Explorer's `clang_bb_p2996` (`-freflection-latest -stdlib=libc++`) and `edg-7_0-reflection` |
| static-dispatch.md | 5 | C++17, C++20, C++23 | |
| type-erasure.md | 3 | C++17, C++20, C++26 | the `function_ref` block takes the standard branch only on GCC 16.2 (libstdc++ 16) |
| compile-cost-and-diagnostics.md | 2 | C++17, C++20 | |
| pitfalls.md | 4 | C++17, C++20 | |

Every block has `main`; all were run on GCC and Clang (both libraries) and under ASan and UBSan, with
exit code 0. MSVC builds were also executed by Compiler Explorer with exit code 0.

Runs that back statements but are not published as examples:

- Feature-test macro probes on GCC 16.2 (with and without `-freflection`), Clang 23.1 (both
  libraries) and MSVC 19.51 `/std:c++latest`: reflection, expansion statements, pack indexing,
  `function_ref`, `move_only_function`, `copyable_function`, deducing `this`, `if consteval`,
  `__cpp_concepts`, `__cpp_nontype_template_args`, `__cpp_constexpr`, `__cpp_consteval`,
  `__cpp_deduction_guides`, `__cpp_lib_define_static`, `__cpp_annotations` (absent everywhere).
- `std::function_ref` on GCC 16.2: `std::cw<&S::add>` accepted, `std::nontype` rejected.
- Alias-template CTAD, floating-point NTTPs, `+0.0` against `-0.0` as template arguments, and
  `[[no_unique_address]]` against `[[msvc::no_unique_address]]` (MSVC 19.51 ignores the standard
  spelling silently at `/W4`).
- `decltype(auto)` returning `(local)`: warnings on all three compilers, in a function and a lambda.
- `return args...[I];` from a function returning `int&&`: accepted by GCC 16.2, rejected by Clang
  23.1 (recorded as a divergence; the published example avoids the construct).
- Template-instantiation depth: GCC 900, Clang 1024, MSVC 1000 (error C2999). Fold expressions over
  5000 elements: Clang 23.1 stops at its expression-nesting limit of 2048 (`-fbracket-depth` raises
  it), GCC 16.2 was killed by Compiler Explorer's resource limits, MSVC 19.51 compiled it; 1000 and
  2000 elements compiled on GCC and Clang.
- Diagnostics of an unconstrained, an `enable_if` and a concept-constrained `average` (GCC and Clang),
  and the ambiguity of duplicated and negated atomic constraints on the three compilers.
- `enable_if` in two defaulted type template parameters: a redefinition error on the three compilers.
- `static_assert(false)` in a discarded `if constexpr` branch in C++17 mode: accepted by all three.
- Assembly at `-O2`: CRTP against deducing `this` (GCC, Clang); `std::visit` against a `switch` with 3
  and 12 alternatives on libstdc++, libc++ and the Microsoft STL; expression template against plain
  operators (GCC, Clang); the `if consteval` CRC-32C function (GCC, Clang, MSVC); the reflection
  serialiser (GCC); the C++17 `FunctionRef` consumer (GCC, Clang).
- `std::move_only_function` in-place limits with a counting `operator new`: libstdc++ 16 (40 bytes,
  in place up to 24 bytes) and the Microsoft STL 19.51 (64 bytes, in place up to 56 bytes); a callable
  with a potentially throwing move is allocated on both; `copyable_function` and `function_ref` sizes
  on libstdc++ 16.
- The dangling `std::max` case: ASan `stack-use-after-scope` on GCC at `-O1` and Clang at `-O0`,
  nothing on Clang at `-O1`; GCC's `-Wdangling-reference` fired with `-Wextra`, not with `-Wall` alone.
- `std::iota_view`'s iterator models `std::random_access_iterator` while its `iterator_category` is
  `input_iterator_tag` (three compilers); `sizeof(std::variant<Add, Reset>)` is 16 on the three
  libraries.
- `-ftime-report` on GCC 16.2 for the depth example (excerpt quoted).

Not executed: the build-measurement commands (`-ftime-trace` over a project, ClangBuildAnalyzer,
`vcperf`) need a local build; they are checked against their documentation and marked "not executed
here" in the skill.

## 3. Errors and dated statements found in the inputs

Books (read for topics; nothing copied):

- *C++ Template Metaprogramming* (Di Gennaro, 2015), section 3.2: the recursive `digit` metafunction
  uses an undeclared lower-case `i` for its parameter `I`; the listing does not compile as printed.
- *Modern C++ Design* (Alexandrescu, 2001), section 1.8, footnote: says that for an unused member
  function of a class template the compiler does no semantic checking and "symbols are not looked
  up". Under two-phase lookup (C++98 onward, implemented by GCC and Clang, and by MSVC under
  `/permissive-` since Visual Studio 2017 15.3) non-dependent names are looked up and checked at the
  definition. The skill states the current rule (`lookup-and-customisation.md`, section 1).
- *Effective Modern C++* (Meyers, 2015), Item 2: `auto x4{ 27 };` is described as deducing
  `std::initializer_list<int>`. N3922, applied as a defect report against C++11, made it `int`; the
  skill states the current rule. Item 30's "declaration-only integral `static const` data members"
  failure case no longer applies to `static constexpr` members (implicitly `inline` since C++17); the
  skill says so.
- *Expert C++*, second edition (2023): in the specialisation-and-overloading section, `tyename` and
  `F<int>(i)` are typos for `typename` and `f<int>(i)`; the SFINAE example declares `template <long X>`
  but uses `I`, and the text calls the function `div` while the code names it `dismem`, so the listing
  does not compile; in the concepts section `operator+` is declared to return `bool` but returns a
  `Money`, `concept addable = requires (T obj) {obj + obj;}` lacks the final semicolon, and the C++20
  iterator concepts are called `readable` and `writable` (the standard names are
  `std::indirectly_readable` and `std::indirectly_writable`).
- *Functional Programming Using Modern C++* (Alheraki, 2025), section 10.1: the expression-template
  example declares `template <typename E1, typename E2> operator+(const E1&, const E2&)` with no
  constraint, so it matches every pair of types its namespace or ADL brings in; its nodes hold every
  operand by `const&`, so an expression stored with `auto` dangles, which the text does not mention;
  the matrix-product version is presented as avoiding intermediate matrices and "fusing" the work,
  without saying that lazy evaluation is wrong when the destination aliases an operand (`A = A * B`)
  and recomputes each element on every read. The skill's version constrains the operators, holds
  temporary nodes by value, and lists the pitfalls with Eigen's documentation as the source.
- *C++ Primer*, fifth edition (2013), section 16.2.6: says that after `s2 = std::move(s1)` the
  moved-from string "has indeterminate value". The standard library leaves moved-from objects in a
  valid but unspecified state; "indeterminate value" is the term for uninitialised objects. Section
  16.1.5 says an explicit instantiation definition instantiates every member; since C++20 members
  whose constraints are not satisfied are not instantiated (`temp.explicit`).

Discrepancies between sources, resolved in favour of the primary one:

- P0848R3 (conditionally trivial special members): cppreference's C++20 support table lists Clang
  16; Clang's own status page lists Clang 19. The skill cites Clang 19 from Clang's page.
- The kit's C++26 reference lists `std::function_ref` constructors without naming the binding form;
  the current draft and libstdc++ 16 use `std::constant_wrapper` (`std::cw`) where earlier drafts
  had `std::nontype` (P3948R1, per the libstdc++ commit). The skill states both and the version that
  has each.
- MSVC 19.51 reports `__cpp_constexpr` as `202002L` with `/std:c++latest` although the kit's C++23
  reference lists C++23 `constexpr` relaxations as implemented in 19.51; the skill tells readers that a
  macro guard under-reports MSVC.

Errors caught in this skill's own drafts before publication (kept here because they are easy to
repeat): a fold expression was first described as having "no depth at all" (it is nested as deep as
the pack is long, and failed at 5000 elements on two compilers); GCC's `-Wdangling-reference` was
first attributed to `-Wall` (the manual and the test say `-Wextra`); an explicit destructor call
`source->~F()` on a closure type compiled on GCC and Clang but failed on MSVC 19.51 (C2300), so the
example uses `std::destroy_at`.

## 4. Left open

Nothing is marked "unconfirmed" in the skill. Points the maintainer may want to know:

- The titles of P3795R2 and P4156R0, which cppreference and GCC's status page group with the
  reflection papers, could not be confirmed; the skill lists only the seven papers whose titles Herb
  Sutter's Sofia report gives.
- ClangBuildAnalyzer's latest release number could not be read (github.com refused automated
  fetches); the skill names the tool and its documented commands without a version.

## 5. For the coordinator

- No change is needed in `THIRD-PARTY-NOTICES.md` (no skill-pack content; books are listed in the
  skill's `NOTICE.md`), and no `eng/check-kit.sh` exception is needed.
- `bash eng/check-kit.sh` on 2026-11-30 reported no problem in this skill's files; it reported
  `skills/cpp-data-messaging: no SKILL.md`, which belongs to another task in progress.
- The kit's C++20 reference row for concepts gives P0848R3 as Clang 19 and cppreference says 16;
  Clang's status page agrees with the kit (no change needed there).


## Final revision (2026-11-30)

A second, independent read of every file of the skill (SKILL.md, NOTICE.md and the eight reference
files), with the riskiest claims checked again against primary sources and by compiling.

### Changes

| File | Was | Now | Source |
|---|---|---|---|
| references/lookup-and-customisation.md | optional `typename` (P0634R3): "MSVC 19.29" | "MSVC 19.28 (Visual Studio 2019 16.9 ...; cppreference lists 19.29)" | Microsoft's conformance table (VS 2019 16.9); Compiler Explorer: a return type and an alias declaration without `typename` fail on 19.28 / VS 16.8 (C4346, C2061) and compile on 19.28 / VS 16.9 and 19.29 / VS 16.10 with `/std:c++latest /permissive-` |
| references/deduction-forwarding-variadics.md | value template parameters: "a pointer argument cannot point to a string literal or into an array element" | cannot point to a string literal; before C++20 also not to a subobject such as an array element | Compiler Explorer: `At<&table[1]>` is rejected by GCC 16.2, Clang 23.1 and MSVC 19.51 in C++17 mode and accepted in C++20 mode (P1907R1) |
| references/deduction-forwarding-variadics.md | "(`cpp-standards`, C++23 reference)" | the in-repo path `.claude/skills/cpp-standards/references/cpp23.md` | REVISE item 6 |
| references/static-dispatch.md | the policy example called `ring.push(...)` three times and ignored the `bool` that reports a refused push | the three results are kept and checked in `main`'s return value (an ignored result of a call that can fail, a defect pattern the coordinator asked every reviewer to look for) | compiled again on the six configurations: pass |
| NOTICE.md | pointed readers to `docs/reviews/cpp-templates-generic-programming.md` "in the kit's repository" | says the review log is kept by the braniac-cpp project and is not part of the kit copied into a repository (the path does not exist in a repository that uses the kit) | REVISE item 6; the same wording issue was noted for `low-latency-hpc-engineering` in the coordinator's follow-ups |

### Re-verified and found correct

- Clang 23.1 stops a fold expression over 3000 elements with "exceeded expression nesting limit of
  2048", and `-fbracket-depth=4000` lets it compile (Compiler Explorer).
- GCC 16 release notes: nested diagnostics are the new default and "-fno-diagnostics-show-nesting or
  -fdiagnostics-plain-output" restore the old output; reflection is "enabled by -std=c++26
  -freflection"; C++20 modules "must be enabled by -fmodules". GCC manual: `-freflection` "Enable
  experimental C++26 Reflection"; `-Wdangling-reference` "is enabled by -Wextra".
- Feature-test macros (probe of 2026-11-30, see `docs/reviews/cpp-standards-family.md`): GCC 16.2
  without `-freflection` defines no reflection macro and defines `__cpp_expansion_statements`
  202506L; `__cpp_constexpr` is 202406L on GCC 16.2 and Clang 23.1 and 202002L on MSVC 19.51;
  `__cpp_pack_indexing` 202311L on GCC 15 and 16 and Clang 21 to 23, absent on MSVC 19.51;
  `__cpp_nontype_template_args` 201411L on Clang 23.1; `__cpp_deduction_guides` 201703L on Clang
  23.1; `__cpp_lib_function_ref` and `__cpp_lib_copyable_function` only in libstdc++ 16;
  `__cpp_lib_move_only_function` absent from libc++ 21 to 23.
- The measured `std::function` in-place limits quoted in SKILL.md and type-erasure.md (16 bytes and
  trivially copyable only in libstdc++, 24 in libc++, 48 in the Microsoft STL; `sizeof` 32 / 48 / 64)
  were measured again for `cpp-stl` and agree; they also agree with FACTS.md, as do the
  `move_only_function` sizes, the `function_ref` and `std::cw` statement, MSVC's ignored
  `[[no_unique_address]]` and the `std::visit` code-generation table.
- Clang status page: P0848R3 Clang 19, P1814R0 Clang 19 partial (macro not updated), P2582R1 no,
  P1306R5 Clang 23 partial, P2996 no, P2662 Clang 19.

### Compiled

Eight blocks were compiled again on the six configurations of section 1 (GCC 16.2, Clang 23.1 with
libstdc++ and with libc++, MSVC 19.51, and GCC and Clang under ASan and UBSan), and run wherever they
have `main`: static-dispatch.md blocks 1, 4 and 5 (CRTP and deducing `this`, `std::variant` against
`switch`, expression templates); type-erasure.md block 2 (the never-allocating `InplaceTask` with its
counting `operator new`); compile-time-programming.md blocks 1 and 3 (the `if consteval` CRC-32C, and
the reflection serialiser with `-freflection` on GCC); compile-cost-and-diagnostics.md block 1
(recursion, fold and flat expansion); deduction-forwarding-variadics.md block 8 (class-type and `auto`
template parameters, next to the edited row). All 48 builds passed. The one code change of this
revision (static-dispatch.md block 2, the `Ring` policies) was then compiled and run again on the six
configurations: pass.

Two defect patterns were searched for in every block: a call with side effects inside `assert` (the
skill's examples use no `assert`; they report through `main`'s return value or `static_assert`), and
an ignored return value of a call that can fail (only the `Ring::push` calls above). Compiler Explorer
executes MSVC programs; the MSVC builds of the skill's blocks were run, as section 2 says.

### Not settled

Nothing new. The two points of section 4 (titles of P3795R2 and P4156R0; ClangBuildAnalyzer's release
number) are unchanged; neither is stated as fact in the skill.
