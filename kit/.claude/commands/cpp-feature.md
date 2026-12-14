---
description: "Implements a C++ feature the way the repo already works: reads its conventions (standard, error strategy, layout, naming, test framework, build), plans the change and shows the plan when it adds a public header, changes an API or ABI, adds a dependency or touches a hot path, writes the tests first where practical, implements within the repo's standard, then runs the cpp-validate gate, a security pass on code that handles external input, and a measurement on a hot path. Reports what was run and what was not. Use when asked to add a feature, an API, a class or a component to a C++ code base."
argument-hint: "<what the feature should do>"
---

Feature request: $ARGUMENTS

Build the feature end to end in the repo's own style. Git: none (`.claude/brainiac/BRAINIAC.md`); the
user decides what to commit.

## 1. Understand

- Read `.claude/brainiac/BRAINIAC.md`, the repo's `AGENTS.md` and `CLAUDE.md` (with their "Code Review
  Rules"), and the code around where the feature belongs. Start from the closest existing feature
  and copy its shape.
- Find, before writing anything:
  - the **standard** each affected target builds with (`.claude/rules/cpp/cpp-standard.md`); no feature
    from a newer one, and never raise it;
  - the **error strategy** and whether the code builds without exceptions or RTTI
    (`.claude/rules/cpp/error-handling.md`);
  - naming, layout, header style and the formatter configuration (`.claude/rules/cpp/coding-style.md`);
  - the **test framework**, how tests are registered and run
    (`.claude/skills/cpp-testing/SKILL.md`, section 1);
  - the **build**: presets, targets, the package manager (`.claude/skills/cpp-build-tooling/SKILL.md`,
    section 1);
  - whether the feature runs on a declared **hot path** (`.claude/rules/cpp/hot-path.md`) or reads
    **external input**;
  - which headers are public, and whether the library ships as a shared library whose ABI others
    depend on.
- Ask about anything that changes the design before writing code: ownership and lifetime across
  the interface, the API shape, threading, how errors are reported.

## 2. Plan

List, briefly: the files to add and change; the public interface with what the signature cannot
show (ownership and lifetime of pointer and reference parameters, preconditions, what is thrown or
returned on failure, thread-safety: BRAINIAC.md, "Comments and documentation"); the CMake changes
(`target_sources`, `target_link_libraries` with a scope keyword); the tests (the behaviour, the error
paths, the boundaries); any dependency.

Show the plan and **wait for agreement** when the feature adds a public header, changes an existing
public API or ABI, adds a dependency (cpp.md, foundation 5), touches a declared hot path, or
adds threads or shared state. Otherwise show it in a few lines and go on.

## 3. Tests first, where practical

Write the test for the behaviour through the public interface, with a name that states it. Declare
the minimal interface so the test compiles, then see the assertion fail before implementing. Register
the test the way the repo's other tests are registered. Deterministic: no wall-clock time, no sleeps,
no real network, a fixed seed (`.claude/rules/cpp/testing.md`). The `cpp-test-engineer` agent can write
a larger set (property tests, a fuzz target for a parser) when the feature needs one.

## 4. Implement

- In the repo's standard and idiom: `.claude/skills/cpp-modern-idioms/SKILL.md` for the form per
  standard, `.claude/skills/cpp-stl/SKILL.md` for container choice and invalidation,
  `.claude/skills/cpp-templates-generic-programming/SKILL.md` for generic code. Code that must work
  across standards checks feature-test macros.
- Ownership in types, RAII for every resource, no owning raw pointers, `[[nodiscard]]` on results
  that report failure, `const` by default, the repo's error strategy only.
- External input: validated where it enters, checked arithmetic on sizes
  (`.claude/rules/cpp/security.md`).
- On a hot path: `.claude/rules/cpp/hot-path.md` (no allocation, system call or blocking lock in the
  steady state), and a counting `operator new` test when the feature claims "no allocation"
  (`.claude/skills/cpp-memory-allocators/references/allocation-cost-and-detection.md`, section 3).
- Shared state between threads: the order of preference in
  `.claude/skills/cpp-lock-free-concurrency/SKILL.md` section 1 (do not share, one writer, a mutex,
  then a library); a lock-free structure of your own only with the user's agreement and the proof
  that section asks for.
- Change only what the feature needs: do not reformat, rename or modernise code around it.

## 5. Validate

- Read `.claude/commands/cpp-validate.md` and follow it: build with warnings as errors, the tests
  with an empty run counted as a failure, format and lint on the changed files, and the sanitizer
  builds when the feature touches memory, lifetimes or threads.
- The feature reads external input: read `.claude/commands/cpp-security-review.md` and follow it on
  the files the feature added or changed, reading them directly (no git needed; Claude Code's own
  `/security-review` is a different checklist).
- The feature runs on a hot path: measure it as `.claude/commands/cpp-benchmark.md` describes and
  report the numbers, or say plainly that it was not measured.

Build errors and failing tests you introduce are part of the job: fix them and keep going. Stop
early only for a design question from step 1, or when the same failure survives three different
fixes; then report what you tried.

## 6. Report

- What the feature does and its public interface (signatures, ownership, errors, thread-safety).
- Files created and changed.
- Tests added, and the results of every gate run, with what was not run and why.
- The security pass verdict, and the hot-path numbers or "not measured".
- Open questions and follow-ups.

Say what to commit (run no git command) and append one line to `.claude/progress.log`.
