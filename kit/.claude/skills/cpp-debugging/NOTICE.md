# Notice

This skill was written from scratch for Brainiac on 2026-11-27. Its statements come from primary
documentation and tool sources, listed at the end of each reference file, and from programs written
for it and run on Compiler Explorer. No sentence, table, listing or figure was copied from any of the
works below.

## Books consulted

Supplied by the maintainer as plain text. They were used as topic checklists: which subjects a
treatment of debugging covers and which pitfalls it warns about. Every fact in the skill was then
taken from primary documentation or measured.

| Title (as in the supplied file name) | Author and publisher, as shown in the text | How it was read |
|---|---|---|
| Modern C++ Debugging (Principles to Advanced Diagnostics, C++11 - C++26) | prepared by Ayman Alheraki; April 2026 | table of contents in full; the sanitizer, time-travel debugging, GDB and core-dump passages by search |
| C++ Fixing Memory Safety Issues (Safe C++: Fixing Memory Safety Issues) | David Spuler; Aussie AI Labs, 2024 | front matter and the passages on memory checkers and sanitizers by search |
| C++ 100 Mistakes and How to Avoid Them (100 C++ Mistakes and How to Avoid Them) | Rich Yonts; Manning | searched for debugging and sanitizer content; little on this subject |
| C++ Low-Level Internals and Common Pitfalls | no author or publisher shown | title page and topic list; lifetime and undefined-behaviour topics as a checklist |
| C++ Mastering Pointers (Mastering C++ Pointers: From Fundamentals to Advanced Techniques) | prepared by Ayman Alheraki; simplifycpp.org, January 2025 | the passages on Valgrind and AddressSanitizer by search |

## Skill pack consulted

`low-level-dev-skills` (MIT, "Copyright (c) 2026 chessMan"), folders `debuggers/gdb`, `debuggers/lldb`,
`debuggers/core-dumps`, `debuggers/debug-optimized-builds`, `debuggers/dwarf-debug-format`,
`debuggers/concurrency-debugging`, `runtimes/sanitizers`, `runtimes/fuzzing`, `profilers/valgrind`,
`profilers/strace-ltrace` and the user-space-relevant parts of `kernel/kernel-debugging`. It was used
as a list of topics and of commands to verify. No text or code from it is reproduced. A number of its
commands and option defaults were found to be wrong; they are recorded in the kit's review log for
this skill (`docs/reviews/cpp/cpp-debugging.md` in the kit's repository).

## What differs from those inputs

- Every C++ example is a complete program, compiled without warnings on GCC 16.2, Clang 23.1 (two
  standard libraries) and MSVC 19.51 and run; every sanitizer and fuzzer report that the text quotes
  was reproduced with the stated flags.
- Slowdown and overhead figures are quoted only from the tool's own documentation, with the source
  named, or are left out.
- Tool behaviour that differs between compilers and libraries (UBSan check groups, container
  annotations, `std::stacktrace`, build IDs) was measured on each instead of being stated in general.
- Debugger sessions and shell commands could not be executed in the writing environment; they are
  marked as such and were checked against the manuals option by option.
