# Embedded key-value stores: RocksDB, LMDB, redb, fjall, sled

Storage engines linked into the process: which crate, what state it is in, and what reads
and writes cost and block on. Checked on 2026-11-30 against: the RocksDB wiki (tuning
guide, compaction, WAL performance, write stalls) and `HISTORY.md`; docs.rs rocksdb 0.25.0
(crate page, `DBCommon`, `WriteOptions`) and the READMEs of `rust-rocksdb/rust-rocksdb` and
the `zaidoon1/rust-rocksdb` fork; the LMDB documentation (lmdb.tech/doc); docs.rs heed
0.23.1 (`EnvOpenOptions`, `Database`) and heed-types 0.21.0; the READMEs of redb, fjall and
sled; the crates.io API (versions, dependency requirements) and repository commit feeds. No
code here is compiled: these crates link C or C++ libraries or are not on the Rust
Playground, and they need a file system. Every call named was checked on docs.rs. Versions
re-checked on 2026-12-07 (the fork, redb and RocksDB itself had newer releases), with heed's
`unsafe fn open` and rocksdb's `WriteOptions` read again.

The engine trade-offs (B+tree against LSM, amplification, durability settings) are in
`database-design.md`.

## 1. The crates

| Crate | Version (date), MSRV | Engine | State |
|---|---|---|---|
| `rocksdb` (repository `rust-rocksdb/rust-rocksdb`) | 0.25.0 (2026-08-16), 1.88 | RocksDB (C++), statically linked; `librocksdb-sys` 0.19.0+11.8.1, so RocksDB 11.8.1 | Maintained; builds need Clang and LLVM |
| `rust-rocksdb` (fork, repository `zaidoon1/rust-rocksdb`) | 0.55.0 (2026-12-04), 1.91 | RocksDB via `rust-librocksdb-sys` 0.50.0+11.14.0, so RocksDB 11.14.0 | Its README: "Regular updates with latest RocksDB releases" and "Active maintenance". RocksDB itself is at 11.16.0 (2026-12-03) |
| `heed` | 0.23.1 (2026-10-26) | LMDB (C), "Rust-centric LMDB abstractions with minimal overhead" | Maintained (repository `meilisearch/heed`). `heed3` targets LMDB's `mdb.master3` branch with encryption at rest and checksums, and becomes stable when that LMDB version is released |
| `redb` | 5.0.1 (2026-12-02), 1.90 | Pure Rust, "loosely inspired by lmdb": copy-on-write B+trees | README: "Stable and maintained"; "The file format is stable" |
| `fjall` | 3.1.13 (2026-10-25), 1.90 | Pure Rust LSM tree "similar to RocksDB" | "100% safe & stable Rust"; stable disk format, breaking changes only with a major version and a migration path |
| `sled` | 0.34.7 (2021-09-12); 1.0.0-alpha.124 (2024-10-11) | Pure Rust | README: "if reliability is your primary constraint, use SQLite. sled is beta", and the on-disk format will change before 1.0 with manual migrations; a rewrite is in progress. Not for new production use |

Choosing:

- **Write-heavy, large data, tunable**: RocksDB. Accept a C++ build and an LSM's write stalls.
- **Read-heavy, data that fits the address space, many readers, one writer**: LMDB through
  `heed`, or `redb` for pure Rust.
- **LSM in pure Rust, no C++ toolchain**: `fjall`.
- **SQL**: SQLite (the `rusqlite` crate) is outside this skill; sled's own README points to
  it.

## 2. RocksDB

- **Writes can block.** When memtables wait to flush (`max_write_buffer_number`), level-0
  files pile up (`level0_slowdown_writes_trigger`, `level0_stop_writes_trigger`) or pending
  compaction bytes pass `soft_pending_compaction_bytes` / `hard_pending_compaction_bytes`,
  RocksDB slows writes to `delayed_write_rate`, each write sleeping "for sometime (typically
  1ms)", or stops them and "the thread can be blocked indefinitely" (wiki "Write Stalls").
- **Make a stall an error instead.** `WriteOptions::set_no_slowdown(true)` makes such a write
  fail "immediately with `Status::Incomplete()`" (docs.rs). The wiki adds that these writes
  are not batched with others, "which might result in a slight performance hit".
  `set_low_pri(true)` marks background writes so they are the ones slowed when compaction is
  behind. A latency-critical writer uses `no_slowdown` and decides what to do with the
  refusal.
- **Durability per write.** `set_sync(false)` is the default: the WAL write reaches the OS
  page cache and "is not crash safe"; `set_sync(true)` fsyncs before returning (with group
  commit across concurrent writers); `disable_wal(true)` loses the write on a crash
  (wiki "WAL Performance", docs.rs `WriteOptions`).
- **Reads: avoid the copy.** `get` returns a `Vec<u8>`, an allocation and a copy;
  `get_pinned` returns a `DBPinnableSlice` "so as to avoid unnecessary memory copy".
