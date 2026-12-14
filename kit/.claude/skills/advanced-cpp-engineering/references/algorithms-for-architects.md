# Algorithms for Architects (the ones that change designs)

Not an interview catalog (leetcode-session-format.md owns that mode). These are the algorithms
whose existence changes *which architecture is feasible* - the difference between "we need a
bigger cluster" and "we need a Bloom filter." Implementing the classic algorithms and data structures
in C++ is covered by `.claude/skills/principal-dsa-cpp/SKILL.md` and `.claude/skills/cpp-stl/SKILL.md`.

## Placement & balancing

- **Consistent hashing (+ virtual nodes)**: shard/cache placement where membership changes; only
  about K/N keys move on resize (K keys, N nodes) vs rehash-everything. Virtual nodes (on the
  order of a hundred per server is a common choice) smooth load and heterogeneity. Jump/rendezvous hashing when a simpler, table-free mapping fits. The enabling
  fact behind elastic caches and partitioned stores.
- **Power-of-two-choices**: sample two servers, pick the less loaded - maximum load drops from
  about ln n / ln ln n to about ln ln n / ln 2 (n items into n bins, Azar et al.; Mitzenmacher),
  no global state. The default LB algorithm answer; beats "least connections
  from a stale table."
- **Weighted fair queueing / DRR** when tenants must share a resource proportionally - the
  algorithmic core of QoS and multi-tenant isolation.

## Admission, rate, and overload

- **Token bucket** (rate + burst; the API rate-limiter default; O(1) per request, refill by
  timestamp arithmetic - no timer threads) vs **leaky bucket** (smoothing to a constant drain).
  Distributed limiting: local buckets + async budget sync beats a synchronous central counter
  (which becomes the outage).
- **Sliding-window counters** for accuracy at window edges; fixed windows for cheapness.
- **CoDel/adaptive shedding** thinking for queues: drop by *time in queue*, not queue length -
  converts overload into bounded latency instead of stale work.

## Probabilistic structures (trade certainty for orders of magnitude)

| Structure | Question answered | Cost profile | Architecture unlock |
|---|---|---|---|
| Bloom filter | "definitely not present?" | m bits, n keys, k hashes; FP rate ≈ (1−e^{−kn/m})^k, minimized at k = (m/n) ln 2; about 9.6 bits/key and k = 7 for 1% | Skip disk/network on misses: LSM point reads, cache-penetration guard, dedup pre-check |
| Counting/blocked Bloom, cuckoo filter | same + deletes / cache-friendlier | slightly more | Same, with churn |
| Count-Min Sketch | approximate frequencies | KB-MB fixed | Heavy hitters, W-TinyLFU admission, abuse detection |
| HyperLogLog | distinct count | ~1.5 KB for a typical error of 2% at cardinalities beyond 10^9 (Flajolet et al., 2007) | Cardinality dashboards, JOIN-free uniques |
| t-digest / HDR histogram | quantiles (p99!) over streams | KBs | Latency SLO monitoring that merges across shards |
| Reservoir sampling | uniform sample of a stream | O(k) memory | Debug/analytics sampling without storing the stream |

Teach the shared move: when the exact answer needs O(n) memory or a global pass, a sketch answers
approximately in O(1)-ish memory with a provable error - and the error bound goes in the design
doc.

## Caching algorithms (the design decisions inside "add a cache")

- Eviction: LRU (hash + intrusive list, O(1)) is the baseline; **W-TinyLFU** (CMS-based admission
  in front of segmented LRU, with a small LRU window ahead of it; the policy of the Caffeine
  cache) gives high hit rates under scans; LFU where
  frequency truly dominates. Scan resistance is the property to ask about, not the acronym.
- Stampede control: single-flight (one loader per key, others wait), TTL jitter, early
  probabilistic refresh. A cache without stampede control is a thundering-herd amplifier in front
  of your database.
- Invalidation is the architecture problem: TTL (bounded staleness, simple) vs event-driven
  (precise, needs the outbox/CDC pipeline) - choose per data class and write it down.
- Negative caching (cache the miss) against penetration; Bloom filter in front against
  nonexistent-key floods.

## Ordering, time, and ids

- Lamport clocks (happens-before, cheap) vs vector clocks (detect concurrency, O(nodes)) - what
  "ordered" can even mean without a single writer.
- Snowflake-style ids: timestamp | node | sequence (Twitter's original layout: 41 bits of
  milliseconds, 10 bits of machine id, 12 bits of sequence, kept under 64 bits) - sortable,
  coordination-free; the answer to
  "UUIDv4 shredded my B-tree locality" (random keys = random page writes).
- Sequence numbers from a single writer per shard: the cheap total order that makes replay,
  dedup, and gap detection trivial - design for single-writer streams wherever possible.

## Search & selection at design scale

- Complexity thresholds that flip designs: at n = 10^5 an O(n²) pass is 10^10 steps, which is
  seconds of CPU at best (compaction, dedup, matching - needs sort/hash); whether per-request
  O(log n) against O(1) matters is a measurement against the latency budget - don't let
  asymptotics justify complexity the constants don't.
- External/merge patterns: data > RAM ⇒ run generation + k-way merge (sort), partitioned hashing
  (join/group-by) - the same two moves underlie databases and batch pipelines.
- Top-K over streams: a size-K heap, or a counter-based summary when memory must be bounded
  regardless of the number of distinct keys: Space-Saving (Metwally, Agrawal and El Abbadi, 2005;
  frequent and top-k elements with error guarantees) or Misra-Gries (1982; the values occurring
  more than n/k times).
- Nearest-neighbor: an exact search compares the query with every vector. HNSW (Malkov and
  Yashunin: a multi-layer graph, approximate, with logarithmic scaling of search) and IVF (an
  inverted file over a partition of the space; a query probes a few cells) change what
  "similarity search" costs -
  selection between them is a recall/latency/memory triangle; pick on the triangle, then read the
  library's own docs for internals.

## Using this file

In a design, an algorithm earns its place with a sentence of arithmetic: "Bloom @ 1% FP over 1B
keys = 1.2 GB RAM, saves ~99% of miss I/O at 200k lookups/s = X fewer disks." Require that
sentence - from yourself and from reviewed designs. An algorithm named without its numbers is
decoration.
