# Domain 12 — Distributed Systems and Network Services

Read this for RPC service design, resilience, consensus, replication, and any question
about latency across a network boundary.

## The numbers that drive every design

The order of these costs is stable; the values are not. The figures below are the
well-known order-of-magnitude list from Jeff Dean's LADIS 2009 keynote ("Numbers
Everyone Should Know"): they describe 2009 datacenter hardware, name no machine, and
are quoted here to show the ratios. Storage and networks have changed most since
then, which is why no NVMe figure is given. Measure the values for the deployment in
question and write those into the design.

| Operation | Figure (Dean, 2009) | How to measure it today |
| --- | --- | --- |
| L1 cache reference | 0.5 ns | `perf stat -d`; the Intel manual figures in `low-latency-and-tail.md` |
| Main memory reference | 100 ns | The same, with a working set larger than the last-level cache |
| Send 2 KB over a 1 Gbps network | 20,000 ns (20 µs) | The RPC client's latency histogram against a no-op handler |
| Round trip within the same datacenter | 500,000 ns (0.5 ms) | The same histogram between two hosts; `ping` for the network alone |
| Disk seek (spinning disk) | 10,000,000 ns (10 ms) | Not applicable to flash; measure `fsync`/`fdatasync` on the actual device |
| Packet from California to the Netherlands and back | 150,000,000 ns (150 ms) | The histogram between the two regions; bounded below by distance |

A consensus round trip is at minimum one network RTT to a quorum, so a Raft commit
cannot be faster than the RTT inside the region, or between regions when the quorum
spans them. Any design that puts consensus in a per-request path has accepted that
floor. Naming this number early prevents most bad architecture decisions.

## Service skeleton

```rust
// A fragment (it runs inside an async fn that returns a Result).
// Cargo.toml: tonic = "0.14", tower = { version = "0.5", features = ["limit", "load-shed", "timeout"] },
//             tower-http = { version = "0.7", features = ["trace"] }, tokio = { version = "1", features = ["full"] }
// Not compiled as a whole for this page: tonic is not on the Rust Playground. The tower
// stack was compiled and run there (tower 0.5.3); every tonic call was checked against
// the tonic 0.14.9 documentation on docs.rs, and `TraceLayer::new_for_grpc` against
// tower-http 0.7.1.
// MyServer is the tonic-generated server type; state, addr and shutdown_signal() are the application's.

// Order is the design: a layer added first sees the request first.
let layers = tower::ServiceBuilder::new()
    .layer(tower_http::trace::TraceLayer::new_for_grpc())
    // Outside the limit, so a request that finds no free permit is rejected at once
    // instead of waiting for one.
    .load_shed()
    // The bound on in-flight work: this is the backpressure.
    .concurrency_limit(512)
    // On expiry the handler's future is dropped, which cancels it.
    .timeout(Duration::from_millis(250))
    .into_inner();

tonic::transport::Server::builder()
    // Small RPC frames must not wait for Nagle's algorithm to fill a segment.
    .tcp_nodelay(true)
    // HTTP/2 pings find peers that vanished without closing the connection.
    .http2_keepalive_interval(Some(Duration::from_secs(20)))
    .layer(layers)
    .add_service(MyServer::new(state))
    .serve_with_shutdown(addr, shutdown_signal())
    .await?;
```

The middleware goes through `Server::layer`, not around the service: `add_service` needs
a `NamedService` whose error type is `Infallible`, which a tower-wrapped service is not.
tonic's `Server` also has its own `timeout`, `load_shed(true)` (documented as rejecting
with `RESOURCE_EXHAUSTED`) and `concurrency_limit_per_connection`; check how a tower
layer's error reaches the client in a test before relying on its status code.

The ordering of that stack is the design: layers added first see the request first, so
`load_shed` outside `concurrency_limit` means excess requests are rejected immediately
instead of waiting for a permit. Reversed, callers wait at the limiter and nothing is
ever shed, because the service inside `load_shed` is always ready.

## Backpressure

Backpressure is the mechanism that keeps a queue bounded; without it, overload converts
into unbounded latency and then into memory exhaustion. The three legitimate responses to
saturation:

1. **Reject** (load shed) — return `RESOURCE_EXHAUSTED` immediately. Preserves latency
   for accepted work. Correct for latency-sensitive services.
2. **Block the producer** — a bounded channel that applies pressure upstream. Correct
   inside a pipeline where the producer can slow down.
3. **Drop oldest** — for streams where freshness beats completeness (market data,
   telemetry).

