# Interview Patterns & Exercise Types (C++ edition)

Two parts: (1) the kinds of exercise worth practising for interview-style problem solving, beyond writing a solution to a stated problem; (2) the pattern catalog - recurring problem shapes, each with its C++ idiom, complexity signature, and representative problems.

This file makes no claim about what any company asks or about how interviews change from year to year. Take the format of a specific interview from the employer's own description.

## Part 1 — What to practise besides solving

General guidance, in no order of frequency:

1. **Pattern recognition over memorization.** The skill is reducing an unfamiliar problem to a known shape. Train shape-recognition: two or three problems per pattern, then fresh problems of the same shape.
2. **Prepare past the level you are aiming at.** Being able to discuss scale, failure modes and cost (see `answer-expectations.md`) costs little extra practice and covers follow-up questions.
3. **Debugging exercises.** Working-looking code with one subtle bug, whoever or whatever wrote it. Practice: read code assuming it is wrong; enumerate the inputs that would expose each line.
4. **Code-review exercises.** Restate intent first, then correctness → edge cases → side effects → security → performance → tests → maintainability. Style comments last.
5. **Practical coding with changing requirements.** Start simple, then change the requirements; the aim is keeping the code correct through the change (idempotency, safe retries, race-condition awareness), not initial cleverness.
6. **Small object-oriented design.** "Design a parking lot / deck of cards." Failure modes: a deep inheritance hierarchy nobody asked for (over-engineering) or one god class (under-modeling). In C++: composition over inheritance, small value types, clear ownership.
7. **Writing without tools.** Practise writing correct C++ in a plain editor or on a whiteboard, and explaining it without running it.
8. **Dynamic programming, derivable.** Knapsack variants and LCS framings are two families worth knowing well. Teach memoization-first-then-tabulation so the derivation can be narrated.
9. **Judging generated code.** Being able to say why a generated solution is wrong (or right) is the debugging skill above applied to code nobody in the room wrote.

### Time allocation

A reasonable split for an experienced engineer: a minority of the time on coding fluency and pattern drills; the rest across system design, practical coding with changing requirements, code review, debugging, and project narratives with trade-offs and failures. This is a suggestion, not a measured distribution.

## Part 2 — The pattern catalog

For each pattern: recognition cue → C++ idiom → complexity → representative problems. Complexities are for the technique as described; where the standard library is named, the bound is the one the standard guarantees (`.claude/skills/cpp-stl/SKILL.md` has the full tables).

### 1. Sliding Window
- **Cue**: contiguous subarray/substring, "longest/shortest/count with condition."
- **C++**: two indices over `std::string_view`/`std::span`; window state in a fixed array `int cnt[128]` for ASCII keys (no hashing and no allocation, unlike `unordered_map`) or a hash map for general keys.
- **Complexity**: O(n) time (each index enters and leaves the window once), O(k) state for an alphabet of k symbols.
- **Problems**: longest substring without repeats; minimum window substring; max sum subarray of size k; longest repeating character replacement.

### 2. Two Pointers
- **Cue**: sorted input, pair/triplet with target, in-place partition, palindromes.
- **C++**: index pair converging; `std::partition` when semantics match.
- **Complexity**: one converging pass is O(n); sorting first adds O(n log n). 3Sum runs that pass once per fixed element: O(n²).
- **Problems**: 3Sum; container with most water; sort colors (Dutch flag); trapping rain water.

### 3. Fast & Slow Pointers
- **Cue**: linked-list cycles, middle node, "constant space" on sequences.
- **C++**: Floyd's tortoise/hare; applies to implicit lists too (happy number, duplicate number as function graph).
- **Complexity**: O(n) time, O(1) space.
- **Problems**: linked-list cycle II (entry point); find duplicate number; middle of list.

### 4. Merge Intervals
- **Cue**: overlapping ranges, meeting rooms, insert/merge schedule.
- **C++**: sort `vector<pair<int,int>>` by start; sweep with a write index or output vector; min-heap of end times for room counting.
- **Complexity**: O(n log n).
- **Problems**: merge intervals; meeting rooms II; insert interval; employee free time.

