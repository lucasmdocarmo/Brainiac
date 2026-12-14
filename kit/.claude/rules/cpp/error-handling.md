---
paths:
  - "**/*.{cpp,cc,cxx,c++,cppm,ixx,c,h,hh,hpp,hxx,h++,ipp,inl,tpp}"
  - "**/CMakeLists.txt"
  - "**/*.cmake"
  - "**/CMakePresets.json"
description: >
  C++ error handling: one strategy per repo (exceptions, error codes or a result type),
  no ignored failure, exception safety, noexcept, destructors, and code built without
  exceptions. Rule numbers are from the C++ Core Guidelines.
---

# Error Handling Rules

The repo's error strategy wins (`00-brainiac.md`). Find it before writing code: does the code throw, return
codes, or return a result type? Is it built with exceptions disabled (`-fno-exceptions` on GCC and Clang)?

## One strategy

- **DO** use the strategy the repo already uses, and decide it early in a new design (E.1).
  Rationale: Two strategies in one code base means callers handle neither completely.

- **DON'T** add `std::expected` (C++23) or error codes to code that throws, or exceptions to code built
  without them.
  Rationale: The second mechanism is the one nobody checks.

## Never lose a failure

- **DON'T** ignore a return value that reports failure. Mark such functions `[[nodiscard]]` (C++17).
  Rationale: An unchecked error code is an error that happened and was thrown away.

- **DON'T** write an empty `catch`, and don't `catch (...)` unless you rethrow or are at a boundary
  that must not let exceptions through (a thread entry point, a C callback, `main`).
  Rationale: A swallowed exception leaves the program running in a state nobody reasoned about.

- **DON'T** catch what you cannot handle (E.17). Let it reach a caller that can.
  Rationale: Catch-and-log at every level produces five log lines and no recovery.

- **DO** validate input at the boundary and report bad input as an error. An `assert` is for a bug.
  Rationale: Assertions are compiled out when `NDEBUG` is defined, so in such a build the check is gone.

## With exceptions

- **DO** throw a type derived from `std::exception` that was designed for the purpose (E.14), by value,
  and catch from a hierarchy by reference to const (E.15).
  Rationale: Catching by value slices; throwing an `int` or a string literal tells the handler nothing.

- **DO** keep every function at least basic exception-safe: no leak, no broken invariant. Own every
  resource with an object (E.6).
  Rationale: Any call may throw unless it is `noexcept`; clean-up code that is not in a destructor does not run.

- **DON'T** let an exception leave a destructor, a deallocation function or `swap` (E.16), or a move
  operation.
  Rationale: Destructors are `noexcept` by default: an exception leaving one calls `std::terminate`.

- **DO** declare `noexcept` only when the function truly cannot fail or the program cannot survive
  its failure (E.12): move operations, `swap`, destructors, simple accessors.
  Rationale: `noexcept` is a promise. A `noexcept` function that throws ends the program.

- **DON'T** use exceptions for expected, frequent outcomes (E.3).
  Rationale: "Not found" in a lookup is a result, not an error. Return `std::optional` (C++17).

## Without exceptions

- **DO** return an error from every function that can fail and check every one (E.27): an error code,
  or `std::expected<T, E>` in C++23.
  Rationale: With no exception to propagate, an unchecked return is the only way a failure gets lost.

- **DO** make failure of construction visible: a factory function that returns the result type, or
  an object the caller must check before use (E.25).
  Rationale: A constructor cannot return an error.

- **DON'T** call a standard library function that reports failure only by throwing, such as
  `std::vector::at`, `std::stoi` or `std::optional::value`, unless you know it cannot fail here.
  Rationale: With `-fno-exceptions` such a failure ends the program: libstdc++ calls `abort()` where it
  would have thrown, or throws from its compiled library code with no handler to reach, which calls
  `std::terminate`.

- **DON'T** report errors through global state such as `errno` in new interfaces (E.28).
  Rationale: Global state is overwritten by the next call and is easy to forget to read.

## Checking results

- **DON'T** dereference a `std::optional` or `std::expected` without checking it.
  Rationale: `*value` on an empty object is undefined behaviour; `.value()` throws instead.
