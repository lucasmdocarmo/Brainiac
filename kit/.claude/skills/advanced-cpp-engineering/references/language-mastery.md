# Domain 2 — C++ Language Mastery

This file is a checklist of what to have at hand. Which standard introduced a feature and which
compiler and library ship it: `.claude/skills/cpp-standards/SKILL.md`. Idiomatic forms per
standard: `.claude/skills/cpp-modern-idioms/SKILL.md`. Depth in this skill:
`value-semantics-and-lifetime.md` and `templates-and-compile-time.md`.

## Core language (C++17/20/23)

- Move semantics: move constructor, move assignment, `std::move` as a cast only,
  perfect forwarding with `std::forward<T>`, forwarding references `T&&` (the
  standard's name for what is often called a universal reference).
- Copy elision: returning a prvalue is guaranteed to elide since C++17; NRVO
  (returning a named local) is allowed but optional, with a move as the
  fallback — do not write `return std::move(local);`, it prevents NRVO.
- `if constexpr` (C++17): compile-time branch without SFINAE boilerplate.
- Concepts (C++20): `requires` clauses, `concept` definitions, constrained `auto`; prefer
  over `enable_if` for readability and error quality.
- Coroutines (C++20): `co_await`, `co_yield`, `co_return`; `coroutine_handle<Promise>`,
  custom awaitable types, `std::suspend_always` / `std::suspend_never`.
- Structured bindings, `std::variant` with `std::visit`, `std::optional` (all
  C++17); `std::span` (C++20; a non-owning pointer-and-size view).
- C++23: `std::expected`, `std::flat_map`, `std::mdspan`, `std::print`. Library
  support for these differs between libstdc++, libc++ and MSVC; check the
  feature-test macro (`cpp-standards`, `references/cpp23.md`).

## Template metaprogramming

- SFINAE: `std::enable_if`, `std::void_t` (C++17), the detection idiom — in
  C++20 code concepts replace most uses.
- Variadic templates: parameter packs, fold expressions `(... + args)` (C++17),
  `std::index_sequence` for compile-time indexing.
- `if constexpr` vs tag dispatch vs specialization: know when each compiles
  faster.
- Explicit instantiation to reduce link time in large codebases.
- Policy-based design: behavior injection via template parameters, resolved at
  compile time (no dynamic dispatch).

## Undefined behavior taxonomy

A program that executes any of these has no defined behaviour, and the compiler
may assume it never happens. Name the specific UB when reviewing or writing code.

- Signed integer overflow (check first, use unsigned arithmetic, or the GCC/Clang
  builtin `__builtin_add_overflow`; C++26 draft: the saturating functions in
  `<numeric>`, named `saturating_add` and so on since March 2026).
- Null pointer dereference, and adding a non-zero offset to a null pointer
  (adding zero is defined).
- Out-of-bounds access (even if the memory is mapped and readable).
- Use-after-free and use-after-scope (includes returning a pointer to a local).
- Strict aliasing violation: accessing an object through a pointer of unrelated
  type; use `memcpy` for type-punning, or `std::bit_cast` (C++20).
- Data race: concurrent read and write without synchronization is UB regardless
  of hardware visibility — TSan reports only races on paths the run executed, in
  code built with it.
- Unsequenced modification: `i = ++i + i++` and `n = ++i + i` are UB in every
  standard. `i = i++` and `a[i] = i++` were UB until C++17 and are well-defined
  since (the right operand of an assignment is sequenced before the left);
  `f(++i, ++i)` went from UB to unspecified order in C++17. `(a = b, c = d)` is
  fine.
- Uninitialized reads: using the indeterminate value of a local variable is UB
  up to C++23. In the C++26 draft it is erroneous behaviour instead (a defined
  but wrong value the implementation may diagnose), still a bug. Copying a struct
  with uninitialized padding as bytes is not UB, but sending those bytes over the
  network leaks whatever was in memory.

## ABI stability

- Itanium C++ ABI (Linux/macOS): name mangling, vtable layout, RTTI.
- PIMPL idiom for ABI-stable shared libraries: hide implementation behind a
  pointer.
- `extern "C"` linkage: removes mangling, enables `dlsym`, mandatory for C
  interop.
- Versioned symbols on Linux (GNU toolchain): the `.symver` assembler directive,
  or `__attribute__((symver("name@VERSION")))` since GCC 10.
- ABI break triggers: adding virtual functions, reordering members, changing
  base classes, adding non-empty base classes, changing `sizeof` of exported
  types. Details: `compiler-internals.md`.
