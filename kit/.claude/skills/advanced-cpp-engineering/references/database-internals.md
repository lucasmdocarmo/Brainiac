# Database & Storage-Engine Internals

Two audiences, one body of knowledge: (a) the architect *selecting and tuning* a database - who
must reason from internals, not marketing; (b) the C++ engineer *building* a storage layer - the
canonical "serious C++ system." Teach both views on every topic.

Engine behaviour differs by product and version: where a statement names an engine, it was
checked against that engine's documentation (PostgreSQL 19 documentation, MySQL 8.4 reference
manual, the RocksDB wiki, LMDB's `lmdb.h`); check the manual of the version you use. The papers
behind the named techniques are listed under "Sources" at the end. No timing figure is quoted:
storage latency is measured on the device.

## The storage triangle: write, read, and space amplification

Every engine trades among the three; no engine escapes:

- **B-tree family** (PostgreSQL indexes, InnoDB - which clusters the table on the primary key -
  and LMDB; all three call their structure a B-tree): logarithmic point/range reads, writes cost
  read-modify-write of pages (write amplification via page rewrites and WAL; LMDB is the
  exception in mechanism - copy-on-write pages and no write-ahead log). Wins read-heavy and mixed
  OLTP.
- **LSM-tree** (O'Neil et al., 1996; RocksDB, Cassandra, LevelDB): sequential writes into a
  memtable + log, flushed to immutable sorted files (SSTables), background compaction merges
  them. Wins write-heavy/append streams; pays with read amplification (check memtable + several
  levels - RocksDB embeds a Bloom filter in each SST file so a point lookup can skip files that
  cannot hold the key) and compaction cost (a background CPU/I-O consumer that *is* part of your
  capacity plan: RocksDB slows down or stops writes when flush or compaction cannot keep up,
  which it calls a write stall, and that shows up as tail latency).
  RocksDB's own summary of the trade: leveled compaction "minimizes space amplification at the
  cost of read and write amplification"; tiered compaction (its "universal" style) "minimizes
  write amplification at the cost of read and space amplification" - a tunable, not a fact.
- **Heap + index** (Postgres tables): row location indirection (and its vacuum/bloat corollary).

Selection heuristic: read-mostly OLTP → B-tree store; write-heavy telemetry/event/KV → LSM;
in-process embedded state → LMDB/RocksDB by the same rule.

## Durability: WAL and recovery (the part that makes it a database)

- Write-ahead logging: the change is durable when the *log* record is fsynced, not when the page
  is written; pages flush lazily (checkpoints bound recovery time). ARIES recovery (Mohan et al.,
  1992) = analysis pass → redo pass (repeat history) → undo pass (roll back the loser
  transactions).
- The fsync is the latency floor of commit, and its cost is the device's flush time: measure it
  (`pg_test_fsync` on a PostgreSQL host reports the time per sync method; `fio` with
  `--fsync=1` does the same for a raw file). **Group commit**
  batches many transactions per fsync - the databases' version of the universal batching lever
  (PostgreSQL: "one fsync of the WAL file may suffice to commit many transactions"; `commit_delay`
  and `commit_siblings` widen the window).
- Building one in C++: append-only file, CRC per record, sequence numbers, `O_DIRECT` +
  aligned buffers (the kernel "may impose alignment restrictions on the length and address of
  user-space buffers and the file offset") or explicit fsync discipline: `fsync` returns when
  the device reports the transfer complete, and a new or renamed file also needs an `fsync` of
  its directory. Torn-write handling (full-page images, as PostgreSQL's `full_page_writes`, or
  checksums+repair). Bugs here are data loss, so this module gets crash-injection tests
  (kill -9 loops, write-fault injection) - correctness by testing discipline, not by review alone.

## Buffer pool (the database's memory architecture)

Fixed budget of page frames; hash table page_id → frame; eviction policy that resists scan
pollution (LRU-K or 2Q rather than plain LRU - one table scan must not evict the working set;
PostgreSQL uses a clock sweep and gives bulk reads a small private ring of buffers for the same
reason); dirty pages written back by background writers; pin counts so eviction never races active
readers. In C++ terms: a sharded hash table + intrusive lists + per-frame latches - a concurrency
and memory-architecture exercise (see memory-and-ownership.md and concurrency-architecture.md;
this is where those disciplines earn their keep).

## MVCC and isolation (what "consistent read" actually is)

- MVCC: writers create versions; readers read a snapshot (transaction id + visibility rules) -
  "reading never blocks writing and writing never blocks reading" (PostgreSQL). Garbage collection of dead versions (vacuum / compaction of undo)
  is an operational capacity item, not a footnote.
- Isolation levels as *anomaly menus*: Read Committed (non-repeatable reads allowed), Snapshot
  Isolation (what PostgreSQL calls Repeatable Read; write skew allowed - the on-call example of
  Cahill et al.: two doctors each check that two are on call and each take themselves off),
  Serializable (SSI in PostgreSQL: looks for a "dangerous structure" of two adjacent
  rw-antidependencies and aborts a transaction with SQLSTATE 40001 - retry loops are part of
  the client contract). The same level name can mean different things in different engines;
  read the engine's manual.
- Locking reality: even MVCC engines take row locks on writes. PostgreSQL waits
  `deadlock_timeout` (1 s by default) on a lock, then checks for a deadlock and aborts one of
  the transactions involved. Its documentation gives the design rule that lock hierarchies give:
  "acquire locks on multiple objects in a consistent order".

## Indexes and query execution (selection-side literacy)

- B-tree index serves =, <, range, prefix, ORDER BY on its key prefix; composite key order matters
  ("most efficient when there are constraints on the leading (leftmost) columns"; PostgreSQL 18
  added skip scans, which help only when the leading column has few distinct values); a covering
  index (`INCLUDE` columns) allows an index-only scan, which still visits the heap for pages not
  marked all-visible; every index taxes every write.
- Hash index: equality only. GIN: values with several components, such as arrays. BRIN: columns
  whose values follow the physical order of the rows. `bloom` (an extension): equality on
  arbitrary combinations of columns. (PostgreSQL's index types; other engines differ.)
- The optimizer estimates cost from statistics (row counts, histograms); pathologies are stale
  stats and correlated columns (misestimated selectivity and then a bad plan; PostgreSQL's remedy
  is extended statistics, `CREATE STATISTICS`). Reading a query
  plan (`EXPLAIN ANALYZE`) is a required architect skill: seq vs index scan, join algorithm
  (nested loop / hash / merge), where the row-count estimate diverges from actual.
- Execution models: the iterator model (Volcano, Graefe 1994: every operator has open, next,
  close) handles a row per call - simple, with a high interpretation overhead per row;
  vectorized execution (MonetDB/X100, 2005) passes a vector of about a thousand values per call,
  which amortizes that overhead and suits caches and SIMD; JIT compilation of expressions and
  tuple deforming (PostgreSQL does it with LLVM).

## Applying internals to application architecture

- Hot-row contention (counters, balances) → shard the row or queue the mutations; the database's
  row lock is a serialization point exactly like a contended cache line.
- Bulk writes → batch into transactions sized by WAL/group-commit behavior (thousands of
  single-row autocommits pays one log flush per row instead of one per batch).
- Connection pools are mandatory (a PostgreSQL connection is a backend process): keep the pool
  small - the PostgreSQL wiki's starting point for throughput is
  ((core_count × 2) + effective_spindle_count) active connections - and queue in the app with
  admission control instead.
- Pagination by key (`WHERE id > last ORDER BY id LIMIT n`), never OFFSET at depth ("the rows
  skipped by an OFFSET clause still have to be computed inside the server").
- Read replicas surface replication lag - route read-your-writes traffic accordingly (see
  distributed-systems.md).

## Review checklist (data layer)

- Engine choice argued from the amplification triangle and the measured read/write mix?
- Commit latency budget includes the fsync/group-commit reality? Batching applied?
- Isolation level chosen per transaction type with its anomalies named (write skew!)? Retry loops
  where serializable?
- Index set justified per query, write tax counted? Plans actually read?
- Hot rows, connection pool sizing, pagination pattern, vacuum/compaction capacity - all addressed?

## Sources

- PostgreSQL documentation (chapters on indexes, WAL, MVCC, explicit locking, planner statistics,
  JIT, `LIMIT` and `OFFSET`, connection establishment), the buffer manager README in its source
  tree, and the PostgreSQL wiki page "Number Of Database Connections".
- MySQL 8.4 reference manual, "InnoDB Index Types" and "The Physical Structure of an InnoDB
  Index". RocksDB wiki: "Compaction", "Universal Compaction", "RocksDB Bloom Filter", "Write
  Stalls". Cassandra documentation, "Storage Engine". LevelDB `doc/impl.md`. LMDB `lmdb.h`.
- P. O'Neil, E. Cheng, D. Gawlick and E. O'Neil, "The Log-Structured Merge-Tree (LSM-Tree)",
  Acta Informatica, 1996.
- C. Mohan et al., "ARIES: A Transaction Recovery Method ...", ACM TODS 17(1), 1992.
- E. O'Neil, P. O'Neil and G. Weikum, "The LRU-K Page Replacement Algorithm For Database Disk
  Buffering", 1993; T. Johnson and D. Shasha, "2Q", VLDB 1994.
- D. Ports and K. Grittner, "Serializable Snapshot Isolation in PostgreSQL", PVLDB 5(12), 2012.
- G. Graefe, "Volcano - An Extensible and Parallel Query Evaluation System", IEEE TKDE, 1994;
  P. Boncz, M. Zukowski and N. Nes, "MonetDB/X100: Hyper-Pipelining Query Execution", CIDR 2005.
- Linux man pages open(2) and fsync(2).
