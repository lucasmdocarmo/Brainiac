# Measuring data and messaging paths, and the review checklist

What to record around every client, the tools each system provides for seeing where time
goes, and the checklist for reviewing a change that touches serialisation, messaging, a
data store or a cache. Commands are quoted from each system's documentation (Kafka 4.4
operations, librdkafka 2.16.0, redis.io, PostgreSQL 19, RocksDB wiki) as of 2026-11-30;
they were checked there and **not executed here**. The user runs them; enabling server-side
features (`pg_stat_statements`, Redis latency monitoring, librdkafka statistics in
production) is the system owner's decision.

Histograms, clocks and coordinated omission are explained once, with compiled code, in
`.claude/skills/rust-debugging-profiling-observability/references/latency-measurement.md`.

## 1. What to record around every client

For each dependency (a topic, a Redis, a database, a cache), as HDR histograms or
counters, exported off the hot thread:

| Metric | Why |
|---|---|
| Enqueue-to-send time of the hand-off queue | The hot thread's view: how long a decision waits before it leaves the process |
| Queue depth and drops | A growing depth precedes drops; every drop is a decision someone must know about |
| Batch size (records per request) | Tells whether linger or batching settings do what you think |
| Client call latency, by operation | p50, p99, p99.9, p99.99 and maximum, at the production rate |
| Pool acquire time | Waiting for a connection is not database time; without the split, a small pool looks like a slow database |
| Errors, retries, time-outs, refusals (`QueueFull`, `no_slowdown`, slow consumer) | Each is a place where work was lost or delayed |
| Cache hits, misses, loads per key, evictions | A low hit ratio means the cache adds a lookup to every miss |
| Consumer lag | How far a consumer is behind its log |

Record queue wait separately from service time everywhere: their sum alone cannot tell an
overloaded client from a slow server
(`.claude/skills/advanced-rust-engineering/references/distributed-systems.md`).

## 2. Per-system tools

| System | Question | Tool | Source |
|---|---|---|---|
| Kafka producer | Where does produce latency go? | librdkafka statistics: `statistics.interval.ms` and `ClientContext::stats`; fields `int_latency`, `outbuf_latency`, `rtt`, `throttle`, `batchsize`, `batchcnt` | librdkafka `INTRODUCTION.md` ("Latency measurement"), `STATISTICS.md` |
| Kafka consumer | How far behind is the group? | `bin/kafka-consumer-groups.sh --bootstrap-server <host:port> --describe --group <group>` (columns `CURRENT-OFFSET`, `LOG-END-OFFSET`, `LAG`) | Kafka 4.4 "Basic Kafka Operations" |
| Kafka end to end | Producer to consumer time | Message `CreateTime` timestamps with synchronised clocks | librdkafka `INTRODUCTION.md` |
| Redis | Which commands are slow? | `SLOWLOG GET` (execution time only) | redis.io `SLOWLOG GET` |
| Redis | What caused a spike? | `CONFIG SET latency-monitor-threshold 100`; `LATENCY LATEST`; `LATENCY DOCTOR` | redis.io latency monitor |
| Redis | How much latency is the host's own? | `redis-cli --intrinsic-latency 100`, on the server | redis.io "Diagnosing latency issues" |
| Redis | Did a fork stall it? | `latest_fork_usec` in `INFO` | same |
| PostgreSQL | Why is this query slow? | `EXPLAIN (ANALYZE, BUFFERS)`; I/O timings in it when `track_io_timing` is on | PostgreSQL 19 `EXPLAIN` (`database-design.md`) |
| PostgreSQL | Which queries cost the most overall? | `pg_stat_statements` (needs `shared_preload_libraries` and a restart) | PostgreSQL 19 F.34 |
| RocksDB | Write amplification, stalls | `rocksdb.stats` property; stall messages in `LOG` | RocksDB wiki "Tuning Guide", "Write Stalls" |
| Any client, in process | What does a call allocate? | A counting global allocator in a test (`serde-and-json.md`, `off-the-hot-thread.md`); heap profilers in `.claude/skills/rust-memory-allocators/references/hidden-allocations.md` | |
| Any client, in process | Which system calls and wake-ups happen on the hot thread? | `strace -f -c`, `perf trace -s`, `perf stat -e context-switches` | `.claude/skills/rust-async-io-networking/references/measuring-and-review.md` |

## 3. Review checklist

**Hot thread and hand-off**

