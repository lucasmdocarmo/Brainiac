# Log: `rust-data-messaging` skill (new)

Date: 2026-11-30. Scope: `kit/.claude/skills/rust-data-messaging/` (`SKILL.md`, `NOTICE.md`
and thirteen files under `references/`). The skill is new; nothing was imported. It serves
item 15 and Parts V and VIII of the maintainer's master guideline, Rust column, as task R8
specifies.

## How the content was verified

- **Toolchain:** the Rust Playground, stable channel, rustc 1.100.1, edition 2024; rustfmt and
  Clippy of that toolchain with default lints; Miri on the Playground's nightly, once with
  `"aliasingModel": "stacked"` and once with `"tree"`.
- **Crates as resolved by the Playground:** serde 1.0.229, serde_json 1.0.154, tokio 1.54.1,
  tokio-postgres 0.7.18, futures 0.3.34. Every other crate in the skill is absent from the
  Playground's crate list (checked against `play.rust-lang.org/meta/crates`), so its calls were
  checked on docs.rs only, and no code using it appears in the skill.
- **Published text is what was compiled.** Each example was written as a file, formatted with
  the Playground's rustfmt, checked, and inserted into the reference by a build script. After
  the last edit a second script extracted every `rust` block from the published files and sent
  each one to `/format` (must come back unchanged), `/clippy`, `/execute` (binaries) and, when it
  contains `unsafe`, to `/miri` with both aliasing models.
- **Web sources** were fetched with curl on 2026-11-30 and searched for the statements used;
  quotations in the skill are short and attributed. Repository activity came from each
  repository's commit feed (`commits.atom`) and the crates.io API.
- **Books** were searched for their chapters on databases, caching, messaging and serde; the
  relevant passages were read in the book text. No text or code from them is in the skill.

## Results: 5 Rust blocks

| File | Block | Run | Clippy | Miri (stacked / tree) |
|---|---|---|---|---|
| `serde-and-json.md` | 1 allocation counts for serde_json decoding | ok (debug and release give the same counts) | clean | clean / clean |
| `binary-formats-and-evolution.md` | 1 schema evolution with serde and JSON | ok | clean | no `unsafe` (`forbid(unsafe_code)`); also ran clean under both models |
| `off-the-hot-thread.md` | 1 hand-off with linger batching and per-thread allocation counter | ok, debug and release (drops differ by run) | clean | clean / clean (with the `cfg(miri)` sizes) |
| `postgres-and-sql.md` | 1 tokio-postgres prepare, pipelining, binary COPY | compiled as a library, not run (no server) | clean | no `unsafe` |
| `caching.md` | 1 sharded cache with single-flight, TTL jitter, CLOCK eviction | ok (paused Tokio clock) | clean | no `unsafe` (`forbid(unsafe_code)`); an extra Miri attempt timed out on the Playground (1 000 tasks, 2 000 keys) |

All five were also re-extracted from the published files after the last edit and re-checked:
rustfmt unchanged, Clippy clean, run results as above.

Measured values quoted in the text come from these runs and are labelled as one run on the
Playground's shared machine: serde_json allocation counts (identical in debug and release),
the nesting limit (127 levels parse, 128 fail), `size_of::<serde_json::Value>()` = 32, the
hand-off's 0 allocations for `std::sync::mpsc::sync_channel` against 127 for Tokio's bounded
`mpsc` while filling 4 096 slots, and the cache's expiry spread.

Two probes were run and not published: one isolating which `IgnoredAny` payload shapes
allocate in serde_json (nested containers: 1 allocation; flat payloads: 0), used for one
table row; one confirming that disjoint mutable field borrows compile, used to check a book
claim (below).

### Not compiled or not executed, and why

- **Every crate except serde, serde_json, tokio and tokio-postgres**: not on the Playground.
  rdkafka, rocksdb, heed, zmq and Google's protobuf also need C or C++ libraries. The skill
  contains no code for them; method and type names were read on docs.rs at the versions
  named.
- **The tokio-postgres example** was compiled (and linted) as a library; running it needs a
  PostgreSQL server.
- **Shell commands, SQL and server settings** (`kafka-consumer-groups.sh`, `redis-cli`,
  `SLOWLOG`, `LATENCY`, `EXPLAIN`, `CREATE INDEX`, `synchronous_commit` and the others):
  quoted from the systems' documentation, marked as not executed.
