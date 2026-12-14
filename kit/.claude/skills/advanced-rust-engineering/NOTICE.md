# Notice: advanced-rust-engineering

## Books consulted

In round 3 of the review (2026-11-26) the following books were read for topic checklists: which
hot-path subjects a senior reference should cover, and in what order. They were consulted as plain
text extracted from the maintainer's copies.

| Title | Author | Publisher, year | Chapters consulted |
|---|---|---|---|
| Effective Rust: 35 Specific Ways to Improve Your Rust Code | David Drysdale | O'Reilly Media, 2024 | List of items; the opening of Item 20 (over-optimization) |
| Programming Rust: Fast, Safe Systems Development | Jim Blandy and Jason Orendorff | O'Reilly Media | Table of contents only (collections, concurrency, unsafe code) |
| Hands-On Concurrency with Rust | Brian L. Troutwine | Packt Publishing, 2018 | Table of contents: chapters 2 (sequential performance and testing), 6 and 7 (atomics, memory reclamation) |
| Rust for C++ Developers | Dan Olson | Packt Publishing, 2026 | Table of contents: chapter 10 (Optimization in Rust) |

**No text, table, listing or figure from these books is reproduced in this skill.** They supplied
topics only (aliasing and bounds checks, hidden allocations, measuring before optimizing, atomics and
reclamation). Every statement in the references is written in original wording, every example is
original code, and each fact was verified against primary documentation: the Rust standard library
documentation, the Rust Reference, the Cargo and rustc books, the Rust release notes, docs.rs for
each crate, kernel.org and the Linux man pages, kubernetes.io, and the papers and vendor manuals cited
next to each figure. The review logs in `docs/reviews/rust/` of the kit repository list the source of
each statement.

## Other inputs

The maintainer's master guideline (a mapping of systems topics to C++ and Rust tools) set which
topics the references must serve. Tool and crate names taken from it were checked against the
tool's own documentation or crates.io before they were written.

## Sources of the figures

Timing figures in the references are quoted with their source next to them: the Intel 64 and IA-32
Architectures Optimization Reference Manual (document 248966-051US, October 2026), Agner Fog's
"Instruction tables" (2025-09-20) and "The microarchitecture of Intel, AMD, and VIA CPUs"
(2026-05-23), Jeff Dean's LADIS 2009 keynote, the Rust Performance Book, and "The Tail at Scale"
(Dean and Barroso, Communications of the ACM, 2013). Short factual figures are cited, not copied
tables.
