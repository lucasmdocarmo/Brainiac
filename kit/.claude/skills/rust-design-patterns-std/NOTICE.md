# Notice: `rust-design-patterns-std`

## What was consulted

**Books**, read for topics, pitfalls and the order of ideas only. The chapters on collections,
iterators, strings, smart pointers, I/O, files, processes, time, concurrency, traits, error
handling, design patterns and C++ comparison were read in the book text:

| Title (as in the supplied file name) | Author and publisher shown in the text |
|---|---|
| The_Rust_Programming_Language | Steve Klabnik and Carol Nichols, "The Rust Programming Language", No Starch Press, copyright 2018 Mozilla Corporation and the Rust Project Developers |
| Programming_Rust | Jim Blandy and Jason Orendorff, "Programming Rust", O'Reilly Media, copyright 2018 |
| Effective_Rust | David Drysdale, "Effective Rust", O'Reilly Media, copyright 2024 Galloglass Consulting Limited |
| Design_Patterns_and_Best_Practices_in_Rust | Evan Williams, "Design Patterns and Best Practices in Rust", Packt Publishing, copyright 2026 |
| Rust_Standard_Library | Jan Nils Ferner and Daniel Durante, "Rust Standard Library Cookbook", Packt Publishing, copyright 2018 |
| Rust_for_C++_Developer | Dan Olson, "Rust for C++ Developers", Packt Publishing, copyright 2026 |
| The_Rust_Programming_Handbook | Francesco Ciulla, "The Rust Programming Handbook", Packt Publishing, copyright 2025 |
| rust_ebook | Nouman Azam, "Rust: The Practical Guide", Rheinwerk Publishing (Rheinwerk Computing), copyright 2025 |
| Rust_Essentials | Ivo Balbaert, "Rust Essentials", Packt Publishing, copyright 2015 |
| Rust_Programming_By_Example | Guillaume Gomez and Antoni Boucher, "Rust Programming By Example", Packt Publishing, copyright 2018 |
| Rust_Cookbook | Vigneshwer Dhinakaran, "Rust Cookbook", Packt Publishing, copyright 2017 |
| Creative_Projects_for_Rust_Programmers | Carlo Milanesi, "Creative Projects for Rust Programmers", Packt Publishing, copyright 2020 |

**No sentence, table, listing or figure from any book is copied into this skill.** All text is
original, and all code was written for this skill and compiled as described below. Several of
the books predate the current edition and standard library; where a book and the primary
documentation disagree, the documentation was followed, and the disagreements are listed in
`docs/reviews/rust/rust-design-patterns-std.md` in the kit's repository.

**No skill pack and no part of the master guideline was used**; the task named none for this
subject.

## Other sources quoted or summarised

- **The Rust API Guidelines** (rust-lang.github.io/api-guidelines, licensed MIT or Apache-2.0):
  the checklist's item identifiers (C-CASE, C-CONV and the others) are used as names; the
  descriptions in `references/api-and-anti-patterns.md` are condensed in original words.
- **"Parse, don't validate"** is the title of Alexis King's 2019 article
  (lexi-lambda.github.io); the phrase is attributed where it appears, and the explanation is
  original.
- **cppreference.com**: facts about C++ are cited to it, with one short attributed quotation
  ("valid but unspecified"); everything else from it is paraphrased.
- **Short phrases from the Rust standard library documentation and the Rust Reference** (such
  as "currently 8 KiB", "pre-allocated", "will likely abort") are quoted with their source.

## What decided the content

Primary documentation, fetched on 2026-12-07: doc.rust-lang.org (std for stable 1.100.1, the
Reference, the Rustonomicon), the Rust source at tag 1.100.1 and hashbrown at v0.17.1, the
release notes, the Rust API Guidelines, the Clippy lint list, docs.rs and the crates.io API for
crate versions, serde.rs, the Linux man pages `rename(2)`, `fsync(2)` and `vdso(7)`, and
cppreference.com.

## How it was verified

Twelve Rust programs, each built and run on the Rust Playground (stable 1.100.1, edition 2024)
in debug and release, clean under Clippy 0.1.100 and unchanged by rustfmt. The three with
`unsafe` code (counting allocators) are clean under Miri with Stacked Borrows and with Tree
Borrows. Shell commands were checked against their manuals and not executed. Counts and
results are in the log named above.
