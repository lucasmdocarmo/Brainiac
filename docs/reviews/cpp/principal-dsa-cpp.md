# Review log: principal-dsa-cpp

Technical review of `kit/.claude/skills/principal-dsa-cpp/`, done 2026-11-26. All four files:
`SKILL.md`, `references/big-tech-bar.md`, `references/cpp-performance.md`,
`references/interview-patterns.md`. No file was renamed or deleted.

How things were checked:

- Standard library guarantees (complexity, invalidation, the standard a feature belongs to, library
  support): en.cppreference.com pages fetched on the review day, and the kit's own verified tables in
  `kit/.claude/skills/cpp-standards/references/`.
- Code: the skill has no fenced C++ block, only inline fragments. Every inline fragment was wrapped
  into a complete program (scratch file `dsa-frags.md`: one program with the eleven catalog idioms,
  one with the SPSC ring, padding, `pmr` arena and `midpoint`) and compiled through the Compiler
  Explorer API on GCC 16.2 (`g162`), Clang 23.1 (`clang2310`) and MSVC 19.51
  (`vcpp_v19_51_VS18_6_x64`) with `-std=c++20 -Wall -Wextra -Wpedantic -Werror -pthread` /
  `/std:c++20 /W4 /WX /permissive- /EHsc`, and run on GCC and Clang with asserts on the results.
- Statements about companies, hiring and interview formats: not checkable against any primary
  source, so they were reworded as general guidance or removed (task item 4).
- Sources are data only; nothing in them was executed.

"Depth": **full** = every checkable statement matched to a source, a compile/run, or removed;
**partial** = see the note in that section.

---

## SKILL.md

Depth: full.

| Was | Now | Source |
|---|---|---|
| Description: "calibrated to the big-tech hiring bar (Google, Meta, Anthropic, Tesla, NVIDIA, HFT) and the 2025-2026 interview loop" | "for production code and for interview-style problem solving" | Unverifiable company claims; reworded. `name:` unchanged |
| Persona: "big-tech experience (Google-scale distributed systems, Anthropic-scale inference serving, Tesla-scale real-time autonomy, HFT-grade latency)" | The same four kinds of system without company names | Brief: no persona talk about employers |
| "Why this bar": "Staff postings at Google explicitly require ~8 years ...; Anthropic's inference roles demand ...; Tesla autonomy roles demand ...; Interview loops in 2025–2026 shifted ..." | The section keeps its heading and states the four checkable expectations (correct, complexity derived, tested, explained) and says the skill does not claim to know what an employer asks | Unverifiable; removed as fact |
| "Default to C++20; use C++23 features when they materially help" with no reference to the repo | Inside a repo the repo's standard rules (`.claude/rules/cpp-standard.md`); the C++20 default applies to a standalone problem; library support for `<flat_map>` given; C++26 named as a draft | `kit/.claude/rules/cpp-standard.md`; https://en.cppreference.com/w/cpp/compiler_support/23 (`<flat_map>`: libstdc++ 15, libc++ 20, MSVC 19.51; `mdspan`: 16, 18, 19.39; `<expected>`: 12, 16, 19.33) |
| "pattern recognition is the highest-leverage interview skill and the thing rubrics reward" | "reducing an unfamiliar problem to a known shape is what makes the rest of the solution quick" | Claim about rubrics not checkable |
| "unordered_map costs a heap allocation per node and a pointer chase per probe; a sorted vector + binary search is O(log n) with perfect locality" | Node per element and a pointer to follow; a sorted `std::vector` with `std::lower_bound` is O(log n) comparisons over one contiguous block with no per-element allocation. "Perfect locality" removed: a binary search jumps across the array | https://en.cppreference.com/w/cpp/container/unordered_map ; https://en.cppreference.com/w/cpp/algorithm/lower_bound |
| Interview mode: "asked at Google"; "the 2025–2026 loop changes (... anti-cheat-driven return of in-person ...)"; "Senior/staff loops score ..."; "variants the interviewer would actually ask next" | Neutral wording; the exercise types are kept as things to practise | Unverifiable; reworded |
| "quantify (ns per cache miss, bytes per node, cycles per branch mispredict)" | Quantify with what can be counted or measured (bytes per node, allocations, cache and branch misses from a profiler) | Brief rule 5: no performance figure without a source or a measurement |
| Sibling skills: "`python-core-mastery` leads" (no such skill in this kit); `advanced-cpp-engineering` by bare name | In-repo paths to advanced-cpp-engineering, low-latency-hpc-engineering, cpp-build-tooling, cpp-stl, cpp-testing; the Python sentence removed | `eng/check-kit.sh` (paths exist) |
| Reference list: "the 2025–2026 pattern catalog ... what changed in big-tech loops"; "competency map distilled from recent senior/staff+ postings (Google, Anthropic, Tesla, Meta, NVIDIA, HFT)" | Describes what the two files now contain | See below |

