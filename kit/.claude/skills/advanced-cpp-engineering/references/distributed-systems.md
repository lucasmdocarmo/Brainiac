# Distributed Systems for C++ Architects

Distribution begins the moment state or calls cross a process boundary. Everything here is about
making that crossing correct first, fast second - and about the C++-specific edges (serialization
cost, version skew of compiled binaries, loss of LTO across the wire).

This file is design guidance; the named results (CAP, PACELC, Raft, sagas, fencing tokens) are
summarized, not derived. Each was checked against the publication listed under "Sources" at the
end; read it before relying on a detail.

## The non-negotiable facts (teach these until reflexive)

1. **Networks partition; you choose C or A when they do (CAP), and latency vs consistency when
   they don't (PACELC).** Every replicated design states its choice explicitly. "We'll have both"
   means the choice will be made by an outage.
2. **Retries cannot give exactly-once delivery.** A sender that times out cannot tell a lost
   request from a lost reply, so retrying may duplicate. Exactly-once *effect* is built:
   idempotency keys, dedup tables in the same transaction as the effect, upserts, transactional
   outbox on the producer side. What a broker calls exactly-once (Kafka: an idempotent producer
   plus transactions) is processing "once and only once" inside that system; its documentation
   says other destinations "generally" have to cooperate.
3. **There is no "now" across machines.** Wall clocks skew; ordering comes from Lamport/vector
   clocks, sequence numbers from a single writer, or bounded-uncertainty clocks if the
   infrastructure provides them (Spanner's TrueTime returns an interval and commits wait out the
   uncertainty). Any design comparing timestamps from two machines for
   correctness is a finding.
4. **Failure detection is a timeout, i.e., a guess.** A "dead" node may be slow and still writing.
   Fencing tokens (a number that increases with every grant, checked by the resource, which
   rejects a write carrying an older token) are what make leader change safe; a lease without
   fencing does not protect against a holder that paused and still believes it holds the lease.

## Consistency & replication decision table

| Need | Mechanism | Cost |
|---|---|---|
| Linearizable small state (config, leader, locks) | Consensus - Raft (understand: leader election, log replication, commit index, joint consensus for membership) | Majority quorum on every write; in the normal case "a single round of RPCs to a majority of the cluster"; availability lost when majority lost |
| Read-heavy scale with staleness tolerance | Leader + async followers; read-your-writes via session stickiness or min-LSN reads | Replication lag is a product feature now - surface it |
| Write scale beyond one node | Sharding by key (consistent hashing for elastic membership, range for scans) | Cross-shard transactions become sagas or 2PC; rebalancing story required on day one |
| Multi-writer availability (AP) | CRDTs (replicas converge without coordination) or last-writer-wins with vector-clock conflict detection | Semantics work moves into merge functions; LWW orders operations "at the cost of losing concurrent updates" - say so |
| Cross-service invariants | Saga: sequence of local transactions, each with a compensating transaction, or 2PC where a coordinator is acceptable | A saga gives up isolation: other transactions see its intermediate states, and a compensation undoes only semantically. 2PC blocks if the coordinator fails after the participants prepared |

## RPC and service contracts (the C++ edge)

- gRPC as the default inter-service protocol: HTTP/2, streaming in both directions, deadlines,
  generated C++ stubs. Architecture rules regardless of framework:
  **deadlines propagate** (every call carries the remaining budget; a call without a deadline is
  an unbounded resource hold; gRPC C++ propagates a deadline to child calls only when that is
  enabled explicitly, while Java and Go do it by default), **retries only on idempotent methods,
  with jittered backoff and a retry budget** (gRPC configures retries per method in the service
  config, applies jitter to the backoff, and has retry throttling; the Google SRE book describes a
  per-request budget of three attempts and a per-client budget of 10% of requests), **hedging
  only with idempotency** (gRPC's hedging policy is meant for methods that are safe to execute
  more than once; a method has a retry policy or a hedging policy, not both).
- Version skew is the steady state: old and new binaries always coexist during deploys. Wire
  contracts evolve additively (new optional fields; never renumber or reuse proto field numbers,
  and `reserved` the numbers and names of deleted fields); consumers tolerate unknown fields
  (proto3 parsers preserve them since protobuf 3.5); contract tests pin both directions.
- **Serialization selection** (this is on the latency budget line):

