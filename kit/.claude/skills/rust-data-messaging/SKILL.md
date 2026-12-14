---
name: rust-data-messaging
description: Serialisation, messaging, data stores and caching for latency-critical Rust - the serde cost model measured (borrowed and Cow fields, escapes, from_slice against from_reader, Value, enum representations, nesting limits), serde_json, simd-json and sonic-rs; parser crates (nom, winnow, chumsky, logos, tree-sitter, pest) and rules for parsing untrusted input; binary formats and schema evolution (prost and Google's protobuf crate, FlatBuffers, Cap'n Proto, rkyv, postcard, the end of bincode); keeping clients off the hot thread with preallocated bounded queues and batching, measured; Kafka through rdkafka/librdkafka (producer types, linger, batching, acks, idempotence, partitioner, statistics, consumer offsets, rebalancing, KIP-848) and rskafka; ZeroMQ (zmq, tmq, zeromq), RabbitMQ (lapin, amqprs, streams), NATS (async-nats, JetStream), and where Flink and Airflow fit; Redis and Valkey (licences, the redis crate, pipelining, RESP3, Streams, scripts, latency tools); PostgreSQL (tokio-postgres pipelining, prepared statements, binary COPY, sqlx, diesel, deadpool and bb8 pools, commit durability), TimescaleDB, ClickHouse, Cassandra and ScyllaDB, InfluxDB 3, kdb+, MongoDB, RocksDB, LMDB (heed), redb, fjall, sled, Arrow, Polars and DataFusion; database design for performance (LSM against B+tree, indexes, partitioning, WAL settings, EXPLAIN ANALYZE BUFFERS, time-series schemas); caching patterns, stampede prevention (single-flight, TTL jitter, XFetch), eviction policies (LRU, CLOCK, TinyLFU, S3-FIFO, SIEVE), moka, quick_cache, foyer, and a complete sharded cache with a stampede guard; and a review checklist. Use when choosing or reviewing a wire format, a parser, a message broker client, a database or key-value store client, a pool, or a cache in Rust, when a schema changes, or when a path that talks to one of them shows latency, allocation, stalls, lag or lost messages.
---

# Rust data, messaging and caching

How a Rust service turns messages into bytes and back, talks to brokers and databases, and
caches, when latency matters: what each crate does underneath, what it costs the calling
thread, what it guarantees about delivery and durability, and how to measure it. Depth is
in the files under `references/`; this page is the map and the rules.

Facts were checked on 2026-11-30 against primary sources: the serde book, docs.rs and each
crate's README and repository for the versions named in each file, the documentation of
each system (librdkafka 2.16.0, Apache Kafka 4.4, libzmq, RabbitMQ 4.4, NATS, Redis and
Valkey, PostgreSQL 19, the RocksDB wiki, LMDB, Cassandra 5.0, ClickHouse, TimescaleDB,
InfluxDB 3), the standard library source at tag 1.100.1, and the papers cited for caching.
Five Rust programs are included: four were built and run on the Rust Playground with stable
1.100.1 (edition 2024), one was compiled as a library because it needs a PostgreSQL server;
all are clean under Clippy and unchanged by rustfmt, and the two that contain `unsafe` (a
counting allocator) are clean under Miri with Stacked Borrows and with Tree Borrows. Crates
that are not on the Playground were not compiled; every call named was checked on docs.rs.
**Commands, SQL and server settings were checked against their documentation and not
executed.** Revised on 2026-12-07: the programs were run again, defaults and quotations
re-read at their sources, and crate versions brought up to that day's releases.

Before acting: the repo's own formats, clients, pools, schema and `rust-version` win
(`.claude/brainiac/BRAINIAC.md`). A change made for speed needs the measurement
`.claude/rules/rust/performance.md` asks for, and a hot path follows `.claude/rules/rust/hot-path.md`.
Broker, database and server settings, licences, and installing tools such as `sqlx-cli` are
the owner's or user's decisions: describe them; the user applies them. Connection strings
and credentials come from the environment, never from source (foundation 3).

## Which file to read