Checked and found correct: `std::expected`, `std::flat_map`, `std::mdspan` are C++23
(cppreference); the compile line `g++ -std=c++20 -O2 -Wall -Wextra -fsanitize=address,undefined`
(a program was built and run with exactly these flags on GCC 16.2 and Clang 23.1, exit 0);
the three-phase pipeline and the output template state no checkable fact.

Kept as the author's teaching approach: the "Professor + Professional" framing, the phases, the
output template, "What an interviewer asks next" as a section name.

---

## references/big-tech-bar.md

Depth: full, by reduction. The file was almost entirely statements about named companies: what
their postings require, what their interview loops contain, and what they "pay for". None can be
verified against a primary source, so, as the task allows, the file was reduced to what can be
checked on an answer. **The file was not deleted and not renamed.**

Removed as unverifiable:

- "Google staff postings state ~8 years of DSA experience alongside 3+ years of technical leadership."
- "ML/AI experience appears in most 2025–2026 staff postings even for non-ML teams."
- Every "Posted bar" / "Posted focus" / "Loop" line under Google, Anthropic, Tesla, NVIDIA and
  "HFT / quant dev (Citadel, Jane Street, HRT, Jump)", and the names of the comparison companies.
- "in-person rounds restored"; "the canonical 12-pattern coding rounds"; "the one sector where hard
  DSA plus hard C++ trivia coexist in the same hour".
- "KV-cache paging and eviction is literally an LRU/arena problem at datacenter scale"; "radix sort
  dominance on GPU"; "memory budgets in KB not GB".

Kept, reworded without company names:

- The technical content of each "DSA translation" and "Emphasize" list, now grouped by kind of
  system (large-scale services and storage; request serving and scheduling; real-time, embedded and
  robotics; GPU and data-parallel code; low-latency systems).
- The level calibration (senior, staff, principal), now labelled as guidance for sizing an answer
  and "not a description of any company's levels".

Added (a correctness gap: the file must say what the bar is once the company claims are gone): the
section "The four expectations" (correctness, complexity analysis, testing, communication).
Its checkable statements and their sources:

| Statement | Source |
|---|---|
| `std::nth_element` is linear on average | https://en.cppreference.com/w/cpp/algorithm/nth_element |
| `std::sort` is O(n log n) comparisons | https://en.cppreference.com/w/cpp/algorithm/sort |
| `std::unordered_map` lookup is constant on average, linear in the worst case | https://en.cppreference.com/w/cpp/container/unordered_map/find |
| Out-of-bounds access, signed overflow, use of an invalidated iterator and a data race are undefined behaviour | `kit/.claude/braniac/BRANIAC.md` foundation 1; https://en.cppreference.com/w/cpp/language/ub |
| MSVC has AddressSanitizer only | `kit/.claude/braniac/BRANIAC.md`, "Commands" |
| Little's law: average number in the system = arrival rate x average time in the system | A theorem of queueing theory (Little, 1961); not fetched, stated as its standard formula |

Not verified, kept as guidance and labelled so in the file: which structures matter most in which
domain, and what distinguishes a senior, staff and principal answer.

---

## references/cpp-performance.md

Depth: full for every statement about the language, the library and the tools; the cost table was
replaced by a sourced one. The ladder and the "construction rules" are the author's teaching and
were kept.

