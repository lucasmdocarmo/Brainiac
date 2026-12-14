# Static-Analysis & Tooling Toolchain

The layered approach (the order is this skill's recommendation, not a property of the tools):
cheapest and free first, most expensive and deepest last. Each layer
catches things the previous one structurally cannot; none of them replaces the manual reading
pass in `code-smell-catalog.md` — tools are necessary, not sufficient. Each tool documents what it
looks for, and none claims to find every defect. Treat a clean tool run as "nothing obvious," never
as "correct."

The commands below are run from the repo, on the build directory the repo already has. They install
nothing; a tool that is missing is reported as a gap, and installing it is the user's decision.
The CMake side (running the tools as part of the build, presets, CI jobs) is in
`.claude/skills/cpp-build-tooling/references/static-analysis-and-format.md`.

## Layer 1 — Compiler warnings (free, always on)

Before any external tool, raise the compiler's own diagnostics and keep the build clean under
them. For GCC and Clang:

```
-Wall -Wextra -Wpedantic -Wshadow -Wconversion -Wsign-conversion -Wnon-virtual-dtor
-Wold-style-cast -Wcast-align -Woverloaded-virtual -Wnull-dereference -Wdouble-promotion
-Wformat=2
```

GCC also has `-Wuseless-cast`; Clang does not know it and answers with
`-Wunknown-warning-option` (checked on Clang 23.1). MSVC's counterpart of the basic set is
`/W4 /permissive-`. These are compiler flags: they belong in the target's compile options
(`target_compile_options`, or the repo's presets), not after `cmake --build build --`, which hands
them to the build tool instead of the compiler. Once the codebase is clean under this set, turn
warnings into errors in CI so it cannot regress (`-Werror`, `/WX`, or
`CMAKE_COMPILE_WARNING_AS_ERROR=ON` with CMake 3.24 or later).

Compiler-native analyzers add a path-sensitive layer on top of warnings: Clang's `--analyze` (the
Clang Static Analyzer; `scan-build` or CodeChecker drive it over a whole project, and its checkers
also run inside clang-tidy as `clang-analyzer-*`) and MSVC's `/analyze`. GCC's `-fanalyzer` is not
in that list for C++: the GCC manual says the analyzer is only suitable for C code, and the GCC 16
release notes say it works on simple C++ examples but is not likely to be usable on production
C++ code. Use it for the C parts of a codebase.

## Layer 2 — clang-tidy

Usually the first tool to add: it is built on Clang, so it works on the parsed program (the AST)
rather than on text, it reads the real compile commands from `compile_commands.json`, and it
organizes its checks (568 names in the clang-tidy 23.1 list, aliases included) into groups.

| Group | What it targets |
|---|---|
| `bugprone-*` | Suspicious patterns that compile cleanly but are usually wrong: use-after-move, narrowing conversions, identical if/else branches, suspicious `memset`, pointer arithmetic misplaced inside an allocation call |
| `cert-*` | CERT C++ secure-coding rules — a security-leaning subset that overlaps `bugprone`/`cppcoreguidelines` |
| `clang-analyzer-*` | The Clang Static Analyzer's checkers (path-sensitive, inter-procedural, by symbolic execution): null dereferences, memory leaks, use-after-free, dead stores |
| `cppcoreguidelines-*` | Checks for a subset of the C++ Core Guidelines — ownership (`gsl::owner`), bounds safety, resource management |
| `modernize-*` | Flags and often auto-fixes dated idioms: raw `new` → `make_unique`, `typedef` → `using`, missing `override`, loop → range-`for` |
| `performance-*` | Unnecessary copies, missing moves, inefficient container use, unnecessary value parameters |
| `portability-*` | A small group (six checks in 23.1): SIMD intrinsics tied to one architecture, inline assembler, restricted system includes, containers of `const` elements, `#pragma once`, uninstantiated virtual member functions of templates |
| `readability-*` | Naming, complexity, redundant code — genuinely useful, also the noisiest group; curate per project |
| `google-*` / `hicpp-*` / `misc-*` | Style-guide-specific and miscellaneous checks; enable selectively, they frequently conflict with an existing house style |

Use `assets/clang-tidy-starter.clang-tidy` as the starting config for a project with none (it is
the kit's only starter file and sets no naming convention); the repo's own `.clang-tidy` always
wins. Run it over a project with `run-clang-tidy` (shipped with
clang-tidy; the source file is `run-clang-tidy.py`)
or with `scripts/run-static-analysis.sh`, which wraps it. On single files:

```
clang-tidy -p build src/a.cpp src/b.cpp
```

`-p` names the directory that holds `compile_commands.json`. Do not write
`clang-tidy file.cpp -- -std=c++17`: when flags are given after `--`, clang-tidy uses them and does
not read `compile_commands.json`, so the file is analysed with flags the build does not use. A check and its alias are two names; disabling one
leaves the other on (see the comments in the starter file).

A workable adoption path (a recommendation): record the current findings as a baseline, gate CI on
new findings only, and reduce the baseline over time, instead of requiring the whole backlog to be
fixed before the gate is switched on.

## Layer 3 — Cppcheck

A second opinion with its own parser and its own analysis: the Cppcheck manual states the goal as
detecting only real errors with as few false positives as possible, which means it accepts missing
some. Its findings and clang-tidy's overlap only in part, so run both.

```
cppcheck --enable=all --inconclusive --suppress=missingIncludeSystem \
         --project=build/compile_commands.json --error-exitcode=1
```

`--project` takes the path to the compilation database (here in `build/`). `--enable=all` also
turns on `unusedFunction`, which the Cppcheck help recommends only when the whole program is
scanned. `--inconclusive` reports findings the analysis could not settle; the help text says there
are false positives with it — worth it for a first sweep of an unfamiliar codebase, worth
reconsidering for a CI gate. Maintain a suppression file for accepted false positives rather than
silencing entire checks.

## Layer 4 — Dynamic sanitizers

If the test suite does not run clean under ASan+UBSan, that is a Blocker-severity finding
regardless of what else the review turns up — static tools cannot prove the absence of the bugs
sanitizers catch at runtime. For the deep workflow (build flags, the ASan/UBSan/TSan/MSan matrix,
interpreting reports), defer to `advanced-cpp-engineering`'s `debugging-sanitizers.md` and
`sanitizer-matrix.sh`; the review-level obligation here is simply: run them, and treat any finding
as a Blocker until proven otherwise. For code with threads, ThreadSanitizer (`-fsanitize=thread`,
GCC and Clang, in a build of its own) is the check for data races and lock-order inversions;
what it does and does not prove is in `hot-path-review.md`, parts B3 and B5.

## Layer 5 — Build hygiene: include-what-you-use

```
iwyu_tool.py -p build > iwyu.log
```

`-p` is the directory with `compile_commands.json`. include-what-you-use has built-in mappings for
the standard library's internal headers (e.g. `<bits/...>`), so those are not suggested. For a
third-party library whose public header differs from the header that declares the symbol, add a
mapping file (`-Xiwyu --mapping_file=<file>.imp`); the project no longer ships `.imp` files, and
`-Xiwyu --export_mappings=<dir>` writes the built-in ones out as a starting point. IWYU must match
the Clang version it was built against (its README has the table). High value on any codebase
with a slow incremental build; low priority on a small, fast-building one.

## Layer 6 — Deep / commercial analysis (reach for these deliberately, not by default)

| Tool | When to reach for it |
|---|---|
| **PVS-Studio** (commercial) | General-purpose analysis; its C++ diagnostics are grouped as general analysis, micro-optimizations, 64-bit errors, MISRA, AUTOSAR and OWASP. CMake 4.3 and later can run it next to the compiler (`CMAKE_<LANG>_PVS_STUDIO`, Makefile and Ninja generators) |
| **Coverity** (commercial) | A commercial analyser for whole projects. Its capabilities were not verified for this kit: recommend it only on the vendor's current documentation |
| **SonarQube** | A code-quality server that keeps findings and their history in one place; its documentation has a section on C, C++ and Objective-C analysis. Reach for it when the team wants the trend, not a single run |
| **CodeQL** | Query-based analysis of a database built from the code (C and C++ are supported languages); used mainly for security patterns such as tainted data reaching a sink |

Recommend one of these when the codebase's risk profile (security-critical, safety-critical, or
simply large and long-lived enough that trend data matters) justifies the setup cost — not as a
default first step for every review.

## Which tool for which job — quick reference

| Question | Answer |
|---|---|
| "Is there an obvious bug in this function?" | clang-tidy `bugprone-*` + `clang-analyzer-*`, then Cppcheck as a second opinion |
| "Does this actually have a memory or data race at runtime?" | Sanitizers — static tools cannot prove this, only suggest it |
| "Is our build slow because of includes?" | IWYU + Clang's `-ftime-trace` (GCC 16.2 rejects the option) with ClangBuildAnalyzer to summarize the traces |
| "Are we shipping this to a security-sensitive environment?" | CodeQL or Coverity, in addition to everything above |
| "Did this change slow the hot path, or add a race to it?" | Not a static-analysis question: the profilers, counters and sanitizer runs in `hot-path-review.md` |
| "Do we have zero tooling today?" | Compiler warnings maxed out first, then `assets/clang-tidy-starter.clang-tidy`, in that order |
