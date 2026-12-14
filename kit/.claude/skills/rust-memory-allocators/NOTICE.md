# Notice: `rust-memory-allocators`

## What was consulted

**The maintainer's master guideline** ("Systems programming ecosystem mapping"), items 1
(allocators) and 16 (zero-copy design and memory layout) and Part IV section A (memory leaks
and allocation regressions). It supplied the list of topics, tools and crates. Every name on it
was treated as a claim and checked.

**A skill pack**, `low-level-dev-skills` (MIT licence, "Copyright (c) 2026 chessMan"), four of
its skills: `allocators/custom-allocators`, `allocators/numa-programming`, `rust/rust-unsafe`
(with `references/unsafe-patterns.md`), `rust/rust-profiling` and
`low-level-programming/cpu-cache-opt`. They were used as a checklist of topics and of commands
to verify. No text and no code from them is reproduced here.

**Books**, read for topics, pitfalls and the order of ideas only:

| Title (as in the supplied file name) | Author and publisher shown in the text |
|---|---|
| Programming_Rust | Jim Blandy and Jason Orendorff, "Programming Rust: Fast, Safe Systems Development", O'Reilly Media, copyright 2018 |
| Effective_Rust | David Drysdale, "Effective Rust: 35 Specific Ways to Improve Your Rust Code", O'Reilly Media, copyright 2024 |
| Practical_System_Programming_for_Rust_Developers | Prabhu Eshwarla, Packt Publishing, copyright 2020 |
| Rust_Standard_Library | Jan Nils Ferner and Daniel Durante, "Rust Standard Library Cookbook", Packt Publishing, copyright 2018 |
| Rust_for_C++_Developer | Dan Olson, "Rust for C++ Developers", Packt Publishing, copyright 2026 |

**No sentence, table, listing or figure from any book is copied into this skill.** All text is
original, and all code was written for this skill and compiled as described below.

## What decided the content

Primary documentation, fetched on 2026-11-26: the Rust release notes, the standard library
documentation and the Reference for Rust 1.100.0; the Rust source for the one implementation
detail quoted (`alloc/src/raw_vec/mod.rs`); docs.rs and crates.io for every crate; the Linux
man-pages (man7.org) and the kernel documentation (docs.kernel.org) for system calls, huge
pages, memory policy and cgroups; the jemalloc manual and wiki; the Valgrind manual; the
heaptrack and Bytehound READMEs; the Miri README; the Clippy lint list for 1.100.

Where a book or the skill pack disagreed with those sources, the primary source was followed.
The disagreements are listed in `docs/reviews/rust/rust-memory-allocators.md` in the kit's
repository.

## How it was verified

Every Rust example is a complete program. All but three were built and run on the Rust
Playground (stable 1.100.0, edition 2024) and linted with Clippy 0.1.100; the three exceptions
use crates or crate features that the Playground does not provide and say so in their first
line. Examples that contain `unsafe` were run under Miri, except three that depend on Linux
facilities Miri does not implement. Counts, results and the list of what was not compiled are
in the log named above.
