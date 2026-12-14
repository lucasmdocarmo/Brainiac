# Notice: `rust-unsafe-ffi-security`

## What was consulted

**The maintainer's master guideline** ("Systems programming ecosystem mapping"), items 22
(Rust interop and core tooling, both columns: cxx, autocxx, cbindgen, Corrosion, rustup,
cargo, Clippy, rustfmt, rust-analyzer, Miri, cargo-nextest), 23 (security: cargo-audit,
cargo-deny, cargo-fuzz, loom, shuttle, rustls, ring) and the `unsafe` part of item 16
(`repr(C)`, `repr(packed)`, zero-copy), Rust column. It supplied the list of topics, tools
and crates. Every name on it was treated as a claim and checked.

**A skill pack**, `low-level-dev-skills` (MIT licence, "Copyright (c) 2026 chessMan"), these
skills: `rust/rust-unsafe`, `rust/rust-ffi`, `rust/rust-security`,
`rust/rust-sanitizers-miri`, the six under `runtimes/` (binary hardening, formal
verification, fuzzing, sanitizers, Emscripten, Wasmtime) and the three under `security/`.
They were used as a checklist of topics and of commands to verify. No text and no code from
them is reproduced here. Errors found in them are listed in the log named below.

**Books**, read for topics, pitfalls and the order of ideas only:

| Title (as in the supplied file name) | Author and publisher shown in the text |
|---|---|
| Rust_for_C++_Developer | Dan Olson, "Rust for C++ Developers", Packt Publishing, copyright 2026 (chapters on C and C++ interop and on optimisation with `unsafe`) |
| Programming_Rust | Jim Blandy and Jason Orendorff, "Programming Rust", O'Reilly Media, copyright 2018 (chapter "Unsafe Code", including foreign functions) |
| Effective_Rust | David Drysdale, "Effective Rust", O'Reilly Media, copyright 2024 (items on `unsafe` and on FFI) |
| Speed_Up_Your_Python_with_Rust | Maxwell Flitton, "Speed Up Your Python with Rust", Packt Publishing, copyright 2021 (PyO3 passages only) |
| Programming_Webassembly_With_Rust | Kevin Hoffman, "Programming WebAssembly with Rust", The Pragmatic Programmers, copyright 2019, beta edition (the `extern` and `wasm-bindgen` passages only) |
| Rust_Standard_Library | Jan Nils Ferner and Daniel Durante, "Rust Standard Library Cookbook", Packt Publishing, copyright 2018 (the recipe on `unsafe` wrappers only) |

**No sentence, table, listing or figure from any book is copied into this skill.** All text
is original, and all code was written for this skill and compiled as described below.

**The C++ edition of this kit**, skill `cpp-security-hardening`, was read as a cross-check
for facts that are not specific to Rust (the OpenSSF hardening guide, `checksec`, `readelf`,
sandboxing, libFuzzer's return values). Nothing was copied from it.

## Compiler output shown in the skill

The assembly excerpt in `references/hot-path-and-review.md` is output of rustc 1.100.0 for
code written for this skill, obtained on Compiler Explorer (godbolt.org) on 2026-11-30. The
Miri, compiler and run-time messages quoted in the reference files are output of the Rust
Playground for programs written for this skill.

## What decided the content

Primary documentation, fetched on 2026-11-30: the Rust Reference, the Rustonomicon, the
standard library documentation, the edition guide, the Rust Book's chapter on unsafe Rust,
the release notes up to Rust 1.100.1, the rustc book (exploit mitigations, codegen options,
lint listings, platform support), the Unstable Book, the Cargo book, the rustup book, the
unsafe-code-guidelines glossary, the Miri README, the Clippy lint list, cppreference (for the
C library functions named), and for every tool and crate its own documentation (docs.rs,
the tool's book or README) with versions and dates from the crates.io and GitHub APIs.

Where a book or the skill pack disagreed with those sources, the primary source was
followed. The disagreements are listed in `docs/reviews/rust/rust-unsafe-ffi-security.md` in the
kit's repository.

## How it was verified

Every Rust program is complete. All were formatted with rustfmt and linted with Clippy
0.1.100 on the Rust Playground (stable 1.100.1, edition 2024) and built and run there;
every program that contains `unsafe` was also run under Miri (nightly) with Stacked Borrows
and with Tree Borrows. Three programs exist to show undefined behaviour and are labelled;
one declaration block was compiled as a library and not linked. Shell commands, Cargo and
tool configurations, and the blocks marked as not compiled were checked against the tools'
documentation and were not executed. Counts, results and exceptions are in the log named
above.
