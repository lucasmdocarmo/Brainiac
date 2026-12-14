# Review log: code-reviewer-cpp

Technical review of `kit/.claude/skills/code-reviewer-cpp/`, done 2026-11-25 and 2026-11-26.
Scope of this log: `SKILL.md`, `assets/*`, `scripts/*.sh` and five files in `references/`
(architecture-review-patterns, code-smell-catalog, modernization-and-library-guide,
review-report-format, static-analysis-toolchain). The other nine reference files
(benchmarking-and-statistics, compiler-internals, cpp-hot-path-semantics, defect-taxonomy,
design-patterns, exception-safety, templates-and-compile-time, testing-and-correctness,
value-semantics-and-lifetime) belong to another reviewer (`docs/reviews/shared-cpp-references.md`)
and were not edited here.

How things were checked:

- Tools and flags: each tool's own documentation or source, fetched on the review days
  (clang.llvm.org, gcc.gnu.org, cmake.org, learn.microsoft.com, the Cppcheck and
  include-what-you-use repositories). clang-tidy itself was run through Compiler Explorer
  (tool `clangtidytrunk`, LLVM 24.0.0git) for `--verify-config`, `--list-checks` and a sample run.
- Language and library rules: en.cppreference.com, and compilation on Compiler Explorer with GCC 16.2
  (`g162`), Clang 23.1 (`clang2310`) and MSVC 19.51 (`vcpp_v19_51_VS18_6_x64`),
  `-std=c++NN -Wall -Wextra -Wpedantic -Werror -pthread` / `/std:c++NN /W4 /WX /permissive- /EHsc`.
- Sources are data only; nothing in them was executed.

"Depth" says how far the check went: **full** = every checkable statement matched to a source or a
compile/run; **read-through** = read line by line, the listed claims checked, the rest is judgement
or process text with nothing to look up.

---

## SKILL.md

Depth: full. Every path, every tool statement and every language statement was checked; the review
doctrine (roles, tone, report rules) is the author's and was kept.

Corrections:

