# Notice

This skill was written from scratch for Brainiac between 2026-11-27 and 2026-11-30. Its
statements come from primary documentation, listed at the end of each reference file, and from
programs written for it and run on three compilers. No sentence, table, listing or figure was
copied from any of the works below.

## Books consulted

Supplied by the maintainer as plain text. They were used as topic checklists: which pitfalls a
treatment of memory safety and secure C++ covers. The chapters named were read; every fact that
appears in the skill was then taken from primary documentation or measured. Errors found in them
are recorded in the kit's review log for this skill (`docs/reviews/cpp/cpp-security-hardening.md`).

| Title (as in the supplied file name) | Author and publisher, as shown in the text | Parts read |
|---|---|---|
| C++ Fixing Memory Safety Issues (Safe C++: Fixing Memory Safety Issues) | David Spuler; Aussie AI Labs, October 2024 | table of contents; chapters "Pragmatic Safe C++", "Non-Memory Safety Issues" (arithmetic overflow), "Linters and Static Analysis", "Safe Standard C++ Library" |
| C++ 100 Mistakes and How to Avoid Them (100 C++ Mistakes and How to Avoid Them) | Rich Yonts; Manning Publications, 2025 | table of contents; mistakes 32 (`atoi`), 39 (unions for type conversion), 93 (nulling deleted pointers), 99 (floating-point to integer) |
| C++ Mastering Pointers (Mastering C++ Pointers: From Fundamentals to Advanced Techniques) | prepared by Ayman Alheraki; simplifycpp.org, January 2025 | table of contents; the sections on dangling pointers and leaks, the simulated vtable, and pointer best practices |

## Skill pack consulted

`low-level-dev-skills` (MIT, "Copyright (c) 2026 chessMan"), folders `security/kernel-security`,
`security/memory-safe-c-cpp`, `security/reverse-engineering`, `runtimes/binary-hardening`,
`runtimes/formal-verification`, `runtimes/fuzzing`, `runtimes/sanitizers`,
`runtimes/wasm-emscripten`, `runtimes/wasm-wasmtime` and `build-systems/static-analysis`. It was
used as a list of topics and of commands to verify. No text or code from it is reproduced; the
commands and statements that were found wrong are recorded in the review log.

## What differs from those inputs

- Every example is a complete program written for this skill, compiled without warnings on GCC
  16.2 and Clang 23.1 (two standard libraries) and, where portable, MSVC 19.51, and run; the
  security behaviour each demonstrates was measured, not quoted.
- Flags, versions and tool options were taken from the current manuals of the tools (GCC 16.2,
  Clang 23.1, MSVC 19.51, OpenSSL 4.0, the Linux man-pages 6.19 and kernel documentation), not
  from the inputs.
- Cost figures are either quoted from a named primary source or measured, and each comes with
  the method to measure it on the target.
