---
description: "Refactors C++ code without changing its behaviour: pins the current behaviour with characterisation tests first, changes the code in small steps that each build with warnings as errors and pass the tests, keeps the public API and ABI unchanged unless asked, stays within the repo's C++ standard, checks performance before and after where the code is hot, and reports what was left alone and any bug it preserved. Use when asked to refactor, clean up, restructure, extract or modernise C++ code."
argument-hint: "<what to refactor and why>"
---

Refactor request: $ARGUMENTS

Change the structure, not the behaviour. Git: none; to undo a step, edit the files back.

## 1. Scope

- Restate the goal and the exact code in scope. A request that mixes a refactor with a feature or a
  bug fix is two tasks: propose splitting it.
- Find the standard the code builds with. "Modernise" means the idioms of that standard
  (`.claude/skills/cpp-modern-idioms/SKILL.md`), never a raised standard
  (`.claude/rules/cpp/cpp-standard.md`). Replacements for dated idioms and their real cost:
  `.claude/skills/code-reviewer-cpp/references/modernization-and-library-guide.md`.
- Size it: callers (Grep for the symbols), the public headers involved, and whether they are an
  **ABI** others depend on (an installed library, a shared library, a plug-in interface).
- Is the code on a declared hot path (`.claude/rules/cpp/hot-path.md`)? Then performance is part of
  "behaviour" for this task.

## 2. Characterise

- Find the tests that reach the code (Grep the test tree for its symbols; run them with
  `ctest ... -R '<pattern>' --output-on-failure --no-tests=error`).
- Where coverage is missing, first add characterisation tests that pin what the code does today,
  odd cases included: outputs for the edge inputs, error paths, exceptions or error codes, ordering.
  They pass on the unchanged code. Pin behaviour, not structure: through the public interface
  (`.claude/skills/cpp-testing/references/test-design.md`).
- Code that does memory, lifetime or thread work: run those tests under the sanitizers first
  (`.claude/commands/cpp-validate.md` step 5). Undefined behaviour found now is not behaviour to
  preserve: report it and ask how to proceed.
- Hot path: take the baseline now, with the repo's benchmark on a release build, and keep that
  build directory unchanged for the comparison (`.claude/commands/cpp-optimize.md` steps 2 and 3
  describe the method).

## 3. Plan

List the steps, each small and checkable: rename, extract a function or a type, replace an owning
raw pointer with `std::unique_ptr`, introduce a value type, split a header, remove dead code that
nothing reaches (confirm that no caller, test, reflection-like registration or build script uses it).
Show the plan and wait for agreement when it is large or touches a public header.

## 4. Change in small steps

After each step: build with warnings as errors, run the characterisation and existing tests, and run
the sanitizer build when the step changed ownership, lifetimes or threading. Keep, unless the request
says otherwise:

- **the API:** names, signatures, default arguments, thrown types, `noexcept`, header names;
- **the ABI** of anything others link against: the layout of exported classes (members, base
  classes, virtual functions and their order), inline functions and templates in installed headers,
  enum values (`.claude/skills/cpp-computer-architecture/references/abi-and-calling-conventions.md`
  section 6);
- **the error strategy and the exception guarantees** of each function.

On a hot path, watch for refactors that change cost: a template replaced by `std::function` or a
virtual call, a value replaced by `std::shared_ptr`, an extra indirection or copy, a container
changed, a function moved across translation units so it is no longer inlined without LTO. Measure
against the baseline after the steps that could matter; a regression beyond the noise is undone or
reported with its numbers.

Format only the lines you change; do not rename or reformat outside the scope
(`.claude/rules/cpp/coding-style.md`).

## 5. Verify

Read `.claude/commands/cpp-validate.md` and follow it. Compare behaviour before and after for the
pinned cases, and the benchmark for a hot path.

## 6. Report

- What changed, step by step.
- What was deliberately left alone, and why.
- Behaviour that looked like a bug but was preserved: list it as a follow-up; do not fix it silently.
- API and ABI: "unchanged", or exactly what changed with the user's agreement.
- Performance: before and after numbers on the hot path, or "not on a hot path" or "not measured".
- What was run and what was not.

Say what to commit (run no git command) and append one line to `.claude/progress.log`.
