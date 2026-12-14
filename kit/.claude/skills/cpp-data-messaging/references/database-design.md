# Database design for performance

Checked on 2026-11-30 against the PostgreSQL 19 documentation ("Index-Only Scans and Covering
Indexes", "BRIN Indexes", "Table Partitioning", "Asynchronous Commit", `EXPLAIN`, "Using EXPLAIN",
`PREPARE`) and the 18.0 release notes, the PgBouncer reference, the RocksDB wiki, `lmdb.h`, the Redis
latency documentation, the InfluxDB 3 write API documentation, the ClickHouse guides on insert
strategy and sparse primary indexes, and the Apache Cassandra data-modelling introduction. Each
statement names the database it holds for: the same word (index, partition, sync) means different
things in different engines.

The internals behind these choices (B-tree versus LSM, MVCC, WAL and recovery, the optimizer) are
in `.claude/skills/advanced-cpp-engineering/references/database-internals.md`. This file is the
practical layer: the decisions that set a data path's latency, and the database's own documentation
for each.

## 1. Start from the access paths

Write down, before the schema, every query the latency path depends on: its filter, its sort, its
result size, its rate, and its budget. Then choose the engine and the keys so that each of those
queries reads as little as possible. A design argued from the queries can be checked with
`EXPLAIN`; one argued from the entities cannot.

## 2. Indexes (PostgreSQL)

- **A B-tree index serves equality, ranges and order on its leading columns.** Composite indexes
  are ordered: put the columns compared with `=` first, the range or sort column after.
- **Covering indexes**: `CREATE INDEX ... ON t (key) INCLUDE (payload)` stores extra columns so that
  a query can be answered by an index-only scan. Two documented limits: the payload columns are
  "never used to guide index scans", and the scan still visits the table for any page whose
  visibility-map bit is not set (recently changed pages), so the benefit depends on how fast the
  table changes. Wide payload columns bloat the index and slow searches.
- **Partial indexes**: `CREATE INDEX ... WHERE condition` indexes only the rows a hot query needs
  (open orders, unprocessed events), smaller and cheaper to maintain; an index-only scan can use a
  partial index's predicate.
- **BRIN**: "designed for handling very large tables in which certain columns have some natural
  correlation with their physical location within the table", such as an append-only time column.
  It stores a summary (for ordered types, the minimum and maximum) per range of pages; it is very
  small and lets a scan skip ranges that cannot match.
- **Every index costs every write** that touches its columns, and memory to stay cached. Keep an
  index only for a query that needs it; check usage statistics before adding the next one.

## 3. Partitioning and sharding keys

PostgreSQL declarative partitioning ("Table Partitioning", best practices):

- Partition by the column "which most commonly appear[s] in `WHERE` clauses", so that pruning
  removes partitions; pruning happens at planning and, for parameters and joins, at execution.
- Plan retention into the scheme: "an entire partition can be detached fairly quickly", and
  dropping a partition deletes its rows without row-by-row work. `DETACH PARTITION ... CONCURRENTLY`
  takes a weaker lock on the parent than a plain detach or a `DROP TABLE` of the partition.
- Too many partitions cost planning time and memory per session, especially when pruning leaves
  many; the planner handles "up to a few thousand partitions fairly well" when queries prune all
  but a few.

Distributed stores:

