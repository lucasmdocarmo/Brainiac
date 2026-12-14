# What a Strong Answer Has to Show

This file states what can be checked on an answer itself: the engineering expectations that hold
for production work and for interview-style problem solving, the data structures that matter in
each problem domain, and how the depth of an answer scales with seniority. Use it to (a) decide
what a solution must demonstrate, (b) decide how deep Phase 3 (scaling/architecture) should go, and
(c) tailor practice to the domain a user is aiming at.

It makes no statement about what a particular employer asks or requires. That is known only from
the employer's own published material; do not present a guess about it as fact.

## The four expectations (every answer, every level)

- **Correctness.** The solution handles the stated constraints and the edge cases: empty input, one
  element, duplicates, the maximum size, values at the limits of the type. No undefined behaviour:
  no out-of-bounds access, no signed overflow (a sum of `int` values near the limit needs a wider
  type), no use of an invalidated iterator, no data race. State the invariant a loop maintains when
  it is not obvious; an invariant is what lets a reader check the code without running it.
- **Complexity analysis.** Time and space, derived, not recited: say what is counted and why the
  bound holds, and say whether it is worst case, average case or amortized. For the standard
  library, quote the guarantee the standard gives (for example `std::nth_element` is linear on
  average, `std::sort` is O(n log n) comparisons, `std::unordered_map` lookup is constant on average
  and linear in the worst case) and call anything beyond the guarantee a hypothesis until measured.
- **Testing.** A few asserts or test cases that cover the edge cases above, and a compile line with
  warnings on. Code that touches memory or lifetimes is run under AddressSanitizer and
  UndefinedBehaviorSanitizer, concurrent code under ThreadSanitizer (GCC and Clang; MSVC has
  AddressSanitizer only).
- **Communication.** Clarifying questions before code (input size, duplicates, memory limit, may
  the input be modified); the brute-force solution and its cost first; then the improvement and
  what it trades; the complexity stated at the end. Explaining is part of the work: a solution
  nobody else can check has to be trusted, and a reviewed one does not. This is why the Professor
  half of this skill exists.

## Problem domains → which structures and algorithms to emphasize

These are groupings by kind of system, not by employer. They are this skill's guidance on where to
spend practice time, not a measured ranking.

### Large-scale services and storage
- Emphasize: hashing and partitioning (consistent hashing for shard assignment), caching tiers and
  eviction policies, ordered indexes (B-trees, LSM-trees), graph and string problems, and the
  vocabulary of trade-offs (consistency against availability, memory against CPU, latency against
  throughput).

### Request serving and scheduling (including model inference serving)
- Emphasize: queues and scheduling policies, batching (bin-packing and knapsack formulations),
  load balancing (consistent hashing, the power of two choices), cache design, and queueing
  arithmetic such as Little's law: for a stationary queue, the mean number of units in the system
  equals the arrival rate times the mean time a unit spends in it, L = λW (J. D. C. Little, "A
  Proof for the Queuing Formula: L = λW", Operations Research 9(3), 1961). Price a choice in the
  resource it consumes, and check correctness under concurrency.

### Real-time, embedded and robotics
- Emphasize: ring buffers and single-producer/single-consumer queues, fixed-capacity structures
  with no heap allocation after initialization, spatial structures (k-d trees, quadtrees, voxel
  grids), shortest-path search (Dijkstra, A*), and worst-case rather than average complexity.
  Typical constraints: a fixed memory budget, exceptions disabled (`-fno-exceptions` on GCC and
  Clang), deterministic timing. See `cpp-performance.md`.

### GPU and data-parallel code
- Emphasize: decomposition into parallel primitives (map, reduce, scan, histogram), data layouts
  that let many threads work without touching the same memory, sorting networks and radix sort.
  Here "optimize this loop" often means "restructure the data".

### Low-latency systems
- Emphasize: constant factors, measured; contiguous and intrusive containers, open-addressing hash
  tables, monotonic structures for sliding windows, single-producer/single-consumer queues, the
  C++ memory model, and the cost of dispatch and allocation. Report latency as percentiles and the
  maximum, not as a mean. The trade-off table from Phase 2 carries most of the answer. See
  `cpp-performance.md`.

## Depth calibration (how the same answer grows with seniority)

This is guidance for sizing an answer, not a description of any organization's levels.

- **Senior**: correct pattern choice, clean C++, complexity stated, edge cases enumerated, one solid
  alternative compared, handles changed requirements without a rewrite.
- **Staff**: all of the above, plus unprompted scale analysis (what breaks at 10x and 100x),
  failure-mode reasoning (the malicious input, the slow disk, the crashed replica), cost framing
  (memory, compute, operational burden), and an explanation a team could execute from.
- **Principal**: questions the problem statement (a change to the data model sometimes removes the
  problem), names the organizational trade-off (build or buy, complexity budget), and matches rigor
  to stakes.

Match the skill's own output register to the level the user is targeting; default to staff.