- **Miri for the hand-off program** ran with the smaller sizes the program selects under
  `cfg(miri)` (64 slots, 600 records); the full-size run timed out on the Playground's Miri.

## Sources per file

| File | Primary sources |
|---|---|
| `SKILL.md` | The references below; `.claude/rules/hot-path.md`, `.claude/rules/performance.md` and `.claude/braniac/BRANIAC.md` for consistency |
| `serde-and-json.md` | serde.rs (lifetimes, field, container and variant attributes, enum representations); docs.rs serde_json 1.0.154 (`from_reader`, `from_slice`, `Deserializer::disable_recursion_limit`, `StreamDeserializer`, `RawValue`, `Map`, feature list) and its `Cargo.toml` and `src/map.rs` at v1.0.154; serde 1.0.229 `private/de.rs` (`TaggedContentVisitor`); simd-json README and docs.rs 0.19.0; sonic-rs README |
| `parsers.md` | docs.rs nom 8.0.0, winnow 1.0.5, chumsky 0.14.2, logos 0.16.1 (and README), tree-sitter 0.27.2, pest 2.9.7, memchr 2.8.3; tree-sitter.github.io |
| `binary-formats-and-evolution.md` | prost README, docs.rs prost 0.14.6 (`Message`) and prost-build (`Config::bytes`), tokio-rs/prost issue #2; protobuf.dev (proto3 guide, best practices, Rust reference, building Rust protos, Rust design decisions); flatbuffers.dev (Evolution, Rust) and docs.rs flatbuffers 25.12.19 (`FlatBufferBuilder`); capnproto.org schema language and docs.rs capnp 0.28.3 (`ReaderOptions`); docs.rs rkyv 0.8.18 and rkyv.org FAQ; bincode 3.0.0 source and RUSTSEC-2025-0141; postcard README and wire format; Cargo Book (pre-release requirements) |
| `off-the-hot-thread.md` | std source at tag 1.100.1 (`sync/mpmc/array.rs`, `waker.rs`, `context.rs`, `sys/sync/thread_parking/mod.rs`, `futex.rs`); docs.rs tokio 1.54.1 (`sync::mpsc` "Allocation behavior"); rust-rdkafka 0.40.0 `src/producer/base_producer.rs`; docs.rs redis 1.8.3, tokio-postgres 0.7.18, rocksdb 0.25.0; RocksDB wiki "Write Stalls"; `zmq_socket(3)` |
| `kafka.md` | docs.rs rdkafka 0.40.0 (producer and consumer modules and types, `BorrowedMessage`, `ClientContext`, `ConsumerContext`, `Consumer`, `StreamConsumer::split_partition_queue`) and README; librdkafka v2.16.0 `CONFIGURATION.md` and `INTRODUCTION.md`; crates.io dependency data (rdkafka-sys 4.11.1+2.16.0); Kafka 4.4 documentation (design, producer configs) and downloads page; rskafka README |
| `brokers.md` | api.zeromq.org (`zmq`, `zmq_socket`, `zmq_setsockopt`), libzmq releases; READMEs and docs.rs for zmq 0.10.0, zeromq 0.7.0, tmq 0.5.0, lapin 4.13.0, amqprs 2.1.5, async-nats 0.53.0, fe2o3-amqp 0.18.4; rabbitmq.com (confirms and acknowledgements, prefetch, quorum queues, streams, release information); docs.nats.io (core NATS, JetStream, streams); flink.apache.org and the Flink Kafka connector page; airflow.apache.org (3.4.0) and the Kubernetes provider's operators page |
| `redis-valkey.md` | redis.io (pipelining, RESP specification, Streams, Pub/Sub, Lua scripting, diagnosing latency, latency monitor, `SLOWLOG GET`, client-side caching, licences); valkey.io and Valkey README; docs.rs redis 1.8.3 (crate page, `MultiplexedConnection`, `AsyncPushSender`, `AsyncConnectionConfig`, `Pipeline`); fred README and commit feed |
| `postgres-and-sql.md` | PostgreSQL 19 (architecture, `max_connections`, `PREPARE`, `plan_cache_mode`, `statement_timeout`, populating a database, asynchronous commit, WAL configuration, libpq pipeline mode, protocol message flow and cancellation, versioning); docs.rs tokio-postgres 0.7.18, sqlx 0.9.1 (crate, README, `query!`, `PgConnectOptions`, `PoolOptions`), diesel 2.4.0, diesel-async 0.10.0, deadpool-postgres 0.14.2, bb8 0.9.1 |
| `database-design.md` | PostgreSQL 19 (index-only scans, partial indexes, BRIN, partitioning, WAL, `EXPLAIN`, `pg_stat_statements`) and the `EXPLAIN` pages of 17 and 18; RocksDB wiki (tuning guide, compaction, WAL performance, write stalls); LMDB documentation; Cassandra 5.0 (data modelling, compaction); ClickHouse (primary indexes, bulk inserts, asynchronous inserts); TimescaleDB README, `LICENSE`, Tiger Data `CREATE TABLE` |
| `embedded-stores.md` | RocksDB wiki and `HISTORY.md`; docs.rs rocksdb 0.25.0 (`DBCommon`, `WriteOptions`), READMEs of rust-rocksdb and its fork, crates.io dependency data; LMDB documentation (overview, `mdb_env_set_mapsize`); docs.rs heed 0.23.1 and heed-types 0.21.0; READMEs of redb, fjall, sled |
| `distributed-and-analytical-stores.md` | ScyllaDB Rust driver README and book; ScyllaDB README; seastar.io "Shared-nothing Design"; Cassandra 5.0 documentation; ClickHouse Rust client README and ClickHouse documentation; TimescaleDB README; InfluxDB 3 Core README and docs.influxdata.com (write API, client libraries), influxdb3-client README; code.kx.com "C client for q"; docs.rs kdbplus 0.3.9, mongodb 3.10.2 (crate, `Client`), arrow 60.2.0, polars 0.55.2, datafusion 56.0.0; crates.io descriptions |
| `caching.md` | docs.rs and READMEs: moka 0.12.16, mini-moka, quick_cache 0.7.0, foyer, dashmap 6.2.1, lru; docs.rs tokio 1.54.1 (`OnceCell::get_or_try_init`, `Mutex`); std `HashMap`; Caffeine wiki (Efficiency, Design); arXiv 1512.00727; PVLDB 8(8) p. 886; s3fifo.com; usenix.org NSDI 2024 SIEVE page; pkg.go.dev singleflight; redis.io client-side caching |
| `measuring-and-review.md` | librdkafka `INTRODUCTION.md`; Kafka 4.4 "Basic Kafka Operations"; redis.io latency pages and `SLOWLOG GET`; PostgreSQL 19 `EXPLAIN` and `pg_stat_statements`; RocksDB wiki |