| Question | File |
|---|---|
| What does decoding allocate? Borrowed or owned fields, escapes, `from_slice` or `from_reader`, `Value`, `RawValue`, enum representations, float precision, nesting limits; simd-json and sonic-rs | `references/serde-and-json.md` |
| Which parser crate for which input; rules for parsing untrusted input; what a parser costs on a hot path | `references/parsers.md` |
| prost or Google's protobuf, FlatBuffers, Cap'n Proto, rkyv, postcard, bincode's status; what each format lets you change in a schema | `references/binary-formats-and-evolution.md` |
| How do I keep a producer, cache or database client away from a latency-critical thread? Which queue allocates? What does a wake-up cost? | `references/off-the-hot-thread.md` |
| rdkafka's producer and consumer types, librdkafka settings and defaults, latency against throughput, idempotence, offsets, rebalancing; rskafka | `references/kafka.md` |
| ZeroMQ crates and high-water marks, RabbitMQ confirms and prefetch, NATS and JetStream, AMQP 1.0; Flink and Airflow | `references/brokers.md` |
| Redis or Valkey: licences, the server's cost model, the `redis` crate, pipelining, RESP3, Streams, latency tools | `references/redis-valkey.md` |
| PostgreSQL clients, round trips, prepared statements, pipelining, COPY, pools, commit durability | `references/postgres-and-sql.md` |
| LSM or B+tree, indexes, partitioning, WAL settings, reading `EXPLAIN (ANALYZE, BUFFERS)`, time-series schemas | `references/database-design.md` |
| RocksDB, LMDB through heed, redb, fjall, sled | `references/embedded-stores.md` |
| Cassandra and ScyllaDB, ClickHouse, TimescaleDB, InfluxDB 3, kdb+, MongoDB, Arrow, Polars, DataFusion | `references/distributed-and-analytical-stores.md` |
| Cache patterns, stampedes, eviction policies, moka, quick_cache, foyer; a sharded cache with a stampede guard | `references/caching.md` |
| What to record around every client, each system's own diagnostic tools, the review checklist | `references/measuring-and-review.md` |

Related skills: fixed-layout wire messages, framing, FIX, SBE, Aeron and ITCH are in
`.claude/skills/rust-async-io-networking/references/protocols-and-codecs.md`; Tokio and
back-pressure in `.claude/skills/rust-async-io-networking/references/tokio-runtime.md`;
`zerocopy`, `bytemuck`, `rkyv` and `bytes` in
`.claude/skills/rust-memory-allocators/references/layout-and-zero-copy.md`; rings,
channels and concurrent maps in `.claude/skills/rust-lock-free-concurrency/SKILL.md`;
histograms and coordinated omission in
`.claude/skills/rust-debugging-profiling-observability/references/latency-measurement.md`;
fuzzing and dependency audits in `.claude/skills/rust-unsafe-ffi-security/SKILL.md`;
service-level design (timeouts, retries, idempotency, consensus) in
`.claude/skills/advanced-rust-engineering/references/distributed-systems.md`.

## What costs time on a data or messaging path

- **A network round trip per request**: the largest item for every remote store. Three of
  them for a PostgreSQL query passed as a string; two for an unprepared CQL statement with
  values; one per command for Redis without a pipeline.
- **Allocation and copying in the client**: rdkafka allocates a `CString` for the topic and
  librdkafka copies the payload on every `send`; serde builds an owned value per `String`
  field; `serde_json::Value` builds a tree (12 allocations for a 70-byte message, measured).
- **Waiting for durability**: a PostgreSQL commit waits for the WAL flush; `acks=all` waits
  for the in-sync replicas; a synchronous RocksDB write waits for `fsync`.
- **Blocking under back-pressure**: RocksDB write stalls, a ZeroMQ `PUSH` socket at its
  high-water mark, a full producer queue, an exhausted connection pool.
- **Server-side stalls**: a slow Redis command or script blocks every client; a fork for a
  snapshot; compaction falling behind.
- **Hand-off costs**: a queue that allocates as it fills (Tokio `mpsc`: one block per 32
  messages), and a wake-up of a sleeping consumer, which on Linux is a `futex` system call
  on the sending thread.
- **Misses**: a cache miss pays the store's latency plus the lookup; a stampede sends every
  concurrent miss to the store at once.

The design goal that follows: the latency-critical thread decides and writes a fixed-size
record into a preallocated queue; everything that encodes, allocates, batches, waits for a
network or a disk, or can block runs on other threads, with bounded queues and counted
drops between them.

## Choosing

**A wire format**, stopping at the first that fits:

1. A fixed layout read with `zerocopy`, when you own both ends and the record is flat.
2. SBE or the venue's own format for exchange data (async-io skill).
3. FlatBuffers or Cap'n Proto when another language reads it in place.
4. Protocol Buffers with `prost` for evolving, cross-language control messages, off the
   per-message path (it allocates per string field and drops unknown fields).
5. `rkyv` for Rust-only data written once and read many times, never evolved in place.
6. JSON at the edges only, decoded with `from_slice` into borrowing types.

**A messaging system**: Kafka for a replayable partitioned log with consumer groups; RabbitMQ
(quorum queues, streams) for routed work queues with per-message acknowledgement; NATS for
lightweight pub/sub and request-reply, JetStream when messages must survive; ZeroMQ for
brokerless links between processes you control; Aeron or the venue's feed for market data.
Details and the comparison table: `references/brokers.md`.

**A store**: PostgreSQL (and TimescaleDB) for relational and transactional data; Redis or
Valkey for shared in-memory state; RocksDB, LMDB or redb inside the process; ClickHouse,
InfluxDB 3 or kdb+ for analytical time series; Cassandra or ScyllaDB for partitioned writes
at scale.

