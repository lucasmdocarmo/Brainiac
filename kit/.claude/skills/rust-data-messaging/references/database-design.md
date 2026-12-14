# Database design for performance

Storage engines and what they amplify, indexes, partitioning, the durability settings a
commit pays for, reading a query plan, and schemas for time series. Every claim is tied to
the database's own documentation: PostgreSQL 19 (and the 17 and 18 pages where behaviour
changed), the RocksDB wiki (tuning guide, compaction, WAL performance, write stalls), the
LMDB documentation, the Apache Cassandra documentation (data modelling, compaction), the
ClickHouse documentation (sparse primary indexes, bulk and asynchronous inserts) and the
TimescaleDB README and `CREATE TABLE` reference, all fetched on 2026-11-30. SQL and server
settings are quoted from those documents and were not executed here. Changing a production
database's settings is its owner's decision. Re-read on 2026-12-07 for the RocksDB figures
and compaction taxonomy, PostgreSQL 19 (`PREPARE`, asynchronous commit, `EXPLAIN`), the
TimescaleDB 2.23.0 partitioning default and the ClickHouse insert and key-order advice.

## 1. Storage engines: B+tree against LSM tree

| | B+tree, updated in place or copy-on-write | LSM tree |
|---|---|---|
| Examples | PostgreSQL heap and B-tree indexes; LMDB and redb (copy-on-write B+trees) | RocksDB, fjall, Cassandra, ScyllaDB |
| Writes | Find the page, change it (and log it); random I/O | Append to a log and a memtable; sorted files written in bulk and merged later by compaction |
| Reads | One root-to-leaf path | Memtable, then possibly several sorted files; Bloom filters skip files for point reads |
| Hidden cost | Page splits, vacuum or free-page tracking | Compaction: write amplification, and stalls when it falls behind |

RocksDB's tuning guide defines the three amplification factors used to compare engines:
**write amplification** (bytes written to storage per byte written to the database: 10 MB/s
written and 30 MB/s seen at the disk is 3), **read amplification** (disk reads per query)
and **space amplification** (bytes on disk per byte of data). Its worked example of leveled
compaction (level multiplier 10, 500 GB of data) arrives at a write amplification of about
33 and a space amplification of 1.14, and notes that Bloom filters cut point-read
amplification but do not help range scans. Measure yours: the guide says to divide the disk
write rate (`iostat`) by the database write rate, or read the `rocksdb.stats` property.