## Errors found in the inputs

### Master guideline

- **"kx-rs / kdbplus crates"**: no crate named `kx-rs` exists on crates.io; the crate `kx`
  (1.3.0) is an unrelated tool that switches Kubernetes contexts. The Rust kdb+ crates are
  `kdbplus` 0.3.9 (2024-06-29) and `kdb` 0.3.0 (2021), both little used.
- **Kafka "Zero-copy batching"**: librdkafka can avoid copying payloads "if so desired by the
  application", but rust-rdkafka 0.40.0 always passes `RD_KAFKA_MSG_F_COPY` (librdkafka copies
  key and payload) and allocates a `CString` for the topic on every `send` (source,
  `base_producer.rs`). Not zero-copy from Rust.
- **Kafka "linger.ms vs throughput tuning"** implies a simple trade; librdkafka documents that
  at high throughput a higher `linger.ms` can also lower latency. Stated with the source.
- **"Rust: redis-rs, fred"**: the crate is published as `redis`; `fred` has had no release or
  commit since 2025-02-27.
- **"ZeroMQ ... IPC/TCP/PGM multicast ... Rust: zmq / tmq"**: `zmq` has not released since
  2022-11 (last commit 2025-05); the pure-Rust `zeromq` crate (not named in the guideline)
  supports TCP and IPC only.
- **Caching "Rust moka/dashmap/quick_cache"**: `dashmap` is a concurrent map with no eviction
  or expiry, not a cache.
- **"ScyllaDB is a C++ Seastar thread-per-core drop-in replacement"**: ScyllaDB's README says
  "API-compatible with Apache Cassandra" and "shared-nothing"; "drop-in replacement" is not a
  claim found in its documentation, so the skill uses the README's words.
