# Log: cpp-standards, cpp-coding-standards, cpp-modern-idioms

These three skills were written in phase 1b (kit 0.2.0, 2026-11-25) with their sources listed inside
each file and had no review log of their own. Later rounds touched `cpp-standards` in places; those
changes are recorded in `docs/reviews/shared-cpp-references.md` (addenda of 2026-11-27 and 2026-11-30:
the volatile compound-assignment row, structured binding as a condition, MSVC `<format>` under
`/std:c++20`, `[[carries_dependency]]` on MSVC). This file records the final revision.

Files: `kit/.claude/skills/cpp-standards/SKILL.md` and `references/cpp11.md`, `cpp14.md`, `cpp17.md`,
`cpp20.md`, `cpp23.md`, `cpp26.md`; `kit/.claude/skills/cpp-coding-standards/SKILL.md` and `NOTICE.md`;
`kit/.claude/skills/cpp-modern-idioms/SKILL.md` and `NOTICE.md`.

## Final revision (2026-11-30)

### How it was checked

- Every file was read from start to end.
- Pages fetched on 2026-11-30: isocpp.org/std/status; herbsutter.com (list of posts and the trip report
  of 2026-11-21); learn.microsoft.com (`/std` reference, the language conformance table updated
  2026-10-16, "What's new for MSVC Build Tools" updated 2026-11-20); devblogs.microsoft.com ("MSVC
  Build Tools version 14.52 now generally available", 2026-11-16); cmake.org 4.5.1 documentation
  (`CXX_STANDARD`, `cmake-cxxmodules(7)`); gcc.gnu.org (GCC 16 changes, C++ dialect options, warning
  options, libstdc++ status); clang.llvm.org (C++ status); libcxx.llvm.org (C++17 status);
  en.cppreference.com (`compiler_support/20`, `attributes/carries_dependency`,
  `string/basic_string/to_string`); eel.is/c++draft (`algorithms.parallel.defns`, `cpp.cond`,
  `depr.impldec`, `diff.cpp23`); timsong-cpp.github.io/cppwp/n4659 (`algorithms.parallel.exec`); the
  C++ Core Guidelines source (raw `CppCoreGuidelines.md` from the isocpp repository).
- Feature-test macro probes on Compiler Explorer: one program printing 120 language and library
  macros, run on GCC 13.2 (`-std=c++2b`), 14.1, 15.1 and 16.2 (`-std=c++26`), Clang 23.1 with
  libstdc++, Clang 21.1, 22.1 and 23.1 with `-stdlib=libc++`, and MSVC 19.51 (`/std:c++latest`).
- Flag and default probes: `-std=c++26`/`c++2c` (GCC 13.4, 14.1; Clang 16.0, 17.0.1),
  `-std=c++23`/`c++2b` (GCC 10.5, 11.1; Clang 11.0.1, 12.0.1, 16.0, 17.0.1), `-std=c++20`/`c++2a`
  (GCC 9.5, 10.1; Clang 10.0), `-std=c++17`/`c++1z` (Clang 4.0.1, 5.0), `-std=c++14`/`c++1y`
  (Clang 3.4.1, 3.5), `/std:c++23` and `/std:c++26` on MSVC 19.51, and `__cplusplus` without `-std`
  on GCC 6.5, 10.5, 15.3, 16.2 and Clang 22.1, 23.1.

### Changes

| File | Was | Now | Source |
|---|---|---|---|
| cpp-standards/SKILL.md | "Related skills" named two skills without a path | in-repo paths, plus `cpp-stl` and `cpp-templates-generic-programming` | REVISE item 6; `eng/check-kit.sh` |
| cpp-standards/SKILL.md | no hot-path guidance | one bullet in section 2: a newer standard is not a performance change by itself; which features change generated code; changing `-std` can change library ABI (GCC 16 lists ABI changes in C++20 components, experimental before 16) | gcc.gnu.org/gcc-16/changes.html; `.claude/rules/hot-path.md` |
| cpp-standards/SKILL.md | checked 2026-11-25 | adds the 2026-11-30 re-check | this revision |
| cpp11.md, cpp14.md, cpp17.md, cpp20.md, cpp23.md, cpp26.md | example notes: compiled 2026-11-25 (cpp17 and cpp20 on Clang 22.1.0) | each adds the 2026-11-30 rebuild on GCC 16.2, Clang 23.1 (both libraries), MSVC 19.51 and the sanitizers, and its result | the builds below |
| cpp-modern-idioms/SKILL.md | compiled 2026-11-25 | adds the 2026-11-30 rebuild | the builds below |
| cpp11.md | `[[carries_dependency]]` "removed in C++26"; `<codecvt>` and `<strstream>` "removed in C++26" | "removed in the C++26 draft" | `kit/.claude/rules/cpp-standard.md` (C++26 is a draft) |
| cpp11.md | implicit copy deprecation "Still only deprecated in C++17; no removal confirmed" | "Still deprecated, not removed, in the C++26 draft ([depr.impldec])" | eel.is/c++draft/depr.impldec |
| cpp14.md | "it is the default mode of GCC 6.1 through GCC 10" | "`gnu++14` is the default of GCC 6.1 through GCC 10" (the default is the GNU dialect) | GCC 6.5 and 10.5 report `__cplusplus` 201402L without `-std` |
| cpp17.md | "with `par_unseq` the callable must not lock or allocate" | must not call a library function that synchronizes with another call, such as locking a mutex; memory allocation and deallocation are exempt | N4659 [algorithms.parallel.exec] paragraph 5; current draft [algorithms.parallel.defns] paragraph 5 (which also exempts lock-free atomic read-modify-write operations) |
| cpp17.md | libstdc++ parallel algorithms: "the program must link against Intel TBB 2018 or later (`-ltbb`) once `<execution>` is included" | the manual's statement, attributed to the manual; without the TBB headers GCC 10 and later select a serial backend, GCC 9.1 does not compile; libc++ 23 only with `-fexperimental-library` | libstdc++ manual, status note 3; Compiler Explorer (no TBB): GCC 9.1 fails, GCC 10.1 and 16.2 define `_PSTL_PAR_BACKEND_SERIAL` and run `par` |
| cpp17.md | `hardware_*_interference_size`: availability only | adds that GCC derives the value from `-mtune`, that GCC 16.2 warns (`-Winterference-size`, on by default) when a header uses it, and to keep it out of an ABI | GCC warning options manual; Compiler Explorer: no warning in the main file, a warning with notes when the same code is in a header (`# 1 "counters.h"`), default value 64 |
| cpp20.md | CMake modules: "Ninja 1.11 or newer or Visual Studio 2022 generators ...; CMake does not support header units" | adds the Visual Studio 18 2026 generator and clang-cl 19.1 (CMake 4.4, Ninja only); "CMake 4.5 still does not support header units" | cmake.org 4.5.1 `cmake-cxxmodules(7)` |
| cpp23.md | `std::stacktrace` libstdc++ "14 (partial in 12)" | adds "GCC 16.2 links it only with `-lstdc++exp`" | Compiler Explorer: link fails without the flag, runs with it; FACTS.md |
| cpp23.md | formatting ranges, libstdc++ "15" | "15 (the macro only from 16)" | Compiler Explorer: `std::format("{}", vector)` works on GCC 15.1 (fails on 14.1); `__cpp_lib_format_ranges` undefined on 15.1, 202207L on 16.2 |
| cpp23.md | `import std` in CMake: "GCC 15+" | "GCC 15+ (16+ on macOS)"; "GCC 16 still requires `-fmodules`" | `cmake-cxxmodules(7)` 4.5.1; GCC 16 changes ("must be enabled by -fmodules") |
| cpp23.md | note on testing MSVC by version | adds: a minimal CTAD-through-inherited-constructors case compiles on MSVC 19.30 and later, before the listed 19.51, and macros lag on GCC (`__cpp_lib_format_ranges`, `__cpp_deduction_guides` 202207L only in GCC 16 although GCC 14 performs that CTAD) | Compiler Explorer: MSVC 19.30, 19.40, 19.44, 19.50, 19.51 accept; GCC 13.4 rejects, 14.1 accepts; macro probes |
| cpp26.md | status "as of 2026-11-25" | re-checked 2026-11-30, no change | herbsutter.com (no post after 2026-11-21); isocpp.org/std/status |
| cpp26.md | "Removed from the language" did not list `[[carries_dependency]]` | listed | eel.is/c++draft/cpp.cond Table 21 (no `carries_dependency`); cppreference "removed in C++26" |
| cpp-coding-standards/SKILL.md | "(`cpp-standards` skill)" | the in-repo path | REVISE item 6 |
| cpp-coding-standards/SKILL.md | "Titles are quoted as written" while some title cells carry a standard tag or "(the "rule of zero")" | says that such tags and glosses are the kit's | Core Guidelines source: the six cells differ only by those additions |
| cpp-coding-standards/SKILL.md | no hot-path guidance beyond the Per rules | a paragraph after Per.19 pointing to `.claude/rules/hot-path.md` (steady-state allocation, system calls, locks, cache layout, static dispatch, percentiles to p99.99 and the maximum) | `.claude/rules/hot-path.md` |
| cpp-modern-idioms/SKILL.md | "(`cpp-standards` skill)", "see `cpp-coding-standards`", "Related skills" without paths | in-repo paths; `cpp-stl` and `cpp-templates-generic-programming` added | REVISE item 6 |
| cpp-modern-idioms/SKILL.md | C++23 example used `std::is_same_v` and `std::decay_t` without `<type_traits>` | `#include <type_traits>` added (the page says every example is a complete translation unit; SF.10) | compiled again (below) |
| cpp-modern-idioms/SKILL.md | no hot-path guidance | three short additions: the cost of `shared_ptr` copies on a hot path; node-based containers allocate per element (measured 1000 allocations per 1000 inserts on three libraries); the measured in-place limits of `std::function` (16 bytes and trivially copyable only / 24 / 48) | Compiler Explorer measurement with a counting `operator new` on libstdc++ 16, libc++ 23 and MSVC STL 19.51; agrees with FACTS.md |

### Re-verified and found correct

- C++26 status: first DIS ballot not approved (five national bodies voted Disapprove), Búzios vote
  111 / 9 / 8, the four papers adopted, second ballot not yet scheduled (Herb Sutter, 2026-11-21).
  isocpp.org says only that C++23 is published and C++26 work is under way.
- MSVC: `/std:c++14` is the default and lowest mode (no mode below C++14 since VS 2017) and keeps some
  C++17 features; `/std:c++20` implies `/permissive-`; `/std:c++23preview` since VS 2022 17.13;
  `/std:c++23` in Build Tools 14.52 (VS 2026 18.12 and LTSC 18.11, November 2026) with
  `/std:c++23preview` deprecated; STL C++23 feature complete in 14.52 with constexpr `<cmath>` opt-in
  under `/Zc:cmath`; MSVC 19.51 ignores `/std:c++23` and `/std:c++26` with D9002 (compiled).
- CMake `CXX_STANDARD` values: 17 (3.8), 20 (3.12), 23 (3.20), 26 (3.25); `import std` from 4.5,
  Ninja only, Clang 18.1.2, MSVC 14.36, GCC 15.
- Standard switches: GCC 14.1 and Clang 17.0.1 are the first to accept `-std=c++26`/`c++2c`;
  GCC 11.1 accepts `-std=c++23` and `-std=c++2b`, GCC 10.5 rejects `c++2b`; Clang 12 accepts `c++2b` and
  Clang 17 `c++23`; GCC 10 and Clang 10 accept `-std=c++20`, GCC 9.5 only `c++2a`; Clang 5 accepts
  `c++17`, Clang 4 only `c++1z`; Clang 3.5 accepts `c++14`, 3.4 only `c++1y`.
- Defaults: GCC 16.2 compiles as C++20 (`__cplusplus` 202002L) and its release notes say so; GCC 15.3
  as C++17; GCC 6.5 and 10.5 as C++14; Clang 22.1 and 23.1 as C++17.
- Library rows probed by macro (all agree with the files): libstdc++ `ranges::to` 14, container range
  constructors 15, `mdspan` 16, `flat_map`/`flat_set` 15, `print` 14, `generator` 14,
  `move_only_function` 12 (defined on 13.2), `start_lifetime_as` 16, `forward_like` 14, `out_ptr` 14,
  `bind_back` 14, `views::concat` 15, the C++26 rows of `cpp26.md` (inplace_vector 202603L,
  function_ref 202603L, copyable_function, optional<T&>, saturation 202603L, contracts, format
  202603L, indices, cache_latest, as_input, submdspan, aligned_accessor, indirect, polymorphic,
  string subview, debugging 202403L); libc++ `zip` 22, `enumerate`, `stride`, `fold` 23, no `chunk`,
  `slide`, `cartesian_product`, `as_const`, `generator`, `stacktrace`, `spanstream`,
  `move_only_function`, `start_lifetime_as`, `atomic<shared_ptr>`, special math functions or
  parallel algorithms (without `-fexperimental-library`); `<chrono>` macro 201611L (calendars
  partial); `is_within_lifetime` and `string_subview` 22; `text_encoding` and saturation's new names
  23; MSVC STL 19.51 has every C++23 row listed and none of the C++26 rows marked "no".
- Language rows probed by macro: pack indexing GCC 15 / Clang (21 to 23 tested); placeholder `_` GCC
  14; `= delete("reason")` GCC 15; `static_assert` message GCC 14; structured bindings 202403L on GCC
  15 and 202411L on GCC 16 and Clang 21 to 23; contracts, expansion statements, constexpr exceptions
  and constexpr virtual inheritance only on GCC 16; `#embed` GCC 15, absent on Clang 23.1; trivial
  unions and concept template parameters nowhere; MSVC 19.51 defines no C++26 language macro and
  reports `__cpp_constexpr` 202002L; GCC and Clang predefine `__cpp_digit_separators`, MSVC does not.
- libc++ versions in `cpp17.md`: floating-point `from_chars` fails on 19.1 and compiles on 20.1;
  `hardware_destructive_interference_size` absent on 18.1, present on 19.1; `<memory_resource>`
  missing on 15.0, present on 16.0. libc++'s C++17 status page still lists the parallel algorithms and
  the special math functions as "In Progress".
- Clang status page: coroutines "Partial" (complete except Windows), P0634R3 Clang 16, P1907R1 Clang
  18 partial, P0848R3 Clang 19, P1814R0 Clang 19 partial, P2582R1 no, P2718R0 Clang 20, P1306R5 Clang
  23 partial, P2996 and P2900 no, `#embed` Clang 24, pack indexing Clang 19.
- MSVC conformance table: P0634R3 VS 2019 16.9 (confirmed by compiling: 16.8 rejects a return type
  without `typename`, 16.9 and 16.10 accept), P1907R1 16.6, P0840R2 16.9, P1236R1 17.14, P1774R8
  `[[assume]]` "no", P2582R1 "no", P0847R7 17.13.
- C++ Core Guidelines (document dated Jun 14, 2026, still current): all 133 rule numbers and titles in
  `cpp-coding-standards/SKILL.md` match the headings of the source exactly, apart from the kit's
  tags; the 144 distinct rule numbers cited anywhere in the five skills of this revision all exist.
  The NL section calls itself "suggestions", NL.10 "a default to use only if you have a choice", and
  SF.8 calls `#pragma once` a vendor extension, as the skill says.
- `std::to_string` before C++26 relies on the current C locale for floating point; from C++26 it is
  specified through `std::format` and `1e-7` gives `"1e-07"` ([diff.cpp23]); the removals listed in
  `cpp26.md` match [diff.cpp23].
- FACTS.md items that touch these files agree with them: MSVC ignores the standard
  `[[no_unique_address]]`; `start_lifetime_as` support; volatile compound assignment;
  `__cpp_structured_bindings` values; MSVC `<format>` under `/std:c++20` from VS 2022 17.2 and VS 2019
  16.11.14; `import std` in CMake 4.5.

### Compiled

Every C++ block of the three skills was extracted from the files as they stand after this revision and
compiled through the Compiler Explorer API on six configurations: GCC 16.2, Clang 23.1 (libstdc++ 15,
Compiler Explorer's default) and Clang 23.1 with `-stdlib=libc++` (libc++ 23), each with
`-std=c++NN -Wall -Wextra -Wpedantic -Werror -pthread -O2`; MSVC 19.51 with `/std:c++NN` (`c++14` for
the C++11 file, `c++latest` for C++23 and C++26) `/W4 /WX /permissive- /EHsc /O2`; and GCC 16.2 and
Clang 23.1 with `-O1 -g -fsanitize=address,undefined -fno-sanitize-recover=all`. Blocks with `main`
were run on all six (MSVC included). Success means exit code 0, no diagnostic, and exit code 0 when
run.

| File | Blocks | Result |
|---|---|---|
| cpp-standards/SKILL.md | 1 | all pass |
| cpp11.md | 4 | all pass |
| cpp14.md | 5 | all pass |
| cpp17.md | 6 | all pass |
| cpp20.md | 5 | all pass |
| cpp23.md | 6 | all pass except the three failures the file states: `<generator>` missing in libc++ 23, `<mdspan>` missing in Compiler Explorer's libstdc++ 15 for Clang (both Clang configurations that use it), `std::move_only_function` missing in libc++ 23 |
| cpp26.md | 5 | all pass, except the documented one: the contracts example links on GCC 16.2 only with `-fcontracts` (built and run separately with the flag: prints `contracts: yes`); the reflection example was also built and run with `-freflection` (prints `reflection: yes, blue`) |
| cpp-coding-standards/SKILL.md | 14 | all pass (C++20; fragments without `main` compiled only) |
| cpp-modern-idioms/SKILL.md | 8 | all pass, including the C++23 block after the added `<type_traits>` |

54 blocks (blocks without `main` are compiled on the four non-sanitizer configurations only); no
code block was changed except the one include. Probe programs
(feature-test macros, standard switches, defaults, `-Winterference-size`, the parallel backend,
CTAD from inherited constructors, P0634R3 on MSVC 16.8 / 16.9 / 16.10, the allocation measurement)
are in the session's scratch folder and not published.

### Two defect patterns searched for

At the coordinator's request every block of the three skills was searched for a call with side
effects inside `assert` and for an ignored return value of a call that can fail. None of the blocks
uses `assert` (they check through `main`'s return value or `static_assert`). No result that reports a
failure is ignored: the `<filesystem>` example checks every `std::error_code`, the parsing examples
check `ec` and `ptr`, the C++26 `inplace_vector` example checks `try_push_back`. Results that are not
failures are left as written (`insert_or_assign`, which always succeeds; `try_emplace` of a key known
to be new in the idioms example), as are the return values of the output calls (`std::printf`,
`std::puts`, `std::println`, streams), which the examples do not check. Compiler Explorer executes
MSVC programs, and the MSVC builds above were run.

### Not settled, and for the coordinator

- Nothing in these files is left marked "unconfirmed".
- `kit/.claude/skills/advanced-cpp-engineering/references/concurrency-architecture.md` and
  `leetcode-session-format.md` said a `par_unseq` callable must not allocate (and, in the second, use
  non-lock-free atomics). The standard exempts allocation (N4659 and the current draft); the two
  sentences were corrected with the smallest edit, as REVISE.md allows when verification settles it.
  `concurrency-architecture.md` also says "libstdc++ needs TBB and `-ltbb`": that is the libstdc++
  manual's wording, but GCC 10 and later fall back to a serial backend without the TBB headers; the
  owner of that skill may want the nuance (not edited).

## Addendum (2026-11-30, coordinator)

`cpp-coding-standards/SKILL.md`: added F.48 ("Don't `return std::move(local)`") and C.66 ("Make move
operations `noexcept`") to the rule tables. Both are cited elsewhere in the kit (`rules/performance.md`
and `cpp-design-architecture/references/error-strategy.md`) and were missing from the verified list.
Titles copied from the C++ Core Guidelines source (`CppCoreGuidelines.md`, master, fetched 2026-11-30;
the section headings at lines 3938 and 6541).
