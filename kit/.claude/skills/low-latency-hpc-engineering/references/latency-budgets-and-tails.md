# Latency Budgets and Tail Behaviour

The tail is not the mean with bad luck. It has its own causes, its own mathematics, and its own
fixes. This file is the theory behind every p99 conversation.

## Contents

1. Little's law and the two questions it answers
2. Utilization is the tail
3. Variability: why M/G/1 matters more than M/M/1
4. The tail-at-scale multiplication
5. Building a latency budget
6. Techniques that actually reduce tails
7. Load shedding and admission control
8. Percentile arithmetic that people get wrong
9. Measuring the tail honestly
10. Worked example

---

## 1. Little's law

```
   L = λ · W          L = items in system, λ = arrival rate, W = time in system
```

Trivial to state, and it answers two questions that come up constantly:

- **How much concurrency do I need?** A service handling λ = 50,000 req/s with W = 2 ms must have
  L = 100 requests in flight. If the thread pool has 32 threads and each holds a request for its
  whole life, the system cannot exceed 16,000 req/s no matter how fast the code is.
- **How deep is my queue really?** Measured L and λ give W without instrumenting latency at all -
  useful when the only available metrics are queue depth and throughput.

Apply it per stage, not just end to end. The stage where required concurrency exceeds available
concurrency is the bottleneck, and it is usually not the one people suspect.

## 2. Utilization is the tail

For a single server with Poisson arrivals and exponentially distributed service times (M/M/1), mean
waiting time in the queue is:

```
   W_queue = S · ρ/(1-ρ)          S = mean service time, ρ = λ·S = utilization

   ρ = 0.5  →  wait = 1.0 × service time
   ρ = 0.8  →  wait = 4.0 ×
   ρ = 0.9  →  wait = 9.0 ×
   ρ = 0.95 →  wait = 19.0 ×
   ρ = 0.99 →  wait = 99.0 ×
```

```
  latency
     ▲                            ┃
     │                          ┃
     │                       ┃            ← the knee is not a cliff you can optimize away;
     │                   ┃                  it is the shape of queueing itself
     │        ┈┈┈┈┈┈┈┈
     └──────────────────────────►  ρ
       0.5    0.7   0.85  0.95
```

The operational consequence, and the one to state whenever someone asks to optimize a system running
hot: **above ρ ≈ 0.8, latency is a capacity decision, not a code decision.** An implementation with
1.2x the throughput moves ρ from 0.95 to 0.79 and cuts mean time in system by about 5x
(S/(1-ρ): 20 S before, 0.83 S / 0.21 = 4.0 S after) - which is why the code change appears
heroic. The same change at ρ = 0.4 takes it from 1.67 S to 1.25 S.

This is also why *every* core being busy is not the goal for a latency-sensitive service, and why
Kubernetes CPU limits that pin a pod at its quota ceiling produce exactly this curve inside the
cgroup.

## 3. Variability: M/G/1 and why service-time spread dominates

With general (non-exponential) service times, the Pollaczek-Khinchine formula gives:

```
   W_queue = (ρ / (1-ρ)) · (1 + C²ᵥ)/2 · E[S]

   C²ᵥ = squared coefficient of variation of service time = (σ/µ)²
```

Read that middle factor carefully: **service-time variability multiplies the queueing delay just
as utilization does.** Two systems with the same mean service time but C²ᵥ of 0.5 and 5.0 have
mean queue waits differing by 4x at the same load ((1 + 5)/2 against (1 + 0.5)/2). With C²ᵥ = 1
(exponential service) the formula reduces to the M/M/1 result above.

This is the mathematical justification for a large family of engineering practices that otherwise
look like fussiness:

- Bounded, predictable work per request (no unbounded loops over user data, paginate everything).
- Separating heterogeneous work into separate queues/pools, so a rare 100 ms request does not sit in
  front of a thousand 200 µs requests (head-of-line blocking).
- Removing GC pauses, allocator slow paths, page faults, and JIT compilation from the steady state.
- Bounded retries: a retry storm multiplies both λ and C²ᵥ.

## 4. The tail-at-scale multiplication

When a request fans out to N independent servers and waits for all of them:

```
   P(request is slow) = 1 - (1 - p)^N

   With p = 1% chance a server exceeds 10 ms:
     N = 1    →  1% of requests are slow
     N = 10   →  9.6%
     N = 100  →  63%
     N = 1000 →  99.996%

   ⇒ At fan-out 100, more than half of user requests wait for at least one server that is
     slower than its own p99.
```

This is the arithmetic of Dean and Barroso's "The Tail at Scale" (Communications of the ACM,
2013); it assumes the servers are slow independently. It has a direct HPC analogue: a
collective across P ranks waits for the slowest, so per-node OS jitter that is invisible at P = 4
dominates at P = 4096. The same arithmetic, two different communities.

