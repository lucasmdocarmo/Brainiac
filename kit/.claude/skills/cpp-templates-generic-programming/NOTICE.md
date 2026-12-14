# Notice

This skill was written from scratch for Brainiac on 2026-11-30. Its statements come from primary
documentation, listed at the end of each reference file, and from programs written for it and
compiled on GCC 16.2, Clang 23.1 and MSVC 19.51 (and run, and run under sanitizers, on GCC and
Clang). No sentence, table, listing or figure was copied from any of the works below.

## Books consulted

Supplied by the maintainer as plain text. They were used as topic checklists: which subjects a
treatment of templates and generic programming covers, in what order, and which pitfalls it warns
about. Their tables of contents were read, and the chapters on deduction, specialisation, SFINAE,
compilation complexity, policies, typelists, perfect forwarding, explicit instantiation, concepts and
expression templates were read; the books were not read cover to cover. Errors and dated statements
found in them are recorded in the review log for this skill that the Brainiac project keeps with
its sources; the log is not part of the kit copied into a repository.

| Title (as in the supplied file name) | Author and publisher, as shown in the text |
|---|---|
| C++ Template Metaprogramming (Advanced Metaprogramming in Classic C++) | Davide Di Gennaro; Apress, 2015 |
| Modern C++ Design (Modern C++ Design: Generic Programming and Design Patterns Applied) | Andrei Alexandrescu; Addison Wesley, 2001 |
| C++ Effective Modern (Effective Modern C++) | Scott Meyers; O'Reilly Media, 2015 |
| C++ Expert (Expert C++, second edition) | Marcelo Guerra Hahn, Araks Tigranyan, John Asatryan, Vardan Grigoryan, Shunguang Wu; Packt Publishing, 2023 |
| C++ Functional Programming (Functional Programming Using Modern C++) | prepared by Ayman Alheraki (simplifycpp.org), January 2025; no publisher shown |
| C++ Primer, fifth edition | Stanley B. Lippman, Josée Lajoie, Barbara E. Moo; Addison-Wesley, 2013 |

## Skill pack

The `low-level-dev-skills` pack was not used for this skill.

## What differs from those inputs

- Every C++ example is original and was compiled with warnings as errors on three compilers and two
  standard libraries; every complete program was run, and run again under AddressSanitizer and
  UndefinedBehaviorSanitizer.
- Four of the books predate C++17 and one predates C++11; everything taken from them is restated for
  the standard that now provides it, with the standard named, and *Modern C++ Design*'s techniques are
  mapped to their standard replacements.
- Claims about generated code are backed by assembly produced on Compiler Explorer for the compilers
  named; no speed-up figure from any input is repeated.