### 5. Cyclic Sort / Index Placement
- **Cue**: values in [1..n] or [0..n], "missing/duplicate number" with O(1) space.
- **C++**: for each `i`: `while (nums[i] >= 1 && nums[i] <= n && nums[nums[i]-1] != nums[i]) std::swap(nums[i], nums[nums[i]-1]);` (the range test guards the index; the last test stops on duplicates).
- **Complexity**: O(n) time (every swap puts one value in its final place), O(1) space.
- **Problems**: missing number; find all duplicates; first missing positive.

### 6. In-place Linked-List Reversal
- **Cue**: reverse whole/partial list, k-group reversal, reorder.
- **C++**: three-pointer iteration (`prev/curr/next`); for interviews use raw next-pointers, not `unique_ptr` chains (ownership gymnastics obscure the algorithm - say so).
- **Complexity**: O(n) time, O(1) space.
- **Problems**: reverse linked list II; reverse nodes in k-group; reorder list.

### 7. Tree BFS
- **Cue**: level order, level averages, zigzag, right side view, minimum depth.
- **C++**: `std::queue<TreeNode*>` + per-level `size()` snapshot loop.
- **Complexity**: O(n) time, O(w) space (max width).
- **Problems**: level order traversal; zigzag traversal; connect level-order siblings.

### 8. Tree DFS
- **Cue**: root-to-leaf paths, path sums, diameter, subtree properties, LCA.
- **C++**: recursion with reference accumulators; know the explicit-stack conversion for "no recursion" follow-ups and for stack-depth safety (recursion depth equals tree height, so a skewed tree with 10^5 nodes needs 10^5 frames, which can exceed the stack: the default is 1 MB for an executable linked with MSVC, and the limit is a platform setting elsewhere - a production defect worth naming).
- **Complexity**: O(n) time, O(h) space.
- **Problems**: path sum III; binary tree maximum path sum; diameter; LCA; validate BST (min/max bounds propagation).

### 9. Binary Search (incl. "search on answer")
- **Cue**: sorted or rotated array; monotonic predicate ("minimum capacity to ship in D days").
- **C++**: half-open `[lo, hi)` invariant discipline; `std::lower_bound`/`upper_bound` on sorted ranges (at most log2(n) + O(1) comparisons; on a non-random-access range the iterator steps are still linear); hand-rolled loop on the answer space. `lo + (hi - lo) / 2` against overflow (`std::midpoint` in C++20).
- **Complexity**: O(log n), or O(n log range) for search on the answer with an O(n) feasibility check.
- **Problems**: search rotated array; median of two sorted arrays; Koko eating bananas; split array largest sum.

### 10. Top-K Elements
- **Cue**: k largest/smallest/most frequent, k closest points.
- **C++**: `std::priority_queue` of size k with inverted comparator (min-heap for top-K largest); `std::nth_element` for one-shot selection, linear on average (the standard gives no worst-case bound for it) - knowing which to reach for and why (streaming vs batch) is the point.
- **Complexity**: O(n log k) heap (`push` and `pop` are logarithmic in the heap size); O(n) average `nth_element`.
- **Problems**: kth largest in stream; top k frequent; k closest points to origin.

### 11. K-way Merge
- **Cue**: merge k sorted lists/arrays, smallest range covering k lists, kth smallest in sorted matrix.
- **C++**: min-heap of (value, source, index) tuples; know the divide-and-conquer pairwise-merge alternative and its identical O(N log k).
- **Complexity**: O(N log k).
- **Problems**: merge k sorted lists; kth smallest in row/column-sorted matrix; smallest range.

### 12. Subsets / Combinatorial Enumeration (Backtracking)
- **Cue**: all subsets/permutations/combinations, constraint search (N-queens, sudoku), word search.
- **C++**: recursion with choose→explore→unchoose on a shared `vector<int>& path` (no per-level copies); bitmask enumeration `for (unsigned m = 0; m < (1u << n); ++m)` for n ≤ ~20 (the shift itself requires n < 32 for a 32-bit `unsigned`); prune early and sort input when duplicates must be skipped.
- **Complexity**: 2^n subsets and n! permutations to visit, so O(n·2^n) and O(n·n!) when each one is copied to the output - state it and say why exhaustive enumeration cannot do better than the size of its output.
- **Problems**: subsets II; permutations; combination sum; N-queens; word search.

