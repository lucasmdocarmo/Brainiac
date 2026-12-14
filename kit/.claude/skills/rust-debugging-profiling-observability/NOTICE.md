# Notice: `rust-debugging-profiling-observability`

## What was consulted

**The maintainer's master guideline** ("Systems programming ecosystem mapping"), items 9
(debuggers), 17 (observability) and 19 (profilers), Part III (profiling, diagnostics and
performance analytics), Part VI (observability, APM and telemetry stack) and "Latency
Metrics" in Part IV, Rust column. It supplied the list of topics, tools and crates. Every
name on it was treated as a claim and checked; the results, including the names that turned
out to be renamed or unmaintained, are in the log named below.

**A skill pack**, `low-level-dev-skills` (MIT licence, "Copyright (c) 2026 chessMan"): the
skills `rust/rust-debugging`, `rust/rust-profiling`, `rust/rust-sanitizers-miri`,
`observability/ebpf-rust`, and as a topic checklist `profilers/*`, `observability/ebpf`,
`debuggers/*`. They were used as a list of topics and of statements to verify. No text and
no code from them is reproduced here; several of their statements were found to be wrong
(see the log).

**Books**, read for topics, pitfalls and the order of ideas only:

| Title (as in the supplied file name) | Author and publisher shown in the text |
|---|---|
| Effective_Rust | David Drysdale, "Effective Rust: 35 Specific Ways to Improve Your Rust Code", O'Reilly Media, copyright 2024 Galloglass Consulting Limited |
| Programming_Rust | Jim Blandy and Jason Orendorff, "Programming Rust", O'Reilly Media, copyright 2018 |
| Practical_System_Programming_for_Rust_Developers | Prabhu Eshwarla, "Practical System Programming for Rust Developers", Packt Publishing, copyright 2020 |
| Hands-On_Concurrency_with_Rust | Brian L. Troutwine, "Hands-On Concurrency with Rust", Packt Publishing, copyright 2018 |

**No sentence, table, listing or figure from any book is copied into this skill.** All text
is original, and all code was written for this skill and compiled as described below.

**The C++ kit's skills** `cpp-debugging` and `cpp-profiling-observability` (same maintainer)
were read as a cross-check of facts about GDB, rr, perf, flame graphs, bcc and bpftrace.
This skill was written independently for Rust; where it states the same fact, the fact was
checked again against the primary source named in its file.

## What decided the content

Primary documentation, fetched on 2026-11-30 unless a file says otherwise: the Rust 1.100.0
sources and standard library documentation, the Reference, the Cargo and rustc books, the
Unstable Book, the Rust blog; the Miri README; the GDB manual; the perf manual in the Linux
tree; the READMEs and documentation of rr, bpftrace, heaptrack, Valgrind, flamegraph,
samply, inferno, cargo-careful, cargo-instruments, cargo-bisect-rustc, aya and the other
crates and tools named in each file; docs.rs for every crate at the version named; the
Prometheus and OpenTelemetry documentation; the Intel instruction reference for `RDTSC`,
`RDTSCP` and `CPUID`; crates.io and the GitHub API for versions and dates. Where a book, the
skill pack or the guideline disagreed with those sources, the primary source was followed.
The disagreements are listed in `docs/reviews/rust/rust-debugging-profiling-observability.md` in
the kit's repository.

## How it was verified

Eleven Rust programs were built and run on the Rust Playground (stable 1.100.0, edition
2024, x86-64 Linux), formatted with rustfmt and linted with Clippy; the programs with
`unsafe` code were run under Miri on the Playground's nightly, with the exceptions stated in
the files. One assembly comparison came from rustc 1.100.0 on Compiler Explorer. Examples
for crates the Playground does not offer, and every debugger, profiler, tracing and shell
command, are marked as not compiled or not executed. Counts, results and exceptions are in
the log named above.
