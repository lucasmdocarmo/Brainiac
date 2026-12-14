# Cassandra and ScyllaDB, ClickHouse, time-series stores, kdb+, MongoDB, and in-process analytics

The Rust clients for the remaining stores, their state, and the few behaviours of each that
decide latency. Checked on 2026-11-30 against: the ScyllaDB Rust driver README and book
(load balancing, prepared statements) and docs.rs scylla 1.10.0; the Seastar
"Shared-nothing Design" page; the Apache Cassandra 5.0 documentation (data modelling,
compaction); the ClickHouse Rust client README and the ClickHouse documentation (bulk and
asynchronous inserts, primary indexes); the TimescaleDB README, `LICENSE` and Tiger Data
`CREATE TABLE` reference; the InfluxDB 3 Core README and documentation (write API, client
libraries) and the `influxdb3-client` README; KX's "C client for q" page; docs.rs for
`kdbplus` 0.3.9, `mongodb` 3.10.2, `arrow` 60.2.0, `polars` 0.55.2 and `datafusion` 56.0.0;
the crates.io API for versions and descriptions. No code here is compiled: none of these
crates is on the Rust Playground and each needs a server or large native dependencies.
Versions re-checked on 2026-12-07 (only `klickhouse` had a newer release).

## 1. Cassandra and ScyllaDB

| Crate | Version (date), MSRV | What it is |
|---|---|---|
| `scylla` | 1.10.0 (2026-11-06), 1.94 | "Async CQL driver for Rust, optimized for ScyllaDB, fully compatible with Apache Cassandra"; pure Rust, Tokio. Token-aware routing, and shard-aware and tablet-aware routing for ScyllaDB |
| `cdrs-tokio` | 10.0.0 (2026-11-04), 1.80 | "Async Cassandra DB driver written in Rust" |
| `cassandra-cpp` | 3.0.2 (2024-06-18) | Built "on top of the DataStax C++ driver"; a C++ build dependency, no release since 2024 |

ScyllaDB is "API-compatible with Apache Cassandra" and "embraces a shared-nothing
approach" (its README); it is written in C++ on the Seastar framework, whose documentation
describes a model that "shards all requests onto individual cores", one thread per core with
explicit message passing between them. The Rust driver's load balancing chooses a target
that is "a pair <node, optional shard>": with ScyllaDB it sends a request to the shard that
owns the data, so the request does not have to be forwarded between cores on the server.

From the driver's documentation:

- **Prepare once.** "Prepared statements provide much better performance": an unprepared
  statement with values costs "2 round trips" (the driver prepares it first for type
  safety) against 1 for a prepared one. "Repeatedly calling prepare() for the same
  statement before each execution wastes resources and significantly degrades
  performance": prepare at start-up and keep the `PreparedStatement`.
- **Routing.** The recommendation is the `DefaultPolicy` "with token-awareness enabled and
  latency-awareness disabled". Prepared statements carry the metadata that lets the driver
  compute the replicas, so token-aware routing depends on preparing.
- **Model by query** (Cassandra documentation): data modelling is "query-driven", tables are
  denormalised per access pattern, and the partition key decides placement. Keep partitions
  bounded (time buckets) and choose compaction for the workload (`database-design.md`).

## 2. ClickHouse

| Crate | Version (date) | What it is |
|---|---|---|
| `clickhouse` (repository `ClickHouse/clickhouse-rs`) | 0.15.3 (2026-10-13), MSRV 1.89 | "Official pure Rust typed client". Uses the `RowBinaryWithNamesAndTypes` (default since 0.14, validates row types against the schema) or `RowBinary` format over HTTP; LZ4/ZSTD compression; TLS. A native TCP protocol is listed as planned |
| `klickhouse` | 0.17.0 (2026-12-02) | "Pure Rust SDK for working with Clickhouse with the native protocol" |

ClickHouse is built for large batched writes and analytical reads, and its documentation is
explicit about the write side:

- **Batch.** "Inserting data in batches of at least 1,000 rows, and ideally between
  10,000-100,000 rows", and about one insert query per second, because every insert creates
  parts that background merges must combine.
- **The client's `Inserter`** (feature `inserter`) does this: it keeps one `INSERT` open and
  ends it in `commit()` when `max_rows`, `max_bytes` or `period` is reached, so all rows
  between thresholds go into one statement. Call `end()` to flush on shutdown.
- **Server-side batching** (`async_insert=1`) buffers small inserts on the server. With the
  default `wait_for_async_insert=1` the client is acknowledged after the flush to disk;
  `wait_for_async_insert=0` acknowledges on buffering, which the documentation calls "very
  risky": no guarantee of persistence, errors only at flush time. Its "strong
  recommendation" is `async_insert=1,wait_for_async_insert=1`.
- **Validation trade.** Plain `RowBinary` skips schema validation "which can potentially lead
  to increased performance", at the cost of unclear errors when the Rust row type and the
  table drift apart; the README recommends tests that check them.

