---
paths:
  - "**/*.{cpp,cc,cxx,c++,cppm,ixx,c,h,hh,hpp,hxx,h++,ipp,inl,tpp}"
  - "**/CMakeLists.txt"
  - "**/*.cmake"
  - "**/CMakePresets.json"
description: >
  C++ coding style: formatting and naming follow the repo, then const-correctness,
  initialization, types, classes, headers and includes. Rule numbers are from the
  C++ Core Guidelines.
---

# Coding Style Rules

The repo's own style wins (`00-brainiac.md`): its `.clang-format`, its `.clang-tidy`, its naming and its
layout. These rules fill the gaps. The numbers in brackets are C++ Core Guidelines rules; the full list is
in `.claude/skills/cpp-coding-standards/SKILL.md`.

## Formatting and naming

- **DO** let `clang-format` with the repo's `.clang-format` decide layout, and format only the lines you change.
  Rationale: A hand-formatted or wholesale-reformatted file buries the real change in the diff.

- **DO** follow the naming style the code around you uses (NL.8). Keep ALL_CAPS for macros only (NL.9).
  Rationale: Consistency beats any one style, and an ALL_CAPS constant can be rewritten by a macro of the same name.

- **DON'T** encode the type in a name (NL.5), and don't abbreviate what a full word says clearly.
  Rationale: The type changes; the name then lies.

## Declarations

- **DO** initialize every object where it is declared (ES.20), in the smallest scope that works (ES.5).
  Rationale: Reading an uninitialized value is undefined behaviour up to C++23. The C++26 draft makes it
  erroneous behaviour for automatic variables only, which is still a bug; memory from `new` keeps the old rule.

- **DO** make it `const` or `constexpr` unless it is modified later (ES.25), and make member functions
  `const` unless they change the object (Con.2).
  Rationale: What cannot change needs no tracking, by the reader or the optimiser.

- **DO** use `auto` when the type is obvious from the right-hand side or awkward to spell. Write
  `auto&` or `const auto&` when you do not want a copy.
  Rationale: Plain `auto` deduces a value type, so it copies from an lvalue, and it hides proxy types such
  as the result of `vector<bool>::operator[]`.

- **DON'T** use C-style casts, and avoid casts at all (ES.48); where one is needed, use a named cast (ES.49).
  Rationale: A C-style cast silently picks whichever of `static_cast`, `const_cast` and `reinterpret_cast` compiles.

- **DO** use `nullptr` (ES.47), `enum class` (Enum.3), `using` for aliases (T.43), `override` on every
  overrider (C.128), and `[[nodiscard]]` on functions whose result must not be dropped (C++17).
  Rationale: Each one turns a class of silent mistakes into a compile error or a warning.

## Classes

- **DO** write no destructor, copy or move operations when the members manage themselves (C.20). If
  you must write one, write or `=delete` all five (C.21), with `noexcept` move operations.
  Rationale: A missing special member is copied or moved member-wise, which is wrong for a resource.

- **DON'T** make a data member `const` or a reference in a type that is copied or moved (C.12).
  Rationale: The type keeps its copy constructor but loses assignment. Keep the member private instead.

- **DO** make single-argument constructors `explicit` (C.46) and establish the invariant in the
  constructor (C.41).
  Rationale: An implicit conversion from one argument is rarely meant; a half-built object is a bug waiting.

- **DO** give a polymorphic base a public virtual destructor or a protected non-virtual one (C.35).
  Rationale: Deleting a derived object through a base pointer without a virtual destructor is undefined behaviour.

## Headers and includes

- **DO** make every header self-contained (SF.11) and include what you use, not what happens to be
  included by something else (SF.10).
  Rationale: Code that compiles by accident breaks when an unrelated header changes.

- **DON'T** write `using namespace` at global scope in a header (SF.7), nor inside a namespace there.
  Rationale: It changes name lookup in every file that includes the header.

- **DO** use the include-guard style the repo already uses (SF.8).
  Rationale: The guidelines ask for `#include` guards; many repos use `#pragma once`. Mixing them helps nobody.

- **DON'T** define a non-`inline` function or variable in a header.
  Rationale: Two translation units that include it break the one-definition rule; the linker may not tell you.

## Scope of a change

- **DON'T** modernise, rename or reformat code you were not asked to touch.
  Rationale: It hides the change that matters and can alter an API or ABI others depend on.