- **Watch compaction.** The tuning guide reads write amplification from the `rocksdb.stats`
  property (`DB::property_value` in the crate) or from the disk write rate divided by the
  database write rate; the "Write Stalls" page says stalls are logged in RocksDB's `LOG`
  file together with compaction statistics. Sustained stalls mean compaction is not keeping
  up: fewer writes, more compaction threads, or a different compaction style.

## 3. LMDB through heed

What the LMDB documentation states:

- **One writer, many readers, no blocking between them.** "Writes are fully serialized; only
  one write transaction may be active at a time", and "readers run with no locks; writers
  cannot block readers, and readers don't block writers".
- **Long read transactions make the file grow.** "Read transactions prevent reuse of pages
  freed by newer write transactions, thus the database can grow quickly." Keep read
  transactions short; a reader that a crashed process left behind has the same effect until
  stale readers are cleared (`mdb_reader_check`).
- **Do not open the same environment twice in one process**, and do not use LMDB on remote
  file systems.

What heed adds:

- **Opening is `unsafe`.** `EnvOpenOptions::open` is an `unsafe fn` because the environment
  is a memory map: modifying the file underneath, "in or out of process", is undefined
  behaviour. Its documentation also calls flags such as `NO_SYNC`, `NO_META_SYNC` and
  `NO_LOCK` unsafe. The `// SAFETY:` comment states who else can touch the file.
- **`map_size`** must be a multiple of the OS page size and is "also the maximum size of the
  database" (LMDB `mdb_env_set_mapsize`, default 10 485 760 bytes); a write past it fails
  with `MDB_MAP_FULL`. Set it for the growth you expect.
- **Zero-copy reads.** `Database::get` decodes with `BytesDecode<'txn>`, so a codec such as
  `heed::types::Bytes` ("totally borrowed") returns a slice of the memory map, valid until
  the read transaction ends. Reading a page that is not resident is a page fault, and on a
  cold file a disk read: warm the data, or keep the hot set small.
- **Codecs**: heed-types offers `SerdeJson` and `SerdeBincode` codecs; bincode is no longer
  maintained (`binary-formats-and-evolution.md`), so prefer your own byte layout with
  `Bytes` for data on a hot path.

## 4. redb and fjall

- **redb** gives ACID transactions, MVCC with "concurrent readers & writer, without
  blocking", crash safety by default, savepoints, and multi-process access with one or
  several writer processes. Its model is LMDB's (copy-on-write B+trees) in safe Rust.
- **fjall** is an LSM tree with keyspaces (column families) and atomic writes across them,
  LZ4 compression by default, optional serializable transactions and key-value separation
  for large values. Two documented behaviours matter: by default a write reaches OS buffers
  "but not to disk" until you call `Database::persist` with a `PersistMode` (it matches
  RocksDB's default, the README says), and a database "may not be loaded in parallel from
  separate processes". A returned `Slice` keeps its whole backing block alive; copy out
  values you keep for long. The README suggests a block cache of about 20 to 25% of memory,
  or more when the data set fits entirely.

## 5. Rules

1. **Storage calls stay off the hot thread** (`off-the-hot-thread.md`). Even a memory-mapped
   read can fault to disk; an LSM write can stall.
2. **State the durability of every write path** (`sync`, `persist`, WAL on or off) next to
   the code, with what a crash may lose.
3. **Prefer borrowed reads** (`get_pinned`, heed's borrowed codecs) and short read
   transactions.
4. **Count stalls and refusals** (`no_slowdown` errors, RocksDB stall statistics) as
   metrics, and alert on them.
5. **Pin the engine version** and read its release notes before upgrading: an embedded
   engine's file format is your data's format.

## Sources

- RocksDB wiki: "RocksDB Tuning Guide" (amplification, `rocksdb.stats`), "Write Stalls",
  "WAL Performance"; `HISTORY.md` (11.15.1; 11.16.0 on 2026-12-07).
- docs.rs rocksdb 0.25.0: crate page, `DBCommon` (`get`, `get_pinned`, `property_value`,
  `write_opt`), `WriteOptions` (`set_sync`, `disable_wal`, `set_no_slowdown`,
  `set_low_pri`); READMEs of rust-rocksdb and of the zaidoon1 fork; crates.io dependency
  data for both.
- LMDB documentation, lmdb.tech/doc (overview, caveats).
- docs.rs heed 0.23.1 (crate page, `EnvOpenOptions::open`, `map_size`, `Database::get`),
  heed-types 0.21.0 (`Bytes`, `Str`, `SerdeJson`, `SerdeBincode`); heed README.
- READMEs: redb (repository `cberner/redb`), fjall (`fjall-rs/fjall`), sled
  (`spacejam/sled`); crates.io API; repository commit feeds.