**A cache**: moka for a general-purpose cache with expiry; quick_cache for low overhead and
load coordination without TTL; foyer when the cache spills to disk; a per-thread copy or an
atomically swapped snapshot for data read on every message.

## Rules

**The hot thread**

- **No client call on a latency-critical thread.** Producers, caches, databases, Redis and
  file-writing loggers run elsewhere; the hot thread writes a `Copy` record into a
  preallocated bounded queue (`references/off-the-hot-thread.md`).
- **Every queue is bounded, every drop counted**, and what "full" means is decided in
  advance: drop, overwrite the oldest, or keep the latest per key.
- **Prove allocation-free paths with a counting allocator in a test**, as the examples do.

**Serialisation and parsing**

- **Decode from a buffer you own, into borrowing types**: `from_slice`, `&str`, `Cow` with
  `#[serde(borrow)]`; never `from_reader` on a socket.
- **No `Value`, untagged or internally tagged enums on a hot path**; skip what you do not
  read (`IgnoredAny`, `RawValue`).
- **Bound size and nesting before and during parsing**; fuzz every parser of untrusted
  input.
- **Integers with a stated scale for prices and quantities.**

**Schema evolution**

- **Never reuse a field number or position; new fields optional; readers deploy first.**
- **No `deny_unknown_fields` between services; `#[serde(other)]` for enums that may grow.**
- **Version positional formats explicitly; keep sample messages of every released version in
  CI.**
- **Relays forward original bytes**; a re-encode drops what the relay's schema does not know.

**Messaging**

- **Set delivery settings explicitly and write down why**: Kafka `acks`,
  `enable.idempotence`, `linger.ms`, `compression.codec`, `partitioner`; RabbitMQ publisher
  confirms and prefetch; NATS core or JetStream.
- **At-least-once means duplicates**: store offsets after processing, make handlers
  idempotent by key.
- **Know where each system drops**: ZeroMQ `PUB` at the high-water mark, NATS slow
  consumers, RabbitMQ automatic acknowledgement, core NATS and Redis Pub/Sub (at-most-once
  by design); count each one.

**Stores**

- **Connect at start-up and reuse**: one multiplexed Redis connection, a bounded and warmed
  SQL pool; never per request.
- **Remove round trips**: prepared statements, pipelines, COPY, batched inserts.
- **Every remote call has a deadline, and a timed-out write may have happened.**
- **State the durability of every write path** and what a crash may lose.
- **Nothing slow on a shared server**: no `KEYS`, no long scripts, plans checked with
  `EXPLAIN (ANALYZE, BUFFERS)`.

**Caches**

- **Bounded, with a jittered TTL and single-flight loading**; failures not cached forever.
- **No lock across `.await`; values behind `Arc`; keys looked up without allocating.**
- **An invalidation path and a staleness bound for every cached type.**

**Dependencies**

- **Check maintenance on the day a crate is proposed.** Several named here are dormant or
  replaced: `bincode` 3.0.0 does not build; `fred`, `zmq`, `sled` and `mini-moka` have
  had no release for more than a year (as of 2026-11-30).
- **Server licences are a decision, not a detail**: Redis 7.4 and later, TimescaleDB's
  `tsl` features.

## How to see it

The user runs these; each file names the source.

| Question | Tool | File |
|---|---|---|
| What does this decode or send allocate? | A counting `#[global_allocator]` in a test | `references/serde-and-json.md`, `references/off-the-hot-thread.md` |
| Where does Kafka produce latency go? | librdkafka statistics (`int_latency`, `outbuf_latency`, `rtt`) | `references/kafka.md` |
| Is the consumer keeping up? | `kafka-consumer-groups.sh --describe` (lag) | `references/measuring-and-review.md` |
| Which Redis command stalls the server? | `SLOWLOG GET`, `LATENCY DOCTOR` | `references/redis-valkey.md` |
| Why is this SQL slow? Which statements cost most? | `EXPLAIN (ANALYZE, BUFFERS)`, `pg_stat_statements` | `references/database-design.md` |
| Is RocksDB stalling? | `rocksdb.stats`, stall lines in `LOG` | `references/embedded-stores.md` |
| Is the cache helping? | Hit ratio, loads per key, evictions | `references/caching.md` |
| What is the tail, really? | HDR histograms per dependency, at production rate | `references/measuring-and-review.md` |

## What this costs

- **More threads and queues**: a hand-off per client, each with a bound, a drop policy and
  metrics to watch.
- **Latency for durability, or durability for latency**: every `acks`, `synchronous_commit`
  and `sync` choice gives one up for the other; the choice has to be written down.
- **Duplicates as a normal case**: at-least-once delivery needs idempotent handlers and keys.
- **Schema discipline**: reserved numbers, compatibility tests, staged deployments.
- **C and C++ build dependencies** for librdkafka, RocksDB, LMDB, libzmq and Google's
  protobuf, with their own versions to track.
- **Staleness**: every cache is a copy that can be wrong for up to its TTL.
