# Notice

This skill was written from scratch for Brainiac on 2026-11-30. Its statements come from primary
documentation, listed at the end of each reference file: the C++ working drafts and cppreference,
the GCC, Clang, GNU ld, GDB, OpenOCD and QEMU manuals, the Itanium and Arm C++ ABIs, Arm's Cortex-M4
generic user guide, Application Note 321, semihosting specification and CMSIS 6.4.0, ST's
STM32F405/407 datasheet, errata sheet, CMSIS device header and HAL/LL driver sources, the
FreeRTOS-Kernel, Zephyr, ESP-IDF, newlib, picolibc, ETL and Pigweed sources and documentation, the
RISC-V psABI and privileged specification, and the scheduling papers of Liu and Layland (1973),
Joseph and Pandya (1986) and Audsley, Burns, Richardson, Tindell and Wellings (1993). The code is
original and was compiled on Compiler Explorer with ARM GCC 16.2.0, RISC-V GCC 16.2, GCC 16.2, Clang
23.1 and MSVC 19.51. No sentence, table, listing or figure was copied from any of the works below.

## Books consulted

Supplied by the maintainer as plain text and used as topic checklists. The parts named in the third
column were read. Every fact in the skill was then taken from primary documentation; statements in
these books that primary sources contradict are recorded in the kit's review log for this skill
(`docs/reviews/cpp/cpp-embedded-baremetal.md`) and are not repeated here.

| Title (as in the supplied file name) | Author and publisher, as shown in the text | Parts read |
|---|---|---|
| C++ Low-Level Internals and Common Pitfalls | no author or publisher shown in the text | the sections on object layout, alignment and padding, undefined behaviour, and virtual calls in constructors |
| C++ Mastering Pointers (Mastering C++ Pointers: From Fundamentals to Advanced Techniques) | "Prepared by Ayman Alheraki", simplifycpp.org, January 2025 | the passages of chapter 1 on pointers for hardware registers and memory-mapped I/O |
| C++ Expert (Expert C++, second edition) | Marcelo Guerra Hahn, Araks Tigranyan, John Asatryan, Vardan Grigoryan, Shunguang Wu; Packt Publishing, 2023 | chapter 1 (compilation, linking, start-up before `main`, memory segments) and the `volatile` type-trait passage of chapter 4 |

## Skill pack consulted

`low-level-dev-skills` (MIT, "Copyright (c) 2026 chessMan"), folders `baremetal/*` (all fourteen
skills), `embedded/freertos`, `embedded/linker-scripts`, `embedded/openocd-jtag`, `embedded/zephyr`,
`qemu/qemu-embedded-simulation`, `qemu/resource-optimization-lowend` and `kernel/os-dev-scratch` (in
outline). It was used as a list of topics and of claims to check. No text or code from it is
reproduced; the claims found to be wrong or unconfirmable are recorded in the review log.

## Master guideline

The maintainer's systems-programming guideline (items 3, 10 and 20) set the list of topics and
tools: `-ffreestanding`, `-nostdlib`, `-fno-exceptions`, `-fno-rtti` and linker scripts; FreeRTOS,
Zephyr, the STM32 HAL, ESP-IDF, Pigweed and ETL; `qemu-system-*`, `qemu-user` and cross toolchains.
Each was checked to exist and to be maintained, with its current version where the skill depends on
it.

## What differs from those inputs

- Every example is complete and compiled; the startup file, linker script and run-time support file
  were linked into Cortex-M4 images and the result inspected with `readelf` and `nm`.
- Register addresses, bit positions and sequences are traced to the vendor's documents, and the one
  manual that could not be fetched (ST's RM0090) is named as such.
- Latency figures are quoted only from Arm, with the conditions they hold for, next to the method to
  measure them on the target; sizes are measurements of this skill's own programs.
