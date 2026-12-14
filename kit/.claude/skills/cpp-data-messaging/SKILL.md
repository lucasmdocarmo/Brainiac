---
name: cpp-data-messaging
description: Data and messaging for C++ systems with a latency budget - keeping broker and database clients off the hot thread (a compiled single-producer hand-off with drop-and-count back-pressure, and what each client call blocks on or allocates); serialization for speed (FlatBuffers, Cap'n Proto, Protocol Buffers with arenas, SBE by reference) and the schema evolution rules of each; JSON with simdjson On-Demand (padding, lifetimes, validation scope, instruction-set selection) and a compiled resumable state-machine parser, with ANTLR 4, PEGTL and tree-sitter in outline; Apache Kafka through librdkafka (batching, compression, acks, idempotence, transactions, the poll loop, offsets stored after processing, eager and cooperative rebalancing, KIP-848) and the state of modern-cpp-kafka; ZeroMQ through libzmq and cppzmq (patterns, high-water marks, socket thread rules, transports); RabbitMQ through AMQP-CPP, rabbitmq-c and Qpid Proton; NATS through nats.c; where Flink and Airflow meet C++; Redis and Valkey through hiredis, redis-plus-plus and libvalkey (pipelining, RESP3, Pub/Sub, Streams, Lua, client-side caching, licence history); RocksDB and LMDB as embedded engines (amplification, compaction, write stalls, durability flags); PostgreSQL through libpq and libpqxx (pipeline mode, prepared statements, COPY, chunked reads), TimescaleDB, ClickHouse's native client, Cassandra and ScyllaDB drivers, MongoDB, InfluxDB 3 and kdb+ in outline; database design for performance (indexes, partitioning and sharding keys, durability settings, pools, EXPLAIN ANALYZE BUFFERS, time-series schemas); and caching (in-process building blocks, LRU, CLOCK and W-TinyLFU, update patterns, stampede control, a compiled sharded LRU with single flight). Use when choosing or reviewing a wire format, a parser, a message broker client, a cache or a database access path in C++, when a client library appears in a latency profile, or when designing how a low-latency component publishes, consumes, stores or caches data.
---

# Data and messaging for latency-critical C++

This skill is for everything a latency-critical C++ program exchanges with the systems around it:
the formats it encodes, the brokers it publishes to and consumes from, the databases and caches
it reads and writes. Its position: those clients are built for throughput and convenience, so they
stay off the hot thread; the hot path works on fixed records it owns; and each guarantee (delivery,
durability, freshness) is chosen per data class and written down.

Every statement was checked on 2026-11-30 against primary sources: each library's own repository,
headers and documentation at the version named (librdkafka 2.16.0, libzmq 4.3.5 and cppzmq 4.11.0,
hiredis 1.5.1, simdjson 5.3.0, FlatBuffers 25.12.19, Cap'n Proto 1.5.0, Protocol Buffers 36.2,
RocksDB 11.13.2, LMDB 0.9.36, PostgreSQL 19, and the others listed in each file), the servers'
documentation (Kafka, RabbitMQ, Redis, ClickHouse, Cassandra, InfluxDB, KX), and the papers cited.
Ten example programs are complete. Six were compiled without warnings on GCC 16.2 and Clang 23.1
(`-std=c++20 -Wall -Wextra -Wpedantic -Werror`) and run on Compiler Explorer, under ASan with UBSan
and, where threads are involved, ThreadSanitizer; the hiredis and LMDB programs were built together
with those libraries' sources. Four of the six (the hand-off, the cache, the protocol parser and the
simdjson decoder) were also compiled and run with MSVC 19.51. Four (librdkafka, cppzmq, RocksDB,
libpq) were compiled against the
libraries' real headers and could not be linked or run there; each says so next to its code. No
latency, throughput or speed-up figure is given: they depend on the deployment, and each file gives
the method to measure them.

Server settings (persistence, sysctls, transparent huge pages, broker configuration) are the
operator's to change; the skill describes them so that a service can state what its latency and
durability depend on. Find the standard the target builds with first
(`.claude/skills/cpp-standards/SKILL.md`): the examples are C++20.

## Reference files

