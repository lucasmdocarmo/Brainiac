# Latency budget

A budget is a contract between an SLO and a set of components. Fill this in **before** optimizing.
A budget that is only written after the fact is a description, not a constraint.

Reference material: `references/latency-budgets-and-tails.md` (Little's law, the utilization curve,
Pollaczek-Khinchine, fan-out arithmetic). Compute the numbers with
`scripts/latency_stats.py`.

---

## 1. The objective

| Field | Value |
|---|---|
| Service / path name | |
| Objective percentile | p99 (state it explicitly; p99.9 and p50 are different products) |
| Objective value | ___ ms |
| Measured where | client-observed / load-balancer / service entry — say which |
| Offered load at objective | ___ req/s, peak ___ req/s |
| Window | rolling 5 min / 30 days |
| Consequence of breach | error budget burn / contractual penalty / user-visible timeout |

**The measurement point is part of the objective.** A p99 measured inside the process excludes
queueing at the accept backlog, which is usually where the tail lives.

---

## 2. Stage decomposition

One row per stage the request actually passes through. Concurrency is what the stage can serve in
parallel; it is what turns a service time into a queueing delay.

| # | Stage | Median | p99 | Concurrency | Notes / dependency |
|---|---|---|---|---|---|
| 1 | Ingress + TLS | | | | |
| 2 | Auth | | | | cacheable? |
| 3 | Application compute | | | | |
| 4 | Cache lookup | | | | hit rate ___% |
| 5 | Datastore | | | | on cache miss only |
| 6 | Downstream fan-out | | | | N = ___ parallel calls |
| 7 | Serialization + egress | | | | |
| | **Sum of medians** | | | | |
| | **Sum of p99s** | | | | not the end-to-end p99, which is at least the largest stage p99 and can exceed this sum: measure it (`references/latency-budgets-and-tails.md` §8) |
| | **Headroom** | | | | target ≥ 30% of the objective |

### Fan-out correction

If a stage issues N parallel calls and waits for all of them, the slowest dominates:

```
P(all N under the per-call p99) = 0.99^N

  N =   1   →  99.0% of requests clear it
  N =  10   →  90.4%
  N = 100   →  36.6%   ← most parent requests now wait for a call slower than its p99
```

With N = ___, the per-call percentile you must budget against is
p(1 − target_miss/N), **not** p99. State it here: ______.

---

## 3. Queueing allowance

Service time is not response time. At utilization ρ, waiting time inflates by roughly ρ/(1−ρ)
service times (M/M/1); with variable service times multiply by (1+C²ᵥ)/2.

| Field | Value |
|---|---|
| Stage under scrutiny | |
| Service time S | ___ ms |
| Arrival rate λ | ___ req/s |
| Servers c | |
| Utilization ρ = λS/c | |
| C²ᵥ (from `latency_stats.py`) | |
| Predicted wait W | ___ ms |
| Measured wait | ___ ms |

If predicted and measured disagree by more than ~2x, the arrival process is not what the model
assumes (bursty arrivals, coordinated clients, retry storms). Investigate before trusting the
budget.

**Capacity vs variability.** If ρ < 0.5 and the tail is still bad, adding servers will not fix it.
The problem is C²ᵥ — reduce variance (cap work per request, remove GC/compaction pauses, bound
retries) rather than buying hardware.

---

## 4. Jitter and interference allowance

Budget these explicitly; they are the difference between a benchmark and production. The
mitigations in the table change machine-wide settings: the person who owns the machine decides
and applies them (see `references/os-and-kernel-tuning.md`).

| Source | Allowance | Mitigation | Verified by |
|---|---|---|---|
| Scheduler preemption | ___ µs | `isolcpus`, `nohz_full`, SCHED_FIFO | `perf sched latency`, runqlat |
| cgroup CPU throttling | ___ µs | raise quota or remove it | `cpu.stat` → `nr_throttled` |
| Frequency / C-state transitions | ___ µs | limit idle states (`cpupower idle-set -D <µs>`), fixed governor | `turbostat` |
| Page faults / TLB shootdown | ___ µs | `MAP_POPULATE`, `mlock`, hugepages | `perf stat` page-faults |
| Allocator slow path | ___ µs | preallocate, arena, pool | heaptrack / dhat |
| GC or reclamation pause (Rust: `Drop` cascade; C++: destructor storm) | ___ µs | defer/batch frees off the hot path | |
| NIC interrupt coalescing | ___ µs | affinity + `ethtool -C` | |
| Neighbour noise (shared host) | ___ µs | isolation, dedicated node | |
| **Total jitter allowance** | | | |

Note: cgroup CPU throttling is a frequent cause of container tail latency that looks like an
application bug. Check `nr_throttled` before profiling anything.

---

## 5. Verdict

| Check | Result |
|---|---|
| Sum of stage medians + queueing + jitter ≤ objective? | |
| Headroom ≥ 30%? | |
| Which stage owns the largest share of the p99? | |
| Which stage owns the largest share of the *variance*? | |
| Is the binding constraint capacity or variability? | |
| What would have to be true for this budget to be wrong? | |

The last two rows are the ones worth arguing about. Everything above them is arithmetic.

---

## 6. Actions ranked by expected p99 reduction

| Action | Predicted Δp99 | Cost / risk | Owner |
|---|---|---|---|
| | | | |

Rank by predicted effect, then execute in that order and re-measure after each. A change whose
predicted effect does not materialize means the model of the bottleneck was wrong — return to §2
rather than stacking another change on top.
