# Notice

This skill was written from scratch for Brainiac on 2026-11-30. Its statements come from primary
documentation, listed at the end of each reference file, and from programs written for it and
compiled on GCC 16.2, Clang 23.1 and MSVC 19.51 (run on all three, and under sanitizers on GCC and
Clang). No sentence, table, listing or figure was copied from any of the works below.

## Books consulted

Supplied by the maintainer as plain text. They were used as topic checklists: which subjects a
treatment of C++ design and architecture covers, in what order, and which pitfalls it warns about.
Their tables of contents were read, and the chapters on API design, design patterns and idioms,
PIMPL, factories, state and visitors, observers, singletons, functional programming and its
performance, shared-library boundaries, legacy code, clean-code principles, performance-critical
code and Boost were read; the books were not read cover to cover. Errors and dated statements found
in them are recorded in the kit's review log for this skill
(`docs/reviews/cpp/cpp-design-architecture.md` in the kit's repository).

| Title (as in the supplied file name) | Author and publisher, as shown in the text |
|---|---|
| C++ Software Architecture (Software Architecture with C++) | Adrian Ostrowski, Piotr Gaczkowski; Packt Publishing, 2021 |
| Clean C++ (Clean C++: Sustainable Software Development Patterns and Best Practices with C++ 17) | Stephan Roth; Apress, 2017 |
| C++ Clean Code (Clean Code in C++: A Concise and Practical Edition for Professionals) | prepared by Ayman Alheraki (simplifycpp.org), December 2025; no publisher shown |
| C++ Refactoring (Refactoring with C++) | Dmitry Danilov; Packt Publishing, 2024 |
| C++ Functional Programming (Functional Programming Using Modern C++) | prepared by Ayman Alheraki (simplifycpp.org), January 2025; no publisher shown |
| Modern C++ Design (Modern C++ Design: Generic Programming and Design Patterns Applied) | Andrei Alexandrescu; Addison Wesley, 2001 |
| C++ Boost Libraries (Learning Boost C++ Libraries) | Arindam Mukherjee; Packt Publishing, 2015 |
| C++ For Financial Engineers (Introduction to C++ for Financial Engineers: An Object-Oriented Approach) | Daniel J. Duffy; John Wiley & Sons, 2006 |
| C++ Effective Modern (Effective Modern C++) | Scott Meyers; O'Reilly Media, 2015 |

## Skill pack

The `low-level-dev-skills` pack was not used for this skill.

## What differs from those inputs

- Every C++ example is original and was compiled with warnings as errors on three compilers and two
  standard libraries; every complete program was run, and run again under AddressSanitizer and
  UndefinedBehaviorSanitizer (and ThreadSanitizer for the threaded one). The Boost example was built
  on GCC and Clang only.
- Several books predate C++17, one predates C++11, and one predates the current Boost; everything
  taken from them is restated for the standard and the Boost release that now apply, with the
  version named.
- Claims about generated code are backed by assembly produced on Compiler Explorer for the compilers
  named; no speed-up figure from any input is repeated, and the skill quotes no timing except one
  labelled compile-time measurement.