## 3. Time-series stores

- **TimescaleDB** is "a PostgreSQL extension": use the PostgreSQL clients and rules
  (`postgres-and-sql.md`). Hypertables partition by time into chunks and convert older
  chunks to a compressed columnstore; continuous aggregates refresh rollups incrementally.
  Licensing is split between Apache 2.0 and the Timescale License (`tsl` directory)
  (`database-design.md`).
- **InfluxDB 3 Core** (MIT or Apache-2.0) is "built with Rust, Apache Arrow, DataFusion",
  stores Apache Parquet files on object storage or local disk, accepts line protocol over
  HTTP (port 8181) and answers SQL, InfluxQL and Flight SQL. Writes go to
  `/api/v3/write_lp`: with `no_sync=false` (the default) a write is acknowledged "after WAL
  persistence completes", with `no_sync=true` "before"; `accept_partial` (default true)
  decides whether a batch with bad lines is partly accepted. The InfluxDB 3 documentation
  lists `influxdb3-client` (0.3.0, 2026-08-27, repository `InfluxCommunity/influxdb3-rust`) as
  its Rust client library; it writes over HTTP and queries over Arrow Flight. Batch points
  per request, as with ClickHouse.
- **kdb+** is reached from C through KX's C API (`k.h`, linking `c.o` for standalone clients
  such as feed handlers). The Rust crates are small: `kdbplus` 0.3.9 (2024-06-29) offers an
  IPC client and an API for building q shared libraries; `kdb` 0.3.0 (2021) is older. The
  `kx` crate is unrelated (it switches Kubernetes contexts), and a `kx-rs` crate does not
  exist. Evaluate `kdbplus` against KX's licence and your q version, or write a thin FFI
  layer over `k.h` yourself (`.claude/skills/rust-unsafe-ffi-security/references/ffi.md`).

## 4. MongoDB

`mongodb` 3.10.2 (2026-11-19) is "the officially supported MongoDB Rust driver"; its
documentation gives the MSRV as 1.94.1 and MongoDB 4.4 as the oldest supported server. The
API is async (a blocking API behind the `sync` feature). A `Client` "uses `std::sync::Arc`
internally" and is meant to be created once and cloned into tasks; the documentation
suggests typed collections (`Collection<T>` with your own `Serialize`/`Deserialize` type)
over `Document` to cut BSON conversion work. Creating a client per request, as some older
book examples do, pays for connection and topology discovery every time.

## 5. In-process analytics: Arrow, Polars, DataFusion

| Crate | Version (date), MSRV | What it is |
|---|---|---|
| `arrow` | 60.2.0 (2026-11-21), 1.88 | "A complete, safe, native Rust implementation of Apache Arrow": columnar in-memory arrays. "Only little-endian platforms are officially supported" |
| `parquet` | 60.2.0 | Parquet files, same repository |
| `polars` | 0.55.2 (2026-08-06) | DataFrames "based on Apache Arrow's memory model"; the lazy API is recommended (queries optimised before running); features are opt-in to limit compile time; SIMD paths need the `nightly` feature |
| `datafusion` | 56.0.0 (2026-11-24), 1.95 | "An extensible query engine written in Rust that uses Apache Arrow as its in-memory format": SQL and DataFrame APIs, CSV, Parquet, JSON, Avro |

These are batch tools: they pay off when an operation touches many rows of a column at once
(end-of-day analytics, backtests, aggregations over captured data), and their dependency
trees and compile times are large. They do not belong on a per-message path. A common
split is a hot path that writes fixed-size records to a log and an analytics job that reads
the log into Arrow batches.

## Sources

- ScyllaDB Rust driver: README (repository `scylladb/scylla-rust-driver`), book pages
  "Load balancing" and "Prepared statements"; docs.rs scylla 1.10.0. seastar.io
  "Shared-nothing Design".
- Apache Cassandra 5.0 documentation: data modelling introduction, compaction overview.
- ClickHouse Rust client README; ClickHouse documentation "Bulk inserts", "Asynchronous
  inserts (async_insert)", "A practical introduction to primary indexes in ClickHouse".
- TimescaleDB README and `LICENSE`; Tiger Data documentation, `CREATE TABLE`.
- InfluxDB 3 Core README (repository `influxdata/influxdb`); docs.influxdata.com: InfluxDB 3
  Core overview, "Write data using the /api/v3/write_lp endpoint", "Client libraries";
  `influxdb3-client` README.
- code.kx.com "C client for q"; docs.rs kdbplus 0.3.9.
- docs.rs mongodb 3.10.2 (crate page, `Client`).
- docs.rs arrow 60.2.0, polars 0.55.2, datafusion 56.0.0.
- crates.io API: versions, dates, MSRVs and descriptions (including `kx`, `klickhouse`,
  `cdrs-tokio`, `cassandra-cpp`).