| File | Read it for |
|---|---|
| `references/hot-path-hand-off.md` | what each client call does on the calling thread; the hand-off (fixed records, SPSC ring, publisher thread, drop-or-fail policy, inbound direction and offsets); a compiled example; how to prove the hot thread makes no system call and no allocation |
| `references/serialization-formats.md` | choosing between SBE, FlatBuffers, Cap'n Proto and Protocol Buffers; how each reads and writes; protobuf arenas; verification of untrusted buffers; schema evolution rules side by side |
| `references/json-and-text-parsing.md` | simdjson On-Demand and DOM: validation scope, padding, lifetimes, capacity, kernel selection; a compiled trade-message decoder; rules for a safe hand-written parser and a compiled NATS protocol parser tested at every split point; PEGTL, ANTLR 4, tree-sitter and LLVM ORC in outline |
| `references/kafka-librdkafka.md` | librdkafka's threads and callbacks; producer batching, compression, acks, idempotence, transactions, partitioner compatibility, shutdown; consumer poll loop, offset storing for at-least-once, rebalancing (eager, cooperative, KIP-848), fetch settings; a compiled producer and consumer; latency statistics |
| `references/zeromq-rabbitmq-nats.md` | which system for which job; ZeroMQ thread rules, high-water-mark behaviour per socket type, linger, transports, zero-copy messages, a compiled example; RabbitMQ acknowledgements and confirms with AMQP-CPP, rabbitmq-c, SimpleAmqpClient and Qpid Proton; nats.c threads, flushing and slow consumers; Flink and Airflow |
| `references/redis-valkey.md` | licences per version; single-threaded command execution and the server's own latency causes; hiredis, redis-plus-plus and libvalkey; pipelining; Pub/Sub; Streams and consumer groups; Lua and Functions; a compiled pipeline and RESP parser built with hiredis |
| `references/embedded-engines-rocksdb-lmdb.md` | RocksDB versus LMDB; RocksDB amplification, starting options with 11.13.2 defaults, write stalls, WAL durability, reads without copies, API changes; LMDB readers, single writer, durability flags, map size, transaction rules; compiled examples |
| `references/sql-and-analytics-clients.md` | libpq threading, prepared statements and plan caching, pipeline mode, COPY, chunked reads, a compiled example; libpqxx 8; TimescaleDB; ClickHouse's C++ client and insert strategy |
| `references/other-data-stores.md` | Cassandra and ScyllaDB drivers and their state; MongoDB's pool; InfluxDB 3 writes from C++; kdb+'s C interface and tick architecture |
| `references/database-design.md` | access paths first; PostgreSQL indexes (composite, covering, partial, BRIN); partitioning and sharding keys; what an acknowledged write survives, per system and setting; pools; reading `EXPLAIN (ANALYZE, BUFFERS)`; time-series schemas |
| `references/caching.md` | cache tiers; update patterns and their races; stampede control; LRU, delayed promotion, CLOCK and W-TinyLFU; Abseil, Boost, folly, oneTBB and CacheLib building blocks; keeping two tiers coherent; a compiled sharded LRU with single flight, TTL jitter and an allocation check |

Related kit content: market-data and order-entry codecs (SBE, FIX, ITCH, MDP 3.0) and Aeron in
`.claude/skills/cpp-low-latency-networking/references/wire-protocols-and-codecs.md`; queues and
their proofs in `.claude/skills/cpp-lock-free-concurrency/references/queues.md`; allocation
counting in `.claude/skills/cpp-memory-allocators/references/allocation-cost-and-detection.md`;
latency histograms in `.claude/skills/cpp-profiling-observability/references/latency-measurement.md`;
parser security rules in `.claude/skills/cpp-security-hardening/references/input-handling.md`;
storage-engine internals and distributed-systems guarantees in
`.claude/skills/advanced-cpp-engineering/references/database-internals.md` and
`.claude/skills/advanced-cpp-engineering/references/distributed-systems.md`.

## 1. What costs time on a data or messaging path

| Cost | Where it comes from | How to see it |
|---|---|---|
| a network round trip per operation | one command, query or produce acknowledged at a time | count round trips per unit of work; pipeline or batch |
| system calls | each send and receive; flushes; `fsync` for durability | `perf trace -s -t <tid>`, `strace -c` on a test system |
| allocation | a message object per produce (librdkafka), document objects, protobuf messages off an arena, node-based caches | a counting `operator new` test over the path |
| locks and waits inside clients | partition queues, connection pools that block when empty, single-writer engines | off-CPU profiles; `futex` in `perf trace` |
| parsing and decoding | text formats, decode-everything binary formats | profile; bytes per second on recorded messages |
| durability | WAL flushes, AOF `fsync`, replication acknowledgements | per-setting latency; the table in `database-design.md` |
| background work you do not control | compaction and write stalls, server forks for snapshots, broker rebalances | the engine's statistics (`rocksdb.stats`, librdkafka `stats_cb`), server latency monitors |
| misses | a cache miss or a cold page | hit ratios per class; miss-latency histograms |

## 2. Decide in this order

1. **Name the data classes** and, for each, the guarantee it needs: may it be lost, duplicated,
   stale, reordered, and by how much. Market-data snapshots, orders and audit records get different
   answers.
2. **Keep every client off the hot thread.** The hot path produces and consumes fixed records
   through rings; client threads do the rest (`references/hot-path-hand-off.md`).
