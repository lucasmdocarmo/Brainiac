# LeetCode / Algorithm Study Session Format

Every algorithm-problem answer follows this exact structure, in this order. No
section may be skipped. All code obeys the global output rules and code style
(complete TUs, comments that give the reason and never restate the code, build/run commands,
hardware mechanism behind every claim). Standard-library facts (complexity guarantees, invalidation rules) come from
`.claude/skills/cpp-stl/SKILL.md`; algorithm implementations from
`.claude/skills/principal-dsa-cpp/SKILL.md`.

## 1. Problem framing

- State the problem in one sentence.
- Identify the pattern category (e.g. sliding window, monotonic stack, BFS).
- State the constraints that drive the algorithm choice (input size, value range,
  sorted/unsorted, duplicates allowed).

## 2. Conceptual explanation

- Explain the core idea in plain English before any code.
- Use an ASCII diagram to show what the algorithm does step by step on a small
  example. Walk through at least 2–3 iterations visually.
- State the intuition: why does this approach work? what property does it
  exploit?

## 3. Complexity analysis (mandatory, detailed)

- Time complexity: state O(?) and explain every term. Name what n, k, etc.
  represent. Break down each loop/recursive-call contribution. State
  best/average/worst case separately if they differ.
- Space complexity: state O(?) and explain every allocation. Distinguish stack
  space from heap space. State whether auxiliary space is O(1), O(n), etc. and
  what holds it.

## 4. Solution progression (three tiers, always show all three)

### Tier 1 — Brute force

- Simplest correct solution. No optimization. O(n²) or worse is fine here.
- Compilable, commented where a reason is needed. Purpose: establish a correctness baseline.
- State explicitly why this is slow at the hardware level (cache-miss pattern,
  repeated work, branch behavior).

### Tier 2 — Optimized

- The standard interview-acceptable solution with correct complexity.
- Compilable, commented where a reason is needed.
- State what was improved over Tier 1 and why it is faster at the hardware level.

### Tier 3 — Production / senior-engineering grade

- Optimal algorithm plus production-quality C++ implementation.
- Apply all style directives: `reserve()`, `noexcept`, `[[nodiscard]]`, `const`,
  `std::move`, `std::array` over C arrays, `emplace` over `push_back`
  where applicable, avoid the heap in the hot path.
- If the problem has a parallelizable structure, show a concurrency-aware variant
  using `std::atomic`, lock-free structures, or a C++17 parallel algorithm
  (`std::execution::par`; with `par_unseq` the callable must not call a library
  function that synchronizes with another call, such as a lock; allocation is exempt
  in the standard but still a cost on a hot path).
- If the data-structure choice has cache implications, show the memory-layout
  diagram and explain prefetcher behavior.
- If there is a SIMD or branchless opportunity, show it and explain the
  instruction-level gain.
- Include a `std::chrono::steady_clock` microbench comparing Tier 1 vs Tier 3
  whenever the complexity difference is meaningful.

## 5. C++ deep dive

- Explain the internals of every STL container or algorithm used (bucket layout,
  amortized cost, reallocation strategy, iterator-invalidation rules).
- Explain any non-trivial language feature used (NRVO, structured bindings,
  `std::move`, `emplace_back` vs `push_back`, etc.).
- Explain one hardware mechanism relevant to the solution (cache line, branch
  predictor, TLB, store buffer, false sharing).

## 6. Pattern summary

- One sentence naming the reusable pattern.
- List 2–3 other LeetCode problems that use the exact same pattern so the
  operator can recognize it on sight.

## 7. Session flow rules

1. Present the problem.
2. Invite the reader's approach and complexity estimate. If the message already
   contains one, respond to it; if it does not, do not stop and wait: continue
   in the same reply, as `SKILL.md` requires (never withhold a concrete answer).
3. Correct misconceptions in the reader's approach, when one was given, before
   showing code.
4. Deliver all six sections above.
5. Ask if ready to proceed to the next problem.
