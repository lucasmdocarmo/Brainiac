# Notice

This skill was written from scratch for Brainiac on 2026-11-26 and 2026-11-27. Its statements come
from primary documentation, listed at the end of each reference file, and from programs written for
it and compiled and run on GCC 16.2, Clang 23.1 and MSVC 19.51. No sentence, table, listing or figure
was copied from any of the works below.

## Books consulted

Supplied by the maintainer as plain text. They were used as topic checklists: which subjects a
treatment of optimisation and compilers covers and which pitfalls it warns about. Their tables of
contents were read, and the passages on compiler hints, optimiser behaviour, inlining, undefined
behaviour and template instantiation were located by search and read; the books were not read cover
to cover. They contain little on compiler flags, link-time or profile-guided optimisation and nothing
on BOLT, Propeller, linkers or binary formats, so nearly all of this skill comes from the manuals.

| Title (as in the supplied file name) | Author and publisher, as shown in the text |
|---|---|
| C++ Low-Level Internals and Common Pitfalls | no author or publisher shown |
| C++ High Performance, second edition | Björn Andrist and Viktor Sehr; Packt Publishing, 2020 |
| C++ High Performance II (C++ High Performance, first edition) | Viktor Sehr and Björn Andrist; Packt Publishing, 2018 |
| C++ Template Metaprogramming (Advanced Metaprogramming in Classic C++) | Davide Di Gennaro; Apress, 2015 |
| C++ Multithreading and Low-Level Optimizations (C++ Ultra-Low Latency: Multithreading and Low-Level Optimizations) | David Spuler; Aussie AI Labs, 2025 |
| Modern C++ Benchmarks and Tools Arsenal (Modern C++ Verification Arsenal) | prepared by Ayman Alheraki; no publisher or year shown |

## Skill pack consulted

`low-level-dev-skills` (MIT, "Copyright (c) 2026 chessMan"), folders `compilers/*`,
`binaries/*`, `zig/zig-cross`, and in outline `zig/zig-cinterop`, `zig/zig-build-system`,
`compiler-internals/*`, `platform/*` and `low-level-programming/interpreters`. It was used as a list
of topics and of commands to verify. No text or code from it is reproduced. A number of its
statements and commands were found to be wrong or out of date; they are recorded in the kit's review
log for this skill (`docs/reviews/cpp/cpp-compilers-codegen.md` in the kit's repository).

## What differs from those inputs

- Every C++ example is original, compiled without warnings on three compilers and, where it is a
  complete program, run, and run again under ASan and UBSan.
- Statements about what a flag enables are taken from the compiler's manual for the version named,
  not from general knowledge; where the behaviour could be observed (generated assembly, compiler
  reports, tool output) it was observed on Compiler Explorer and the observation is quoted.
- No speed-up figure from any input is repeated. The skill gives the method for measuring a gain
  and points to the kit's existing table of sourced figures.
