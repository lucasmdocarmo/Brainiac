# Notice: `rust-async-io-networking`

## What was consulted

**The maintainer's master guideline** ("Systems programming ecosystem mapping"), items 2
(async I/O), 21 (runtimes) and 27 (ultra-low-latency networking, kernel bypass and financial
protocols), and "Syscalls and context switches" in Part IV, Rust column. It supplied the list
of topics, tools and crates. Every name on it was treated as a claim and checked; several
were found not to exist or to be something else (see the log named below).

**A skill pack**, `low-level-dev-skills` (MIT licence, "Copyright (c) 2026 chessMan"), five
of its skills: `rust/rust-async-internals`, `async-io/io-uring`, `async-io/af-xdp`,
`async-io/dpdk` and `hpc/rdma-verbs`. They were used as a checklist of topics and of
statements to verify. No text and no code from them is reproduced here. A sixth skill named
in the task, `qemu/protocol-analysis`, is about I2C, SPI and UART and was not used.

**Books**, read for topics, pitfalls and the order of ideas only:

| Title (as in the supplied file name) | Author and publisher shown in the text |
|---|---|
| Async_Rust | Maxwell Flitton and Caroline Morton, "Async Rust", O'Reilly Media, copyright 2024 (an early-release text) |
| Asynchronous_Programming_in_Rust | Carl Fredrik Samson, "Asynchronous Programming in Rust", Packt Publishing, copyright 2024 |
| Programming_Rust | Jim Blandy and Jason Orendorff, "Programming Rust", O'Reilly Media, copyright 2018 |
| Rust_Web_Programming | Maxwell Flitton, "Rust Web Programming", third edition, Packt Publishing, copyright 2026 |
| Rust_Web_Development | Karuna Murti, "Rust Web Development with Rocket", Packt Publishing, copyright 2022 |
| Practical_System_Programming_for_Rust_Developers | Prabhu Eshwarla, "Practical System Programming for Rust Developers", Packt Publishing, copyright 2020 |

**No sentence, table, listing or figure from any book is copied into this skill.** All text is
original, and all code was written for this skill and compiled as described below.

## Protocols and specifications

The multicast receiver and the framing example implement published wire formats: Nasdaq's
MoldUDP64 (version 1.00) and the frame shape of SoupBinTCP. The fixed-layout decoder uses the
"Add Order" message of Nasdaq TotalView-ITCH 5.0. The FIX example follows the tag=value
rules of FIX 4.4 for BeginString, BodyLength, CheckSum and data fields. The code is new; the
specifications belong to their publishers and are cited in each file.

## What decided the content

Primary documentation, fetched on 2026-11-27 unless a file says otherwise: the standard
library documentation, the Reference and the release notes for Rust 1.100.0; docs.rs and
tokio.rs for Tokio 1.54.1 and the other crates at the versions named in each file; the
crates.io API for versions, dates and licences; each crate's repository for its README and
last commit; the Linux manual pages and kernel documentation named in each file's source
list. Where a book, the skill pack or the guideline disagreed with those sources, the primary
source was followed. The disagreements are listed in
`docs/reviews/rust/rust-async-io-networking.md` in the kit's repository.

## How it was verified

Twenty-two Rust programs were built and run on the Rust Playground (stable 1.100.0, edition
2024, Linux 7.0 on x86-64), formatted with rustfmt and linted with Clippy. The one that
contains a hand-written pin projection also ran clean under Miri. The examples that make
system calls through `libc` could not run under Miri, which does not model those socket
options. One io_uring example and every shell command are marked as not compiled or not
executed. On 2026-12-07 every program was run again with stable 1.100.1, and the io_uring
example was compiled against a stub of its crate's documented signatures. Counts, results
and exceptions are in the log named above.
