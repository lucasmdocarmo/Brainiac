---
paths:
  - "**/*.{cpp,cc,cxx,c++,cppm,ixx,c,h,hh,hpp,hxx,h++,ipp,inl,tpp}"
  - "**/CMakeLists.txt"
  - "**/*.cmake"
  - "**/CMakePresets.json"
description: >
  C++ testing: tests for new behaviour and fixed bugs, deterministic and isolated tests,
  the repo's framework and CTest, sanitizers for memory, lifetime and thread changes,
  and never weakening a test to make a change pass.
---

# Testing Rules

The repo's framework, layout and naming win (`00-brainiac.md`): GoogleTest, Catch2, doctest or its own.
Don't add a second test framework. Depth is in `.claude/skills/cpp-testing/SKILL.md`.

## What to test

- **DO** add a test for every new behaviour, and for every bug you fix a test that fails before the fix.
  Rationale: A bug without a test comes back; a feature without one is broken by the next change.

- **DO** test the failure paths: bad input, empty and maximum sizes, the allocation or I/O that fails.
  Rationale: Error handling is the code that runs least and breaks most.

- **DO** test through the public interface.
  Rationale: Tests bound to private details break on every refactor and prove nothing about behaviour.

- **DON'T** delete, disable or loosen a failing test to make a change pass.
  Rationale: The test is evidence. If it is wrong, say why and fix it as a separate, visible change.

## How to write them

- **DO** make each test check one behaviour, with a name that states it.
  Rationale: When it fails, the name is the bug report.

- **DO** keep tests deterministic: no wall-clock time, no real network, no shared global state, a
  fixed seed for random data, a unique temporary directory per test.
  Rationale: A test that sometimes fails is ignored, and then it hides real failures.

- **DON'T** sleep to wait for another thread. Use a condition variable, a latch (C++20) or a future,
  with a bounded wait.
  Rationale: A sleep is too short on a loaded machine and wastes time on an idle one.

- **DO** pass dependencies in (a clock, a file system, a connection) so a test can supply a fake.
  Rationale: Code that reaches for globals cannot be tested in isolation.

- **DO** prefer a fake with real behaviour to a mock with scripted calls; mock only to verify an interaction.
  Rationale: A test that restates the implementation call by call passes when the code is wrong in the same way.

## Running them

- **DO** run the tests through CTest with the repo's preset or build directory, and make an empty
  run a failure: `ctest --preset <name> --output-on-failure --no-tests=error`, or
  `ctest --test-dir build --output-on-failure --no-tests=error`.
  Rationale: A test binary that was never registered runs zero tests and reports success.

- **DO** run the suite under AddressSanitizer and UndefinedBehaviorSanitizer when a change touches
  memory, lifetimes, casts or arithmetic on sizes, and under ThreadSanitizer when it touches threads
  (`.claude/brainiac/cpp.md`, "Commands"). On MSVC only AddressSanitizer exists.
  Rationale: Undefined behaviour often passes its tests; the sanitizers are what make it fail.

- **DON'T** combine ThreadSanitizer with AddressSanitizer in one build.
  Rationale: The two cannot be combined; each needs its own build directory.

- **DO** pass `-fno-sanitize-recover=all` so that a finding fails the run.
  Rationale: By default most undefined-behaviour findings only print, and the test still exits with 0.

- **DON'T** report work as done on the strength of tests you did not run. Say what was run and what was not.
  Rationale: "The tests should pass" is not a result.

## Coverage

- **DON'T** treat a coverage number as the goal.
  Rationale: Coverage shows which lines ran, not that their results were checked. Use it to find untested code.