| Was | Now | Source |
|---|---|---|
| Cost table "keep these numbers in working memory": L1 ~1 ns (4–5 cycles), L2 ~4 ns, L3 ~10–20 ns, main memory ~60–100 ns, branch mispredict ~15–20 cycles, atomic RMW ~20 ns / 100+ ns contended, malloc ~20–50 ns, mutex ~20–40 ns. No source | A table with the six figures from Norvig's "approximate timing for various operations on a typical PC", attributed, presented as orders of magnitude and ratios, with "measure on the machine". The rows that had no source (L3, atomics, malloc, contended mutex) became a sentence that names the mechanism and says to measure | https://norvig.com/21-days.html (instruction 1 ns, L1 0.5 ns, branch misprediction 5 ns, L2 7 ns, mutex lock/unlock 25 ns, main memory 100 ns) |
| "an uncontended atomic RMW ~20 ns" | "costs more than a plain one because it is a locked instruction on x86" | Generated code on Compiler Explorer, `-O2`: `lock add` (GCC 16.2) and `lock inc` (Clang 23.1) for `fetch_add`, plain `add`/`inc` for an `int` |
| "Contiguity buys prefetching and SIMD" | "contiguous, which is what hardware prefetchers and vectorizing compilers work with" | Reworded; no figure claimed |
| "`std::unordered_map` (chaining, allocation per node, pointer chase per probe). Name `absl::flat_hash_map`-style designs as the production norm" | Node-based, and what that buys (pointers and references stable across a rehash); open addressing "the usual alternative when that stability is not needed" | https://en.cppreference.com/w/cpp/container/unordered_map ; https://abseil.io/docs/cpp/guides/container ("Iterators, references, and pointers to elements are invalidated on rehash") |
| Index-based nodes: "halves pointer size on 64-bit, makes teardown O(1) region free" | 8-byte pointer becomes a 4-byte index; one deallocation, and no per-node destructor work only when the node type is trivially destructible | A `vector<T>` destructor destroys each element (https://en.cppreference.com/w/cpp/container/vector/~vector) |
| SoA: "beats `vector<Point3>` for per-axis sweeps (3x bandwidth reduction on the touched field)" | "reads one third of the bytes" | Arithmetic; the "beats" claim removed |
| `monotonic_buffer_resource` "demonstrates the concept with standard tooling" | C++17, with library support: libstdc++ 9, libc++ 16, MSVC 19.13 | https://en.cppreference.com/w/cpp/memory/monotonic_buffer_resource ; https://en.cppreference.com/w/cpp/compiler_support/17 |
| "Real-time/embedded (Tesla-profile) ... `static_vector`-style" | No company; `boost::container::static_vector`, and `std::inplace_vector` named as C++26 draft | https://www.boost.org/doc/libs/latest/doc/html/container/non_standard_containers.html ; https://en.cppreference.com/w/cpp/container/inplace_vector ; cpp26.md |
| "a predictable branch is nearly free, a 50/50 branch costs ~15–20 cycles" | No cycle figure; refers to the table; `perf stat -e branches,branch-misses` | https://man7.org/linux/man-pages/man1/perf-stat.1.html (event names in its example output) |
| "`min = a < b ? a : b` compiles to `cmov`" | "is often compiled to a conditional move, but the compiler decides" | No guarantee exists; the text already said to verify |
| "`__restrict` where honest"; "`std::simd`-style"; "8 floats per AVX2 op is the payoff to cite" | `__restrict` is a compiler extension accepted by GCC, Clang and MSVC; `std::simd` is in the C++26 draft; a 256-bit register holds 8 `float`, an upper bound, not a promise | A function with `__restrict` parameters compiled on GCC 16.2, Clang 23.1 and MSVC 19.51 with warnings as errors; https://en.cppreference.com/w/cpp/numeric/simd ("since C++26") |
| "An unannotated `std::atomic` defaulting to seq_cst in a hot loop is a defect to flag" | A point to raise in review: say why the total order is needed or name the weaker ordering | https://en.cppreference.com/w/cpp/atomic/atomic/fetch_add (default `memory_order_seq_cst`). "Defect" was too strong: the code is correct |
| "cached copies of the opposing index ... (the Disruptor trick)" | The technique described; the attribution removed | The attribution could not be confirmed. The technique is documented in https://github.com/rigtorp/SPSCQueue (README, "the caching increases throughput ...") |
| False sharing: "(64 on x86) ... This single fix is worth 10x on contended counters" | C++17, `<new>`; 64 on x86-64 with the three compilers; library support; "measure it and show the numbers"; MSVC `/W4` warning C4324 | `static_assert(std::hardware_destructive_interference_size == 64)` compiled on all three; https://en.cppreference.com/w/cpp/thread/hardware_destructive_interference_size ; compiler support table (libstdc++ 12.1, libc++ 19, MSVC 19.11); C4324 seen on MSVC 19.51 when compiling the ring buffer |
| "bounded MPMC via ticket/sequence-number design (Vyukov-style) or use a vetted library" | "a bounded MPMC ring with a sequence number per slot, or a maintained library"; hazard pointers and RCU named as C++26 draft, not shipped | The page usually cited for the attribution (1024cores.net) no longer serves the article (it returned unrelated content on 2026-11-26), so the name was dropped; cpp26.md |
| Data race: "two threads, same location, at least one write, no ordering" | Adds "at least one is not atomic" and "neither happens before the other" | https://en.cppreference.com/w/cpp/language/multithread |
| "LRU: hash map + intrusive doubly-linked list, O(1) all operations" | "O(1) on average" (hash lookup is constant on average, linear in the worst case) | https://en.cppreference.com/w/cpp/container/unordered_map/find |
| W-TinyLFU: "the production default (Caffeine) and the correct 'what would you actually ship' answer" | What the policy does, in the words of Caffeine's documentation; "a good answer ... when hit rate matters more than simplicity" | https://github.com/ben-manes/caffeine/wiki/Efficiency |
| "For LLM KV-cache specifically: paged blocks + prefix sharing is an arena allocator + trie of block hashes" | Removed | No source for the design statement |
| Verification: flags without compilers; "report ns/op and bytes/op" | GCC/Clang and MSVC named; sanitizers in separate builds; MSVC has AddressSanitizer only; `benchmark::ClobberMemory` spelled in full; `perf stat` marked as Linux; pointer to cpp-testing | `kit/.claude/braniac/BRANIAC.md`; https://github.com/google/benchmark/blob/main/docs/user_guide.md |

Checked and found correct: sorted `vector` + `lower_bound` versus `std::map`; `std::bitset`;
`std::string_view`/`std::span` as views; `std::scoped_lock` (C++17); the meaning given for
`relaxed`, `acquire`/`release` and `seq_cst` (https://en.cppreference.com/w/cpp/atomic/memory_order);
power-of-two capacity with a mask; ABA and reclamation as the hard part of MPMC; LFU with
frequency lists; consistent hashing, request coalescing and TTL jitter as named techniques.

Compile results: the SPSC ring described in the "construction rules" (relaxed load of the own
index, acquire load of the other side's index only when the cached copy says full or empty,
release store to publish, `alignas` padding, power-of-two mask) was written out and run with one
producer and one consumer over 100000 items: correct sum on GCC 16.2 and Clang 23.1. On MSVC 19.51
it compiles once C4324 is disabled. The same program was also built with `-fsanitize=thread` and run on GCC 16.2 and Clang 23.1:
exit 0, no report. That is a test run, not a proof of the orderings.

---

## references/interview-patterns.md

Depth: full for Part 2 (every complexity and every standard-library statement); Part 1 reworded.

Part 1, removed or reworded as unverifiable:

| Was | Now |
|---|---|
| Title "Interview Patterns & the 2025–2026 Loop"; "what changed in big-tech interview loops through 2025–2026"; "they came from tracking real loops through mid-2026" | "Interview Patterns & Exercise Types"; a paragraph saying the file makes no claim about what any company asks |
| "Rubrics at Google-tier companies reward ... Roughly 10–12 core patterns cover ~85%+ of questions" | The skill itself (reduce to a known shape), no percentage |
| "The bar shifted up one level. Senior candidates get staff-scope questions ..." | "Prepare past the level you are aiming at", as advice |
| "Debugging rounds grew the most ... (often AI-generated code ...)"; "Code-review rounds are standard for seniors" | Debugging and code-review exercises, with the same practice method and review order |
| "Proctored OAs with behavior analysis; Google restored in-person onsites from late 2024 onward" | "Writing without tools" as a thing to practise |
| "Many companies dropped DP from standard loops in 2025; where it remains (notably Google-tier) ..." | The DP families and the derivation method, no claim about frequency |
| "AI-tool fluency is assumed at senior level" | "Judging generated code" as a skill |
| "~25% coding fluency and pattern drills" | "a minority of the time", marked as a suggestion |
| "The first twelve are the canonical Google-loop set"; pattern 15 title "(reduced footprint, still Google-relevant)"; "digit DP only if the target company still asks hards"; "a senior signal"; "interviewers respect you for naming"; "the fastest-growing round types" | Removed or neutral |

Part 2 corrections:

| Pattern | Was | Now | Source |
|---|---|---|---|
| 1 Sliding window | "`int cnt[128]` (beats `unordered_map` on constants)" | "for ASCII keys (no hashing and no allocation, unlike `unordered_map`)"; why it is O(n) | Performance claim replaced by the mechanism |
| 2 Two pointers | "O(n) after sort" listed with 3Sum | One pass O(n), sort O(n log n), 3Sum O(n²) | 3Sum fixes one element and runs the pass for each: n passes of O(n) |
| 5 Cyclic sort | `while (nums[i] != i+1 && ...) std::swap(...)` with a literal `...` | The complete condition, with what each test is for | Compiled and run (sorts `{3,1,5,4,2}`) |
| 8 Tree DFS | "n up to 10^5 nodes on a skewed tree overflows the call stack" | "can exceed the stack": depth equals height; default 1 MB for MSVC-linked executables, a platform setting elsewhere | https://learn.microsoft.com/en-us/cpp/build/reference/stack-stack-allocations |
| 9 Binary search | "`std::lower_bound`/`upper_bound` on containers" | "on sorted ranges", the comparison bound, the non-random-access caveat, `std::midpoint` (C++20) | https://en.cppreference.com/w/cpp/algorithm/lower_bound ; https://en.cppreference.com/w/cpp/numeric/midpoint |
| 10 Top-K | "O(n) average selection" | Same, plus "the standard gives no worst-case bound"; `push`/`pop` logarithmic | https://en.cppreference.com/w/cpp/algorithm/nth_element ; https://en.cppreference.com/w/cpp/container/priority_queue/push |
| 12 Backtracking | "O(2^n) subsets, O(n!) permutations"; bitmask "for n ≤ ~20" | O(n·2^n) and O(n·n!) when each result is copied out; the shift needs n < 32 | Output-size arithmetic; shifting by the width of the type is undefined (https://en.cppreference.com/w/cpp/language/operator_arithmetic) |
| 13 Graphs | "inverse-Ackermann amortized, effectively O(1)" | "amortized inverse-Ackermann time per operation, which grows so slowly that it is treated as constant"; Kahn O(V + E); how `d[5]` is indexed | Tarjan's bound: textbook result, not re-fetched |
| 14 Shortest paths | "`priority_queue<pair<dist,node>, vector<...>, greater<>>` and lazy deletion (... simpler and faster in practice than decrease-key)"; "O(E log V)" | A type that compiles; "non-negative weights only"; the reason for lazy deletion (`std::priority_queue` has no decrease-key); O(E log E) = O(E log V) with up to E heap entries; Bellman-Ford O(V·E) | https://en.cppreference.com/w/cpp/container/priority_queue ; compiled and run (3-node graph). "Faster in practice" removed. Bellman-Ford's bound is the textbook one, not re-fetched |
| 15 DP | "the O(n log n) patience variant with `lower_bound`" | Says what is kept (smallest tail per length) and that `lower_bound` gives the strictly increasing version | Compiled and run (LIS of the standard example is 4) |
| 16 Monotonic deque | — | Added: `std::deque` has constant-time insertion and removal at both ends | https://en.cppreference.com/w/cpp/container/deque |
| 17 Trie | "(pointer-free, cache-friendly, trivially freed) ... the allocation and locality win" | What is saved, counted: one allocation per node, 4-byte indices instead of 8-byte pointers; index 0 as root and as "no child" | Compiled and run |
| 18 Streaming | "p ≈ (1 − e^{−kn/m})^k" | Same formula with its one-line derivation and "no false negatives" | Derivation: a bit stays 0 with probability (1 − 1/m)^{kn} ≈ e^{−kn/m} |

Checked and found correct: `std::partition`; Floyd's cycle detection O(n)/O(1); merge intervals
O(n log n); list reversal; BFS with a per-level size snapshot, O(n) time and O(w) space; k-way merge
O(N log k) by heap or by pairwise merging; `vector<vector<int>>` adjacency; monotonic stack O(n)
amortized (each index pushed and popped once); `array<int,26>` children; Count-Min Sketch,
HyperLogLog, Misra–Gries, reservoir sampling and external merge sort as named techniques.

Not individually sourced (textbook results, stated as such above): the inverse-Ackermann bound for
union-find, the Bellman-Ford bound, A* optimality with an admissible heuristic, and the named
streaming algorithms' properties beyond the Bloom filter formula.

---

## Compile results

| File | Programs | Compilers | Result |
|---|---|---|---|
| scratch `dsa-frags.md`, program 1 (sliding window, cyclic sort, binary search on the answer, top-K by heap and by `nth_element`, bitmask subsets, grid directions, union-find, Dijkstra with lazy deletion, LIS, window maximum, index trie) | 1 | GCC 16.2, Clang 23.1, MSVC 19.51, C++20 | Compiles with no warning on all three; runs with all asserts passing on GCC and Clang |
| scratch `dsa-frags.md`, program 2 (SPSC ring, padding, `pmr` arena, `std::midpoint`) | 1 | same | Compiles and runs on GCC and Clang; on MSVC compiles with C4324 disabled (the warning is the intended padding) |
| `__restrict` function | 1 | same | Compiles on all three; runs on GCC and Clang |
| `static_assert(std::hardware_destructive_interference_size == 64)` | 1 | same, C++17 | Holds on all three (x86-64) |
| The skill's compile line with sanitizers | 1 | GCC 16.2, Clang 23.1 | Builds and runs, exit 0 |

The skill files contain no fenced C++ block; the inline fragments in the files are the ones
compiled above.

## Files changed

`SKILL.md`, `references/big-tech-bar.md` (reduced, see above), `references/cpp-performance.md`,
`references/interview-patterns.md`.

For the maintainer to decide: the file name `big-tech-bar.md` no longer matches its content (the
task said to rename nothing); the description line of `SKILL.md` still asks to be used for interview
preparation, which is kept as a use case without any company claim.

---

## Round 3 (2026-11-26)

Every item left open above is closed here. Method as before: primary sources fetched on the day;
examples compiled through the Compiler Explorer API with GCC 16.2 (`g162`), Clang 23.1
(`clang2310`) and MSVC 19.51 (`vcpp_v19_51_VS18_6_x64`), warnings as errors, and run on all three
(the site executes MSVC programs too).

### Closed items

| Open item | Resolution | Source |
|---|---|---|
| `license: Proprietary` | Checked: this skill's header never had the line; it has only `name:` and `description:` | Read of `SKILL.md`; `eng/check-kit.sh` |
| The file name `big-tech-bar.md` no longer matched its content | Renamed to `references/answer-expectations.md` (title "What a Strong Answer Has to Show"). References updated: two in `SKILL.md`, one in `references/interview-patterns.md`. A search of `kit/`, `eng/` and the root documents finds no other use of the old name (the earlier sections of this log keep it as history) | `grep -rn big-tech-bar kit/` returns nothing |
| Remaining interview-company framing | Removed: the paragraph in the renamed file that narrated what the file "used to describe"; the same kind of sentence in `interview-patterns.md` ("An earlier version stated some as fact; they were removed"); "(senior differentiator)" in a pattern title; "Explaining well is part of the work at senior level, where much of the job is ..." (now: a solution nobody else can check has to be trusted); "knowing the difference is what senior means"; "hand-rolling ... in an interview is a judgment failure" (now: poor judgment under time pressure unless the question is about reclamation); "seven inheritance levels"; "the common families" for DP (now: two families worth knowing). The domain groupings and the depth calibration stay, each labelled in the file as this skill's guidance and not a measured ranking or any organization's levels | Brief: remove framing that states uncheckable things as fact |
| Description line still offers interview preparation | Kept: it names a use of the skill and states nothing about any employer | — |
| Little's law "not fetched" | Fetched and cited in the file: L = λW for a stationary queue | Publisher's abstract of J. D. C. Little, "A Proof for the Queuing Formula: L = λW", Operations Research 9(3), 1961, through https://api.crossref.org/works/10.1287/opre.9.3.383 |
| Inverse-Ackermann bound for union-find "not re-fetched" | Cited in the pattern: amortized cost bounded by the inverse Ackermann function, below 5 in practice | https://algs4.cs.princeton.edu/15uf/ (Sedgewick and Wayne, companion site of *Algorithms*, 4th edition) |
| Bellman-Ford bound "not re-fetched" | V passes over E edges, with negative-cycle detection | https://algs4.cs.princeton.edu/44sp/ ("it always relaxes V E edges") |
| Dijkstra's bound | E log V time and V extra space for the indexed-heap version; the lazy version's E log E equals it up to a factor of two because E ≤ V² | same page |
| A* "optimality with an admissible heuristic" | The file claims no property; it names the technique and now cites the original paper by title | Crossref record 10.1109/TSSC.1968.300136 (Hart, Nilsson, Raphael, 1968) |
| Streaming algorithms' properties "not individually sourced" | Each now carries one property with its paper: Count-Min never underestimates a count (Cormode and Muthukrishnan, 2004); HyperLogLog standard error about 1.04/√m (Flajolet, Fusy, Gandouet, Meunier, 2007); reservoir sampling of n records from a stream of unknown length in one pass (Vitter, 1985). Misra–Gries is named with its paper and no property, because only a scanned copy without text could be fetched | https://dsf.berkeley.edu/cs286/papers/countmin-latin2004.pdf ; https://algo.inria.fr/flajolet/Publications/FlFuGaMe07.pdf ; https://www.cs.umd.edu/~samir/498/vitter.pdf ; Crossref 10.1016/0167-6423(82)90012-0 |
| "Not verified, kept as guidance": which structures matter in which domain; what distinguishes the levels | Still guidance, and the file says so in both places. No fact is asserted | — |
| The Norvig cost table in `cpp-performance.md` | Removed. BRIEF2 requires each row of a number table to name its hardware and year; that essay names neither. The section now gives the mechanisms in order of cost and a table of commands that produce the numbers on the target | perf-stat(1), perf-record(1) on man7.org |
| Low-latency mandate, at the scale of this skill | `cpp-performance.md` rewritten around cache-aware data-structure selection, see below | — |
| Book checklist | Two patterns added to the catalog, see below; `NOTICE.md` written | — |

### references/cpp-performance.md

Kept from the earlier text, unchanged in substance and already verified in round 2: allocation
strategy, branches and SIMD, the concurrency ladder, the lock-free rules, caching and eviction,
verification.

New or replaced:

| Part | Content | Source |
|---|---|---|
| Cost model | Mechanisms instead of nanoseconds; commands to measure | perf man pages; generated code for `fetch_add(1)`: `lock add` (GCC 16.2), `lock inc` (Clang 23.1) |
| Contiguous or node-based (table) | Layout, guarantee and consequence for `vector`/`array`, `deque`, `list`, `map`/`set`, `unordered_map`/`unordered_set`, `flat_map`/`flat_set` | cppreference pages for each container: `deque` not contiguous, expansion without copying existing elements; `list` insertion does not invalidate iterators or references; `map` usually a red-black tree; `unordered_map` references and pointers valid until the element is erased; `flat_map` C++23, logarithmic search, linear insertion and erasure |
| Allocation counts per container | 100 / 100 / 102 to 107 allocations for 100 insertions into `map`, `list`, `unordered_map`; 1 for a reserved vector | Run of the probe program in `code-reviewer-cpp/references/hot-path-review.md` on the three libraries |
| `<flat_map>` support | libstdc++ 15, libc++ 20, MSVC 19.51 | https://en.cppreference.com/w/cpp/compiler_support/23 ; the example compiles as C++23 on the three compilers |
| Open addressing | `absl::flat_hash_map` (inline storage, invalidation on rehash, maximum load factor 87.5%), `absl::node_hash_map`; `boost::unordered_flat_map` (Boost 1.81), `boost::unordered_node_map` | https://abseil.io/docs/cpp/guides/container ; https://www.boost.org/doc/libs/latest/libs/unordered/doc/html/unordered/intro.html ; https://www.boost.org/users/history/version_1_81_0.html . No speed claim is repeated from either document |
| Struct of arrays | Bytes read per element, by `sizeof` | `static_assert(sizeof(Order) == 40)` holds on the three compilers; the comparison compiles to `setge` (no jump) on GCC 16.2 and Clang 23.1 at `-O2`. A first draft said the loop "can be vectorized"; the generated code at `-O2` and `-O3` for baseline x86-64 was scalar, so the sentence was replaced by what was observed |
| Indices instead of pointers | LRU cache with nodes in one vector | Compiled and run |
| SPSC ring | Published as code with the argument for each ordering; fixed 64-byte alignment with the reason (`-Winterference-size`) | Compiled and run on the three; run under `-fsanitize=thread` on GCC 16.2 and Clang 23.1 without a report; GCC manual, Warning Options |
| Weak and strong hardware ordering | One rule added: do not argue from the test machine | https://en.cppreference.com/w/cpp/atomic/memory_order |
| Small-buffer facts | Pointer to the measured table (string 15 / 22 / 15 characters; `std::function`) | `hot-path-review.md` |
| Tail latency | Percentiles and coordinated omission, with a pointer to the worked example | HdrHistogram documentation (see the code-reviewer log) |
| `std::inplace_vector` | "C++26 draft" now adds: among released libraries, libstdc++ 16 only | cppreference compiler support table for C++26; `<inplace_vector>` not found with Clang 23.1 `-stdlib=libc++`, compiles with GCC 16.2 `-std=c++26` |

Compile results: 5 C++ blocks, 17 builds (3 compilers, plus the ThreadSanitizer build of the ring
on GCC and Clang), 17 executed, 0 failures.

### references/interview-patterns.md (claim-by-claim pass)

Round 2 already matched every complexity and library statement of Part 2 to a source or a run. This
round closes what it listed as "not individually sourced" (table above) and adds, from the book
checklist:

| Added | Statements and sources |
|---|---|
| Pattern 19, "Choosing a Sort" | `std::sort` O(n log n) comparisons, equivalent elements not kept in order; `std::stable_sort` O(n log n) with extra memory, O(n log² n) without; `std::partial_sort` about n log k; `std::nth_element` O(n) on average; `std::make_heap` at most 3n comparisons (cppreference pages of each algorithm). Lower bound for compare-based sorting, and insertion sort's exchanges equal to the number of inversions (https://algs4.cs.princeton.edu/22mergesort/ , https://algs4.cs.princeton.edu/21elementary/ ). Counting and radix sort costs follow from the passes they make. The idioms (comparator on `std::tie`, `stable_sort`, `partial_sort`, an LSD radix sort on 32-bit keys) were compiled and run on the three compilers |
| Pattern 20, "Ordered, Hashed and On-Disk Lookup" | Standard containers' guarantees (cppreference, as in `cpp-performance.md`); B-tree height as arithmetic on the fan-out; the LSM-tree's deferring and batching of index changes from a memory component into disk components, suited to insert-heavy workloads (abstract of "The Log-Structured Merge-Tree (LSM-Tree)", Acta Informatica 1996, https://www.cs.umb.edu/~poneil/lsmtree.pdf ) |

`SKILL.md` now says the catalog has 20 patterns.

Book errors noticed: none carried over. The book predates C++11 and the standard library's current
guarantees, so nothing about library behaviour was taken from it; it supplied the list of topics.

### SKILL.md

| Was | Now |
|---|---|
| Two references to `references/big-tech-bar.md` | `references/answer-expectations.md` |
| "which one to write in a 45-minute interview ... knowing the difference is what senior means" | "which one to write under a time limit and which one to ship ... the answer should say why" |
| Performance-depth paragraph | Names what the reference now contains, adds latency as percentiles, says that the file has no table of nanosecond costs and why, and points to `.claude/skills/code-reviewer-cpp/references/hot-path-review.md` for reviewing a change on a latency-critical path |
| Reference list | Updated descriptions; "20 patterns"; `NOTICE.md` listed |

### State after round 3

Files: `SKILL.md`, `NOTICE.md` (new), `references/answer-expectations.md` (renamed from
`big-tech-bar.md`, edited), `references/cpp-performance.md`, `references/interview-patterns.md`.

Compiled in this round: 5 blocks of `cpp-performance.md` (17 builds, 17 runs) and one scratch
program for the pattern 19 idioms (3 builds, 3 runs); 0 failures.

Open items: none. Nothing is marked unconfirmed. One name is given without a property because its
paper could not be read as text (Misra–Gries); the file claims nothing about it.

## Final revision (2026-11-30)

Second, independent pass over every file of the skill (`SKILL.md`, `NOTICE.md`, the three
references), read in full.

### Changes

| File | Was | Now | Source |
|---|---|---|---|
| `references/cpp-performance.md`, open-addressing example | `insert` tested the load-factor limit before looking for the key, so updating a key already stored failed once the table was at its limit (the comment promised failure only "when the table is full") | the probe runs first: a stored key is updated in place at any load; only a new key is refused at the 3/4 limit; `main` now also checks an update at the limit | defect found by reading; compiled and run (below) |
| `references/cpp-performance.md` | "`boost::unordered_flat_map` (Boost 1.81 and later) ... `boost::unordered_node_map` is the open-addressing variant" (the version could be read as 1.81 for both) | `boost::unordered_node_map` (Boost 1.82 and later); release notes added to the sources | Boost 1.82 release notes ("Added node-based, open-addressing containers boost::unordered_node_map and boost::unordered_node_set") |

### Re-verified and found correct (in bulk)

- `fetch_add(1)` with the result unused compiles to `lock add` (GCC 16.2) and `lock inc`
  (Clang 23.1) at `-O2` (generated code inspected on Compiler Explorer).
- Library support for `<flat_map>` (libstdc++ 15, libc++ 20, MSVC 19.51) against the cppreference
  C++23 table, consistent with `SKILL.md` and `code-reviewer-cpp`.
- The standard's complexity statements quoted in `answer-expectations.md` and
  `interview-patterns.md` (`nth_element` linear on average with no worst-case bound for the
  non-policy overloads, `stable_sort`, `partial_sort`, `make_heap`, `lower_bound`), the MSVC 1 MB
  default stack, Little's paper (Operations Research 9(3), 1961), the HyperLogLog standard error and
  the Bloom-filter formula.
- No `assert` with a side effect, no conflict marker, no repeated paragraph.

### Compiled on 2026-11-30 (Compiler Explorer)

| Block | GCC 16.2 | Clang 23.1 | MSVC 19.51 |
|---|---|---|---|
| `cpp-performance.md`, all 5 blocks (the `<flat_map>` one as C++23) | compiled and ran, exit 0 | compiled and ran, exit 0 | compiled |
| open-addressing table (changed), with `-fsanitize=address,undefined -fno-sanitize-recover=all` | ran clean | ran clean | |
| SPSC ring under `-fsanitize=thread` | clean | clean | |

Not settled here: nothing.
