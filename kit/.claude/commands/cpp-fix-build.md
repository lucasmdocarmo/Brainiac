---
description: "Builds the C++ project, collects every configure, compile and link error and every warning, groups them by root cause, and shows a table with the likely cause, the proposed fix and its risk BEFORE changing anything. Fixes only after you choose (all, safe only, or stop), one root cause per round with a rebuild after each, never by silencing a warning or changing the standard or the flags without your agreement; then runs the tests and reports FIXED or UNABLE_TO_FIX per item. Use when the build is broken or full of warnings."
argument-hint: "[--preset <name> | <build-dir>] [--target <name>] [--errors-only | --warnings-only] [--yes]"
---

Arguments: $ARGUMENTS

Bring the build to 0 errors and 0 warnings. Steps 1 and 2 change nothing; fixes start only after the
user's answer in step 3. Git: none (`.claude/brainiac/BRAINIAC.md`); to undo a round, edit the files
back.

## 1. Build and collect

- **The build command:** the repo's own (its docs, scripts or presets: `cmake --build --preset
  <name>`), else BRAINIAC.md's (`cmake -S . -B build -G Ninja ...` when there is no build directory
  yet, then `cmake --build build --parallel`). `--target <name>` builds one target
  (`cmake --build <dir> --target <name>`).
- **Keep going past the first failure**, so one error does not hide the rest, without changing the
  configuration: with Ninja `cmake --build <dir> -- -k 0` (Ninja: keep going until N jobs fail, 0
  meaning no limit); with Makefiles `cmake --build <dir> -- -k` (GNU make: continue as much as
  possible after an error). For another generator, build as configured.
- Keep the output in a file inside the build directory (`... 2>&1 | tee <build-dir>/fix-build-0.log`)
  and search it instead of reading a truncated console.
- **Collect** every diagnostic: kind (configure, compile, link), file and line, the warning flag or
  diagnostic code (`-Wsign-compare`, `C4244`, `LNK2019`), the message, the target. A warning that
  `-Werror` or `/WX` turned into an error still names its warning: classify it as a warning.
  Deduplicate: an error in a header is reported once per translation unit that includes it.
- **Group by root cause.** One missing include or one changed declaration can produce dozens of
  errors; the first error in a translation unit is usually the cause and later ones its echoes. For a
  template error, follow the instantiation notes ("required from") back to the line in this repo. For
  link errors (`undefined reference`, `unresolved external symbol`): a missing
  `target_link_libraries`, a declared but undefined function, a library-order problem, or two builds
  that disagree on an ABI setting. The causes and fixes are in
  `.claude/skills/cpp-build-tooling/references/troubleshooting.md`.
- A configure failure comes first: read CMake's message and the same troubleshooting file.
- When the build has no errors (warnings only), run the tests once now
  (`ctest ... --output-on-failure --no-tests=error`), so failures that were already there are not
  blamed on the fixes.
- `--errors-only` or `--warnings-only` keeps one kind.

## 2. Show the list before touching anything

| # | Kind | Flag or code | Count | Files | Likely cause | Proposed fix | Risk |
|---|---|---|---|---|---|---|---|
| 1 | compile | (error) | 37 | 9 | `order.hpp` no longer includes `<optional>` | include `<optional>` where it is used | safe |
| 2 | warning | `-Wsign-compare` | 6 | 2 | `int` index compared with `size()` | `std::size_t` index, or `std::cmp_less` (C++20) | review |
| 3 | link | `undefined reference` | 4 | 1 | `net` target not linked by `gateway` | `target_link_libraries(gateway PRIVATE net)` | safe |
| 4 | warning | `-Wdeprecated-declarations` | 3 | 3 | a dependency's API changed | the documented replacement, or a dependency decision | risky |

Risk:

- **safe:** cannot change what the program does at run time and touches only the lines named: a
  missing `#include`, a missing `target_link_libraries` to a target that already exists, an unused
  local removed, `override` added, a typo in a name.
