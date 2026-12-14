# Notice

This skill was written from scratch for Brainiac on 2026-11-27. Its statements come from primary
documentation, listed at the end of each reference file, and from programs written for it and
compiled on GCC 16.2, Clang 23.1 and (where portable) MSVC 19.51. No sentence, table, listing or
figure was copied from any of the works below.

## Books consulted

Supplied by the maintainer as plain text. They were used as topic checklists: which subjects a
treatment of performance measurement covers and which pitfalls it warns about. How much of each was
read is stated, because it was not all of it. Every fact in the skill was then taken from primary
documentation, tool source or program output.

| Title (as in the supplied file name) | Author and publisher, as shown in the text | What was read |
|---|---|---|
| Modern C++ Benchmarks and Tools Arsenal (Modern C++ Verification Arsenal) | prepared by Ayman Alheraki; no publisher shown | contents; the sections on Valgrind's profiling tools, profiling on Linux and Google Benchmark |
| C++ High Performance (second edition) | Björn Andrist and Viktor Sehr; Packt Publishing, 2020 | contents; the chapter on analysing and measuring performance (performance counters, profilers, microbenchmarking), in part |
| C++ High Performance II (C++ High Performance, first edition) | Viktor Sehr and Björn Andrist; Packt Publishing, 2018 | contents; the passages on sampling and instrumentation profilers, by keyword search |
| C++ Ultra Low Latency - Multi-threading and Hotpaths (C++ Low Latency: Multithreading and Hotpath Optimizations) | David Spuler; Aussie AI Labs, 2025 | contents; the passages on timing code, profilers and in-memory logging, by keyword search |

## Skill pack consulted

`low-level-dev-skills` (MIT, "Copyright (c) 2026 chessMan"), folders `profilers/linux-perf`,
`profilers/flamegraphs`, `profilers/hardware-counters`, `profilers/heaptrack`,
`profilers/intel-vtune-amd-uprof`, `profilers/strace-ltrace`, `profilers/tracing-profilers`,
`profilers/valgrind`, `observability/ebpf` and `debuggers/debug-optimized-builds`. It was used as a
list of topics and of commands to verify. No text or code from it is reproduced. Several of its
commands and statements were found to be wrong against the tools' own documentation; they are
recorded in the kit's review log for this skill.

## Software used to check examples, not shipped

Source files of HdrHistogram_c 0.12.1 (BSD-2-Clause or CC0) and of the Tracy 0.15 client
(BSD-3-Clause) were sent to the compile service together with this skill's own examples so that the
examples could be built against them. Nothing from either project is included in the skill; the
examples only call their public interfaces.

## What differs from those inputs

- Every complete example was compiled without warnings and run; what could not be compiled is
  marked next to the code with the reason.
- No profiler command was executed (the compile service has none); each option was checked against
  the tool's manual or source, and the skill says so.
- Performance figures quoted by the inputs are not repeated. The few numbers in the skill are
  either program output with the host and date, or quoted from a named primary source.
- Each tool and library carries the version and maintenance state found on 2026-11-27.