| Format | Property | Choose when |
|---|---|---|
| protobuf | Compact, evolvable, parse-to-object | Default; evolvability dominates |
| flatbuffers / Cap'n Proto | Zero-copy read in place | Deserialization on the hot path; large messages read partially |
| SBE (Simple Binary Encoding, a FIX Trading Community standard) | Fixed-layout, fields read in place at offsets given by the schema | Market-data and order paths where decoding is on the latency budget |
| JSON | Human-readable; text parsing on every message | Edges with browsers/humans; never service-to-service hot paths |

- Bound everything at the edge: message sizes, in-flight requests (admission control), connection
  counts. A C++ service without admission control converts overload into OOM or tail collapse.

## Resiliency mechanics (the reach order)

Timeout (every call, always) → retry with randomized exponential backoff (idempotent only,
budgeted) → circuit breaker (closed, open, half-open: stop calling the dead dependency and probe
it) → bulkhead (per-dependency
pools/queues so one dependency's failure can't drain shared resources) → graceful degradation
(the designed cheaper answer) → load shedding (reject early, cheaply, at admission). For each
dependency in a design, answer: *when it fails, what else fails, and who decided that?*

## Observability as architecture

Trace context propagated on every hop (the W3C Trace Context `traceparent` header; the
OpenTelemetry C++ SDK lists traces, metrics and logs as stable), RED metrics per service (rate,
errors, duration) and USE per resource (utilization, saturation, errors), histogram latencies,
structured logs with request ids off the hot path (async ring → drain thread). Without traces,
a failure that crosses services cannot be followed.

## Sources

- CAP: S. Gilbert and N. Lynch, "Brewer's Conjecture and the Feasibility of Consistent, Available,
  Partition-Tolerant Web Services", 2002 (consistency there means linearizability); E. Brewer,
  "CAP Twelve Years Later", 2012. PACELC: D. Abadi, "Consistency Tradeoffs in Modern Distributed
  Database System Design", IEEE Computer, 2012.
- Raft: D. Ongaro and J. Ousterhout, "In Search of an Understandable Consensus Algorithm".
- Fencing tokens: M. Kleppmann, "How to do distributed locking", 2016. TrueTime: J. Corbett et
  al., "Spanner: Google's Globally-Distributed Database", OSDI 2012.
- Clocks: L. Lamport, "Time, Clocks, and the Ordering of Events in a Distributed System", 1978;
  F. Mattern, "Virtual Time and Global States of Distributed Systems", 1988.
- CRDTs: M. Shapiro, N. Preguiça, C. Baquero and M. Zawirski, "A comprehensive study of
  Convergent and Commutative Replicated Data Types", INRIA RR-7687, 2011.
- Sagas: H. Garcia-Molina and K. Salem, "Sagas", SIGMOD 1987. 2PC blocking: J. Gray and
  L. Lamport, "Consensus on Transaction Commit", 2004. Session guarantees (read your writes):
  D. Terry et al., "Session Guarantees for Weakly Consistent Replicated Data", 1994.
- gRPC guides "Deadlines", "Retry" and "Request Hedging" at grpc.io, and gRFC A6 (client
  retries). Protocol Buffers language guide at protobuf.dev. FlatBuffers (flatbuffers.dev),
  Cap'n Proto (capnproto.org), SBE (fixtrading.org/standards/sbe).
- Overload and retries: "Site Reliability Engineering" (Google), chapters "Handling Overload" and
  "Addressing Cascading Failures". Circuit breaker: M. Fowler, "CircuitBreaker". Transactional
  outbox and idempotent consumer: C. Richardson, microservices.io. Kafka design documentation,
  "Message Delivery Semantics".
- W3C Trace Context (Recommendation, 2021); OpenTelemetry C++ documentation; T. Wilkie, "The RED
  Method"; B. Gregg, "The USE Method".

## Distributed-C++ review checklist

- CAP/PACELC choice stated per replicated component? Staleness surfaced where reads are stale?
- Every cross-process effect idempotent or deduped? Outbox on every state+event producer?
- Deadlines propagated? Retry budget and jitter? Circuit breakers on every dependency?
- Fencing on every lease/leader assumption? Any wall-clock comparison for correctness?
- Serialization priced on the budget? Version-skew story (additive evolution, contract tests)?
- Admission control and bounded queues at the edge? Blast radius per dependency drawn?