Silently queueing is not one of them. Any unbounded channel, unbounded thread pool, or
unbounded retry buffer is an incident waiting for a traffic spike.

## Timeouts, retries, hedging

- **Timeout budgets propagate.** A caller with a 250 ms budget that has spent 100 ms
  passes 150 ms downstream, in a deadline header. Fixed per-hop timeouts multiply into
  totals nobody predicted. This is "deadline propagation" in the Google SRE book
  ("Addressing Cascading Failures"). gRPC sends the deadline to the server as a timeout;
  passing it on to outgoing calls is automatic only in some gRPC implementations
  (grpc.io, "Deadlines"), so check what the Rust stack in use does and test it.
- **Retries need three guards**: a retry budget (a percentage of the request rate, not
  only a per-request count), jittered exponential backoff, and idempotency. Without the
  budget, retries amplify a partial outage into a full one. The SRE book ("Handling
  Overload") gives the arithmetic for its own system: three attempts per request alone
  let the load grow to almost 3 times, and adding a per-client budget that allows
  retries only while they are under 10% of requests brings that to about 1.1 times. It
  also says to always randomize the backoff.
- **Circuit breakers** stop calling a failing dependency so it can recover, and so the
  caller fails fast instead of holding resources: after a threshold of failures the
  breaker opens and calls return an error at once, until a trial call succeeds.
- **Hedging** targets p999 specifically: after p95 elapses, send a duplicate to another
  replica and take the first answer. Dean and Barroso ("The Tail at Scale", CACM 2013)
  describe this and put the extra load at about 5%, which is what a p95 threshold
  means. Reads only, unless writes are idempotent by key.

## Idempotency

Every write path that can be retried needs a client-supplied idempotency key and a
dedupe window on the server, or the operation must be naturally idempotent (set, not
increment). This is not optional in a system with retries — at-least-once delivery plus
a non-idempotent handler is exactly-wrong-once semantics. State the dedupe window and
what happens after it expires. For HTTP APIs the IETF draft "The Idempotency-Key HTTP
Header Field" (draft-ietf-httpapi-idempotency-key-header-09, still a draft) describes
the same pattern: a unique key per operation, and a server that publishes how long it
keeps keys.

## What the theory rules out

Three results set the limits every design in this file works inside. State them when
a design claims more than they allow.

- **FLP** (Fischer, Lynch and Paterson, "Impossibility of Distributed Consensus with
  One Faulty Process", JACM 1985): in a fully asynchronous system, every consensus
  protocol has an execution that never terminates, even if only one process can fail.
  Raft and Paxos keep safety always and get termination from timing assumptions: Raft's
  leader election needs timeouts that are long compared with message delay.
- **CAP** (Gilbert and Lynch, 2002; restated in their "Perspectives on the CAP
  Theorem", 2012): when the network partitions, a replicated service cannot both stay
  available on every side and keep every response consistent. It constrains behavior
  during a partition, not during normal operation.
- **PACELC** (Abadi, "Consistency Tradeoffs in Modern Distributed Database System
  Design", IEEE Computer, 2012): if there is a partition, choose between availability
  and consistency; else, in normal operation, choose between latency and consistency.
  The second half is the one a latency budget meets every day: a replicated write that
  waits for other nodes is slower than one that does not.

## Consensus

Raft is the practical default (Ongaro and Ousterhout, "In Search of an Understandable
Consensus Algorithm", extended version: an entry is committed once a majority of the
servers have stored it, and servers write their persistent state to stable storage
before they answer an RPC). The Rust implementations in use are `openraft` (0.10;
its README says the API may still change before 1.0) and TiKV's `raft` crate (the
raft-rs project; 0.7.0, last released in 2023). The cost model, for a three-node
cluster:

```
client ──> leader ──append──> follower A ─┐ majority = 2 of 3 nodes:
                 └──append──> follower B ─┘ the leader plus the first follower to ack
                 └──commit──> reply to client

one RTT to the fastest majority, plus fsync latency at each acking node
```

Consequences to state whenever consensus is proposed:

- Write latency is bounded below by the RTT to the follower whose ack completes the
  majority (the fastest follower of two in a three-node cluster, the second-fastest of
  four in a five-node cluster) plus the time to make the entry durable (`fsync` or
  `fdatasync`; measure it on the actual disk).
- Throughput scales with batching, not with nodes; adding nodes increases fault
  tolerance, not throughput.
- Reads from followers are stale unless you pay for a read index or a lease. For a
  linearizable read the Raft paper has the leader exchange heartbeats with a majority
  first (section 8; Ongaro's dissertation, section 6.4, names the saved commit index
  `readIndex`). A leader lease avoids that round trip, and the paper says why it is
  not the default: it relies on timing, that is on bounded clock skew, for safety.
- Five nodes tolerate two failures (three tolerate one) and each commit waits for two
  followers instead of one. Seven is rarely worth it.

Alternatives worth naming: single-leader replication with async followers (cheap, loses
recent writes on failover), quorum reads/writes without consensus (Dynamo-style,
eventually consistent: the Dynamo paper sets R + W > N for "a quorum-like system" and
notes that the latency of an operation is then set by the slowest of the R or W
replicas), and CRDTs (any replica accepts an update without coordinating with the
others, and replicas that have received the same updates reach the same state; the
price is extra metadata in the state and a restricted set of operations: Preguiça,
"Conflict-free Replicated Data Types: An Overview", 2018).

## Replication and consistency

| Model | Write cost | Read guarantee | Fits |
| --- | --- | --- | --- |
| Single leader, sync replication | RTT to replica | Linearizable from leader | Correctness-critical, one region |
| Single leader, async replication | Local | Stale on followers, data loss window on failover | Throughput-first |
| Quorum (R+W>N) | RTT to the slowest of W nodes | Every read quorum overlaps every write quorum; not linearizable by itself (Abadi 2012: such systems "cannot achieve full consistency as defined by Gilbert and Lynch, even if R + W > N") | Multi-region availability |
| Consensus (Raft/Paxos) | RTT to majority + fsync | Linearizable | Metadata, config, locks |
| CRDT | Local, async merge | Eventual, converges | Collaborative state, counters, sets |

Choose by naming the failure the system must survive and the anomaly it may tolerate. A
design that says "strongly consistent" without saying which anomalies are excluded has
not made a decision.

## Serialization

| Format | Shape | Cost |
| --- | --- | --- |
| `prost` (protobuf) | Schema, cross-language, evolvable | Decoding builds owned values: a `string` field becomes a `String` and a `bytes` field a `Vec<u8>` (prost 0.14 README), so it allocates per such field. It drops unknown fields, so a relay built on it loses fields newer than its schema |
| `bincode` | Rust-to-Rust, compact | No cross-language or evolution story; not for new code: 3.0.0 is a `compile_error!`, and RustSec RUSTSEC-2025-0141 marks the crate unmaintained (`.claude/skills/rust-data-messaging/references/binary-formats-and-evolution.md`) |
| `rkyv` | Zero-copy: validate and access in place | No deserialization step; the archived type is a distinct type |
| `serde_json` | Human-readable | Text parsing and larger messages; fine at the edge, measure before using it internally |
| `flatbuffers`/`capnp` | Zero-copy, cross-language | Access-in-place with schema evolution |

For a hot internal path, zero-copy (`rkyv`, Cap'n Proto) removes the deserialization
step entirely — the message is the data structure. The trade is that validation must
still happen (in rkyv 0.8 the checked entry point is `rkyv::access`, which validates the
bytes with `bytecheck` before handing out a reference; 0.7 called it
`check_archived_root`) and the layout is now part
of the compatibility contract.

## Failure-mode reasoning

For every dependency call, answer four questions in the design, not after the incident:

1. What happens when it is slow? (timeout, and what the caller does with the failure)
2. What happens when it is down? (circuit break, fallback, degrade, or fail)
3. What happens when it returns wrong data? (validation at the boundary)
4. What happens when it returns after we gave up? (cancellation must actually stop
   work, and late responses must not mutate state)

The fourth is the one Rust makes easy to get right — dropping a future cancels it — and
easy to get wrong, because a spawned task keeps running after the handle is dropped
(tokio documents that dropping a `JoinHandle` detaches the task; `abort()` or a
cancellation token stops it).

## Observability for latency

Instrument with `tracing`: a span per request with the request id, spans for each
downstream call, and structured fields rather than formatted messages. Export with
OpenTelemetry. The specific things to record because they answer the questions that
actually come up:

- Queue wait time separately from service time. Total latency without this split cannot
  distinguish an overloaded service from a slow one.
- Percentiles per dependency, not just aggregate.
- Retry and shed counts as first-class metrics.
- Histograms, not averages, exported at a resolution that survives aggregation
  (averaging percentiles across pods is meaningless; export the histogram and merge).