- **"Redis / Valkey ... sub-ms reads"**: an unsourced performance figure; left out.
- **"EXPLAIN ANALYZE"**: correct, and since PostgreSQL 18 `BUFFERS` is included automatically
  with `ANALYZE`; the skill says so with the 17 and 18 pages as evidence.
- **The vendor messaging services in Part V** and the guideline's note on the vendor's AMQP
  1.0 client were left out (kit policy); `fe2o3-amqp` is described as the generic AMQP 1.0
  implementation it is.
- **Task text "bincode/postcard status"**: bincode 3.0.0 is a `compile_error!` crate and
  RUSTSEC-2025-0141 marks bincode unmaintained (the team considers 1.3.3 complete). The
  distributed-systems reference of `advanced-rust-engineering` already says "unmaintained";
  it is consistent with this skill.

### Books

- **"Rust Web Programming" (Flitton, 3rd edition, 2026), chapter 12** calls Redis "an open
  source" store and attributes its speed to a "single-threaded design". Per redis.io's licence
  page, Redis 7.4.x to 7.8.x were offered only under RSALv2 or SSPLv1, which Redis itself says
  are not open source licences; Redis 8 added AGPLv3 as an option. Redis's latency
  documentation calls the design "mostly single threaded". The chapter's claim that sharding
  lets Redis "handle millions of requests per second" has no source and is not used.
- **"Rust Web Programming", chapter 9** builds a global `LazyLock<PgPool>` with
  `connect_lazy`. Not an error, but per sqlx's documentation `connect_lazy` opens no
  connection until one is needed, so the first requests pay for connecting; the skill's pool
  rules say to warm the pool.
- **"Rust Web Development with Rocket" (Murti, 2022)** lists ZeroMQ among "message broker
  applications". ZeroMQ is a messaging library with no broker (`zmq(7)`; the zmq.rs README:
  "a high-performance asynchronous messaging library"). The book uses sqlx 0.5.7; the current
  release is 0.9.1.
- **"Rust Cookbook" (Dhinakaran, 2017)**: the MongoDB recipes open a new client connection
  inside every request handler and use a 2017-era synchronous driver API
  (`mongodb::db::ThreadedDatabase`). The official driver (3.10.2) is async, and its `Client`
  "uses `std::sync::Arc` internally" so that one instance is shared.
- **"Design Patterns and Best Practices in Rust" (Williams, 2026), chapter 9, "Pack
  lightly"**: says that two fields of one struct cannot be borrowed mutably at the same time
  and that `&mut self.messages` and `&mut self.metrics` cannot be passed to two functions "in
  the same scope". That is wrong: borrows of disjoint fields are allowed; a probe that takes
  both borrows and passes them to two functions compiled and ran on the Playground (stable
  1.100.1). The book's remedy wraps each field in `Arc<Mutex<_>>` or `Arc<RwLock<_>>`, which
  adds a lock to every message, and its `publish_and_record` clones the message, at odds with
  the chapter's zero-copy aim. The skill's hand-off pattern avoids both.
- **"Programming Rust" (Blandy and Orendorff, 2018)** describes deriving serde traits as
  needing "a few extra steps" "as of Rust 1.17": outdated (serde's `derive` feature today); not
  used.

### Documentation that disagrees with releases

- **flatbuffers.dev** documents `FlatBufferBuilder::with_internal_capacity` and related
  constructors; the 25.12.19 crate on crates.io does not have them. The skill says so.
- **mongodb**: crates.io records `rust_version` 1.88 for 3.10.2 while the crate documentation
  states an MSRV of 1.94.1; the skill quotes the documentation.
- **Google's `protobuf` 4.x** versions carry a `-release` suffix, a pre-release in semantic
  versioning, so crates.io lists 3.7.2 as the newest stable version and a `"4"` requirement
  does not select 4.x (Cargo Book). The skill explains this rather than giving a version
  requirement.

## Left unconfirmed

Nothing is marked unconfirmed. Statements that could not be confirmed were removed instead:
a Java-client default for the partitioner, compression and in-flight requests (only the Java
defaults found on the Kafka 4.4 configuration page are quoted), the default TimescaleDB chunk
interval, the mechanism of the SIEVE algorithm beyond its abstract, the reason the `influxdb`
crate's README gives for its supported server versions (it states none; the crate is not
recommended), and any latency or throughput figure from a README or vendor page.

## For the coordinator

