# Notice

This skill was written from scratch for Brainiac on 2026-11-26. Its statements come from primary
documentation, listed at the end of each reference file, and from programs written for it and run on
two compilers. No sentence, table, listing or figure was copied from any of the works below.

## Books consulted

Supplied by the maintainer as plain text. They were used as topic checklists. Every fact that
appears in the skill was then taken from primary documentation or produced by a program in the
skill.

| Title (as in the supplied file name) | Author and publisher, as shown in the text | What was read |
|---|---|---|
| C++ Ultra Low Latency - Multi-threading and Hotpaths (C++ Low Latency: Multithreading and Hotpath Optimizations) | David Spuler; Aussie AI Labs, 2025 | the sections on system components, network optimisation and core pinning; the book treats networking as a list of headings, without socket or protocol detail |
| C++ Boost Libraries (Learning Boost C++ Libraries) | Arindam Mukherjee; Packt Publishing, 2015 | chapter 11, "Network Programming Using Boost Asio" (task execution, strands, UDP and TCP, coroutines) |
| C++ For Financial Engineers - An Object-Oriented Approach (Introduction to C++ for Financial Engineers) | Daniel J. Duffy; John Wiley & Sons, 2006 | the table of contents and a search of the text: it covers numerical finance and has no networking, protocol or serialisation content |
| C++ High Performance II (C++ High Performance) | Viktor Sehr and Björn Andrist; Packt Publishing, 2018 | the table of contents and the passages on asynchronous interfaces and thread counts: it has no networking or coroutine content |

## Skill pack consulted

`low-level-dev-skills` (MIT, "Copyright (c) 2026 chessMan"), folders `async-io/af-xdp`,
`async-io/dpdk`, `async-io/io-uring`, `hpc/rdma-verbs`, `low-level-programming/cpp-coroutines` and
`qemu/protocol-analysis`. It was used as a list of topics and of interface names to verify. No text
or code from it is reproduced; the errors found in it are recorded in the kit's review log for this
skill. `qemu/protocol-analysis` is about serial buses (I2C, SPI, UART) and contributed nothing.

## Third-party code used for testing only

The liburing example was compiled and run together with the sources of liburing 2.15
(github.com/axboe/liburing, MIT or LGPL-2.1 at the user's choice), fetched for the test and not
included in the kit. The Asio example was compiled against Boost 1.92.0 as provided by Compiler
Explorer.

## What differs from those inputs

- Every example is a complete program, compiled without warnings on GCC 16.2 and Clang 23.1 and run,
  including the socket, multicast, epoll and io_uring code.
- Interfaces are described from their current manual pages and headers: `io_context`, `co_spawn`
  and `awaitable` in place of the `io_service` and stackful coroutines of 2015; libxdp in place of
  the AF_XDP helpers that libbpf removed; the meaning of `kernel.io_uring_disabled` from the kernel
  documentation.
- No speed-up or latency figure from the inputs is repeated.
- Vendors' products are named only with what the vendor's own repository or site states, with the
  version and licence found on 2026-11-26.