Compaction styles trade the three against each other (RocksDB "Compaction" page): leveled
"minimizes space amplification at the cost of read and write amplification"; tiered
(RocksDB's "Universal") "minimizes write amplification at the cost of read and space
amplification"; RocksDB's default style, `kCompactionStyleLevel`, is a tiered+leveled
hybrid; FIFO drops the oldest files.
Cassandra 5.0's documentation recommends its Unified Compaction Strategy "for new
workloads", keeps size-tiered as the default, describes leveled as "optimized for read heavy
workloads, or workloads with lots of updates and deletes", and time-window compaction as
"designed for TTL'ed, mostly immutable time-series data".

**For a latency budget the LSM tail risk is the write stall.** When flushes or compaction
fall behind, RocksDB slows writes (each write "will sleep for sometime (typically 1ms)") or
stops them "indefinitely" (wiki "Write Stalls"). `embedded-stores.md` shows the
`no_slowdown` write option that turns a stall into an immediate error.

## 2. Indexes (PostgreSQL)

- **Every index is secondary.** An ordinary index scan visits the index and then the table
  ("heap"). An **index-only scan** answers from the index alone, but only if the index has
  every column the query needs and the heap pages are marked all-visible in the visibility
  map, so it pays off on tables whose rows mostly do not change.
- **Covering indexes** add payload columns that are not part of the key:
  `CREATE INDEX ON orders (account_id) INCLUDE (status)`. The documentation advises being
  "conservative" with wide payload columns: they bloat the index.
- **Partial indexes** index only rows matching a predicate. A query for a common value does
  not use an index anyway, so leaving those rows out makes the index smaller and faster to
  maintain: `CREATE INDEX ON orders (created_at) WHERE status = 'open'`.
- **BRIN indexes** store a summary (for example minimum and maximum) per range of table
  pages. For columns correlated with physical order, such as an insert timestamp, the index
  is tiny and lets scans skip whole page ranges; it is "lossy", so matching pages are
  rechecked. `pages_per_range` trades index size against precision.
- **Every index is a cost on every write.** Bulk loads are faster when indexes are built
  after the load ("Populating a Database").

## 3. Partitioning and sharding keys

- **Declarative partitioning** splits a table by range, list or hash. With **partition
  pruning** (`enable_partition_pruning`, on by default) the planner skips partitions whose
  bounds cannot match the `WHERE` clause; check it in the plan.
- **Retention by partition.** Dropping or detaching a partition "is far faster than a bulk
  operation" and avoids "the VACUUM overhead caused by a bulk DELETE".
  `ALTER TABLE ... DETACH PARTITION ... CONCURRENTLY` avoids the exclusive lock on the parent
  that the plain form takes.
- **The key decides the hot spot.** In Cassandra data modelling is "query-driven": tables are
  designed per query, data is denormalised across them, and the partition key decides which
  nodes hold a row. A key that concentrates writes (one partition for "today", one key per
  popular symbol) creates a hot partition whatever the cluster size; add a bucket component
  (time bucket, hash suffix) and read across the buckets.

## 4. Durability settings and what they cost

PostgreSQL ("WAL Configuration", "Asynchronous Commit"):

| Setting | Default | Effect |
|---|---|---|
| `synchronous_commit` | `on` | `on`: commit waits for the local WAL flush (and for synchronous standbys if configured); `remote_apply` waits until standbys have applied it ("much larger commit delays"); `off`: no wait, loss window up to three times `wal_writer_delay`, never corruption. Settable per transaction: `SET LOCAL synchronous_commit TO OFF` |
| `wal_writer_delay` | 200 ms | How often the WAL writer flushes |
| `commit_delay` / `commit_siblings` | 0 / 5 | A delay before the WAL flush so more commits share it; "increases latency by up to the `commit_delay` for each WAL flush"; applied only when at least `commit_siblings` other transactions are active |
| `wal_compression` | `off` | Compresses full-page images in WAL (`pglz`, `lz4`, `zstd` where built in): less WAL volume, more CPU |
| `fsync` | `on` | Off risks "unrecoverable data corruption"; only for databases you can recreate |

RocksDB (wiki "WAL Performance"): `WriteOptions.sync = false` is the default; WAL writes go
to the OS page cache and are "not crash safe". With `sync = true` the WAL is fsynced before
the write returns, and concurrent writers are group-committed into one fsync. LMDB keeps no
write-ahead log at all: its pages are copy-on-write, "so no active data pages are ever
overwritten", which its documentation says removes the need for recovery after a crash.

Every durability choice is a statement about which writes may be lost in a crash. Write it
next to the setting.

## 5. Reading a plan

`EXPLAIN (ANALYZE, BUFFERS) <query>` runs the query and shows, per plan node, actual time,
rows and buffer usage:

- **`ANALYZE` executes the statement.** For `INSERT`, `UPDATE`, `DELETE`, `MERGE` the
  documentation's pattern is `BEGIN; EXPLAIN ANALYZE ...; ROLLBACK;`.
- **`BUFFERS`** reports shared blocks hit (found in PostgreSQL's cache), read, dirtied and
  written, and temporary blocks for sorts and hashes that spilled. Since PostgreSQL 18 it is
  included automatically with `ANALYZE` (the 17 documentation does not include it by
  default).
- **Estimated against actual rows** is the first thing to compare: a large difference means
  stale or insufficient statistics (`ANALYZE` the table) and is usually the cause of a bad
  join method.
- **Timing has a cost**: per-node timing "can slow down the query significantly on some
  systems"; `TIMING OFF` keeps row counts. `SERIALIZE` (with `ANALYZE`) adds the cost of
  converting output for the client, which plain `EXPLAIN ANALYZE` does not include. `WAL`
  reports WAL records and bytes generated.
- **Prepared statements**: `EXPLAIN (GENERIC_PLAN)` shows the plan used once the server
  switches to a generic plan (section 1 of `postgres-and-sql.md`).
- **Across the workload**: `pg_stat_statements` tracks planning and execution statistics of
  all statements; it must be in `shared_preload_libraries` (a server restart) and created
  with `CREATE EXTENSION` in the database. The server owner enables it.

## 6. Time-series schemas

- **Partition by time; drop by time.** In PostgreSQL, range partitions per day or month with
  a BRIN index on the timestamp; retention drops partitions. TimescaleDB automates this: a
  hypertable "automatically partitions your data by time" into chunks (since 2.23.0 on the
  first timestamp column by default) and a columnstore policy converts older chunks to a
  compressed columnar form; `segmentby` and `orderby` settings decide how. Its licence is
  split: Apache 2.0 outside the `tsl` directory, the Timescale License inside it (README,
  `LICENSE`).
- **Sort key = access path in ClickHouse.** MergeTree tables store each part sorted by the
  primary key and keep a sparse index over groups of rows, not every row. Choose the key
  from the columns queries filter on; when key columns differ greatly in cardinality, the
  guide recommends ordering them "by cardinality in ascending order". Insert in
  batches: "at least 1,000 rows, and ideally between 10,000-100,000", and around one insert
  query per second, or use asynchronous inserts (`distributed-and-analytical-stores.md`).
- **Bucket wide partitions in Cassandra and ScyllaDB.** A partition per instrument per day,
  not per instrument forever; time-window compaction for TTL'ed, append-only data.
- **Integers for prices and quantities**, with the scale in the schema; timestamps as UTC
  in one resolution throughout.

## Sources

- PostgreSQL 19: "Index-Only Scans and Covering Indexes", "Partial Indexes", "BRIN
  Indexes", "Table Partitioning", "Populating a Database", "WAL Configuration",
  "Asynchronous Commit", `EXPLAIN` (with the 17 and 18 versions of the page for `BUFFERS`),
  `pg_stat_statements`.
- RocksDB wiki: "RocksDB Tuning Guide", "Compaction", "WAL Performance", "Write Stalls".
- LMDB documentation (lmdb.tech/doc).
- Apache Cassandra 5.0 documentation: data modelling introduction, compaction overview.
- ClickHouse documentation: "A Practical Introduction to Primary Indexes", "Bulk inserts",
  "Asynchronous inserts".
- TimescaleDB README and `LICENSE` (repository `timescale/timescaledb`); Tiger Data
  documentation, `CREATE TABLE` (hypertables).