- Cassandra (and ScyllaDB) place data by partition key ("A partition key is used to partition data
  among the nodes"), so a query that names its partition key reads from one replica set; keep the
  number of partitions a query reads small. The Cassandra documentation's guideline is to keep a
  partition below 100,000 values and 100 MB on disk: bucket a time series by time inside the key
  (instrument and day, not instrument alone).
- ClickHouse's MergeTree stores rows "in lexicographical order (ascending) by the primary key
  columns" with a sparse index of one mark per granule (8192 rows by default); put the columns
  queries filter on into the key, ordered by ascending cardinality.
- In any store that partitions by key range, a key that only increases (a timestamp, a sequence)
  sends every new row to the last range; that partition becomes the write hot spot.

## 4. Durability against latency: what an acknowledged write survives

| System and setting | Acknowledged when | Lost if the server process crashes | Lost if the machine crashes |
|---|---|---|---|
| PostgreSQL, `synchronous_commit = on` (default) | the commit's WAL is flushed | nothing | nothing |
| PostgreSQL, `synchronous_commit = off` | before the flush | commits whose WAL was not yet flushed (the window is at most about three times `wal_writer_delay`): "data loss, not data corruption" | the same |
| PostgreSQL, `fsync = off` | — | — | possibly "arbitrarily bad corruption": never for data you keep |
| RocksDB, `sync = false` (default) | the write reached the operating system | nothing | the most recent writes |
| RocksDB, `sync = true` | after `fdatasync` | nothing | nothing |
| RocksDB, `disableWAL = true` | in the memtable | writes not yet flushed to files | the same |
| LMDB, default | after the data and meta-page syncs | nothing | nothing |
| LMDB, `MDB_NOMETASYNC` | after the data sync | nothing | possibly the last transaction (integrity kept) |
| Redis AOF, `appendfsync always` | after the `fsync`, before the reply | nothing | nothing |
| Redis AOF, `appendfsync everysec` (default) | before the `fsync` | not stated by the documentation | "you may lose 1 second of data" |
| InfluxDB 3, `no_sync=true` | before the WAL is persisted | writes not yet persisted | the same |
| ClickHouse, `async_insert=1, wait_for_async_insert=0` | when buffered on the server | the buffered data | the same |

PostgreSQL's `synchronous_commit` can be set per transaction (`SET LOCAL`), so one database can
keep full durability for orders and relax it for telemetry. Group commit (several transactions per
WAL flush in PostgreSQL, several writers per WAL write in RocksDB) is what makes durable commits
cheap under concurrency; it needs concurrency, which is another reason to batch.

## 5. Connections and pools

- A PostgreSQL connection is a server process. Keep a small pool of long-lived connections and
  queue in the application when it is exhausted, rather than opening more
  (`database-internals.md` has the PostgreSQL wiki's starting formula).
- PgBouncer in transaction mode shares server connections between transactions: no session state
  survives a transaction, and only protocol-level prepared statements are tracked
  (`max_prepared_statements`).
- Every pool has an acquisition wait: redis-plus-plus waits forever by default (`wait_timeout` 0),
  `mongocxx::pool::acquire` blocks when `maxPoolSize` is reached. Set the wait, size the pool for
  the threads, and keep acquisition off the hot thread.

## 6. Reading plans: `EXPLAIN (ANALYZE, BUFFERS)`

- `ANALYZE` runs the statement. For `INSERT`, `UPDATE`, `DELETE`, `MERGE`, wrap it:
  `BEGIN; EXPLAIN (ANALYZE, BUFFERS) ...; ROLLBACK;`.
- Since PostgreSQL 18, `ANALYZE` includes `BUFFERS` by default.
- Read, node by node: estimated rows against actual rows ("whether the estimated row counts are
  reasonably close to reality" is the first thing to look at); `loops` (actual time and rows are
  per-loop averages, multiply by `loops`); `Rows Removed by Filter` (rows read for nothing: an index
  or a better one is missing); the sort method (in memory or on disk); buffers `shared hit` (found in
  PostgreSQL's cache) against `read` (fetched from outside it) and `dirtied`/`written`.
  `track_io_timing` adds the time spent in I/O.
- `SERIALIZE` measures converting the output to text or binary, a cost plain `EXPLAIN ANALYZE`
  leaves out; network transfer is never measured.
- `TIMING OFF` when only row counts are needed: reading the clock per node "can slow down the query
  significantly on some systems". `EXPLAIN ANALYZE` itself adds overhead, so compare plans, not
  absolute times.
- Prepared statements: the first five executions are planned with their parameters, then a generic
  plan may take over (`plan_cache_mode`); check the plan after warm-up with `EXPLAIN EXECUTE`.

## 7. Time-series schemas

- **One narrow row per observation**: time, series key (instrument, sensor), values. Integers for
  identifiers; prices and quantities as scaled integers (`bigint`), not floating point; timestamps
  in UTC at one stated precision.
- **Partition by time** (PostgreSQL partitions or TimescaleDB hypertable chunks), retention by
  dropping or detaching old partitions, never by `DELETE`; a BRIN index on an append-ordered time
  column; B-tree indexes only for the lookups the access paths need.
- **Distributed stores**: the series key plus a time bucket as the partition key; ordered by time
  within the partition.
- **ClickHouse**: a sorting key that starts with the filtered columns of lowest cardinality (for
  example symbol, then time); inserts in large batches (`sql-and-analytics-clients.md`).
- **Roll-ups** for dashboards and analytics (continuous aggregates, materialized views) instead of
  scanning raw ticks per request.
- **Ingest in batches** with the database's bulk path (`COPY`, native blocks, pipelined prepared
  inserts), from a writer thread fed by a ring.

## 8. Mistakes

| Mistake | Consequence | Instead |
|---|---|---|
| designing tables before listing the queries | indexes and keys that serve no hot query | access paths first |
| composite index with the range column first | the equality columns cannot narrow the scan | equality columns first |
| a covering index on a table that changes constantly | index-only scans still visit the table | measure heap fetches in the plan |
| a partition per small time slice "for speed" | planning time and per-session memory grow | partitions sized to retention and pruning |
| deleting old time-series rows with `DELETE` | write load, bloat, vacuum work | drop or detach partitions |
| an unbounded partition key in Cassandra or ScyllaDB (instrument only) | partitions grow without limit | add a time bucket |
| `fsync = off` to make PostgreSQL faster | corruption after a machine crash | `synchronous_commit = off` per transaction where losing the last commits is acceptable |
| `EXPLAIN ANALYZE` on a write without a transaction | the write happens | `BEGIN; ... ROLLBACK;` |
| tuning from estimated costs only | plans that look good and run slowly | `ANALYZE, BUFFERS`, compared with the real latency histogram |
| one connection per request | process creation and authentication per request | a pool, with a bounded acquisition wait |

## Sources

- PostgreSQL 19 documentation: "Multicolumn Indexes", "Index-Only Scans and Covering Indexes", "BRIN Indexes", "Table
  Partitioning" (best practices, partition pruning, maintenance), "Asynchronous Commit", `EXPLAIN`,
  "Using EXPLAIN", `PREPARE`; release notes 18.0 (`BUFFERS` with `ANALYZE`).
- PgBouncer configuration reference.
- RocksDB wiki, "Basic Operations", "WAL Performance"; `include/rocksdb/options.h` (`WriteOptions`)
  at v11.13.2. LMDB 0.9.36 `lmdb.h`.
- redis.io, "Diagnosing latency issues" and "Redis persistence" (AOF `appendfsync`).
- InfluxDB 3 Core documentation, "Use the v3 write_lp API".
- ClickHouse documentation: "Selecting an insert strategy", "A practical introduction to primary
  indexes in ClickHouse" (sparse primary indexes).
- Apache Cassandra documentation, "Introduction" to data modelling.
- redis-plus-plus `README.md`; MongoDB C++ driver documentation, "Create a Connection Pool".
