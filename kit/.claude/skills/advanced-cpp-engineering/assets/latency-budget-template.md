# Latency Budget: <system / path name>

Fill this before optimizing anything. A path with no budget is not a performance problem yet - it
is a requirements gap, and that is the first finding.

## 1. The requirement

- **Path**: from <event that starts the clock> to <event that stops it>.
- **Target**: p50 ___ , p99 ___ , p99.9 ___ , max ___ (state which percentile is contractual).
- **Load at which the target holds**: ___ ops/s sustained, ___ ops/s burst, burst duration ___ .
- **What happens when the target is missed**: (money lost / order rejected / user churn / SLO
  burn). If nobody can answer this, the budget is decorative.

## 2. Hop allocation

Every hop has exactly one owner. Slack is a line item, not a leftover.

| # | Hop | Owner | Budget | Measured p50 | Measured p99 | Mechanism that sets the cost |
|---|-----|-------|--------|--------------|--------------|------------------------------|
| 1 |     |       |        |              |              |                              |
| 2 |     |       |        |              |              |                              |
| 3 |     |       |        |              |              |                              |
| 4 |     |       |        |              |              |                              |
|   | **slack** | — |        | —            | —            | headroom for load growth and jitter |
|   | **total** |   |        |              |              |                              |

Rule: p99(total) ≠ Σ p99(hop). Measure end to end as well as per hop, and reconcile the gap - the
gap is usually queueing between hops.

## 3. Load and capacity arithmetic

- Arrival rate λ = ___ ops/s. Service time S = ___ . Utilization ρ = λS/servers = ___ .
- At the stated ρ, M/M/1 wait ≈ S·ρ/(1−ρ) = ___ . The mean number in the system, ρ/(1−ρ), is 2.3
  at ρ = 0.7, 4 at 0.8 and 9 at 0.9: if the wait at your ρ already uses the budget, the tail is a
  capacity problem and micro-optimization will not fix it. There is no universally safe ρ.
- Little's Law: in-flight concurrency = λ × T = ___ . This number sizes pools, queues, and
  connection counts.
- Fan-out: request touches ___ backends; P(all under budget) = p^n = ___ . State the hedging or
  fan-out-reduction plan if this is below the target percentile.

## 4. Hot-path discipline (check each, or record the exception)

- [ ] No allocation after init on this path (verified by a counting allocator in test, not by
      reading).
- [ ] No locks, or one bounded try-lock with a named fallback.
- [ ] No syscalls (logging goes to a lock-free ring drained off-path).
- [ ] No exceptions thrown on the success path.
- [ ] No `shared_ptr` copies; destruction thread of every object on this path is named.
- [ ] Data resident: pre-touched, `mlockall` where jitter matters, huge pages for large working
      sets.
- [ ] Threads pinned; interrupts steered away from the hot cores if the target is sub-µs.

## 5. Jitter sources considered

| Source | Present? | Mitigation chosen | Residual risk |
|---|---|---|---|
| Scheduler preemption | | | |
| Page faults / THP compaction | | | |
| Allocator slow path | | | |
| Interrupts / IRQ affinity | | | |
| Logging or tracing on-path | | | |
| Lock convoy | | | |
| Neighbour process (co-tenancy) | | | |

## 6. Measurement method

- Instrument: HDR histogram per hop, exported at ___ interval. Averages are not accepted as
  evidence.
- Clock: `CLOCK_MONOTONIC_RAW` or RDTSC with `constant_tsc`/`nonstop_tsc` verified.
- Load generation: constant-rate, open-loop. Confirm the harness does not suffer coordinated
  omission (a closed-loop generator that waits for a response under-reports the tail).
- Regression gate: benchmark in CI with fixed CPU governor; threshold ___ % on p99; owner ___ .

## 7. Verdict

- **Budget met / not met**: ___
- **Dominant cost**: ___ (hop, mechanism, and the counter that proves it)
- **Next lever, with expected gain and cost**: ___
- **What breaks at 10× load**: ___