3. **Choose the wire format by who owns both ends**: fixed layouts or SBE for your own critical
   paths, FlatBuffers or Cap'n Proto for evolvable in-place reads, Protocol Buffers with arenas where
   tooling and evolution dominate, JSON or text only where the other side dictates it.
4. **Choose the system by guarantee**: ZeroMQ for links you own, Kafka for replayable ordered
   streams, RabbitMQ for routed work queues, NATS core for transient fan-out, Redis or Valkey for
   shared state and caching, an embedded engine for local state, a database for the system of
   record.
5. **Batch at every boundary**: pipelines, `COPY`, write batches, `linger.ms`, block inserts. A
   round trip per item is the first thing to remove.
6. **Then tune the client and the server**, one setting at a time, with the same measurement before
   and after.
7. **Keep the evidence** of section 5 in the test suite and the dashboards.

## 3. Rules

### The boundary

- **No broker, database or cache client call on the hot thread**: no produce, no query, no `Put`,
  no pool acquisition. Copy a fixed-size record into a single-producer ring and return.
- **Decide what a full ring means before it happens**: drop and count for latest-value data; fail
  closed for orders and audit; never block the hot thread.
- **The thread that owns a client serves its callbacks** (`rd_kafka_poll`, delivery reports,
  rebalances) and its back-pressure (librdkafka `QUEUE_FULL`, ZeroMQ `EAGAIN`).
- **Commit consumed positions only after processing**, through a feedback path from the hot thread;
  make processing idempotent.
- **Bound every queue and every wait**: rings, client queues, pool acquisition (`wait_timeout`),
  pipelines, prefetch.

### Formats and parsing

- **Validate before access**: FlatBuffers `Verifier`, Cap'n Proto's checked readers with its
  traversal and nesting limits, SBE header and group counts, simdjson's errors plus required fields
  and `at_end()`.
- **Never `readMessageUnchecked` or an unverified FlatBuffers `GetRoot` on received data.**
- **Reuse parsers, builders, arenas and buffers**: one per thread, reset between messages.
- **Money stays in scaled integers** from the wire to storage; decimal text is converted exactly,
  never through `double`.
- **Evolve schemas only in the ways the format allows**: add at the end or with new numbers, never
  reuse or renumber, never change defaults; test old and new readers against stored samples.
- **simdjson padding and lifetimes**: `SIMDJSON_PADDING` spare bytes in the buffer; copy any
  `string_view` you keep before the next parse; one parser per thread.
- **Hand-written parsers are resumable, bounded, binary-safe, fail permanently on error, and are
  tested at every split point and fuzzed.**

### Brokers

- **Kafka**: one message per event, batching by `linger.ms`; `acks=all` with idempotence for data
  that must arrive in order without duplicates; `enable.auto.offset.store=false` and store after
  processing; poll within `max.poll.interval.ms`; `cooperative-sticky` or the KIP-848 protocol to
  avoid stop-the-world rebalances; flush before destroying a producer; match the partitioner to any
  Java producers writing the same keys.
- **ZeroMQ**: a socket belongs to one thread; PUB drops and PUSH blocks at the high-water mark, so
  send with `ZMQ_DONTWAIT`, count refusals and carry sequence numbers; bound `ZMQ_LINGER`.
- **RabbitMQ**: manual acknowledgements with bounded prefetch, publisher confirms, idempotent
  consumers; enable heartbeats in AMQP-CPP; one rabbitmq-c connection per thread.
- **NATS**: a successful publish is not a delivery; bound pending limits and handle slow-consumer
  errors; JetStream when messages must survive.

### Stores

- **Redis and Valkey**: pipeline or aggregate, in bounded batches; no `KEYS` and no slow scripts on
  a shared server; Streams with consumer groups, not Pub/Sub, for data that must arrive; pass every
  key a script touches in `KEYS`; check the licence of the server version.
- **RocksDB**: one shared block cache; Bloom filters for point lookups; `no_slowdown` or another
  thread for writes, because a write stall sleeps or blocks the writer; `sync` chosen per write
  class.
- **LMDB**: short read transactions (reset and renew); copy values out before the transaction ends;
  set the map size; one writer at a time.
- **PostgreSQL**: one connection per thread at a time; prepared statements with parameters;
  pipeline mode or `COPY` instead of a round trip per row; chunked mode for large results;
  `synchronous_commit` relaxed only per transaction and only for data that may lose its last
  commits.
- **ClickHouse**: batches of thousands of rows or server-side async inserts that wait for the flush.

### Design and caching

- **Access paths first**; every index justified by a query; partitions sized for pruning and
  retention; partition keys bounded in time for distributed stores.