- No root file was changed. The new skill needs the usual entries in `README.md`,
  `CHANGELOG.md` and `docs/roadmap.md`, and a version bump if the maintainer counts it as
  user-visible.
- No third-party content was imported; `THIRD-PARTY-NOTICES.md` needs nothing. `NOTICE.md` in
  the skill lists the books.
- `bash eng/check-kit.sh` passes with the skill in place.
- The C++ kit's sibling `cpp-data-messaging` was neither read nor used.

## Final revision (2026-12-07)

An independent second read of every file, start to end. Toolchain: the Rust Playground,
stable 1.100.1, rustfmt and Clippy 0.1.100; Miri on nightly 1.102 with Stacked and Tree
Borrows. The Playground resolved serde 1.0.229, serde_json 1.0.154, tokio 1.54.1 and
tokio-postgres 0.7.19 (read from registry paths in compiler messages).

### Errors found and fixed

- **`caching.md`, quick_cache's policy.** The eviction table said "quick_cache implements"
  S3-FIFO. Its crate documentation (0.7.0 and 0.8.0) describes "a modified version of the
  Clock-PRO algorithm, very similar to the later published S3-FIFO algorithm"; only its
  README labels it S3-FIFO. Both rows now say what each source says.
- **`kafka.md`, a misquotation.** "the single most important configuration property" is not
  librdkafka's wording ("The single most important configuration properties for performance
  tuning is `linger.ms`"); replaced by a paraphrase.
- **`off-the-hot-thread.md`, `let _ = THREAD_ALLOCATIONS.try_with(...)`** twice without a
  comment saying why the `Result` may be dropped; comments added (it fails only during
  thread teardown, when an uncounted allocation is acceptable for a counter).
- **Line wrapping** of three over-long lines (`brokers.md` Flink paragraph,
  `binary-formats-and-evolution.md` bincode paragraph, `caching.md` XFetch and sources).

### Versions updated (crates.io, 2026-12-07)

tokio-postgres 0.7.19 and postgres 0.19.15 (2026-12-03); diesel 2.4.1 and diesel-async 0.10.1
(2026-12-04); deadpool-postgres 0.15.0 (2026-12-02; `RecyclingMethod` and `prepare_cached`
unchanged, read on docs.rs); redis 1.8.4 (2026-12-06), with 2.0.0-rc.5 (MSRV 1.96) noted;
capnp 0.28.4; quick_cache 0.8.0 (released today, MSRV 1.95; same loading API: `get_or_insert_with`,
`get_value_or_guard`, `try_*`); logos 0.16.2; memchr 2.8.4; klickhouse 0.17.0; the
`zaidoon1/rust-rocksdb` fork 0.55.0 with `rust-librocksdb-sys` 0.50.0+11.14.0; redb 5.0.1;
RocksDB 11.16.0 (HISTORY.md, 2026-12-03). serde_json 1.0.155 to 1.0.157 appeared on 2026-12-06
and 07; their release notes were read and do not touch the measured paths, which
`serde-and-json.md` now says.

### Re-verified and found correct

- **librdkafka v2.16.0 `CONFIGURATION.md`** (still the latest release; rdkafka-sys
  4.11.1+2.16.0): every default in `kafka.md` (`linger.ms` 5, `batch.num.messages` 10000,
  `batch.size` 1000000, `compression.codec` none, `acks` -1, `enable.idempotence` false,
  `max.in.flight` 1000000, `retries` 2147483647, `message.timeout.ms` 300000, queue limits
  100000 and 1048576 KiB, `socket.nagle.disable` true, `partitioner` consistent_random,
  `max.poll.interval.ms` 300000, `session.timeout.ms` 45000, `isolation.level`
  read_committed, `fetch.wait.max.ms` 500, `fetch.min.bytes` 1, `queued.min.messages`
  100000, `queued.max.messages.kbytes` 65536, `fetch.queue.backoff.ms` 1000, `check.crcs`
  false, `auto.offset.reset` largest, `partition.assignment.strategy` range,roundrobin,
  `group.protocol` classic "but will change to consumer in next releases",
  `auto.commit.interval.ms` 5000, `statistics.interval.ms` 0); `INTRODUCTION.md` quotations
  (5 ms general purpose, >= 50 ms for throughput, "0 or 0.1", "Does NOT cover the
  exactly-once consumer case"). rdkafka 0.40.0 `FutureProducer::send` queue_timeout and
  `send_result`, `StreamConsumer::recv` "cancellation safe", `split_partition_queue` advice.
  Kafka 4.4 design page ("on the order of 10 ms", Java default `read_uncommitted`,
  "requires cooperation"); 4.4.0 is the newest release.
- **PostgreSQL 19** (released 2026-11-19 per the versioning page; 14 is out of support):
  first five executions with custom plans; asynchronous commit "data loss, not data
  corruption", three times `wal_writer_delay`; `EXPLAIN` options; `pg_stat_statements` is
  F.34 and needs `shared_preload_libraries`. tokio-postgres: "without three round trips (for
  prepare, execute, and close)"; requests sent when first polled.
