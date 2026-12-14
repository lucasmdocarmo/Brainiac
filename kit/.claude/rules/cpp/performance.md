---
paths:
  - "**/*.{cpp,cc,cxx,c++,cppm,ixx,c,h,hh,hpp,hxx,h++,ipp,inl,tpp}"
  - "**/CMakeLists.txt"
  - "**/*.cmake"
  - "**/CMakePresets.json"
description: >
  C++ performance: measure before and after, state guarantees rather than beliefs,
  avoid needless copies and allocations, respect the repo's build settings, and never
  trade safety for speed without a measurement. Rule numbers are from the C++ Core Guidelines.
---

# Performance Rules

Correct first, then measured, then fast. Depth is in `.claude/skills/advanced-cpp-engineering/SKILL.md`
and `.claude/skills/low-latency-hpc-engineering/SKILL.md`.

## Measure

- **DON'T** optimise without a reason (Per.1), and don't claim a gain without a measurement (Per.6).
  Rationale: Intuition about where time goes is wrong often enough that the guidelines forbid relying on it.

- **DO** measure an optimised build (`-O2` or the repo's release configuration), before and after,
  with the same input, and report the numbers and how they were taken.
  Rationale: A debug build tells you nothing about release performance, and one run tells you nothing about noise.

- **DO** find the hot spot with a profiler before changing code.
  Rationale: Speeding up code that takes 1% of the time changes nothing a user can see.

- **DO** say what the standard guarantees (complexity, whether an operation allocates) and call the
  rest a hypothesis until measured.
  Rationale: "X is faster than Y" depends on the compiler, the library, the data and the machine.

## Copies and allocations

- **DO** pass cheap-to-copy types by value and others by reference to `const` (F.16); take a sink
  parameter by value and move from it.
  Rationale: An accidental copy of a string or a container is an allocation and a memory copy.

- **DO** write `const auto&` in a range-for over non-trivial elements, and `auto&` to modify them.
  Rationale: `for (auto x : items)` copies every element.

- **DO** `reserve` a `std::vector` or `std::string` when the final size is known.
  Rationale: Growth reallocates and moves every element (copies it, when the move constructor is not
  `noexcept` and the type is copyable), and invalidates every iterator and reference.

- **DON'T** write `return std::move(local);` (F.48).
  Rationale: Returning a local by name is already a move or is elided; the `std::move` prevents the elision.

- **DO** prefer contiguous containers (`std::vector`, `std::array`) unless you need what another one
  guarantees (Per.19).
  Rationale: Contiguous storage is traversed in address order; node-based containers follow a pointer per element.

- **DON'T** reach for `std::shared_ptr` where one owner will do.
  Rationale: Every copy updates a reference count that has to be safe across threads, and shared ownership makes lifetime hard to reason about.

## Abstraction is not the enemy

- **DON'T** assume low-level or complicated code is faster (Per.4, Per.5). Write the clear version, then measure.
  Rationale: Standard algorithms and containers are what the optimiser and the library authors tune for.

- **DO** move work to compile time where it is natural (`constexpr`, Per.11), without making the code obscure.
  Rationale: A value computed by the compiler costs nothing at run time.

## Safety and build settings

- **DON'T** remove a bounds check, a lock or an error check, add a `reinterpret_cast`, or go lock-free
  for speed, without a measurement that shows the cost and a proof that the result is correct (CP.100).
  Rationale: Undefined behaviour is not a faster program; it is a program with no defined meaning.

- **DON'T** add `-ffast-math`, `-march=native` or `-Ofast`, change the optimisation level, or enable
  LTO or PGO as a side effect of another change.
  Rationale: `-ffast-math` changes floating-point results, `-march=native` builds a binary that may not
  run on other machines, and build settings belong to the repo.

- **DON'T** add `inline`, `[[likely]]` (C++20), `__builtin_expect`, manual prefetching or alignment
  attributes on a guess.
  Rationale: Each can make the code slower; each needs a measurement on the target hardware.

## Concurrency

- **DO** keep a critical section short, and never call unknown code while holding a lock (CP.22).
  Rationale: Lock hold time is what limits scaling, and a callback under a lock is a deadlock risk.

- **DON'T** share writable data between threads when you can pass a copy or partition it (CP.3).
  Rationale: Unshared data needs no lock and causes no cache-line contention.