- **Read plans with `EXPLAIN (ANALYZE, BUFFERS)`** inside a rolled-back transaction for writes.
- **Caches have single flight, TTL jitter and a maximum TTL**; the loader runs without a lock;
  invalidation cancels loads in flight; eviction policy chosen by replaying a real key trace.

## 4. Common mistakes

| Mistake | What goes wrong | Correct form |
|---|---|---|
| producing to Kafka or querying a database from the hot thread | allocation, locks and system calls on the latency path | hand-off ring and a client thread |
| blocking the hot thread when downstream is slow | a broker outage stops the trading or control loop | drop and count, or fail closed |
| auto-stored Kafka offsets with asynchronous processing | messages lost on a crash | store offsets after processing |
| `rd_kafka_destroy` without `rd_kafka_flush` | queued messages dropped | flush with a time limit |
| one ZeroMQ socket used by two threads | undefined behaviour | one socket per thread, `inproc` between threads |
| PUB/SUB for data that must arrive | silent drops at the high-water mark | sequence numbers and recovery, or a persistent system |
| Redis Pub/Sub for durable messaging | at-most-once: lost on disconnect | Streams with `XACK` |
| a round trip per row or per command | latency proportional to the batch | pipelines, `COPY`, aggregate commands |
| FlatBuffers or Cap'n Proto data read without verification | out-of-bounds reads on hostile input | verifier, checked readers |
| reusing a removed protobuf field number | old data misread | `reserved` |
| simdjson views kept after the next parse | dangling `string_view` | copy what persists |
| a long LMDB read transaction | the database file grows | short transactions |
| RocksDB writes on the latency path | write stalls sleep the writer | another thread, or `no_slowdown` |
| a cache without single flight | a stampede on every expiry | load guard per key, jittered TTLs |
| `fsync = off` for speed | corruption after a machine crash | per-transaction `synchronous_commit = off` where loss is acceptable |
| pool acquisition that waits forever | a stall becomes a hang | bounded waits, pools sized for the threads |

## 5. Proof to keep

| Claim | Evidence |
|---|---|
| the hot thread makes no client call | `perf trace -s -t <hot tid>` over a counted run; code review of the hand-off boundary |
| the hot path does not allocate | a counting `operator new` test after warm-up |
| nothing is lost unnoticed | produced = pushed + dropped; published = pushed; delivered + failed = published; consumer gaps by sequence number |
| delivery latency meets its budget | histograms from push to delivery report and from produce to consume, p50 to p99.99 and maximum, at the real rate and in bursts |
| decoders are safe | fuzz targets under ASan and UBSan; verification calls in review |
| schema changes are compatible | old and new readers against stored samples in CI |
| the durability setting is the intended one | the setting read back at start-up and logged, per data class |
| the cache helps | hit ratio per key class, miss-latency histogram, served-age histogram |
| a database change helped | `EXPLAIN (ANALYZE, BUFFERS)` before and after, plus the latency histogram of the calling path |

## 6. Trade-offs to state

- **Every hand-off adds a hop**: the publisher's back-off and batching add delivery latency to buy
  a hot path with no client in it. Say which matters more for each data class.
- **Batching trades latency for throughput** at low rates, and can lower latency at high rates
  (librdkafka's own guidance). Measure at the real rate.
- **Durability costs a flush per commit**; group commit amortises it under concurrency. Relaxing it
  is a decision about which data may be lost, made per data class and written down.
- **In-place formats move cost from decoding to verification and evolution discipline**; parse-to-
  object formats move it to allocation, which arenas mostly remove.
- **On-Demand JSON validates only what it reads**; full validation (DOM) costs a full pass.
- **A cache is a second copy**: every gain in latency is paid in staleness, memory and
  invalidation code.
- **Licences change with versions** (Redis 7.4 and 8.0, TimescaleDB's `tsl` components, libzmq's
  move to MPL-2.0): check before a version becomes a dependency.

## Related skills

- `.claude/skills/cpp-low-latency-networking/SKILL.md`: sockets, event loops, kernel bypass and
  market-data codecs.
- `.claude/skills/cpp-lock-free-concurrency/SKILL.md`: the queues the hand-off is built on, and
  their verification.
- `.claude/skills/cpp-memory-allocators/SKILL.md`: arenas, pools and allocation counting.
- `.claude/skills/cpp-profiling-observability/SKILL.md`: `perf`, tracing, latency histograms and
  coordinated omission.
- `.claude/skills/cpp-security-hardening/SKILL.md`: parsers at trust boundaries, fuzzing, secrets in
  configuration.
- `.claude/skills/cpp-os-kernel-tuning/SKILL.md`: placing client and publisher threads away from hot
  cores.
- `.claude/skills/advanced-cpp-engineering/SKILL.md`: storage-engine internals and
  distributed-systems guarantees.
