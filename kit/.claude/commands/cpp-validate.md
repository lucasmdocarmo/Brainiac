---
description: "Runs the BRAINIAC quality gate on a C++ repo: configure and build with warnings as errors, run the tests through CTest with an empty run counted as a failure, check formatting and clang-tidy on the changed files, and with --sanitize (or when the change touches memory or threads) build and test under AddressSanitizer with UndefinedBehaviorSanitizer and under ThreadSanitizer. Uses the repo's own presets or commands first, then those in BRAINIAC.md. Fixes what fails within the task's scope, stops after three failed attempts on one problem, and reports a table. Use after code changes, before a PR, or when asked to validate, build or run the tests."
argument-hint: "[--sanitize] [--preset <name>] [changed files...]"
---

Arguments: $ARGUMENTS

Run the gate, fix what fails inside this task's scope, and report every step with what was run and
what was not. Git: none (`.claude/brainiac/BRAINIAC.md`); the files this task changed are known from the
conversation, or the user lists them.

## 0. Find how this repo builds

The repo's own commands win (`.claude/brainiac/cpp.md`, "Commands"). Look, in this order:

1. `AGENTS.md`, `CLAUDE.md` and the README for build, test, format and lint commands.
2. Scripts the repo uses (`Makefile`, `justfile`, `build.sh`, a `scripts/` folder) and the CI
   configuration, which shows the gate the team actually runs.
3. `CMakePresets.json`: `cmake --list-presets=all` lists every kind. Use `--preset <name>` when the
   user gave one; otherwise the preset the docs or CI name for development; ask when several fit.
4. Otherwise the BRAINIAC.md commands below, with the build directory `build`. If `build/` already
   exists, reuse it as it is configured; do not delete it to change its settings without asking.

A repo that builds with another system (Bazel, Meson, MSBuild, plain Make) uses that system's
commands; the gates stay the same. The kit's hooks already format edited files and summarise CTest
runs; this command does not repeat them.

## 1. Configure and build

```bash
cmake --preset <name>                       # with presets
cmake --build --preset <name>
```

```bash
cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Debug -DCMAKE_COMPILE_WARNING_AS_ERROR=ON -DCMAKE_EXPORT_COMPILE_COMMANDS=ON
cmake --build build --parallel              # without presets
```

- **0 errors, and 0 warnings in the files this task changed.** If the preset or the project does not
  treat warnings as errors, read the build output for warnings anyway; do not change the preset to
  make them errors. Warnings in files the task did not touch are reported, not fixed.
- `CMAKE_COMPILE_WARNING_AS_ERROR` needs CMake 3.24 or later; `compile_commands.json` comes only from
  the Ninja and Makefile generators.
- Many errors at once: follow `.claude/commands/cpp-fix-build.md` steps 1 to 4 for them.

## 2. Tests

```bash
ctest --preset <name> --output-on-failure --no-tests=error
ctest --test-dir build --output-on-failure --no-tests=error
```

- `--no-tests=error` (CMake 3.17 or later) makes a run that found no test fail. CMake's
  documentation of `CTEST_NO_TESTS_ACTION` (3.26) states that this command-line option takes
  precedence over a test preset's `noTestsAction`.
- On a failure, read the first failing test's output and fix the cause in the product code. A test
  written in this task that is wrong: fix it. An existing test that looks wrong: say why and change it
  only after the user agrees. Never disable, delete, skip or loosen a test to get green
  (`.claude/rules/cpp/testing.md`).
- A test that fails in code this task did not touch is reported as such, not fixed here.

## 3. Formatting

Only when the repo has a `.clang-format`; the repo's own format target or script wins.

```bash
clang-format --dry-run --Werror <changed files>
```

A file this task changed that was not formatted before the task (the format hook leaves such files
alone): judge only the lines you changed, `clang-format --lines=<start>:<end> --dry-run --Werror
<file>`, and format those lines if needed. Never reformat a whole file the task did not create
(`.claude/rules/cpp/coding-style.md`).

## 4. Static analysis

Only when the repo has a `.clang-tidy` and the build directory has a `compile_commands.json`:

```bash
clang-tidy -p <build-dir> <changed .cpp files>
```