- **review:** compiles to different behaviour in some case: sign and conversion fixes (a changed type
  or a cast can change a result), an initial value chosen for a "may be used uninitialised" warning,
  a rename for shadowing, `[[fallthrough]]` versus a missing `break`, a replaced deprecated API,
  `noexcept` added or removed.
- **risky:** reaches beyond the lines named: a public header, API or ABI change; the C++ standard,
  compiler flags or warning settings; adding, upgrading or replacing a dependency; anything that
  needs a design decision.

List separately, as report-only: diagnostics inside third-party code, generated code (protobuf or
FlatBuffers output, files under the build directory) and dependency headers. They are fixed at
their source (the schema, the generator, the dependency version) or by marking dependency headers as
system headers, which is a build change (`.claude/skills/cpp-build-tooling/SKILL.md`, rule 6), not
here.

## 3. One question

Ask one question: "How should I proceed with these <n> items?", with three answers:

1. "Fix only the safe ones": the items marked safe; the rest stay in the report.
2. "Fix all": every item. Before a fix that changes public behaviour or a public header, say what
   changes.
3. "Stop": keep the list; nothing changes.

`--yes` takes answer 1 without asking. It never approves a suppression or a risky item.

## 4. Fix, one root cause per round

- Errors before warnings; within each, the root cause that clears the most items first.
- One root cause per round, with the smallest edit that removes it, in the repo's standard and style.
  Rebuild with the same command and compare: fewer items, continue; the same items, try a different
  fix; more items, undo the round by editing back and try differently. At most three rounds per root
  cause; then mark it UNABLE_TO_FIX with what was tried.
- **Never silence a diagnostic** (`#pragma GCC diagnostic ignored`, `#pragma warning(disable:...)`,
  `-Wno-...`, `// NOLINT`, `[[maybe_unused]]` added only to quiet a warning, `-Werror` or
  `CMAKE_COMPILE_WARNING_AS_ERROR` turned off) unless the user agrees for that diagnostic; then scope
  it to the line or the target, with a comment that says why (`.claude/brainiac/BRAINIAC.md`, "Comments
  and documentation").
- **Never raise or lower the C++ standard, add a `-std=` flag** (`.claude/rules/cpp/cpp-standard.md`),
  change optimisation or warning flags, or edit generated or third-party code to make the build pass.
- **Large batches** (dozens of root causes across many targets): give the production-code items to
  the `cpp-build-fixer` agent and the test-code items to the `cpp-test-engineer` agent. Give each: its
  items, the build command, the rules of this step, the three-round limit, and "no git".

## 5. Verify

- Build once more with the repo's real gate (warnings as errors as the repo configures them) and
  without `-k`.
- Run the tests (`ctest ... --output-on-failure --no-tests=error`). A test that fails after a fix
  means the fix changed behaviour: undo or correct it. Tests that failed before are reported, not
  fixed here.
- A fix that touched memory, lifetimes, casts or threads: run the sanitizer configuration of
  `.claude/commands/cpp-validate.md` step 5 that covers it.
- When files changed, append one line to `.claude/progress.log`.

## 6. Report

```markdown
## Fix build: <target or preset> (<n> errors, <n> warnings at the start)

| # | Kind | Flag or code | Count | Fix | Status |
|---|---|---|---|---|---|
| 1 | compile | (error) | 37 | included `<optional>` in 4 files | FIXED |
| 2 | warning | `-Wsign-compare` | 6 | not chosen | SKIPPED |
| 4 | warning | `-Wdeprecated-declarations` | 3 | needs a dependency decision | UNABLE_TO_FIX |

Build: <n> errors, <n> warnings · Tests: <passed> passed, <failed> failed (<n> failing before the fixes)
Behaviour changes: <each with file:line, or none>
Suppressions added with the user's agreement: <diagnostic, scope, file:line, or none>
Left for the user: <each UNABLE_TO_FIX item, what was tried, the decision it needs>
```

End with the files changed and what to commit; run no git command.
