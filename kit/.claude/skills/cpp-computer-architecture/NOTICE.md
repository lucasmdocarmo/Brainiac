# Notice

This skill was written from scratch for Brainiac on 2026-11-26. Its statements come from primary
documentation, listed at the end of each reference file, and from programs written for it and
compiled on GCC 16.2, Clang 23.1 and MSVC 19.51. No sentence, table, listing or figure was copied
from any of the works below.

## Books consulted

Supplied by the maintainer as plain text. They were used as topic checklists: which subjects a
treatment of hardware-aware C++ covers and which pitfalls it warns about. How much of each was read
is stated, because it was not all of it. Every fact in the skill was then taken from primary
documentation or from compiler output.

| Title (as in the supplied file name) | Author and publisher, as shown in the text | What was read |
|---|---|---|
| C++ CPU SIMD Vectorization (C++ AVX Optimization: CPU SIMD Vectorization) | David Spuler; Aussie AI Labs, July 2025 | contents; the chapters on platform detection, common bugs, branch prediction, instruction-level parallelism, core pinning and false sharing |
| C++ SIMD (SIMD in Modern C++: A Shortcut Guide for Programmers) | prepared by Ayman Alheraki; simplifycpp.org, November 2025 | contents; the sections on auto-vectorisation and `std::experimental::simd`, by keyword search |
| C++ High Performance II (C++ High Performance) | Viktor Sehr and Björn Andrist; Packt Publishing, 2018 | contents only; keyword search for cache and false-sharing material |
| C++ Multithreading and Low-Level Optimizations (C++ Ultra-Low Latency: Multithreading and Low-Level Optimizations) | David Spuler; Aussie AI Labs, 2025 | contents only: its chapters on branch prediction, instruction-level parallelism, core pinning and false sharing repeat those of the first title |
| C++ Ultra Low Latency - Multi-threading and Hotpaths (C++ Low Latency: Multithreading and Hotpath Optimizations) | David Spuler; Aussie AI Labs, 2025 | contents only, for the same reason |
| C++ Low-Level Internals and Common Pitfalls | no author or publisher shown | the sections on object layout, alignment and padding, by keyword search |

## Skill pack consulted

`low-level-dev-skills` (MIT, "Copyright (c) 2026 chessMan"), folders
`computer-architecture/abi-and-calling-conventions`, `branch-prediction-and-speculation`,
`cpu-pipelines-and-hazards`, `memory-hierarchy-and-caches`, `virtual-memory-paging-and-tlb`, and
`low-level-programming/assembly-x86`, `assembly-arm`, `assembly-riscv`, `simd-intrinsics`,
`riscv-vector`, `cpu-cache-opt`, and `platform/arm-sve`, `platform/apple-silicon`. All of them were
read in full and used as a list of topics and of commands to verify. No text or code from the pack
is reproduced. The errors found in it are recorded in the kit's review log for this skill.

## What differs from those inputs

- Every example is a complete program or function compiled without warnings on the compilers
  named in its file, and the x86-64 programs were run. Assembly shown is the output of those
  compilers, not an expectation.
- Hardware numbers are quoted from Intel's optimisation manual, Agner Fog's microarchitecture
  guide, AMD's Hot Chips presentation and uops.info, each with the core it holds for. Round
  figures given by the inputs without a source ("L3 about 40 cycles", "memory 200 to 300 cycles",
  "prefetch 8 to 32 elements ahead") are not repeated.
- Speed-up claims of the inputs are not repeated. Where an example prints a timing, the file says
  on what kind of host it was taken and that it is an illustration.
