---
paths:
  - "**/*.{cpp,cc,cxx,c++,cppm,ixx,c,h,hh,hpp,hxx,h++,ipp,inl,tpp}"
  - "**/CMakeLists.txt"
  - "**/*.cmake"
  - "**/CMakePresets.json"
description: >
  Work inside the C++ standard the repo builds with (C++11, 14, 17, 20, 23 or the C++26
  draft): find it first, use only what it has, and never raise it as a side effect.
---

# C++ Standard Rules

## Know the standard before writing code

- **DO** find the standard the target builds with before writing or reviewing C++: `CMAKE_CXX_STANDARD`,
  the `CXX_STANDARD` property, `target_compile_features`, or the `-std=` / `/std:` flag in
  `compile_commands.json`.
  Rationale: The same code is valid in one standard and an error in another. A compiler's default differs
  between compilers and releases, so it tells you nothing about the repo.

- **DO** say which standard an answer assumes when it matters.
  Rationale: "Use `std::expected`" is right for C++23 and useless for C++17.

## Stay inside it

- **DON'T** use a language or library feature from a newer standard than the target builds with.
  Rationale: It does not compile there, or it compiles only on the one compiler that offers it as an extension.

- **DO** check the feature in the `cpp-standards` skill (`.claude/skills/cpp-standards/SKILL.md`) when
  you are not certain which standard introduced it, or which compiler and standard library versions have it.
  Rationale: Many features people think of as C++17 are C++20 (`std::span`, `contains`, `starts_with`),
  and library support lags the language mode, most of all for C++20 and C++23.

- **DO** write the idiom of the standard in use: concepts in a C++20 repo, `enable_if` only below it.
  Rationale: Code that is older in style than its standard is harder to read and to check.

## Never change the standard as a side effect

- **DON'T** raise or lower the standard, add a `-std=` flag, or switch `CMAKE_CXX_EXTENSIONS` to make
  a change compile.
  Rationale: It changes what every contributor, CI job and consumer of the code must have. It is a task
  of its own, agreed with the user (`.claude/skills/cpp-standards/SKILL.md`, section 4).

## Code that spans standards or compilers

- **DO** test for a feature with its feature-test macro (`__cpp_*`, `__cpp_lib_*` after `<version>`),
  comparing the value, and give a fallback.
  Rationale: A compiler version says little about what its standard library ships.

- **DON'T** test `__cplusplus` on MSVC; use `_MSVC_LANG`.
  Rationale: MSVC keeps `__cplusplus` at `199711L` unless `/Zc:__cplusplus` is given.

## C++26

- **DON'T** treat C++26 as a published standard. It is a draft: use its features only where the repo
  already builds as C++26 or the user asks, guard each with its feature-test macro, and say so.
  Rationale: Names and details were still changing in 2026, and compiler support is partial and uneven.
