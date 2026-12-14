# Notice

This skill covers the topics of the `cpp` skill file ("Modern C++ programming patterns and idioms",
version 1.0.0) supplied by the maintainer of this kit: smart pointers, RAII, move semantics, templates,
containers and algorithms, concurrency, lambdas and error handling. That file names no author and no
licence, so none of its text or code is reproduced here: the page was written from scratch for
Brainiac on 2026-11-25, following the same list of topics.

What differs from that file:

- Every idiom carries the standard that introduced it.
- Every example is a complete program, compiled at its stated standard without warnings on GCC 16.2,
  Clang 23.1 and MSVC 19.51, and run on GCC and Clang.
- Left out on purpose: specialising a function template (C++ Core Guidelines T.144 says to overload
  instead), `new[]` in a hand-written buffer class, a file wrapper that only repeats what `std::fstream`
  already does, and links to skills that are not part of this kit.
- Added: ownership as a decision table, iterator invalidation, `std::jthread`, `std::expected`,
  `std::from_chars`, and the lambda capture rules by standard.
