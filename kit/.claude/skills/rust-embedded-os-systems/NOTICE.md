# Notice: `rust-embedded-os-systems`

## What was consulted

**The maintainer's master guideline** ("Systems programming ecosystem mapping"), items 3
(bare metal), 10 (embedded), 13 (kernel and scheduling), 14 (kernel development), 18
(platform), 20 (QEMU), 24 (virtualisation), 21 (runtimes, for WebAssembly), Part VII
(infrastructure and orchestration) and "NUMA and thread pinning" in Part IV, Rust column. It
supplied the list of topics, tools and crates. Every name on it was treated as a claim and
checked; the results, including what could not be confirmed, are in the log named below.

**A skill pack**, `low-level-dev-skills` (MIT licence, "Copyright (c) 2026 chessMan"): the
skills `rust/rust-no-std`, `embedded/embedded-rust` (with its target reference),
`kernel-dev/rust-for-linux`, `observability/ebpf-rust`, `observability/sched-ext`,
`kernel/kernel-internals`, `virtualization/qemu-kvm`, `virtualization/containers-internals`,
`qemu/qemu-embedded-simulation`, and, for their topic lists only, `baremetal/*`,
`kernel/os-dev-scratch` and `virtualization/hypervisor-internals`. They were used as a list of
topics and of statements to verify. No text and no code from them is reproduced here;
several of their statements were found to be outdated or wrong (see the log).

**Books**, read for topics, pitfalls and the order of ideas only:

| Title (as in the supplied file name) | Author and publisher shown in the text |
|---|---|
| Practical_System_Programming_for_Rust_Developers | Prabhu Eshwarla, "Practical System Programming for Rust Developers", Packt Publishing, copyright 2020 |
| Programming_Rust | Jim Blandy and Jason Orendorff, "Programming Rust", O'Reilly Media, copyright 2018 |
| Programming_Webassembly_With_Rust | Kevin Hoffman, "Programming WebAssembly with Rust", The Pragmatic Bookshelf, copyright 2019 The Pragmatic Programmers, LLC |
| Game_Development_with_Rust_and_WebAssembly | Eric Smith, "Game Development with Rust and WebAssembly", Packt Publishing, copyright 2022 (WebAssembly toolchain chapters only) |

**No sentence, table, listing or figure from any book is copied into this skill.** All text
is original, and all code was written for this skill and compiled as described below.

**The C++ kit's `cpp-os-kernel-tuning` skill** (same maintainer) was read as a cross-check
of kernel and orchestration facts. This skill was written independently for Rust; where it
states the same fact, the fact was checked again against the primary source named in its
file. Commands and short configuration lines taken from primary documentation (the kernel's
CPU isolation document, the Embedded Rust Book's QEMU runner, Kubernetes field names) are
reproduced because they are interfaces, with their source named next to them.

## What decided the content

Primary documentation, fetched on 2026-11-30: the Rust Reference, the rustc book (platform
support and target pages), the `core`, `alloc` and `std` documentation and the release
notes for Rust 1.100.0; the Cargo book; the Linux 7.3 tree on git.kernel.org
(documentation, `mm/mlock.c`, `kernel/sched/deadline.c`, `Kconfig` files, UAPI headers,
samples) and kernel.org's release list; the man-pages project on man7.org; the rt-tests
2.11 and irqbalance sources; docs.rs and crates.io for every crate at the version named;
the Embedded Rust Book, the Embedonomicon, the RTIC 2 book, the defmt book, the esp-rs book,
the probe-rs and aya documentation; the QEMU documentation; the Kubernetes 1.37, Slurm 26.11,
KEDA 2.21 and Docker documentation; the READMEs of rust-vmm, Firecracker, Cloud Hypervisor,
crosvm, distroless, scx, windows-drivers-rs and the operating-system projects named; the
WebAssembly core specification; the Raspberry Pi documentation repository; Crossref for one
paper. Where a book, the skill pack or the guideline disagreed with those sources, the
primary source was followed. The disagreements are listed in
`docs/reviews/rust/rust-embedded-os-systems.md` in the kit's repository.

## How it was verified

Ten Rust blocks were compiled with rustc 1.100.0: the five Linux programs were built, run
and linted (rustfmt, Clippy) on the Rust Playground; the three `no_std` libraries with host
tests were run there under Clippy and Miri and built for bare-metal targets on Compiler
Explorer; the panic handler was built for three bare-metal targets and linted; the Cortex-M
critical section was built for two Cortex-M targets. Three framework skeletons are marked
"not compiled". Shell commands, boot parameters, manifests and runner configurations are
marked "not executed here". On 2026-12-07 all ten were compiled and run again the same way
(rustc 1.100.1 on the Playground, with Miri under Stacked and Tree Borrows; rustc 1.100.0
on Compiler Explorer). Counts, results and exceptions are in the log named above.