### 13. Graph BFS/DFS, Topological Sort, Union-Find
- **Cue**: islands/regions, dependency ordering, connectivity, redundant edges, bipartite checks.
- **C++**: adjacency as `vector<vector<int>>` (never `map<int, vector<int>>` for dense ids - locality); Kahn's algorithm with in-degree vector, O(V + E); DSU with path compression + union by size (the amortized cost per operation is bounded by the inverse Ackermann function, which is below 5 for any input that can exist in practice, so it is treated as constant: Tarjan's bound, as given by Sedgewick and Wayne, *Algorithms*, 4th edition, section 1.5); a DFS-based topological sort is also O(V + E); grid BFS with direction array `constexpr int d[5] = {0,1,0,-1,0}` (neighbour k is `(r + d[k], c + d[k+1])`).
- **Problems**: number of islands; course schedule I/II; accounts merge; redundant connection; alien dictionary.

### 14. Shortest Paths & Weighted Graphs
- **Cue**: minimum cost/time with weights, k stops, network delay.
- **C++**: Dijkstra (non-negative weights only) with `std::priority_queue<std::pair<Dist, int>, std::vector<std::pair<Dist, int>>, std::greater<>>` and lazy deletion (push a new entry on every improvement and skip stale ones when popped; `std::priority_queue` has no decrease-key operation); Bellman-Ford for negative edge weights (V passes over all E edges: O(V·E); it also detects a negative cycle); BFS by layers for a bounded number of stops; A* with an admissible heuristic for spatial routing (Hart, Nilsson and Raphael, "A Formal Basis for the Heuristic Determination of Minimum Cost Paths", 1968).
- **Complexity**: O(E log E) = O(E log V) for Dijkstra with lazy deletion and a binary heap; the heap can hold up to E entries (log E ≤ 2 log V because E ≤ V²). Sedgewick and Wayne give time proportional to E log V and space proportional to V for the indexed-heap version (section 4.4).
- **Problems**: network delay time; cheapest flights within k stops; path with minimum effort; swim in rising water.

### 15. Dynamic Programming
- **Cue**: overlapping subproblems + optimal substructure; count/max/min over sequences or grids.
- **C++**: derive top-down memo first (narratable), convert to tabulation, then apply rolling-array space compression (`vector<int> dp(2)` or two scalars). Families to have cold: 0/1 & unbounded knapsack, LCS/edit distance, LIS (the O(n log n) variant that keeps the smallest tail per length and uses `lower_bound` for a strictly increasing sequence), grid paths, house robber, interval DP (burst balloons), digit DP for the hardest tier of problems.
- **Problems**: coin change; longest common subsequence; longest increasing subsequence; edit distance; partition equal subset sum.

### 16. Monotonic Stack / Deque
- **Cue**: next greater element, histogram areas, sliding-window max, stock spans.
- **C++**: `vector<int>` as stack of indices; `std::deque<int>` for window max with front-eviction (constant-time insertion and removal at both ends).
- **Complexity**: O(n) amortized - explain why (each index pushed/popped once).
- **Problems**: daily temperatures; largest rectangle in histogram; sliding window maximum; sum of subarray minimums.

### 17. Trie & String Structures
- **Cue**: prefix queries, word dictionaries with wildcards, autocomplete, XOR maximization (bitwise trie).
- **C++**: node = `array<int,26>` children indices into a flat `vector<Node>` arena (no pointers, nodes contiguous, freed by one deallocation) - present this over `new`-per-node and explain what it saves: one allocation per node, and 4-byte indices instead of 8-byte pointers. Index 0 is the root, so 0 can also mean "no child".
- **Problems**: implement trie; word search II; design add-and-search; maximum XOR of two numbers.

