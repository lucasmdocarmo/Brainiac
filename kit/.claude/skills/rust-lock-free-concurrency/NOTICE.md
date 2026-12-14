# Notice: `rust-lock-free-concurrency`

## What was consulted

**The maintainer's master guideline** ("Systems programming ecosystem mapping"), item 26
(lock-free, atomics and ring buffers) and Part IV section B (contention and concurrency
hazards), Rust column. It supplied the list of topics, tools and crates. Every name on it was
treated as a claim and checked.

**A skill pack**, `low-level-dev-skills` (MIT licence, "Copyright (c) 2026 chessMan"), four of
its skills: `low-level-programming/memory-model` (with `references/cpp-memory-ordering.md`),
`rust/rust-unsafe`, `rust/rust-sanitizers-miri` and `debuggers/concurrency-debugging`. They
were used as a checklist of topics and of commands to verify. No text and no code from them
is reproduced here.

**Books**, read for topics, pitfalls and the order of ideas only:

| Title (as in the supplied file name) | Author and publisher shown in the text |
|---|---|
| Hands-On_Concurrency_with_Rust | Brian L. Troutwine, "Hands-On Concurrency with Rust", Packt Publishing, copyright 2018 |
| Programming_Rust | Jim Blandy and Jason Orendorff, "Programming Rust", O'Reilly Media, copyright 2018 |
| Effective_Rust | David Drysdale, "Effective Rust", O'Reilly Media, copyright 2024 |
| Rust_Standard_Library | Jan Nils Ferner and Daniel Durante, "Rust Standard Library Cookbook", Packt Publishing, copyright 2018 |

**No sentence, table, listing or figure from any book is copied into this skill.** All text is
original, and all code was written for this skill and compiled as described below.

## Algorithms by other authors

Two queues in `references/queues.md` implement algorithms published by **Dmitry Vyukov** on
his site "1024cores" (now at `https://sites.google.com/site/1024cores/`): the non-intrusive
MPSC node-based queue and the bounded MPMC queue. The site's licence page puts its source
code under the Simplified BSD License and the Apache License 2.0, "Copyright (c) 2010-2011
Dmitry Vyukov". The Rust code in this skill is a new implementation of the algorithms, not a
translation of the published C and C++ listings; the attribution is given because the designs
are his.

The orderings of the sequence lock in `references/seqlock-and-spinlock.md` follow the
analysis in Hans-J. Boehm, "Can Seqlocks Get Along With Programming Language Memory Models?",
HP Laboratories, HPL-2012-68. The Disruptor outline follows the LMAX Disruptor user guide.

## What decided the content

Primary documentation, fetched on 2026-11-26 and 2026-11-27: the standard library
documentation, the release notes, the Reference and the Nomicon for Rust 1.100.0; two files
of the standard library source at tag 1.100.0 for the implementation details quoted; docs.rs
and the crates.io API for every crate; the Miri README; the rustc sanitizer documentation;
the Linux manual pages for `perf-c2c`, `perf-lock`, `perf-trace`, `perf-sched` and `futex`;
the kernel documentation for sequence counters; instruction listings produced with rustc
1.100.0 on Compiler Explorer.

Where a book or the skill pack disagreed with those sources, the primary source was followed.
The disagreements are listed in `docs/reviews/rust/rust-lock-free-concurrency.md` in the kit's
repository.

## How it was verified

Every Rust example is a complete program, built and run on the Rust Playground (stable
1.100.0, edition 2024), formatted with rustfmt and linted with Clippy 0.1.100. Examples that
contain `unsafe` were run under Miri with default settings. Blocks that use crates the
Playground does not carry say so in their first line. The loom models were compiled and run
against a stand-in for loom, not under loom itself. Counts, results and exceptions are in the
log named above.