| Was | Now | Source |
|---|---|---|
| "C++26 was ratified in March 2026 and GCC 16.1 (April 2026) supports most of it" | C++23 is the current published standard; C++26 is a draft as of November 2026; a C++26 feature is recommended only where the repo already builds as C++26 and is marked as draft. Points to `cpp-standards/references/cpp26.md` | `kit/.claude/skills/cpp-standards/references/cpp26.md` (first DIS ballot not approved; second ballot pending); https://isocpp.org/std/the-standard |
| Description: "a modern C++17/20/23/26 feature" | "a modern C++17/20/23 feature (or a C++26 draft feature)" | same |
| Step 1 read "`CMakeLists.txt`/`compile_commands.json`/build flags" with no link to the kit rule | Step 1 starts with the standard, as `.claude/rules/cpp-standard.md` requires, and names the places that rule names | `kit/.claude/rules/cpp-standard.md` |
| Nothing said about git; a review of "a diff" could be read as permission to run `git diff` | New paragraph under "Review contract": the review reads what the user points at and never runs a git command on its own, read-only ones included; it asks for the file list or the diff text | `kit/.claude/braniac/BRANIAC.md`, "Git: never without explicit authorization" |
| The heading "## Review contract — run this sequence, state the ... reasonably assume" ran over three lines, so only the first line rendered as a heading | A short heading and a normal sentence | Markdown: an ATX heading is one line (https://spec.commonmark.org/0.31.2/#atx-headings) |
| "no static analyzer reliably catches iterator invalidation from `erase()` inside a range-`for` over an `unordered_map`" | Removed. Replaced with "a clean run means the tools found nothing, not that the code is correct" | Unverifiable: no source for a statement about every analyzer. Reworded |
| Severity: Blocker = "will or already does cause data loss ... in a reachable path"; Major = "... or portable UB that has not yet manifested but will". Undefined behaviour therefore fitted both levels, and `static-analysis-toolchain.md` called every sanitizer finding a Blocker | Blocker = a correctness, security or memory-safety defect (undefined behaviour included) on a path that can execute, and every sanitizer finding until shown false. Major = structural flaw, or a Blocker-kind defect that no current path reaches. Praise is stated to be "not a defect level". Added the order and how a range in a reference ("Minor–Major") is resolved | Internal consistency (task item 5) |
| "at 10× scale, 10× team size" | "as the code or the team grows" | The factor was not a checkable figure |
| No rule on citing C++ Core Guidelines numbers | A number may be cited only if it is in the verified list in `cpp-coding-standards/SKILL.md` | Task item 5. The skill's own files cite no rule number (checked with a search for `[A-Z][A-Za-z]*\.[0-9]+` patterns) |
| Triage table: `void f(int, int, T&amp; result)` (HTML entity inside a code span prints literally) | `T& result` | CommonMark: entities are not decoded in code spans (https://spec.commonmark.org/0.31.2/#code-spans) |
| "Pre-C++11 workaround; return-by-value now works" | "Often a pre-C++11 habit; a returned local is moved or elided since C++11, and a returned prvalue is never copied since C++17" | https://en.cppreference.com/w/cpp/language/copy_elision ; https://en.cppreference.com/w/cpp/language/return |
| "`vector` reallocation silently falls back to copying" | "`std::vector` reallocation copies the elements instead of moving them when the type is also copyable" | https://en.cppreference.com/w/cpp/container/vector/reserve ; https://en.cppreference.com/w/cpp/utility/move_if_noexcept ; run on GCC 16.2 and Clang 23.1 (4 copies, 0 moves without `noexcept`; 0 copies, 4 moves with it) |
| Routing row "C++17→C++26" | "C++11 to C++23, or the C++26 draft" | cpp26.md as above |
| The nine shared reference files in `references/` were not named anywhere in `SKILL.md` | Seven routing rows name all nine with what each is for | Brief: `SKILL.md` lists its reference files. Paths checked on disk |
| No pointers to the kit's other skills | New section "Other skills in this kit": cpp-standards, cpp-coding-standards, cpp-modern-idioms, cpp-stl, cpp-testing, cpp-build-tooling, advanced-cpp-engineering, low-latency-hpc-engineering | Task item 5; every path exists (`eng/check-kit.sh`) |
| clang-tidy asset described as families "enabled" | "enabled by name (never `*`)", plus how it was verified | See the asset section below |
| `run-static-analysis.sh` "aggregates the results into one triaged summary" | "writes one log per tool into `<build_dir>/code-review-analysis/` and prints a finding count for each" | The script does not triage; it counts lines (read of the script) |

Checked and found correct: the YAML header (`name: code-reviewer-cpp`, `description`), every
`references/`, `assets/` and `scripts/` path named (all exist), the finding format, the triage rows
for `using namespace` in a header, RAII pairs, `catch (...)`, and `std::thread`/`static` state.
`license: Proprietary` in the header was left as the maintainer wrote it (the sibling skills carry the
same line).

Compile results: the claims above are covered by
`rev-frags.md` in the reviewer's scratch folder (3 programs: C++17 vector/`call_once`/`scoped_lock`/
`optional`, C++20 `jthread`/designated initializers/concepts/`span`, C++23 `expected`/`print`):
3 blocks x 3 compilers, 0 failures; 6 runs on GCC and Clang, all exit 0. `SKILL.md` itself has no
C++ code block.

---

## assets/clang-tidy-starter.clang-tidy

Depth: full. Every check name was matched against the clang-tidy 23.1 check list
(https://releases.llvm.org/23.1.0/tools/clang/tools/extra/docs/clang-tidy/checks/list.html, 568
entries) and the current list (https://clang.llvm.org/extra/clang-tidy/checks/list.html, 24.0.0git,
593 entries). The file was then given to clang-tidy trunk on Compiler Explorer:
`--verify-config` prints "No config errors detected"; `--list-checks` shows 458 enabled checks in the
eight named families and no other family; a sample translation unit confirmed which checks fire.
The file does not enable `*` (it starts with `-*` and adds families by name).

Corrections:

| Was | Now | Source |
|---|---|---|
| `-cert-err58-cpp` only. `cert-err58-cpp` is an alias of `bugprone-throwing-static-initialization`, and `bugprone-*` is enabled, so the check kept reporting (seen in the sample run: "initialization of 'g' with static storage duration may throw ... [bugprone-throwing-static-initialization]") | Both names disabled | https://clang.llvm.org/extra/clang-tidy/checks/cert/err58-cpp.html ; https://clang.llvm.org/extra/clang-tidy/checks/bugprone/throwing-static-initialization.html ; sample run before and after |
| Comment: `cert-err58-cpp` "flags static-init-order risk on every non-trivial global" | "flags every static or thread_local variable whose initializer may throw". The check is about exceptions thrown before `main`, not initialization order | same pages (CERT ERR58-CPP, "Handle all exceptions thrown before main() begins executing") |
| `-readability-uppercase-literal-suffix` only. `cert-dcl16-c` is an alias of it and `cert-*` is enabled | `-cert-dcl16-c` added | Alias table in the check list |
| `portability-*` enabled with nothing removed; `portability-avoid-pragma-once` reports every `#pragma once` | `-portability-avoid-pragma-once` added, with the reason. This also matches the kit's other starter file | https://clang.llvm.org/extra/clang-tidy/checks/portability/avoid-pragma-once.html (in the 23.1 list); `kit/.claude/skills/cpp-build-tooling/references/static-analysis-and-format.md` |
| Comment: `bugprone-easily-swappable-parameters` "flags nearly every function with two-or-more same-typed params" | "flags functions with adjacent parameters of the same or convertible types" | https://clang.llvm.org/extra/clang-tidy/checks/bugprone/easily-swappable-parameters.html |
| `CheckOptions` as a list of `key:`/`value:` pairs (the pre-15 form) | The mapping form the current documentation shows, with the note that it needs clang-tidy 15 or later | https://clang.llvm.org/extra/clang-tidy/index.html ; https://releases.llvm.org/15.0.0/tools/clang/tools/extra/docs/ReleaseNotes.html |
| No note on aliases, `HeaderFilterRegex`, `WarningsAsErrors`, or `modernize-*` and the project's standard | Short comments added for each, pointing to the kit's build-tooling reference for the CI form | https://clang.llvm.org/extra/clang-tidy/index.html (option descriptions) |

Checked and found correct: the family globs; `-cppcoreguidelines-avoid-magic-numbers` together with
`-readability-magic-numbers` (alias pair, both already listed);
`cppcoreguidelines-pro-bounds-pointer-arithmetic`, `cppcoreguidelines-pro-type-reinterpret-cast`,
`modernize-use-trailing-return-type`, `readability-identifier-length` (no aliases); the options
`readability-identifier-naming.ClassCase`, `.FunctionCase`, `.VariableCase`, `.PrivateMemberSuffix`
with the values `CamelCase` and `camelBack`
(https://clang.llvm.org/extra/clang-tidy/checks/readability/identifier-naming.html);
`performance-move-const-arg.CheckTriviallyCopyableMove`
(https://clang.llvm.org/extra/clang-tidy/checks/performance/move-const-arg.html); the keys
`WarningsAsErrors`, `HeaderFilterRegex`, `FormatStyle: file`; `NOLINTBEGIN`/`NOLINTEND`.

Difference from the kit's other starter file, left on purpose: this one does not enable `misc-*` and
`concurrency-*`, keeps `WarningsAsErrors` empty (a review run reports, it does not gate) and sets
naming options. The maintainer may want one file instead of two.

## assets/code-review-checklist.md, assets/review-report-template.md

Depth: read-through. Process text with no tool or language facts beyond names already checked above
(`codebase-inventory.sh`, clang-tidy, cppcheck, ASan/UBSan, IWYU). The template's sections match
`references/review-report-format.md` one for one. No change.

---

## references/static-analysis-toolchain.md

Depth: full. Every flag, option, tool name and tool statement was matched to the tool's own
documentation or source, or tried on a compiler.

Corrections:

| Was | Now | Source |
|---|---|---|
| "A published test of cppcheck, PVS-Studio, and clang-tidy against known-buggy snippets found real bugs ... that none of the three flagged" | Removed (no source given, none found). Replaced by "none claims to find every defect" | Unverifiable; removed |
| Warning list ended in `-Wuseless-cast` with no compiler named | The list is for GCC and Clang; `-Wuseless-cast` is named as GCC-only | https://gcc.gnu.org/onlinedocs/gcc/Warning-Options.html (has it); https://clang.llvm.org/docs/DiagnosticsReference.html (does not); Clang 23.1 on Compiler Explorer: "unknown warning option '-Wuseless-cast' [-Wunknown-warning-option]". The other thirteen flags are in both manuals and were accepted by GCC 16.2 and Clang 23.1 |
| Nothing on where the flags go | They are compile options of the target; `cmake --build build -- <flags>` gives them to the build tool, not the compiler. MSVC set and `CMAKE_COMPILE_WARNING_AS_ERROR` (3.24) named | https://cmake.org/cmake/help/latest/manual/cmake.1.html#build-a-project ; `kit/.claude/braniac/BRANIAC.md` |
| "GCC's `-fanalyzer`, Clang's `--analyze` (scan-build), and MSVC's `/analyze` ... run whichever matches the project's primary compiler" | Clang `--analyze` and MSVC `/analyze` kept. GCC `-fanalyzer` is stated as not suitable for C++ code | https://gcc.gnu.org/onlinedocs/gcc/Static-Analyzer-Options.html ("only suitable for use on C code in this release"); https://gcc.gnu.org/gcc-16/changes.html ("usable on simple C++ examples ... not likely to be usable on production C++ code") |
| "a dataflow layer"; `clang-analyzer-*` = "Full dataflow analysis" | "path-sensitive, inter-procedural analysis based on symbolic execution" (the analyzer's own description) | https://clang.llvm.org/docs/ClangStaticAnalyzer.html |
| "`--analyze` (scan-build)" as if one thing | `--analyze` is the driver option; `scan-build` and CodeChecker drive it over a project | https://clang.llvm.org/docs/analyzer/user-docs/CommandLineUsage.html ; https://clang.llvm.org/docs/ClangCommandLineReference.html |
| "The highest-value single tool ... hundreds of checks" | "Usually the first tool to add", with the count from the 23.1 list (568 names, aliases included) | https://releases.llvm.org/23.1.0/tools/clang/tools/extra/docs/clang-tidy/checks/list.html |
| `portability-*`: "Platform-assumption bugs: `restrict` misuse, endianness, type-size assumptions" (none of these is a portability check) | The six checks the group has in 23.1, described from their pages | Check list; https://clang.llvm.org/extra/clang-tidy/checks/portability/ (no-assembler, simd-intrinsics, restrict-system-includes, std-allocator-const, avoid-pragma-once, template-virtual-member-function) |
| `cppcoreguidelines-*`: "Enforces the C++ Core Guidelines directly" | "Checks for a subset of the C++ Core Guidelines" | Check list |
| `bugprone-*`: "misplaced pointer arithmetic" | "pointer arithmetic misplaced inside an allocation call" (`bugprone-misplaced-pointer-arithmetic-in-alloc`) | Check list |
| "Run it via `run-clang-tidy.py` (ships with LLVM)" | `run-clang-tidy` (source file `run-clang-tidy.py`); a single-file command with `-p build`; warning that flags after `--` make clang-tidy skip `compile_commands.json`; alias note | https://raw.githubusercontent.com/llvm/llvm-project/main/clang-tools-extra/clang-tidy/tool/run-clang-tidy.py ; https://clang.llvm.org/extra/clang-tidy/index.html ; `clang/lib/Tooling/CommonOptionsParser.cpp` (a fixed database from the command line is tried first) |
| "Cppcheck is deliberately unsound (it accepts missing some bugs to keep false positives near zero), and its bug database and clang-tidy's rarely find the exact same defects" | The manual's own statement of the goal; "overlap only in part" without a frequency | https://github.com/danmar/cppcheck/blob/main/man/manual.md (Introduction) |
| `--project=compile_commands.json` (file in the current directory) | `--project=build/compile_commands.json`, with what `--enable=all` and `--inconclusive` do in the tool's own words | Cppcheck help text in https://github.com/danmar/cppcheck/blob/main/cli/cmdlineparser.cpp |
| `iwyu_tool.py -p .`; "Needs a mapping file for STL/Boost headers ... use the mapping files that ship with the IWYU project" | `-p build`; IWYU has built-in mappings; a mapping file is for third-party libraries; the project no longer ships `.imp` files; `--export_mappings`; Clang version must match | https://github.com/include-what-you-use/include-what-you-use/blob/master/docs/IWYUMappings.md ("We used to ship `.imp` files ... We no longer do"); README (compatibility table, `iwyu_tool.py -p`) |
| PVS-Studio: "(general, 64-bit portability, OpenMP-specific); has direct CMake integration (CMake 4.3+)" | Diagnostic groups as its documentation lists them (no OpenMP group); the CMake statement kept and made exact (`CMAKE_<LANG>_PVS_STUDIO`, Makefile and Ninja generators) | https://pvs-studio.com/en/docs/warnings/ ; https://cmake.org/cmake/help/latest/release/4.3.html |
| Coverity "common in regulated or safety-relevant codebases ... worth it at scale"; CodeQL "strongest for security-specific patterns" | Neutral descriptions; CodeQL's C/C++ support stated | Market statements were not checkable. https://codeql.github.com/docs/codeql-overview/supported-languages-and-frameworks/ |
| "IWYU + `-ftime-trace`/ClangBuildAnalyzer" | `-ftime-trace` is Clang's; GCC 16.2 rejects it | https://clang.llvm.org/docs/ClangCommandLineReference.html ; GCC 16.2 on Compiler Explorer: "unrecognized command-line option '-ftime-trace'"; https://github.com/aras-p/ClangBuildAnalyzer |
| No statement that nothing is installed | One paragraph: the commands install nothing; a missing tool is a gap to report; pointer to the kit's build-tooling reference | Kit safety rules |

Checked and found correct: `-Wall -Wextra -Wpedantic -Wshadow -Wconversion -Wsign-conversion
-Wnon-virtual-dtor -Wold-style-cast -Wcast-align -Woverloaded-virtual -Wnull-dereference
-Wdouble-promotion -Wformat=2` (both manuals, both compilers); the examples given for `bugprone-*`,
`modernize-*`, `performance-*`; `--suppress=missingIncludeSystem`, `--error-exitcode`; MSVC
`/analyze` (https://learn.microsoft.com/en-us/cpp/build/reference/analyze-code-analysis); the
pointers to `advanced-cpp-engineering`'s `debugging-sanitizers.md` and `sanitizer-matrix.sh` (both
exist).

Not verified, left as the author's judgement: the layer order, "bring to a clean baseline, then gate
on a diff", and the one-line characterizations of Coverity and SonarQube.

## scripts/codebase-inventory.sh, scripts/run-static-analysis.sh

Depth: full read, `bash -n`, and a run of both on a sample tree in the scratch folder (Git Bash, GNU
find). Neither script runs git, `sudo`, an installer, a download or a delete. The inventory script
only reads; the analysis script writes only into `<build_dir>/code-review-analysis/`.

| File | Was | Now | Source |
|---|---|---|---|
| run-static-analysis.sh | IWYU count used `grep -Ec '^should (add\|remove)'`. IWYU prints "`<file>` should add these lines:", so the pattern never matched and the count was always 0 | `' should (add\|remove) these lines:$'`; also looks for `iwyu_tool` when `iwyu_tool.py` is absent | https://github.com/include-what-you-use/include-what-you-use/blob/master/iwyu_tool.py (`SHOULD_ADD_RE`, `SHOULD_REMOVE_RE`) |
| run-static-analysis.sh | `"${CFG_ARG[@]}"` with an empty array under `set -u` | `${CFG_ARG[@]+"${CFG_ARG[@]}"}` | Defensive: bash releases before 4.4 report an empty array as unbound under `set -u` (stated from the bash 4.4 change list, not re-fetched: **unconfirmed**; the new form is valid on every bash and was run on bash 5) |
| run-static-analysis.sh | cppcheck count pattern `\[[a-zA-Z0-9_]+\]$` | also allows `.` and `-` in the id | Cppcheck default template `{file}:{line}:{column}: {severity}: {message} [{id}]` in `cli/cmdlineparser.cpp` |
| run-static-analysis.sh | Header said it "aggregates the results into one triaged summary" | Says what it does: one log per tool and a count; states it installs nothing and runs no git; explains that `source_root` is a regular expression for run-clang-tidy | run-clang-tidy.py (`files` argument) |
| codebase-inventory.sh | File lists went through plain `xargs`, which splits a path at spaces | `xargs -r -d '\n'` | plain xargs splits its input at blanks (GNU findutils manual, xargs); the fixed script was run on a path containing spaces |
| codebase-inventory.sh | With no source files the script printed zero counts and ran greps on nothing | Prints one line and exits 0 | Run on an empty directory |
| codebase-inventory.sh | Looked for `compile_commands.json` only in the root and reported it MISSING otherwise; CMake writes it into the build directory | Searches the top three levels and prints where it is | https://cmake.org/cmake/help/latest/variable/CMAKE_EXPORT_COMPILE_COMMANDS.html |
| codebase-inventory.sh | `delete` count presented as raw `delete` use | Note added that it includes `= delete` and `delete[]` | Sample run (`= delete` was counted) |
| codebase-inventory.sh | TODO markers were counted per file-and-marker (`grep -o` prefixes the file name when given several files) | `-h` added so the table is per marker; `-H` on the two listings so a single file still shows its name | Sample run |
| codebase-inventory.sh | Header | States that it reads only, runs no git, and where the GNU tools come from on Windows and macOS | Read of the script |

Checked and found correct: `-config-file`, `-p` and the positional file regex of run-clang-tidy; the
cppcheck options; the clang-tidy finding pattern `file:line:col: warning|error:`; the prune list.
Not run here: the tool invocations themselves (no clang-tidy, cppcheck or IWYU is installed on the
review machine); they were checked against each tool's option list only.

---

## references/code-smell-catalog.md

Depth: full for the language and tool statements in every row (38 rows); the default severities and
the "detection" hints are the author's judgement and were kept, except where a severity contradicted
the scale in `SKILL.md`.

Corrections:

| Row | Was | Now | Source |
|---|---|---|---|
| Intro | No link to the severity scale or the repo's standard | Two sentences: ranges are resolved in the report; each fix names its standard | `SKILL.md`; `kit/.claude/rules/cpp-standard.md` |
| Naked owning raw pointer | "Blocker if it crosses an exception path" | "Blocker if a path that throws or returns early between the `new` and the `delete` can execute"; `unique_ptr` C++11, `make_unique` C++14 | Scale in `SKILL.md`; https://en.cppreference.com/w/cpp/memory/unique_ptr/make_unique |
| Dangling view | "silent UB, usually surfacing far from the assignment" | "undefined behaviour, and nothing requires a diagnostic" | https://en.cppreference.com/w/cpp/language/ub |
| Use-after-move | "A moved-from object has a valid but unspecified state" (true for standard library types only); "write-only" | Standard library objects: valid but unspecified unless the type says more; a user type: whatever its move operations leave. "assign-or-destroy only". The clang-tidy check's reach described from its page | https://en.cppreference.com/w/cpp/utility/move ; https://clang.llvm.org/extra/clang-tidy/checks/bugprone/use-after-move.html |
| `shared_ptr` cycle | "a leak that looks reachable, so classic leak detectors under-report it" | Removed; "the reference counts never reach zero, so neither object is destroyed" | No source for the detector claim; removed |
| RAII via paired calls | Lock types without standards | `lock_guard`/`unique_lock` (C++11), `scoped_lock` (C++17) | https://en.cppreference.com/w/cpp/thread/scoped_lock |
| Rule of 0/3/5 | "silently disables compiler-generated moves elsewhere, or documents a resource contract the class doesn't actually have" | The exact rule: a user-declared destructor or copy operation stops the implicit move operations, so a "move" copies; implicit copies of a class that frees in its destructor free twice | https://en.cppreference.com/w/cpp/language/move_constructor ("there is no user-declared destructor"); run on GCC 16.2 and Clang 23.1, compiled on MSVC 19.51: a class with `~T() {}` copied its member on `std::move`, the same class without it moved |
| Silent copy | `static_assert(std::is_nothrow_move_constructible_v<T>)` | Same, with the note that `_v` and the message-less `static_assert` are C++17 | Compiled as C++17 on all three |
| Move ops missing `noexcept` | "`std::vector` and friends fall back to copying ... one of the most common invisible C++11+ performance bugs" | `std::vector` only, with the condition (type is copyable) and the reason (strong guarantee); a move-only type is still moved. Frequency claim removed | https://en.cppreference.com/w/cpp/container/vector/reserve ; https://en.cppreference.com/w/cpp/utility/move_if_noexcept ; run (4 copies and 0 moves without `noexcept`, 0 and 4 with) |
| Output parameters | "return-by-value with guaranteed copy elision made it unnecessary" under a "pre-C++11" label (guaranteed elision is C++17) | Moved or elided since C++11; a prvalue is constructed in place since C++17; `optional` C++17, `expected` C++23 | https://en.cppreference.com/w/cpp/language/copy_elision |
| `assert`-only validation | "`assert` compiles out in release" | "`assert` does nothing when `NDEBUG` is defined"; check the repo's release flags | https://en.cppreference.com/w/cpp/error/assert |
| Exceptions as control flow | "Pays the throw-path cost repeatedly and inverts profiling — the 'cold' path looks hot" | What a throw does (exception object, unwinding), and "measure before calling it a performance finding" | Performance claim without a number or source; reworded |
| Template bloat | "duplicates code the linker cannot merge" | Merged only if the linker folds identical code: `--icf=all`/`--icf=safe` (lld), `/OPT:ICF` (MSVC) | https://github.com/llvm/llvm-project/blob/main/lld/docs/ld.lld.1 ; https://learn.microsoft.com/en-us/cpp/build/reference/opt-optimizations |
| Pre-concepts SFINAE | "pays SFINAE's unreadable errors ... on a toolchain that fixes both" | Neutral wording | Opinion stated as fact; reworded |
| Double-checked locking | "Missing the atomics/fences the pattern actually requires; UB on the fast-path read"; severity Major | The unlocked read races with the locked write: a data race, undefined behaviour. `call_once` C++11; function-local static initialised exactly once (C++11). "Major, Blocker if two threads can reach it" | https://en.cppreference.com/w/cpp/language/multithread ; https://en.cppreference.com/w/cpp/language/storage_duration ("the initialization occurs exactly once") |
| Unmanaged thread lifetime | `jthread` "auto-joins" | "its destructor requests stop and joins" | https://en.cppreference.com/w/cpp/thread/jthread |
| `std::endl` | "a syscall-adjacent cost" | "writes a newline and then flushes the stream, on every use" | https://en.cppreference.com/w/cpp/io/manip/endl |
| Non-elidable return | "Blocks NRVO, forcing a real copy or move"; "verify with ... `-fno-elide-constructors`" | Compilers generally cannot apply NRVO there; the container is moved (copied only without a move constructor); verify in generated code; NRVO is permitted, never required. The flag was dropped as a verification method: it disables elision, it does not show whether elision happened | https://en.cppreference.com/w/cpp/language/copy_elision ; https://gcc.gnu.org/onlinedocs/gcc/C_002b_002b-Dialect-Options.html |
| Missing `reserve()` | — | Added: growth is amortized constant; each reallocation moves everything and invalidates iterators | https://en.cppreference.com/w/cpp/container/vector/push_back |
| Vendored code | "`vcpkg`/`Conan`/`CPM.cmake`/pinned git submodule" | Manifest forms with what pins each; "changing how a repo gets its dependencies is the user's decision" | `kit/.claude/braniac/BRANIAC.md` foundation 5 |
| Section 6 heading | "`advanced-cpp-engineering`'s `concurrency-memory-model.md`" | The in-repo path | File exists |

Checked and found correct: `string_view`/`span` dangling description; `.get()` aliasing; `weak_ptr`
on the back-edge; PImpl cost (one indirection, one allocation per object); designated initializers
(C++20); `std::thread` destructor calling `std::terminate` when joinable
(https://en.cppreference.com/w/cpp/thread/thread/~thread); `std::jthread` and `stop_token` (C++20);
by-value versus `const T&`; `clear()` keeping capacity; the build and testing rows.

Compile results: the fragments behind these rows are in the scratch file `rev-frags.md` (3 programs)
and `m.cpp` (implicit move suppressed by a destructor): 4 programs x 3 compilers, 0 failures; 8 runs
on GCC 16.2 and Clang 23.1, all exit 0. The catalog itself has no C++ code block.

## references/modernization-and-library-guide.md

Depth: full. Every row's standard, library name and tool name was checked.

Corrections:

| Was | Now | Source |
|---|---|---|
| "C++26 was ratified in March 2026 ...; GCC 16.1 (April 2026) supports most of it behind `-std=c++26 -freflection`, Clang support is landing via experimental forks" | C++26 is a draft; what the draft contains; GCC 16 has most language features and needs `-freflection` only for reflection; Clang 23 has neither reflection nor contracts; MSVC 19.51 none; no library ships `std::execution` | `kit/.claude/skills/cpp-standards/references/cpp26.md` |
| "check `CMakeLists.txt`/`compile_commands.json`" | The places the kit rule names; note that the library must have the feature too | `kit/.claude/rules/cpp-standard.md` |
| `make_unique`/`make_shared` "C++11/14" without saying which is which | `make_unique` (C++14), `make_shared` (C++11); both clang-tidy checks named | https://en.cppreference.com/w/cpp/memory/unique_ptr/make_unique ; clang-tidy 23.1 check list |
| `std::span`: "Zero-cost view; bounds-checked in hardened/debug builds on recent libstdc++/MSVC" | Not checked by the standard through C++23; checked in the libraries' hardened modes (`_GLIBCXX_ASSERTIONS`, `_LIBCPP_HARDENING_MODE`). The MSVC part was dropped (not confirmed) | https://en.cppreference.com/w/cpp/container/span/operator_at ; `kit/.claude/rules/security.md` |
| "`optional` of a reference isn't allowed" | Ill-formed through C++23; the C++26 draft adds `optional<T&>` | https://en.cppreference.com/w/cpp/utility/optional ; cpp26.md; `std::optional<int&>` rejected by GCC 16.2, Clang 23.1 and MSVC 19.51 as C++23, accepted by GCC 16.2 with `-std=c++26` |
| `<expected>`: "roughly GCC 12+/Clang 16+" | libstdc++ 12, libc++ 16, MSVC 19.33 | https://en.cppreference.com/w/cpp/compiler_support/23 |
| `std::format`/`std::print`: "Type-safe, faster to compile than chained `<<`" | Format string checked against the arguments during compilation; compile-speed claim removed. `format` C++20, `print` C++23 | https://en.cppreference.com/w/cpp/utility/format/format ; https://en.cppreference.com/w/cpp/io/print |
| JSON: "`simdjson` (parse-hot-path), `rapidjson`"; "well-audited format" | simdjson's speed is its stated goal, measure; RapidJSON's last tagged release (1.1.0) is from 2016, development continues on the main branch; "well-audited" removed; licence and maintenance check added | https://github.com/simdjson/simdjson ; https://github.com/Tencent/rapidjson/releases ; GitHub API on 2026-11-26 (all three repositories active, not archived) |
| "Intel TBB"; "`std::execution`/senders-receivers ... prefer a mature third-party executor over `std::execution` until compiler support matures past ratification" | oneTBB (current name and home: uxlfoundation/oneTBB). `std::execution` is in the C++26 draft, no standard library ships it; stdexec is the reference implementation | https://github.com/uxlfoundation/oneTBB ; https://github.com/NVIDIA/stdexec ; cpp26.md |
| Concepts: "far better error messages" | "a diagnostic that names the unsatisfied requirement" | Reworded to what is checkable |
| "Most of range-v3 merged into the standard" | range-v3 was the basis for `std::ranges`; what C++20 and C++23 took | https://github.com/ericniebler/range-v3 (description); https://en.cppreference.com/w/cpp/ranges ; `ranges::to`, `zip_view`, `chunk_view`, `enumerate_view` pages (all "since C++23") |
| Macros row "C++11/17 ... improves debuggability" | Which feature is which standard; "names obey scope and have a type" | cppreference |
| Reflection row: "C++26 ... once the toolchain supports it" | "C++26 (draft)"; only GCC 16 has it, behind `-freflection` | cpp26.md |
| Boost row: "`std::` equivalents" | The four equivalents with their standards; "close but not identical, so a change to test" | https://en.cppreference.com/w/cpp/filesystem ; cppreference pages for each |
| Abseil: "faster hash containers or Google-style status handling" | "open-addressing hash containers or status-object error handling"; speed is to be measured; `flat_hash_map` invalidates pointers and references on rehash, `std::unordered_map` does not | https://abseil.io/docs/cpp/guides/container ; https://en.cppreference.com/w/cpp/container/unordered_map |
| {fmt}: "the pre-standard version of `std::format` ... slightly richer feature set" | Its own description: an implementation of C++20 `std::format` and C++23 `std::print` | https://github.com/fmtlib/fmt (README) |

Checked and found correct: `std::optional` (C++17), `std::expected` (C++23), `std::jthread` (C++20),
`std::variant`/`std::visit`/`std::any` (C++17), concepts (C++20), `constexpr`/`enum class` (C++11),
`if constexpr` (C++17); library names and that each repository exists and is not archived
(nlohmann/json, simdjson, RapidJSON, bshoshany/thread-pool, oneTBB, spdlog, fmt, Abseil, range-v3,
Catch2, GoogleTest; `boost::multi_index`); `absl::flat_hash_map`, `absl::StatusOr`, `absl::Span`
exist. No licence is stated in the file, so none was checked into it.

Not verified, left as the author's judgement: effort estimates in the worked example, and "a team
that prefers `iostream` to `{fmt}` has not made a mistake".

## references/architecture-review-patterns.md

Depth: read-through. The file is design judgement; it has three checkable statements.

| Was | Now | Source |
|---|---|---|
| "see `modernization-and-library-guide.md` for PImpl" (that file does not mention PImpl) | Points to `code-smell-catalog.md` sections 3 and 8, and to the kit's build-speed reference | Search of both files; `kit/.claude/skills/cpp-build-tooling/references/build-speed-and-modules.md` exists |
| "The build takes 40 minutes; changing one `.cpp` rebuilds everything" (changing one `.cpp` recompiles one translation unit; the symptom described is a header change) | "The build is slow; changing one header rebuilds everything" | How a build system tracks dependencies |
| "`std::variant`+`visit`" | "`std::variant` + `std::visit` (C++17) for a closed set" | https://en.cppreference.com/w/cpp/utility/variant/visit |

Checked: cross-references to `SKILL.md` and `review-report-format.md` resolve. The rest (dependency
direction, layering, cohesion, extension points, ABI boundary questions) states no fact to look up.

## references/review-report-format.md

Depth: read-through. Process text; no language or tool fact. Its section list matches
`assets/review-report-template.md`, and its severity names match the scale in `SKILL.md`. No change.

---

## Summary

Files changed: `SKILL.md`, `assets/clang-tidy-starter.clang-tidy`,
`references/static-analysis-toolchain.md`, `references/code-smell-catalog.md`,
`references/modernization-and-library-guide.md`, `references/architecture-review-patterns.md`,
`scripts/codebase-inventory.sh`, `scripts/run-static-analysis.sh`.
Unchanged after review: `assets/code-review-checklist.md`, `assets/review-report-template.md`,
`references/review-report-format.md`.

Statements left marked or open:

- **unconfirmed**: the bash version behind the empty-array fix (see the scripts table).
- The nine shared reference files in this skill still hold the unreviewed text; the corrected copies
  are in `advanced-cpp-engineering/references/` (`docs/reviews/shared-cpp-references.md`).

For the maintainer to decide: the kit now has two starter `.clang-tidy` files (this asset and the one
in `cpp-build-tooling`); the naming options in this one impose a style on a project that has none;
`license: Proprietary` in the header.

---

## Round 3 (2026-11-26)

Every item left open above is closed here. Method as before: primary sources fetched on the day,
examples compiled through the Compiler Explorer API with GCC 16.2 (`g162`), Clang 23.1
(`clang2310`) and MSVC 19.51 (`vcpp_v19_51_VS18_6_x64`), warnings as errors, and run (the site
executes MSVC programs too). Scratch files are outside the kit.

### Closed items

| Open item | Resolution | Source |
|---|---|---|
| `license: Proprietary` in the `SKILL.md` header | Removed (maintainer's decision, BRIEF2). The header now has only `name:` and `description:` | `eng/check-kit.sh` passes |
| Two starter `.clang-tidy` files in the kit | One file: `assets/clang-tidy-starter.clang-tidy`. It was the better-verified of the two (run through `--verify-config` and `--list-checks`; the build-tooling one had only been parsed as YAML). It now also enables `concurrency-*` and `misc-*`, which the other file had, so nothing is lost. `cpp-build-tooling/references/static-analysis-and-format.md` no longer carries a YAML copy: it points to the asset by in-repo path, shows the two keys a CI gate changes (`WarningsAsErrors`, `HeaderFilterRegex`), and keeps its explanation of the choices | Every explicit check name matched against the clang-tidy 23.1 list (https://releases.llvm.org/23.1.0/tools/clang/tools/extra/docs/clang-tidy/checks/list.html, 568 names) and the current list (https://clang.llvm.org/extra/clang-tidy/checks/list.html, 593 names); `clang-tidy --verify-config` on trunk (24.0.0git): "No config errors detected"; `--list-checks`: 487 checks in the ten named families and no other |
| The naming options impose a style | `readability-identifier-naming.*` options removed. A comment says why; the check reports nothing without options (sample run: no naming finding on `S`, `g`, `f`) | https://releases.llvm.org/23.1.0/tools/clang/tools/extra/docs/clang-tidy/checks/readability/identifier-naming.html ; `kit/.claude/rules/coding-style.md` |
| (found while merging) the build-tooling file disabled `misc-non-private-member-variables-in-classes` but left its alias `cppcoreguidelines-non-private-member-variables-in-classes` on | Both names disabled in the single file | Alias table of the 23.1 check list |
| (found while merging) comments said `readability-magic-numbers` reports every literal number and `readability-identifier-length` flags `i`, `j` | Corrected: magic-numbers ignores a few small values by default; identifier-length reports variable names shorter than three characters, and loop counters `i`, `j`, `k` are ignored by default | The two checks' 23.1 pages (`IgnoredIntegerValues`, `MinimumVariableNameLength`, `IgnoredLoopCounterNames`) |
| **unconfirmed**: the bash version behind the empty-array fix | Confirmed. The bash CHANGES file, section "changes between this version, bash-4.4-rc2, and the previous version, bash-4.4-beta2", new feature 3a: "Using ${a[@]} or ${a[*]} with an array without any assigned elements when the nounset option is enabled no longer throws an unbound variable error." So releases before 4.4 need the `${arr[@]+"${arr[@]}"}` form. The comment in the script now cites it | https://tiswww.case.edu/php/chet/bash/CHANGES (the maintainer's copy of the file shipped in the bash source) |
| Scripts checked with `bash -n` and a sample run only | Both scripts read line by line against the tools' option lists and re-tested with stub tools that print their arguments and sample output (see "Scripts" below) | run-clang-tidy.py (LLVM release/23.x), Cppcheck `cli/cmdlineparser.cpp`, `iwyu_tool.py`, find(1), xargs(1), grep(1) on man7.org |
| "Not run here: the tool invocations themselves" | clang-tidy was run through Compiler Explorer with the starter file. cppcheck and IWYU cannot be run there or on this machine; their command lines were checked option by option against their sources, and the script's handling of their output was tested with stubs that emit the documented formats | as above |
| The nine shared reference files "still hold the unreviewed text" | They belong to the reviewer of the shared references, who replaces them in this round; see `docs/reviews/shared-cpp-references.md`. Nothing in this skill's own files depends on their old text; `SKILL.md` routes to them by name only | — |
| `assets/code-review-checklist.md`, `assets/review-report-template.md`: read-through | Full pass, see below | — |
| `references/architecture-review-patterns.md`, `references/review-report-format.md`: read-through | Full pass, see below | — |
| "Not verified, left as the author's judgement" in `static-analysis-toolchain.md` and `modernization-and-library-guide.md` | Resolved, see below | — |
| Low-latency mandate | New `references/hot-path-review.md`, wired into `SKILL.md` (review contract step 5, severity paragraph, finding format, triage table, routing), the checklist, the report template and format, and the inventory script | see "hot-path-review.md" below |

### Scripts

`scripts/run-static-analysis.sh`:

| Was | Now | Source |
|---|---|---|
| The starter config was forced with `-config-file` unless `<source_root>/.clang-tidy` existed. A project whose `.clang-tidy` is in a parent of `source_root` (the usual case when `source_root` is `src`) had its own configuration overridden | `has_project_config` walks from `source_root` up to the root, which is where clang-tidy itself looks; the starter file is used only when nothing is found | https://clang.llvm.org/extra/clang-tidy/index.html (configuration file in the closest parent directory); tested with a stub runner: with `proj/.clang-tidy` the runner receives `-p build src`, without it `-p build -config-file=... src` |
| The output directory was created before the compilation database was checked | Checked first; nothing is created on the error path | Run |
| clang-tidy count used `^[^ ]+:line:col:`, which skips paths with spaces, and counted a header finding once per translation unit | `^.+:[0-9]+:[0-9]+: (warning\|error): `, unique lines only | Stub run: four lines, one duplicate, one path with a space: 3 |
| cppcheck was run with its default output template, whose lines are followed by source-code lines, and the count matched any line ending in `[...]` (an expression such as `a[i]` on a code line would count) | Explicit `--template='{file}:{line}:{column}: {severity}: {message} [{id}]'` and `--quiet`; the count matches the severity field and leaves out `information` messages | `cli/cmdlineparser.cpp` in https://github.com/danmar/cppcheck (help text of `--template`, `-q`, `--enable`, `--inconclusive`, `--suppress`, `--project`; default template with `{code}`) |
| Comment: `-config-file` with no version | `-config-file` exists in run-clang-tidy since LLVM 15 (absent in release/14.x, present in release/15.x) | https://github.com/llvm/llvm-project/blob/release/15.x/clang-tools-extra/clang-tidy/tool/run-clang-tidy.py |
| Header did not say that the file argument is searched, not matched from the start | It does (`file_name_re.search`) | run-clang-tidy.py, release/23.x |

Correction to the round 2 entry: the Cppcheck default template is not
`{file}:{line}:{column}: {severity}: {message} [{id}]`; the default adds the source line (`{code}`)
and an "inconclusive" marker. The script no longer depends on the default.

Confirmed unchanged: `-p`, positional file regex (default `.*`), `-j` default (all cores) of
run-clang-tidy; `iwyu_tool.py -p <build>` (required), its `should add/remove these lines:` output;
`--error-exitcode=<n>` exists in Cppcheck ("If errors are found, integer [n] is returned instead of
the default '0'"), which also settles the "unconfirmed" note on that option in
`cpp-build-tooling/references/static-analysis-and-format.md` (not edited here: outside this task's
files).

`scripts/codebase-inventory.sh`:

| Was | Now | Source |
|---|---|---|
| `--include-vendor` was recognised only as the second argument; given first it was taken as the directory | Either order | Run |
| Module interface units (`.ixx`, `.cppm`) and inline implementation files (`.inl`, `.ipp`, `.tpp`) were not counted | Added to the extension lists | Run on a tree with a `.cppm` file |
| An empty header list sent one empty file name to grep | `xa` drops empty lines | Run |
| `SKILL.md` and the checklist said the script reports the largest classes; it reports files | The two texts corrected | Read of the script |
| No hot-path signal | New block of counts: `std::function`, `shared_ptr`/`make_shared`, node-based containers, `virtual`, `std::endl`, mutex types, `std::atomic`, `memory_order_relaxed` | Run on a sample file with one of each: counts as expected |

Options confirmed against the man pages: `find -regextype posix-extended`, `-prune`, `-maxdepth`,
`-iname`; `xargs -r -d '\n'`; `grep -E -o -h -H -n -c`. Both scripts were run with GNU findutils
4.11 and GNU grep 3.0 under bash 5.3; neither runs git, installs or deletes anything.

### hot-path-review.md (new)

Built on Part IV of the maintainer's systems guideline (A: leaks and allocation regressions; B:
contention, false sharing, memory ordering, ABA and reclamation, deadlock and livelock; C: tail
latency, cache and memory access, system calls and context switches, branching and dispatch, NUMA
and pinning). For each item: what to look for in a diff, why it costs, the command that proves it,
the fix and its price.

Facts and where they come from:

| Statement | Source |
|---|---|
| Small-string capacity: 15 (libstdc++, GCC 16.2), 22 (libc++ 23.1), 15 (Microsoft STL, MSVC 19.51); `sizeof(std::string)` 32 / 24 / 32 | Run of the probe program on the three; `_S_local_capacity` in libstdc++ `bits/basic_string.h` (gcc-16 branch); `__min_cap` in libc++ `<string>` (release/23.x); `_BUF_SIZE`, `_Small_string_capacity` in Microsoft STL `<xstring>` |
| `std::function`: in-place storage up to 16 bytes and only for trivially copyable callables (libstdc++), up to 24 bytes (libc++), up to 48 bytes (Microsoft STL); `sizeof` 32 / 48 / 64 | Run of the probe; `_M_max_size`, `__stored_locally`, `__is_location_invariant` in libstdc++ `bits/std_function.h`; the standard's only guarantee from https://en.cppreference.com/w/cpp/utility/functional/function/function |
| Vector growth: doubling (libstdc++, libc++), by half (Microsoft STL); 8 / 8 / 13 allocations for 100 `push_back` | Run; `_M_check_len` (`bits/stl_vector.h`), `__recommend` (`__vector/vector.h`), `_Calculate_growth` (`<vector>`) |
| `make_shared` one allocation, `shared_ptr<T>(new T)` two; atomic reference counts | Run; https://en.cppreference.com/w/cpp/memory/shared_ptr (implementation notes), https://en.cppreference.com/w/cpp/memory/shared_ptr/make_shared |
| One allocation per element for `std::map`, `std::list`, `std::unordered_map` | Run (100, 100, 102 to 107 for 100 insertions) |
| Exception object: storage unspecified, never from the global `operator new`; from the heap under the Itanium ABI | https://en.cppreference.com/w/cpp/language/throw ; https://itanium-cxx-abi.github.io/cxx-abi/abi-eh.html (`__cxa_allocate_exception`) |
| Library support: `std::flat_map` (libstdc++ 15, libc++ 20, MSVC 19.51), `std::move_only_function` (libstdc++ 12, MSVC 19.32, not in libc++ 23.1), `std::function_ref` and `std::inplace_vector` (C++26 draft, libstdc++ 16 only), `<hazard_pointer>` and `<rcu>` (no library) | cppreference compiler support tables for C++23 and C++26; compiled: `move_only_function` fails with Clang 23.1 `-stdlib=libc++`, `<inplace_vector>` not found there; `function_ref`, `inplace_vector`, `format_to_n`, `pmr::unsynchronized_pool_resource`, `atomic::wait` compile and run with GCC 16.2 `-std=c++26` |
| Futex: no system call without contention; NPTL is built on futexes; priority-inheritance futexes; `PTHREAD_PRIO_INHERIT`, default `PTHREAD_PRIO_NONE` | futex(7), futex(2), pthread_mutexattr_getprotocol(3p) on man7.org |
| False sharing mechanism and conditions | https://docs.kernel.org/kernel-hacking/false-sharing.html |
| `perf c2c record` / `report`, HITM, supported hardware | perf-c2c(1); HITM wording from the article the kernel document cites (https://joemario.github.io/blog/2016/09/01/c2c-blog/) |
| `perf stat -d` (L1 and LLC events; `-d -d` adds TLB events), `-e`, default counters, branch-miss percentage | perf-stat(1) |
| `perf record -g`, `--call-graph dwarf`, frame pointers | perf-record(1); GCC manual, `-fomit-frame-pointer` |
| `perf trace -s`, `-F all --no-syscalls`; `strace -c -f -T -e trace=`; `perf sched record/latency/timehist` | perf-trace(1), strace(1), perf-sched(1) |
| `funclatency -u pthread:pthread_mutex_lock -p <pid>` | https://github.com/iovisor/bcc/blob/master/tools/funclatency_example.txt |
| heaptrack: what it finds, `heaptrack <app>`, `--pid`, `heaptrack_print`, `heaptrack_gui` | https://github.com/KDE/heaptrack (README) |
| Massif: `valgrind --tool=massif`, `ms_print` | https://valgrind.org/docs/manual/ms-manual.html |
| LeakSanitizer inside AddressSanitizer, on by default on Linux, `ASAN_OPTIONS=detect_leaks=1` on macOS, `-fsanitize=leak` | https://clang.llvm.org/docs/AddressSanitizer.html ; https://clang.llvm.org/docs/LeakSanitizer.html ; GCC manual, Instrumentation Options |
| ThreadSanitizer: detects data races, slowdown 5x to 15x and memory 5x to 10x, `detect_deadlocks` (default true), `force_seq_cst_atomics`, not combinable with AddressSanitizer | https://clang.llvm.org/docs/ThreadSanitizer.html ; GCC manual |
| x86 needs no extra instruction for release/acquire; ARM and PowerPC are weakly ordered | https://en.cppreference.com/w/cpp/atomic/memory_order |
| A relaxed publication is reported by ThreadSanitizer as a data race on the payload | Run on GCC 16.2 and Clang 23.1: nine reports in ten runs; the release/acquire version clean |
| `std::scoped_lock` uses a deadlock-avoidance algorithm | https://en.cppreference.com/w/cpp/thread/scoped_lock |
| `final` lets the call be made direct; `-fdevirtualize` at `-O2`; `-Wsuggest-final-types`, `-Wsuggest-final-methods` | Generated code on Compiler Explorer (`-O2`): direct and inlined through a `final` class on both; through the base, an indirect jump (Clang 23.1) and a guarded direct call (GCC 16.2); GCC manual, Optimize Options and C++ Dialect Options |
| `hardware_destructive_interference_size`: 64 on x86-64, derived from `-mtune` in GCC, `-Winterference-size` | Compiled `static_assert`s; GCC manual, Warning Options |
| vDSO functions on x86-64; vDSO calls do not show in strace; libstdc++ clocks call `clock_gettime` | vdso(7); `libstdc++-v3/src/c++11/chrono.cc` (gcc-16 branch) |
| `std::endl` flush writes pending output to the file | https://en.cppreference.com/w/cpp/io/basic_filebuf/sync |
| `mlockall` flags and privilege, `MAP_POPULATE`, `ru_minflt`/`ru_majflt`/`ru_nvcsw`/`ru_nivcsw` | mlockall(2), mmap(2), getrusage(2) |
| Local allocation is the default NUMA policy; pages are placed when first touched; `numactl --hardware`, `--cpunodebind`, `--membind`; `numastat -p`; `taskset -cp`; `/sys/bus/pci/devices/.../numa_node` | set_mempolicy(2), mbind(2), numactl(8), numastat(8), taskset(1), https://www.kernel.org/doc/Documentation/ABI/testing/sysfs-bus-pci |
| Coordinated omission and the corrected recording calls | HdrHistogram README ("Corrected vs. Raw value recording calls"), `hdr_record_corrected_value` in HdrHistogram_c `hdr_histogram.h` |

Left out because it could not be confirmed from a fetched primary source: any statement about how
hardware prefetchers behave (Intel's page refused the request); the file points to the kit's
computer-architecture reference instead and lets the counters decide. From the guideline's list,
k6, jeprof and dotMemory are not named: they were not verified in this round and the method does
not need them.

Compile results for `references/hot-path-review.md`: 10 C++ blocks, 33 builds (3 compilers; the
Linux-only block on GCC and Clang; the two ThreadSanitizer blocks built a second time with
`-fsanitize=thread`), 33 executed, 0 failures. Block 5 (the defective lock-free stack) is run on
one thread only, as the text says.

### SKILL.md

| Was | Now | Source |
|---|---|---|
| `license: Proprietary` | Removed | BRIEF2 |
| Description did not name hot-path review | Names it (hidden allocations, lock contention, false sharing, memory-ordering bugs, system calls on the path) | Task item 6 |
| Seven-step contract with no latency step | Step 5 "Hot-path pass" added (the later steps renumbered): find which paths the repo declares hot, review them against `references/hot-path-review.md`, report defects as defects and costs as hypotheses with a confirming command | `kit/.claude/rules/performance.md` (no gain claimed without a measurement) |
| Severity scale said nothing about performance findings | A paragraph maps hot-path findings onto the scale; the full table is in the reference | Internal consistency with the scale in the same file |
| Finding format | A `Confirm` line for hot-path findings | — |
| Triage table | Three rows added: allocation on a hot path, blocking on a hot path, unexplained atomic ordering | Facts behind them are in `hot-path-review.md` |
| Routing: "a second starter configuration" in cpp-build-tooling | There is one starter file; build-tooling uses the same one. New routing row for `hot-path-review.md` | See the clang-tidy item above |
| Step 2 and the script description said "largest files and classes" | "largest files", plus the new hot-path counts | Read of the script |
| Bundled files list | Describes the single starter file as it now is; adds `NOTICE.md` | — |

### assets/code-review-checklist.md, assets/review-report-template.md (full pass)

Every line was read as a claim. The two files state no language or tool fact of their own beyond
tool names (clang-tidy, cppcheck, ASan/UBSan, IWYU, `codebase-inventory.sh`), all checked in
earlier sections. Changes:

| Was | Now | Reason |
|---|---|---|
| "largest files/classes identified" | "largest files identified" | The script does not find classes |
| "ASan/UBSan at minimum" | Adds "TSan when the code has threads (GCC and Clang; MSVC has ASan only)" | `kit/.claude/braniac/BRANIAC.md`, "Commands" |
| No hot-path section | "Hot-path pass" with fourteen items mirroring `hot-path-review.md`, marked N/A when the repo declares no latency-critical path | Task item 6 |
| Report quality | Two items added: the `Confirm` line, and "no finding states a speed-up without a measurement" | `kit/.claude/rules/performance.md` |
| Template: scope line; finding skeleton | Scope names the hot paths and the evidence; the skeleton has the `Confirm` line | Keeps template and format in step |

The template's sections still match `references/review-report-format.md` one for one (checked
after the edits).

### references/review-report-format.md (full pass)

No language or tool fact. Three statements were of the checkable kind:

| Was | Now | Reason |
|---|---|---|
| "This is the only section most stakeholders will read" | "Write it to stand on its own: a reader who stops here must still have the main points" | A statement about readers that cannot be checked; the instruction is kept |
| Scope section did not mention hot paths | Names them and the evidence, or says none is declared | Task item 6 |
| Findings section | Paragraph on the `Confirm` line and on wording an unmeasured cost as a hypothesis, with numbers only as percentiles and with their method | `kit/.claude/rules/performance.md` |

Checked and correct: the cross-references to `SKILL.md` ("Finding format"),
`modernization-and-library-guide.md` (its worked example has the four columns named here),
`architecture-review-patterns.md` and the template. "Fixable in an afternoon" and "multi-sprint"
are the author's sizing vocabulary, not facts.

### references/architecture-review-patterns.md (full pass)

| Was | Now | Source |
|---|---|---|
| "they are usually the more expensive category to leave unfixed" | The reason instead of the ranking: they get more expensive the longer they stay, because more files depend on the boundary | Unverifiable ranking reworded |
| Circular dependencies between static libraries, with no fact attached | Adds that CMake allows a dependency cycle only between `STATIC` libraries and repeats the cycle on the link line, so no build error points at it | https://cmake.org/cmake/help/latest/command/target_link_libraries.html ("Cyclic Dependencies of Static Libraries") |
| "A build graph that matches the logical graph makes circular dependencies visible as build errors" | Removed as stated: it is false for static libraries (same source). Now: the dependencies become readable from the `target_link_libraries` calls | same |
| Scattered `switch` on a type enum | Adds that a `switch` over an enumeration without `default:` gets `-Wswitch` (in `-Wall`) for a missing enumerator and that `default:` silences it | https://gcc.gnu.org/onlinedocs/gcc/Warning-Options.html (`-Wswitch`); compiled: GCC 16.2 and Clang 23.1 with `-Wall` warn on the `switch` without `default` and not on the one with it |
| "Does it export template instantiations that tie every client to the exact same compiler and flags?" | Asks whether standard library types or templates cross the boundary, which requires an ABI-compatible compiler, library and options, with two documented examples: the libstdc++ dual ABI (`_GLIBCXX_USE_CXX11_ABI`) and MSVC `/GL`/`/LTCG` objects needing exactly the same build tools | https://gcc.gnu.org/onlinedocs/libstdc++/manual/using_dual_abi.html ; https://learn.microsoft.com/en-us/cpp/porting/binary-compat-2015-2017 . "The exact same compiler and flags" was too strong: MSVC documents compatibility across the v140 to v145 tool sets |
| Nothing on threading structure | One paragraph, "Threading and data ownership, at the architecture scale", and one symptom row (unexplained latency spikes), both pointing to `hot-path-review.md` | Task item 6 |

Checked and correct: PImpl and forward declarations as the remedies for a header that rebuilds
everything; `std::variant` + `std::visit` (C++17); the cross-references. Dependency direction,
layering, cohesion, God objects and testability are design guidance with no fact to look up.

### references/static-analysis-toolchain.md (items left as "judgement" in round 2)

| Item | Resolution |
|---|---|
| The layer order | Labelled as this skill's recommendation |
| "Bring to a clean baseline, then gate on a diff" | Reworded as a recommended adoption path, without the claim that otherwise "the tool never gets adopted" |
| Coverity one-liner | Its capabilities could not be confirmed from the vendor's pages in a usable form, so the row now says only that it is a commercial whole-project analyser and that the kit did not verify it |
| SonarQube one-liner | States what its documentation shows: a server that keeps findings over time, with a "C/C++/Objective-C analysis" section (https://docs.sonarsource.com/sonarqube-server/latest/analyzing-source-code/languages/c-family/overview/) |
| Sanitizer layer | Adds ThreadSanitizer for threaded code with a pointer to `hot-path-review.md`; a quick-reference row sends performance questions there |

### references/modernization-and-library-guide.md (items left as "judgement" in round 2)

- Worked example: "makes failure impossible to silently ignore" was wrong for `std::optional`
  (`*` on an empty one is undefined behaviour, https://en.cppreference.com/w/cpp/utility/optional/operator*).
  Now: the failure is in the return type, `[[nodiscard]]` (C++17) diagnoses a dropped result, the
  call sites keep their check; the effort letter is marked as an estimate.
- "A team that prefers `iostream` to `{fmt}` has not made a mistake" is the file's rule for sorting
  suggestions from findings, not a fact; kept.

### references/code-smell-catalog.md (book checklists)

The four books in `NOTICE.md` were read for their tables of contents and the chapters on defects.
Topics the catalogue did not have were added, each checked against a primary source; nothing was
copied.

| Added | Fact checked | Source |
|---|---|---|
| Section 1: lambda that outlives its captures | A by-reference capture does not extend lifetime; `[=]` captures `this`; that implicit capture is deprecated in C++20 | https://en.cppreference.com/w/cpp/language/lambda ("Dangling references"); compiled: GCC 16.2 `-Wdeprecated`, Clang 23.1 `-Wdeprecated-this-capture` |
| Section 1: pointer or reference to a local returned | Diagnosed in the direct cases | Compiled: `-Wreturn-local-addr` (GCC 16.2), `-Wreturn-stack-address` (Clang 23.1), C4172 (MSVC 19.51) |
| Section 1: `weak_ptr::expired()` as a guard | Only meaningful when it returns `true` if the object is shared between threads | https://en.cppreference.com/w/cpp/memory/weak_ptr/expired |
| Section 7: `std::function`/`shared_ptr` by value per event; node-based container where a vector would do; pointer to `hot-path-review.md` | Buffer sizes and allocation counts | Measured, see the hot-path table above |
| Section 10 (new), fourteen rows: non-virtual destructor in a polymorphic base; virtual call in a constructor; member initialization order; mismatched allocation and deallocation; throwing destructor; self-assignment; slicing; argument evaluation order; type punning; unchecked numeric conversion; implicit conversions; missing `override`; shadowing; `exit()` in deep code | Each row states the rule | cppreference: `language/destructor`, `language/virtual`, `language/abstract_class`, `language/constructor` (initialization order), `language/delete`, `language/eval_order`, `language/union`, `language/implicit_conversion` (floating-integral conversions), `language/operator_arithmetic` (overflow, division by zero), `string/byte/atoi`, `utility/program/exit`. Compiled on the three compilers: the base constructor's virtual call ran the base version; `-Wnon-virtual-dtor`, `-Wdelete-non-virtual-dtor`, `-Wuninitialized`, `-Wshadow` and C4457 were emitted as described. Flag membership (`-Wreorder`, `-Wdelete-non-virtual-dtor` in `-Wall`; `-Wshadow` not) from the GCC manual; `float-cast-overflow` in Clang's `undefined` group and outside GCC's, from the Clang UBSan page and the GCC manual |

Every clang-tidy check named in the new rows is in the 23.1 list (`modernize-use-override`,
`cppcoreguidelines-virtual-class-destructor`, `bugprone-unhandled-self-assignment`,
`cppcoreguidelines-slicing`, `bugprone-exception-escape`, `misc-explicit-constructor`,
`bugprone-narrowing-conversions`, `cert-err34-c`, `bugprone-unique-ptr-array-mismatch`,
`bugprone-shared-ptr-array-mismatch`, `clang-analyzer-unix.MismatchedDeallocator`,
`clang-analyzer-optin.cplusplus.VirtualCall`). Three names considered and rejected because they are
not in the list: `bugprone-floating-point-equality`, `bugprone-shadow`,
`clang-analyzer-cplusplus.MismatchedDeallocator`.

Book errors noticed: none was carried over. The books were used for topics, and where a book's
advice is version-dependent (for example "set deleted pointers to NULL") the catalogue gives the
ownership fix instead.

### NOTICE.md (new)

Names the four books and states that no text was copied.

### State after round 3

Files changed in this round: `SKILL.md`, `NOTICE.md` (new), `assets/clang-tidy-starter.clang-tidy`,
`assets/code-review-checklist.md`, `assets/review-report-template.md`,
`references/hot-path-review.md` (new), `references/architecture-review-patterns.md`,
`references/review-report-format.md`, `references/static-analysis-toolchain.md`,
`references/modernization-and-library-guide.md`, `references/code-smell-catalog.md`,
`scripts/run-static-analysis.sh`, `scripts/codebase-inventory.sh`; and, for the single starter
file only, `kit/.claude/skills/cpp-build-tooling/references/static-analysis-and-format.md`.

Open items: none. Nothing in this skill's own files is marked unconfirmed. Statements that could
not be confirmed were removed (prefetcher behaviour, Coverity's capabilities) rather than kept.

## Final revision (2026-11-30)

Second, independent pass over every file of the skill (`SKILL.md`, `NOTICE.md`, 6 own references,
3 assets, 2 scripts), read in full. The nine shared references are logged in
`shared-cpp-references.md` and are byte-identical to the `advanced-cpp-engineering` copies (`cmp`).

### Changes

| File | Was | Now | Source |
|---|---|---|---|
| `references/hot-path-review.md` C3 | `getrusage(RUSAGE_SELF, &r);` with the result ignored, then the counters used | `usage_now` returns `false` when `getrusage` fails; `main` reports with `perror` and exits 1 | getrusage(2) (returns 0 or -1); `.claude/rules/error-handling.md`; the "ignored return value" pattern reported today |
| `references/hot-path-review.md` C1 | the `percentile` helper said "nearest-rank" but rounded `q * n + 0.5` | `std::ceil(q * n)`, the nearest-rank definition, stated in the comment | definition of the nearest-rank percentile (also used by `low-latency-hpc-engineering/scripts/latency_stats.py`) |
| `references/hot-path-review.md` part A | four `(void)x;` C-style casts in the allocation-count program | `static_cast<void>(x);` | `.claude/rules/coding-style.md` (ES.48, no C-style casts) |
| `scripts/run-static-analysis.sh` | the exit status of `run-clang-tidy`, `cppcheck` and `iwyu_tool` was discarded, so a run that failed showed a low count that read as a clean result | each status is kept; a non-zero status prints a note telling the reader to check the log before trusting the count (for cppcheck: a non-zero status means the run failed, since it exits 0 on findings without `--error-exitcode`) | `run-clang-tidy.py` on `release/23.x` (`returncode = 1` when any clang-tidy run fails, `sys.exit(returncode)`); FACTS.md (Cppcheck exit status); error-handling rule. Script still exits 0 once the compilation database is found, as its header says; `bash -n` clean |

### Re-verified and found correct (in bulk)

- clang-tidy 23.1 check list (releases.llvm.org, re-fetched): 568 check names including aliases,
  as `static-analysis-toolchain.md` says; six `portability-*` checks (`avoid-pragma-once`,
  `no-assembler`, `restrict-system-includes`, `simd-intrinsics`, `std-allocator-const`,
  `template-virtual-member-function`); every check named in `code-smell-catalog.md` and
  `defect-taxonomy.md` is in the list (`misc-explicit-constructor` is the primary name in 23.1, with
  `google-explicit-constructor` and `cppcoreguidelines-explicit-constructor` as aliases).
- GCC 16.2 rejects `-ftime-trace` (compiled); GCC 16 release notes: the analyzer "is not likely to
  be usable on production C++ code in this release"; `CMAKE_<LANG>_PVS_STUDIO` "Added in version
  4.3" (cmake.org); `CMAKE_EXPORT_COMPILE_COMMANDS` "implemented only by Makefile Generators and
  Ninja Generators" (CMake 4.5 manual), as `codebase-inventory.sh` prints.
- The allocation table of part A re-measured on 2026-11-30 with the file's own program:
  libstdc++ 16.2 (string 32 B / 15 chars; `std::function` 32 B, 16 B in place, a `shared_ptr`
  capture allocates; 8 allocations for 100 `push_back`), libc++ 23.1 (24 B / 22 chars; 48 B, 24 B in
  place), MSVC 19.51 (32 B / 15 chars; 64 B, 48 B in place; 13 allocations for 100 `push_back`);
  `make_shared` 1, `shared_ptr(new)` 2; node containers 100, `unordered_map` 102 to 107. Matches
  the text and FACTS.md.
- `std::flat_map` support (libstdc++ 15, libc++ 20, MSVC 19.51), `std::expected` (libstdc++ 12,
  libc++ 16, MSVC 19.33), `std::move_only_function` (libstdc++ 12, MSVC 19.32) against the
  cppreference compiler support tables.
- No `assert` with a side effect (the one `assert` in `code-smell-catalog.md` is the smell being
  described); no conflict marker; the only repeated paragraph is the counting `operator new`,
  which two separate complete programs each need.

### Compiled on 2026-11-30 (Compiler Explorer)

| File | Blocks | GCC 16.2 | Clang 23.1 | MSVC 19.51 |
|---|---|---|---|---|
| `hot-path-review.md` | 10 | all compiled and ran, exit 0 | all compiled and ran, exit 0 | 9 compiled and ran; the Linux-only `getrusage` block does not compile there, as marked |
| the two blocks marked "also built with -fsanitize=thread" | 2 | TSan clean | TSan clean | |
| the allocation-count program | 1 | output as above | with `-stdlib=libc++`: output as above | ran: output as above |

Not settled here: nothing.