- **RocksDB wiki**: write stalls ("typically 1ms", "blocked indefinitely", `no_slowdown`,
  not batched); tuning guide example (space amplification 1.14, write amplification 33,
  `iostat`); compaction taxonomy (RocksDB's level style is tiered+leveled).
- **Brokers**: `zmq_socket` (PUB "shall never block", PUSH "messages are not discarded",
  undefined behaviour across threads), `zmq_setsockopt` ("as much as 90% lower",
  `ZMQ_CONFLATE`); libzmq 4.3.5 still the latest release; RabbitMQ confirms page (factor of
  250, "unsafe and not suitable for all workloads", 100 through 300, prefetch of 1,
  quorum-queue cap 2,000), quorum queues page (default choice, mirroring removed in 4.0),
  RabbitMQ 4.4.1 the latest; NATS core at-most-once, JetStream duplicate window 2m0s,
  `async-nats` capacities 2048 and 65536, `nats` crate deprecated; Airflow 3.4.0 the latest
  stable (3.4.1 is a release candidate).
- **Redis**: licence page (7.2 BSD-3-Clause, 7.4.x to 7.8.x RSALv2 or SSPLv1, 8 and later
  tri-licence with AGPLv3); Streams idempotency commands from 8.6.0; redis 1.8.4 quotations
  (pooling, default timeouts, pipelines, cancellation, push sender, `cache-aio`
  experimental, `io::tcp::TcpSettings`); Valkey 9.2.1 (2026-11-26); fred has no commit since
  2025-02-27.
- **serde and serde_json**: container-attribute warning on `untagged`, `from_reader`
  "counter to intuition", `RawValue` "does not require memory allocation", the
  `float_roundtrip` comment in `Cargo.toml` at v1.0.154 ("approximately 2x"); sonic-rs README
  (tape, "maybe very slower", `target-cpu=native`).
- **Binary formats**: RUSTSEC-2025-0141 (reported 2025-12-16, issued 2026-01-07, 1.3.3
  complete, alternatives wincode, postcard, bitcode, rkyv); protobuf 4.36.2-release as a
  pre-release with 3.7.2 the max stable.
- **Stores and caches**: TimescaleDB 2.23.0 partitioning default; ClickHouse batch sizes and
  key-order advice; heed 0.23.1 `unsafe fn open` and `map_size`; rocksdb 0.25.0
  `set_no_slowdown` and `set_low_pri`; moka 0.12.16 `get` with `Equivalent` and the `Arc`
  advice; Caffeine "4-bit CountMinSketch"; the other crate versions in every table
  unchanged.

### Run today (stable 1.100.1)

| File | Block | Result |
|---|---|---|
| `serde-and-json.md` | allocation counts | debug and release: identical counts to the table (2, 0, error, 0, 2, 3, 1, 12, 0/1/1; 127 ok, 128 fails); rustfmt unchanged; Clippy clean; Miri clean under Stacked and Tree |
| `binary-formats-and-evolution.md` | schema evolution | output as described; Clippy clean |
| `off-the-hot-thread.md` | hand-off | 0 against 127 allocations; hot thread 0; debug dropped 1904, release 19480 (scheduling-dependent, as the text says); Clippy clean; Miri clean under Stacked and Tree with the `cfg(miri)` sizes |
| `postgres-and-sql.md` | tokio-postgres library | compiles against 0.7.19 (library and test harness), Clippy clean |
| `caching.md` | sharded cache | every assertion passes (one load for 1000 misses, expiry spread 60.098 s to 65.987 s, 512 entries); Clippy clean |

Nothing in this skill is left unconfirmed.