Fix every warning on lines this task changed; report the rest. Without a `.clang-tidy`, report "lint
not configured" and mention the kit's starter file
`.claude/skills/code-reviewer-cpp/assets/clang-tidy-starter.clang-tidy`; adding it is the user's
decision. With a Visual Studio generator there is no compilation database: report the step as not
run (`.claude/skills/cpp-build-tooling/references/static-analysis-and-format.md`).

## 5. Sanitizers

Run them with `--sanitize`, and also when the task's changes touch memory, lifetimes, casts or
arithmetic on sizes (AddressSanitizer with UndefinedBehaviorSanitizer) or threads and atomics
(ThreadSanitizer), as `.claude/rules/cpp/testing.md` requires. Use the repo's sanitizer presets when it
has them. Otherwise one build directory per configuration (GCC or Clang):

```bash
cmake -S . -B build-asan -G Ninja -DCMAKE_BUILD_TYPE=Debug -DCMAKE_COMPILE_WARNING_AS_ERROR=ON \
  "-DCMAKE_CXX_FLAGS=-fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer -g" \
  -DCMAKE_EXE_LINKER_FLAGS=-fsanitize=address,undefined -DCMAKE_SHARED_LINKER_FLAGS=-fsanitize=address,undefined
cmake --build build-asan --parallel
ctest --test-dir build-asan --output-on-failure --no-tests=error

cmake -S . -B build-tsan -G Ninja -DCMAKE_BUILD_TYPE=Debug -DCMAKE_COMPILE_WARNING_AS_ERROR=ON \
  "-DCMAKE_CXX_FLAGS=-fsanitize=thread -g" \
  -DCMAKE_EXE_LINKER_FLAGS=-fsanitize=thread -DCMAKE_SHARED_LINKER_FLAGS=-fsanitize=thread
cmake --build build-tsan --parallel
ctest --test-dir build-tsan --output-on-failure --no-tests=error
```

- The flags are BRAINIAC.md's; they go on the compile and the link line. AddressSanitizer and
  ThreadSanitizer never share a build. Without `-fno-sanitize-recover=all` most UBSan reports only
  print and the test still passes.
- If the project's own CMake code overwrites `CMAKE_CXX_FLAGS`, the flags never reach the compiler:
  check one compile line in `compile_commands.json`. A project with C sources needs the same value
  in `CMAKE_C_FLAGS`.
- GCC warns with `-Wtsan` where ThreadSanitizer cannot see a synchronisation (`atomic_thread_fence`);
  with warnings as errors that stops the TSan build. Report it; do not silence it
  (`.claude/skills/cpp-debugging/SKILL.md`, "Sanitizers").
- ThreadSanitizer generally needs every library in the process instrumented: synchronisation done
  inside uninstrumented code is invisible to it, which gives false reports in the instrumented code
  and missed races (`.claude/skills/cpp-testing/references/coverage-sanitizers-fuzzing.md`).
- MSVC has AddressSanitizer only (`/fsanitize=address`), not together with `/RTC`, `/ZI` or
  incremental linking. Say which configurations could not run on this toolchain.
- A sanitizer report fails the gate. Fix it when it is in this task's code (the method is in
  `.claude/commands/cpp-debug.md`); otherwise report it with the full report text.

## 6. Fixing

Fix what fails within the task's scope, then run that step again. After three failed attempts on the
same problem, stop and report what you tried. Never silence a warning, a lint check or a sanitizer
report (`#pragma`, `-Wno-...`, `NOLINT`, a suppressions file) without the user's agreement; when
they agree, scope it as narrowly as possible with a comment that says why.

## 7. Report

| Step | Command | Result | What changed |
|---|---|---|---|
| Build | | 0 errors, 0 warnings in changed files | |
| Tests | | passed / failed / total | |
| Format | | | |
| Lint | | | |
| ASan + UBSan | | | |
| TSan | | | |

Under the table: what was not run and why (no `.clang-format`, MSVC, no `compile_commands.json`),
failures that were already there, and anything left for the user. When files changed, list them,
say what to commit (run no git command), and append one line to `.claude/progress.log`.