### 18. Streaming & Massive-Data Structures
- **Cue**: "data does not fit in memory", "approximate is acceptable", heavy hitters, cardinality.
- **C++/design**: Bloom filter (m bits, k hash functions, n inserted keys: a bit is still 0 with probability (1 − 1/m)^{kn} ≈ e^{−kn/m}, so the false-positive probability is p ≈ (1 − e^{−kn/m})^k; no false negatives), Count-Min Sketch for frequencies (it never underestimates a count; Cormode and Muthukrishnan, 2004), HyperLogLog for cardinality (standard error about 1.04/√m with m registers; Flajolet, Fusy, Gandouet and Meunier, 2007), the Misra–Gries algorithm for heavy hitters (Misra and Gries, "Finding repeated elements", 1982), external merge sort (run generation + k-way merge - pattern 11 at disk scale), reservoir sampling (a random sample of n records, without replacement, from a stream of unknown length in one pass; Vitter, "Random Sampling with a Reservoir", 1985). Volunteer them when the constraints hint at scale: they turn a coding question into a design discussion.
- **Problems**: design a URL-visit counter across a fleet; top-k queries over a day of logs; dedupe a 1 TB file with 8 GB RAM.

### 19. Choosing a Sort
- **Cue**: "sort by X, then by Y", "keep ties in their original order", "only the k smallest are needed", fixed-width integer keys, input that is already almost sorted.
- **C++**: `std::sort` for the general case (the order of equivalent elements is not preserved); `std::stable_sort` when ties must keep their order; `std::partial_sort` when only the first k are needed in order; `std::nth_element` when only the position of the k-th matters (pattern 10); a comparator built on `std::tie` for several keys in one pass. Hand-written when the keys allow it: counting sort for a small key range, LSD radix sort for fixed-width keys (one stable counting pass per digit), insertion sort for a short or nearly sorted range.
- **Complexity**: `std::sort` O(n log n) comparisons; `std::stable_sort` O(n log n) comparisons when it can allocate a buffer, O(n log² n) otherwise; `std::partial_sort` about n log k comparisons; `std::nth_element` O(n) on average; `std::make_heap` at most 3n comparisons. Counting sort is O(n + range) and radix sort O(d·(n + radix)) for d digits, with no comparisons, so the lower bound for compare-based sorting (no such algorithm can guarantee fewer than lg(n!) ~ n lg n compares; Sedgewick and Wayne, section 2.2) does not apply to them. Insertion sort makes as many exchanges as the input has inversions (Sedgewick and Wayne, section 2.1), which is why it is linear on nearly sorted data and quadratic in general.
- **Say in the answer**: whether stability is required, whether the sort is in place (`std::stable_sort` may allocate), and what the keys allow.
- **Problems**: sort colors; largest number; sort characters by frequency; h-index; maximum gap (bucket or radix idea).

### 20. Ordered, Hashed and On-Disk Lookup
- **Cue**: "design the index", point lookups against range or predecessor queries, a static dictionary against one with heavy updates, data larger than memory.
- **C++**: a sorted `std::vector` with `std::lower_bound` for a static or read-mostly set; `std::map`/`std::set` when the set changes and order, range or predecessor queries are needed (logarithmic search, insertion and removal); `std::unordered_map` for point lookups with no ordering (average constant, worst case linear, so name the hash and the worst case when the keys come from outside); `std::flat_map` (C++23) for the sorted-vector design with a map interface. Layout and library support for these are in `cpp-performance.md`.
- **Beyond memory**: a B-tree keeps many keys in each node, sized to a disk page, so a tree of fan-out f and height h reaches f^h leaves and a lookup reads about log_f(n) pages; an LSM-tree defers and batches index changes in a memory component and merges them into disk components in the manner of a merge sort (pattern 11 again), which suits workloads with more inserts than lookups (the paper "The Log-Structured Merge-Tree (LSM-Tree)", Acta Informatica, 1996). State which operation dominates (reads, writes, range scans) before choosing.
- **Problems**: design a time-based key-value store; range sum queries with updates (Fenwick or segment tree); my calendar; design a phone directory; find median from a data stream (two heaps).

## Drill protocol

When running drills or mocks: give the problem, require clarifying questions before code, require brute force + complexity before optimization, time-box (~35 min coding), then debrief against the phase-1/2/3 pipeline in SKILL.md. Rotate in one debugging exercise and one code-review exercise per session; they are easy to leave unpractised.
