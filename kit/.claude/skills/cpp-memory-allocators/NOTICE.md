# Notice

This skill was written from scratch for Brainiac on 2026-11-26. Its statements come from primary
documentation, listed at the end of each reference file, and from programs written for it and run on
three compilers. No sentence, table, listing or figure was copied from any of the works below.

## Books consulted

Supplied by the maintainer as plain text. They were used as topic checklists: which subjects a treatment
of memory management covers and which pitfalls it warns about. Their tables of contents were read; of
the short pool-allocator document the whole text was read. Every fact that appears in the skill was
then taken from primary documentation or measured.

| Title (as in the supplied file name) | Author and publisher, as shown in the text |
|---|---|
| C++ Memory Management | Patrice Roy; Packt Publishing, 2025 |
| C++ Advanced Memory Management II (Advanced Memory Management in Modern C++, third edition) | prepared by Ayman Alheraki; August 2026 |
| C++ Memory Pool Allocator - High-Performance Memory Management | no author or publisher shown |
| C++ Mastering Pointers (Mastering C++ Pointers: From Fundamentals to Advanced Techniques) | prepared by Ayman Alheraki; simplifycpp.org, January 2025 |
| C++ High Performance, second edition | Björn Andrist and Viktor Sehr; Packt Publishing, 2020 |
| C++ Ultra Low Latency - Multi-threading and Hotpaths (C++ Low Latency: Multithreading and Hotpath Optimizations) | David Spuler; Aussie AI Labs, 2025 |

## Skill pack consulted

`low-level-dev-skills` (MIT, "Copyright (c) 2026 chessMan"), folders `allocators/custom-allocators`,
`allocators/numa-programming`, `low-level-programming/cpu-cache-opt`,
`low-level-programming/memory-model`, `profilers/heaptrack` and `profilers/valgrind`. It was used as a
list of topics and of commands to verify. No text or code from it is reproduced; several of its commands
were found to be wrong and are recorded in the kit's review log for this skill.

## What differs from those inputs

- Every example is a complete program, compiled without warnings on GCC 16.2, Clang 23.1 (two standard
  libraries) and MSVC 19.51, run, and run again under ASan and UBSan where that applies.
- Speed-up figures quoted by the inputs are not repeated. Numbers are either quoted from a named primary
  source or produced by a program in the skill, with the platform and date.
- Library-specific behaviour (small-buffer sizes, `monotonic_buffer_resource::release`, pool defaults,
  support for C++23 features) was measured on each library instead of being stated in general.