Two corollaries:

- **Component p99 targets must be far tighter than the end-to-end p99 target** when fan-out is
  involved. Compute the requirement rather than inheriting the number.
- **Reducing p99.9 on a component is worth more than reducing its median**, which inverts the usual
  optimization instinct.

## 5. Building a latency budget

Use `assets/latency-budget-template.md`. The method:

```
1. Start from the user-visible target and the percentile it applies to (p99 of 25 ms, not "fast").
2. Decompose into stages that can be measured independently.
3. Assign each stage a p99 budget. Means add across stages; percentiles do not (§8). Two
   facts bound the plan: the end-to-end p99 is never below the largest stage p99 (every stage
   time is non-negative, so each request takes at least as long as its slowest stage), so a
   stage budget above the target is already a breach; and the end-to-end p99 can exceed the sum
   of the stage p99s. Plan with stage budgets whose sum is below the target, then measure the
   end-to-end p99: that measurement, not the arithmetic, decides whether the budget holds.
4. Reserve 20-30% headroom for queueing, retries, and load growth. A budget with no headroom
   is already violated at 80% utilization.
5. Attach an owner and an alert to each stage budget.
```

```
Example: 25 ms p99 end-to-end
  ingress + TLS         1.0 ms   (p99)
  auth (cached)         0.5 ms
  fan-out to 20 shards 12.0 ms   ← dominated by slowest shard: shard p99.95 must be < 12 ms
  merge + rank          3.0 ms
  serialization         1.5 ms
  ─────────────────────────────
  sum                  18.0 ms
  headroom              7.0 ms   (28%)
```

The fan-out line is where budgets usually fail: budgeting the shard at "12 ms p99" gives 20 shards a
combined slow-probability of 18% (1 - 0.99^20), not 1%. For the fan-out stage to be slow at most 1%
of the time, each shard may be slow with probability 1 - 0.99^(1/20) = 0.0005: the shard
requirement is a **p99.95**, and that must be written down explicitly. (A shard p99.9 would give
2%.)

## 6. Techniques that actually reduce tails

Ordered by typical effectiveness per unit of effort:

1. **Remove the pause sources.** cgroup throttling, page faults, THP compaction, allocator trims,
   GC, JIT, log flushes, TLB shootdowns. See `os-and-kernel-tuning.md` §1. This is almost always
   where the largest gain is.
2. **Reduce utilization** (add capacity, shed load, or make the code faster - all three move ρ).
3. **Reduce service-time variability** (§3): bound the work, split heterogeneous queues, precompute.
4. **Hedged requests**: send a duplicate to a second replica after a delay set at the p95, cancel the
   loser. By construction this adds about 5% extra requests; the gain at the tail has to be
   measured. Requires idempotent or
   cancellable operations, and a cap so it cannot amplify under overload.
5. **Tied requests**: enqueue on two replicas, each cancels the other's copy when it starts. Lower
   overhead than hedging, needs cross-replica messaging.
6. **Micro-partitioning + selective replication**: many small shards allow the system to move load
   off a slow node quickly, instead of waiting for a rebalance of large partitions.
7. **Request reordering / SJF-style scheduling**: serving short requests first reduces mean waiting
   time but starves long ones; only with an aging policy.
8. **Isolation**: dedicated cores/pools for latency-critical work, background work fenced into its
   own cgroup with a hard cap.
9. **Backpressure everywhere**: bounded queues at every stage, with the bound derived from the
   latency budget (`queue_depth ≤ target_wait × service_rate`), not chosen for convenience.

Deliberately *not* on this list: adding threads (usually raises variability), increasing buffer sizes
(hides backpressure and converts a fast failure into a slow one), and micro-optimizing the median
path.

## 7. Load shedding and admission control

A system that accepts more work than it can serve converts a capacity problem into a total outage.
Design the failure explicitly:

```
Admission control patterns, from simplest to best:
  fixed concurrency limit       bounded in-flight requests; reject beyond it
  queue-depth threshold          reject when the queue exceeds a depth derived from the budget
  latency-based (adaptive)       track a moving p50/p99 and shed when it exceeds a multiple
  CoDel-style                    drop from the HEAD of the queue when sojourn time stays high —
                                 old requests have already lost their value; serving them is waste
  priority-aware shedding        shed by request class so critical traffic survives
```

Three rules with teeth:

- **Reject fast.** A rejection that takes as long as a success provides no relief.
- **Drop the oldest, not the newest.** A request that has been queued past its deadline is dead
  weight; serving it delays live ones. This is the core CoDel insight applied to RPC.