- [ ] No client call (producer, cache, database, Redis, logger that writes) on a
      latency-critical thread; it writes a fixed-size `Copy` record to a preallocated
      bounded queue.
- [ ] Every queue bounded; the full case decided (drop and count, overwrite oldest,
      conflate); drops exported.
- [ ] The queue does not allocate per send (std `sync_channel`, a ring), or the cost was
      measured (Tokio `mpsc` allocates a block per 32 messages).
- [ ] The wake-up cost on the sending thread is known and acceptable, or the consumer polls.

**Serialisation**

- [ ] Decoding borrows from a buffer the caller owns (`from_slice`, `&str`/`Cow`), with the
      allocation count proven in a test.
- [ ] No `serde_json::Value`, untagged or internally tagged enums, or `from_reader` on a hot
      path.
- [ ] Input size bounded before parsing; nesting limits left on.
- [ ] Prices and quantities are integers with a stated scale; no `f64` round trip.
- [ ] Every parser of untrusted input is fuzzed.

**Schema evolution**

- [ ] No reused field numbers or positions; removed fields reserved.
- [ ] New fields optional with agreed defaults; readers deployed before writers.
- [ ] No `deny_unknown_fields` on messages between services.
- [ ] Positional formats carry an explicit version; samples of each released version are
      decoded in CI.
- [ ] Relays forward original bytes rather than re-encoding with a possibly older schema
      (prost drops unknown fields).
- [ ] No new dependency on `bincode` (3.0.0 does not build; RUSTSEC-2025-0141).

**Kafka**

- [ ] `acks`, `enable.idempotence`, `linger.ms`, `compression.codec`, `partitioner` set
      explicitly with reasons; `partitioner=murmur2_random` where Java producers share the
      topic.
- [ ] Delivery reports handled and counted; message time-outs treated as loss.
- [ ] Offsets stored after processing (`enable.auto.offset.store=false`); handlers
      idempotent.
- [ ] Processing never exceeds `max.poll.interval.ms`; `BorrowedMessage`s dropped promptly.

**Other messaging**

- [ ] ZeroMQ sockets used from one thread; the high-water-mark behaviour of the socket type
      (drop or block) is what the design expects.
- [ ] RabbitMQ: publisher confirms on, manual acknowledgements, bounded prefetch, quorum
      queues for replicated data.
- [ ] NATS: core NATS only for data that may be lost; JetStream with `Nats-Msg-Id` where
      duplicates matter; slow-consumer events monitored.

**Data stores**

- [ ] Connections created at start-up and reused (one multiplexed Redis connection, a
      bounded and warmed SQL pool); never per request.
- [ ] SQL statements prepared once per connection; independent queries pipelined; bulk
      loads through COPY; plans checked with `EXPLAIN (ANALYZE, BUFFERS)`.
- [ ] Every remote call has a deadline; a timed-out write is assumed to have happened
      unless proven otherwise.
- [ ] No slow server-side commands (Redis `KEYS`, long scripts); `SLOWLOG` checked.
- [ ] The durability of every write path (`synchronous_commit`, RocksDB `sync`, fjall
      `persist`, `acks`) is stated next to the code, with what a crash may lose.
- [ ] RocksDB writes on latency-sensitive paths use `no_slowdown` and handle the refusal.

**Caches**

- [ ] A bounded size and a TTL with jitter; single-flight loading; failures not cached
      forever.
- [ ] No lock held across `.await`; values behind `Arc`; lookups without allocating a key.
- [ ] An invalidation path for every write that changes cached data; the staleness bound
      written down.
- [ ] Hit ratio and load counts measured.

**Dependencies and licences**

- [ ] Each new crate's version, last release and maintenance checked on the day it is
      proposed (several in this skill are dormant: `zmq`, `fred`, `sled`, `mini-moka`,
      `kdbplus`).
- [ ] Server licences (Redis 7.4 and later, TimescaleDB's `tsl` features) reviewed by the
      people who own that decision.

## Sources

- librdkafka v2.16.0 `INTRODUCTION.md` and `CONFIGURATION.md`; docs.rs rdkafka 0.40.0
  (`ClientContext`).
- Apache Kafka 4.4 documentation, "Basic Kafka Operations" (consumer groups).
- redis.io: `SLOWLOG GET`, "Redis latency monitoring", "Diagnosing latency issues".
- PostgreSQL 19: `EXPLAIN`, `pg_stat_statements`.
- RocksDB wiki: "RocksDB Tuning Guide", "Write Stalls".
