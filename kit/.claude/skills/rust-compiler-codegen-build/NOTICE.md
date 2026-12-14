# Notice: `rust-compiler-codegen-build`

## What was consulted

**The maintainer's master guideline** ("Systems programming ecosystem mapping"), items 4
(binaries), 5 (build systems), 6 (compiler internals and optimisations), 7 (compilers),
8 (computer architecture: the SIMD, `asm!` and `#[target_feature]` part) and 25 (Zig as a
cross toolchain), Rust column. It supplied the list of topics, tools and crates. Every name
on it was treated as a claim and checked.

**A skill pack**, `low-level-dev-skills` (MIT licence, "Copyright (c) 2026 chessMan"), these
skills: `rust/rustc-basics`, `rust/cargo-workflows`, `rust/rust-build-times`,
`rust/rust-cross`, `compilers/pgo`, the four under `binaries/`,
`low-level-programming/simd-intrinsics`, the five under `computer-architecture/` and
`zig/zig-cross`. They were used as a checklist of topics and of commands to verify. No text
and no code from them is reproduced here.

**Books**, read for topics, pitfalls and the order of ideas only:

| Title (as in the supplied file name) | Author and publisher shown in the text |
|---|---|
| Programming_Rust | Jim Blandy and Jason Orendorff, "Programming Rust", O'Reilly Media, copyright 2018 |
| Effective_Rust | David Drysdale, "Effective Rust", O'Reilly Media, copyright 2024 |
| The_Rust_Programming_Language | Steve Klabnik and Carol Nichols, "The Rust Programming Language", No Starch Press, copyright 2018 |
| Rust_for_C++_Developer | Dan Olson, "Rust for C++ Developers", Packt Publishing, copyright 2026 |
| Speed_Up_Your_Python_with_Rust | Maxwell Flitton, "Speed Up Your Python with Rust", Packt Publishing, copyright 2021 (the crate-type and build configuration passages only) |

**No sentence, table, listing or figure from any book is copied into this skill.** All text
is original, and all code was written for this skill and compiled as described below.

**The C++ edition of this kit**, skill `cpp-compilers-codegen`, was read as a cross-check for
facts that are not specific to Rust (LLVM's PGO and BOLT, linkers, ELF). Nothing was copied
from it.

## Compiler output shown in the skill

The MIR, LLVM IR, assembly and optimisation-remark listings are output of rustc 1.100.0 for
code written for this skill, obtained on Compiler Explorer (godbolt.org) on 2026-11-27, and
shortened where the text says so. The macro-expansion listing is output of the Rust
Playground's nightly compiler for a struct written for this skill.

## What decided the content

Primary documentation, fetched on 2026-11-27: the rustc book, the Cargo book, the Rust
Reference, the standard library documentation and the release notes for Rust 1.100.0; the
rustc development guide; the rustup book; the Rust Blog's announcement of lld as the default
linker; the Rust Performance Book; docs.rs and the crates.io API for every crate; the README
or guide of every tool; the Miri README; the QEMU user-mode documentation; the `perf` manual
pages.

Where a book or the skill pack disagreed with those sources, the primary source was
followed. The disagreements are listed in `docs/reviews/rust/rust-compiler-codegen-build.md` in
the kit's repository.

## How it was verified

Every Rust example is a complete program. All were formatted with rustfmt and linted with
Clippy 0.1.100 on the Rust Playground (stable 1.100.0, edition 2024); all but the build
script were built and run there; examples that contain `unsafe` were also run under Miri.
One example needs the nightly channel and says so in its first line. Shell commands, Cargo
configuration and the PGO, BOLT and cross-compilation pipelines were checked against the
tools' documentation and were not executed. Counts, results and exceptions are in the log
named above.