- **Client-side must cooperate**: exponential backoff *with jitter*, a circuit breaker, and a
  retry budget (e.g. retries ≤ 10% of requests). Without these, shedding triggers a retry storm and
  makes the overload worse.

## 8. Percentile arithmetic that people get wrong

- **Percentiles do not average.** The p99 of a fleet is not the mean of per-host p99s. Merge
  histograms (HdrHistogram merges correctly), never averages of quantiles.
- **Percentiles do not add across stages.** p99(A) + p99(B) ≠ p99(A+B) in general. For stages in
  sequence, the end-to-end p99 is at least the largest stage p99, because A + B ≥ A on every
  request. It equals the sum of the stage p99s when the stages are slow together (a shared
  bottleneck: the same requests are slow in every stage). For independent stages it is often
  below that sum, but it can also be above it: if each of two stages takes no time except for a
  0.6% chance of a long delay, each stage's p99 is zero, yet 1 - 0.994² = 1.2% of requests meet a
  delay, so the end-to-end p99 is the long delay. Measure end-to-end.
- **A p99 over a 5-minute window hides a 3-second outage.** Use shorter windows for alerting, or
  alert on the maximum and on error-budget burn rate.
- **p99 of a low-traffic endpoint is noise.** At 100 requests per window, the nearest-rank p99 is
  the second-slowest sample. Report a count alongside every percentile.
- **Averaging over heterogeneous request types** produces a number that describes no actual request.
  Break down by endpoint, by payload class, by tenant.

## 9. Measuring the tail honestly

The requirements, all of which are violated routinely:

```
[ ] Open-loop load generation (no coordinated omission — see benchmarking-and-statistics.md §4)
[ ] Latency measured from intended send time, at the client, including queueing
[ ] Histograms with adequate resolution, merged not averaged
[ ] Percentiles reported with the sample count and window: p50, p99, p99.9, p99.99 and the maximum
    (about ten samples lie beyond p99.99 in 100,000, so a short run cannot support that figure)
[ ] Load at the intended production ρ, not at whatever the harness produced
[ ] Steady state reached (warm caches, warm JIT, warm connection pools) and stated
[ ] Multiple runs; the tail metric has high variance and one run proves nothing
[ ] Background activity present (compaction, backups, deploys) — production is not quiescent
```

The last one is worth insisting on: a p999 measured on an idle cluster is not the p999 the users
will see, because the events that produce p999 (compaction, GC, rebalancing, a neighbour's batch
job) are exactly what a clean benchmark environment removes.

## 10. Worked example

```
Service: 40,000 req/s, 16 cores available, target p99 = 5 ms.

Step 1 — capacity from Little's law and service time
   Measured mean service time S = 250 µs of CPU per request.
   Required capacity = 40,000 × 250 µs = 10 core-seconds per second = 10 cores.
   ρ = 10/16 = 0.625.

Step 2 — queueing contribution
   Model each core as its own single-server queue (requests are spread evenly, no shared
   queue). This is the pessimistic case: one shared queue in front of 16 cores (M/M/c) waits
   less. With C²ᵥ ≈ 1 (exponential-ish service):
   W_queue ≈ S · ρ/(1-ρ) = 250 µs × 1.67 = 417 µs mean.
   Mean total ≈ 667 µs. Comfortable against a 5 ms p99 target — IF variability is controlled.

Step 3 — where the p99 actually comes from
   Measured C²ᵥ = 6.0 (a few requests do 20x the work of the median).
   W_queue ≈ 250 µs × 1.67 × (1+6)/2 = 1.46 ms mean, and the tail is far worse.
   ⇒ The tail is a VARIABILITY problem, not a capacity problem.
   Fix: split the heavy request class into its own pool. Two queues, each with low C²ᵥ,
   beat one queue with mixed work at identical total capacity.

Step 4 — fan-out check
   Each request queries 12 shards and waits for all.
   For end-to-end p99 = 5 ms, per-shard slow-probability p must satisfy 1-(1-p)^12 ≤ 0.01
   ⇒ p ≤ 0.00084 ⇒ each shard needs its 5 ms bound at about p99.92, not p99.
     (p99.9 alone gives 1 - 0.999^12 = 1.2%.)

Step 5 — headroom and failure
   At ρ = 0.625, a single node loss among 4 raises ρ to 0.83, and ρ/(1-ρ) goes from 1.67 to
   5.0: the mean queue wait triples.
   Provision for N-1, and set the admission limit so that at ρ → 1 the system sheds
   rather than queues.
```

Every number above came from two measurements (S and C²ᵥ) and arithmetic. Do this before the
optimization work, because it decides whether the work should be optimization at all.
