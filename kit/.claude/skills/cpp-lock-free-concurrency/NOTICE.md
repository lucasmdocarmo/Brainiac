# Notice

This skill is original text and original code. Nothing in it was copied from a book, a paper, an
article or another project. Every statement was checked against the primary sources listed at the
end of each reference file, and every program was compiled and run as described there.

## Books consulted

Read for the choice and order of topics and for common pitfalls. No sentence, table, listing or
figure from them appears in this skill.

- "C++ Concurrency in Action", second edition, Anthony Williams, Manning.
- "Modern C++ Concurrency and Parallel Programming: From First Principles to C++26", Ayman Alheraki,
  simplifycpp.org, January 2026.
- "C++ Low Latency: Multithreading and Hotpath Optimizations", David Spuler, Aussie AI Labs, April
  2025.
- "C++ Ultra-Low Latency: Multithreading and Low-Level Optimizations", David Spuler, Aussie AI Labs,
  July 2025.

## Skill pack consulted

"low-level-dev-skills" (MIT, Copyright (c) 2026 chessMan), skills `low-level-programming/memory-model`,
`debuggers/concurrency-debugging`, `runtimes/sanitizers` and `kernel-dev/kernel-concurrency`, used
as a topic checklist. No text or code was carried over; the errors found in it are listed in the
kit's review log `docs/reviews/cpp/cpp-lock-free-concurrency.md`.

## Algorithms by other authors

The implementations here were written for this skill from the published descriptions. The
algorithms are the work of their authors:

- Intrusive MPSC node-based queue and bounded MPMC queue: Dmitry Vyukov (1024cores; the site states
  that its source code is under the Simplified BSD License and the Apache License 2.0).
- The Disruptor: Martin Thompson, Dave Farley, Michael Barker, Patricia Gee and Andrew Stewart,
  LMAX, 2011.
- Hazard pointers: Maged M. Michael, 2004.
- Epoch-based reclamation: Keir Fraser, 2004.
- The lock-free stack: R. Kent Treiber, 1986.
- The seqlock orderings: Hans-J. Boehm, 2012.
- The three-state futex lock: Ulrich Drepper, "Futexes Are Tricky", 2011.
