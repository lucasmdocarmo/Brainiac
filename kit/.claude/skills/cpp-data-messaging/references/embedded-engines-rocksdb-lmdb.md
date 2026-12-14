# Embedded storage engines: RocksDB and LMDB

Checked on 2026-11-30 against the RocksDB wiki ("Setup Options and Basic Tuning", "RocksDB Tuning
Guide", "Leveled Compaction", "Universal Compaction", "Write Stalls", "WAL Performance",
"Block Cache", "RocksDB Bloom Filter", "Basic Operations"), the RocksDB 11.13.2 headers, `README.md`
and `HISTORY.md`, and LMDB 0.9.36's `lmdb.h`, `CHANGES` and `LICENSE`. Both examples were compiled as
stated next to them; the LMDB one was built from its sources and run.

The engine families in general (B-tree versus LSM, the amplification triangle, WAL and recovery) are
covered in `.claude/skills/advanced-cpp-engineering/references/database-internals.md`. This file is
about using the two embedded engines most C++ systems pick from, with their documented knobs.

## 1. Which one

| | RocksDB | LMDB |
|---|---|---|
| structure | LSM tree: memtable and WAL, flushed to sorted files, merged by background compaction | B+tree in one memory-mapped file, copy-on-write pages, no WAL |
| writes | many concurrent writers, grouped into one WAL write (group commit); background flush and compaction threads | one write transaction at a time, across all processes |
| reads | memtables, then files level by level, helped by Bloom filters and the block cache; a miss in the cache is a disk read | a read is a lookup in the mapped file; data comes back as a pointer into the map, no copy |
| readers versus writers | snapshots; readers do not block writers | MVCC: "writers cannot block readers, and readers don't block writers" |
| strengths | write-heavy and larger-than-memory data; compression; tunable | read-mostly data; many concurrent readers; tiny code; no tuning, no compaction |
| costs | write, read and space amplification; compaction CPU and I/O; write stalls; many options | single writer; long read transactions make the file grow; the map size is a hard maximum |
| licence (2026-11-30) | GPLv2 or Apache 2.0, your choice | OpenLDAP Public License 2.8 |

For a hot path: an LMDB read of data already in memory is a memory lookup with no system call (the
first touch of each page is a page fault, so warm the pages you need at start-up); a RocksDB `Get`
can read from disk when the block is not cached. Writes to either belong on another thread
(`hot-path-hand-off.md`).

## 2. RocksDB 11.13.2

The project's repository is github.com/facebook/rocksdb (the GitHub API now redirects it to
github.com/meta/rocksdb); 11.13.2 was released on 2026-11-04.

### API facts that changed

- **`DB::Open` returns the database through `std::unique_ptr<DB>*`.** The overloads were added in
  9.11.0 and the raw `DB**` variants removed in 11.0.0 (`HISTORY.md`). The wiki's "Basic
  Operations" page still shows `rocksdb::DB* db; DB::Open(options, path, &db)`, which does not
  compile against 11.x.
- **`level_compaction_dynamic_level_bytes` is true by default** since 8.4 ("Leveled Compaction"),
  and **`optimize_filters_for_memory` is true by default** in 11.13.2 (`table.h`); the "Setup
  Options and Basic Tuning" page still lists both as settings to turn on.

### Threads

One `DB` object may be shared by any number of threads without external locking; `Iterator` and
`WriteBatch` objects may not ("Basic Operations"). A database directory is opened by one process at
a time. Flushes and compactions run on background threads (`max_background_jobs`, default 2).

### Amplification

The tuning guide defines **write amplification** as bytes written to storage over bytes written to
the database (observe it as disk write bandwidth from `iostat` divided by the application's write
rate, or from `DB::GetProperty("rocksdb.stats")`), **read amplification** as disk reads per query,
**space amplification** as database size on disk over data size. Leveled compaction rewrites each
byte roughly once per level, times the fan-out between levels; universal compaction writes less
and needs more space, temporarily up to double during a compaction, and the wiki warns about its
size limitation above 100 GB per database or column family.

### Starting options (the wiki's, with 11.13.2 defaults)

| Option | Default | Starting point and reason |
|---|---|---|
| `write_buffer_size` | 64 MiB | memtable size; budget for twice the worst case |
| `max_write_buffer_number` | 2 | memtables before writes stall |
| `level0_file_num_compaction_trigger` | 4 | L0 files that start an L0 to L1 compaction |
| `level0_slowdown_writes_trigger` / `level0_stop_writes_trigger` | 20 / 36 | L0 files at which writes slow down / stop |
| `max_bytes_for_level_base` | 256 MiB | target size of the first level |
| `max_background_jobs` | 2 | the wiki suggests 6 for new deployments; one more source of CPU contention near the hot cores |
| block cache (`BlockBasedTableOptions::block_cache`) | 32 MB LRU when not set (8 MB before 8.2) | about a third of the memory budget, the rest left to the page cache; one cache object shared by every column family and database in the process |
| `filter_policy` | none | `NewBloomFilterPolicy(10)`: about 1% false positives; helps point lookups, not range scans |
| `compression` / `bottommost_compression` | – | LZ4 (or Snappy) for upper levels, ZSTD (or Zlib) for the last level |
| `cache_index_and_filter_blocks`, `pin_l0_filter_and_index_blocks_in_cache` | false | bound index and filter memory by the cache; keep L0's pinned |

The wiki's advice after that: if the basic set-up performs well enough, stop tuning; workloads
change and a configuration tuned for today can fall off a cliff tomorrow.

The block cache is sharded (up to 64 shards by default), and each `LRUCache` shard has its own
mutex, because an LRU makes "every cache read a likely write to the cache metadata". The
alternative `HyperClockCache` is "for advanced usage only" according to the wiki.

### Writes, durability and stalls

- `WriteOptions::sync = false` (the default): a write survives a process crash, not a machine
  crash, "similar crash semantics as the `write()` system call". `sync = true` adds `fdatasync`
  before returning. Concurrent writers are grouped into one WAL write and one sync (group commit).
- `disableWAL = true`: the write can be lost even in a process crash.
- `manual_wal_flush = true` keeps WAL data in RocksDB until `DB::FlushWAL()`; `DB::SyncWAL()`
  syncs without blocking other writers, so a separate thread can sync periodically.
- **Write stalls**: when flushes or compactions cannot keep up (too many memtables, too many L0
  files, too many pending compaction bytes), RocksDB slows writers down (each write sleeps, "typically
  1ms") or stops them entirely, and a stall caused by one column family stalls the whole database.
  `WriteOptions::no_slowdown = true` makes such a write return `Status::Incomplete()` instead of
  waiting; low-priority writes (`low_pri`) yield first. Mitigations from the wiki: more background
  jobs, larger memtables, more memtables, anything that lowers write amplification.
- A `WriteBatch` applies many keys atomically with one WAL append.

### Reads

- `PinnableSlice` lets `Get` return a reference to the block in the cache instead of a copy.
- `MultiGet` batches point lookups.
- For range scans, `ReadOptions::iterate_upper_bound` stops the iterator at the end of the range,
  and `fill_cache = false` keeps a one-off scan from evicting the working set.

### Example

<!-- test: hdr-rocksdb -->
```cpp
// C++20
// RocksDB 11 from C++: options set from the wiki's starting points, batched writes that never
// sleep on the calling thread during a write stall, point reads that do not copy the value, and
// a bounded range scan. Compiled against the RocksDB 11.13.2 headers; needs the library to run.
#include <rocksdb/cache.h>
#include <rocksdb/db.h>
#include <rocksdb/filter_policy.h>
#include <rocksdb/iterator.h>
#include <rocksdb/options.h>
#include <rocksdb/slice.h>
#include <rocksdb/table.h>
#include <rocksdb/write_batch.h>

#include <cstddef>
#include <cstdio>
#include <memory>
#include <span>
#include <string>
#include <utility>

namespace store {

rocksdb::Options make_options(std::size_t block_cache_bytes) {
    rocksdb::Options o;
    o.create_if_missing = true;
    o.compression = rocksdb::kLZ4Compression;  // upper levels: cheap to decompress
    o.bottommost_compression = rocksdb::kZSTD; // last level: most of the data, best ratio
    o.max_background_jobs = 4;                 // flush and compaction threads

    rocksdb::BlockBasedTableOptions t;
    t.block_cache = rocksdb::NewLRUCache(block_cache_bytes);  // share one cache per process
    t.filter_policy.reset(rocksdb::NewBloomFilterPolicy(10));  // about 1% false positives
    t.cache_index_and_filter_blocks = true;
    t.pin_l0_filter_and_index_blocks_in_cache = true;
    o.table_factory.reset(rocksdb::NewBlockBasedTableFactory(t));
    return o;
}

enum class WriteResult { ok, stalled, failed };

// One WriteBatch: one WAL append and one memtable insert pass for many keys. With no_slowdown
// the call returns Incomplete instead of sleeping while RocksDB throttles writers.
WriteResult put_batch(rocksdb::DB& db, std::span<const std::pair<std::string, std::string>> kv) {
    rocksdb::WriteBatch batch;
    for (const auto& [k, v] : kv) {
        if (!batch.Put(k, v).ok()) return WriteResult::failed;
    }
    rocksdb::WriteOptions wo;
    wo.sync = false;         // the default: survives a process crash, not a machine crash
    wo.no_slowdown = true;   // a latency-sensitive caller must not block on a write stall
    const rocksdb::Status s = db.Write(wo, &batch);
    if (s.ok()) return WriteResult::ok;
    return s.IsIncomplete() ? WriteResult::stalled : WriteResult::failed;
}

// PinnableSlice can point at the block in the cache instead of copying the value out.
bool get_price(rocksdb::DB& db, const rocksdb::Slice& key, long long& out) {
    rocksdb::PinnableSlice value;
    const rocksdb::Status s = db.Get(rocksdb::ReadOptions(), db.DefaultColumnFamily(), key, &value);
    if (!s.ok()) return false;  // IsNotFound() or a real error
    out = static_cast<long long>(value.size());
    return true;
}

// Keys in [from, to): the upper bound lets the iterator stop without reading past the range.
std::size_t scan(rocksdb::DB& db, const std::string& from, const std::string& to) {
    rocksdb::ReadOptions ro;
    const rocksdb::Slice upper(to);
    ro.iterate_upper_bound = &upper;  // must outlive the iterator
    ro.fill_cache = false;            // a one-off scan should not evict the hot working set
    const std::unique_ptr<rocksdb::Iterator> it(db.NewIterator(ro));
    std::size_t n = 0;
    for (it->Seek(from); it->Valid(); it->Next()) ++n;
    return it->status().ok() ? n : 0;
}

}  // namespace store

int main(int argc, char** argv) {
    if (argc < 2) {
        std::printf("usage: %s <db-directory>\n", argv[0]);
        return 0;
    }
    std::unique_ptr<rocksdb::DB> db;  // RocksDB 11: Open takes std::unique_ptr<DB>*
    const rocksdb::Status s = rocksdb::DB::Open(store::make_options(std::size_t{256} << 20), argv[1], &db);
    if (!s.ok()) {
        std::fprintf(stderr, "open: %s\n", s.ToString().c_str());
        return 1;
    }
    const std::pair<std::string, std::string> rows[] = {{"px:BTCUSD", "443780000"}, {"px:ETHUSD", "23000000"}};
    if (store::put_batch(*db, rows) != store::WriteResult::ok) return 1;
    long long size = 0;
    if (!store::get_price(*db, "px:BTCUSD", size)) return 1;
    std::printf("value bytes=%lld scanned=%zu\n", size, store::scan(*db, "px:", "px;"));
    return 0;
}
```

Compiled without warnings on GCC 16.2 and Clang 23.1 (`-std=c++20 -Wall -Wextra -Wpedantic -Werror
-O2`) against the 51 RocksDB 11.13.2 headers it includes, taken from the release archive and
supplied as files to Compiler Explorer. Not linked and not run: Compiler Explorer has no RocksDB,
and building its large C++ code base from source there was not attempted.

## 3. LMDB 0.9.36

LMDB (part of OpenLDAP; 0.9.36 released 2026-08-06) is one C file and a header.

From `lmdb.h`:

- **Readers**: "the database structure is multi-versioned so readers run with no locks"; a read
  returns a pointer into the map ("no malloc's or memcpy's occur during data fetches"). The memory
  "is owned by the database", must not be modified, and is valid only "until a subsequent update
  operation, or the end of the transaction": copy what you keep.
- **Writers**: "only one write transaction may be active at a time"; a commit syncs the data and
  then the meta page.
- **Durability flags**: `MDB_NOMETASYNC` omits the meta-page sync (a system crash may undo the last
  transaction; integrity is kept); `MDB_NOSYNC` omits syncs entirely (integrity kept only if the
  file system preserves write order and `MDB_WRITEMAP` is not used; otherwise a crash "can corrupt
  the database"); `MDB_WRITEMAP` writes through a writable map ("loses protection from application
  bugs like wild pointer writes").
- **Map size**: `mdb_env_set_mapsize` sets the maximum database size (default 10485760 bytes, so
  every real use sets it); it reserves address space, not memory. `MDB_MAP_FULL` is the error when
  it is reached.
- **Threads**: "A thread can only use one transaction at a time, plus any child transactions"; a
  read transaction is tied to its thread unless the environment is opened with `MDB_NOTLS`, which
  applications that multiplex work over thread pools need.
- **Caveats**: avoid long-lived read transactions (they "prevent reuse of pages freed by newer write
  transactions, thus the database can grow quickly"); do not use an environment after `fork()`;
  do not open the same database twice in one process; do not use it on remote file systems; check
  for stale readers left by crashed processes with `mdb_reader_check`.
- **Cheap repeated reads**: `mdb_txn_reset` releases a read transaction's snapshot but keeps the
  handle; `mdb_txn_renew` starts a new one on it without allocating.
- **Bulk loads**: `MDB_APPEND` appends keys already in order ("fast bulk loading"); out-of-order
  keys fail with `MDB_KEYEXIST`.

### Example

<!-- test: cmake-lmdb -->
```cpp
// C++20
// LMDB 0.9 from C++: one write transaction for a sorted bulk load (one commit, one sync),
// zero-copy reads copied out before the read transaction ends, one read transaction handle
// reset and renewed per lookup, and a cursor range scan. POSIX only (mkdtemp).
#include <lmdb.h>

#include <unistd.h>

#include <array>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <memory>
#include <string>

namespace kv {

struct EnvDeleter {
    void operator()(MDB_env* env) const noexcept { mdb_env_close(env); }
};
using Env = std::unique_ptr<MDB_env, EnvDeleter>;

// A transaction that is aborted unless it was committed.
class Txn {
public:
    Txn() = default;
    Txn(const Txn&) = delete;
    Txn& operator=(const Txn&) = delete;
    ~Txn() {
        if (txn_ != nullptr) mdb_txn_abort(txn_);
    }
    [[nodiscard]] int begin(MDB_env* env, unsigned flags) noexcept {
        return mdb_txn_begin(env, nullptr, flags, &txn_);
    }
    [[nodiscard]] int commit() noexcept {
        const int rc = mdb_txn_commit(txn_);  // the handle is freed whether or not it succeeds
        txn_ = nullptr;
        return rc;
    }
    MDB_txn* get() const noexcept { return txn_; }

private:
    MDB_txn* txn_ = nullptr;
};

// Big-endian keys: LMDB compares keys bytewise by default, so byte order is numeric order.
inline std::array<unsigned char, 8> key_bytes(std::uint64_t k) {
    std::array<unsigned char, 8> out{};
    for (int i = 7; i >= 0; --i) {
        out[static_cast<std::size_t>(i)] = static_cast<unsigned char>(k & 0xff);
        k >>= 8;
    }
    return out;
}

struct Bar {
    std::int64_t open, high, low, close;
};

bool check(int rc, const char* what) {
    if (rc == MDB_SUCCESS) return true;
    std::fprintf(stderr, "%s: %s\n", what, mdb_strerror(rc));
    return false;
}

bool run(const std::string& dir) {
    MDB_env* raw_env = nullptr;
    if (!check(mdb_env_create(&raw_env), "env_create")) return false;
    const Env env(raw_env);
    // The map size is the largest the database may grow to: address space, not memory.
    if (!check(mdb_env_set_mapsize(env.get(), std::size_t{64} << 20), "set_mapsize")) return false;
    if (!check(mdb_env_open(env.get(), dir.c_str(), 0, 0600), "env_open")) return false;

    constexpr std::uint64_t rows = 10'000;
    MDB_dbi dbi = 0;
    {   // Bulk load in one transaction, keys ascending, MDB_APPEND: one commit, one sync.
        Txn txn;
        if (!check(txn.begin(env.get(), 0), "txn_begin")) return false;
        if (!check(mdb_dbi_open(txn.get(), nullptr, 0, &dbi), "dbi_open")) return false;
        for (std::uint64_t k = 1; k <= rows; ++k) {
            auto kb = key_bytes(k);
            const auto p = static_cast<std::int64_t>(k);
            Bar bar{p, p + 5, p - 5, p + 1};
            MDB_val key{kb.size(), kb.data()};
            MDB_val val{sizeof bar, &bar};
            if (!check(mdb_put(txn.get(), dbi, &key, &val, MDB_APPEND), "put")) return false;
        }
        if (!check(txn.commit(), "commit")) return false;
    }

    // One read-only handle, reset and renewed around each lookup: short read transactions
    // (a long-lived one stops old pages from being reused and the file grows) without setting
    // up a new transaction each time.
    Txn reader;
    if (!check(reader.begin(env.get(), MDB_RDONLY), "reader")) return false;
    std::int64_t sum = 0;
    for (std::uint64_t k = 100; k <= rows; k += 100) {
        auto kb = key_bytes(k);
        MDB_val key{kb.size(), kb.data()};
        MDB_val val{};
        if (!check(mdb_get(reader.get(), dbi, &key, &val), "get") || val.mv_size != sizeof(Bar)) return false;
        Bar bar;
        std::memcpy(&bar, val.mv_data, sizeof bar);  // val points into the map: copy it out
        sum += bar.close;
        mdb_txn_reset(reader.get());
        if (!check(mdb_txn_renew(reader.get()), "renew")) return false;
    }

    // Range scan: the five rows from key 5000 on.
    MDB_cursor* cursor = nullptr;
    if (!check(mdb_cursor_open(reader.get(), dbi, &cursor), "cursor_open")) return false;
    auto first = key_bytes(5'000);
    MDB_val key{first.size(), first.data()};
    MDB_val val{};
    int scanned = 0;
    MDB_cursor_op op = MDB_SET_RANGE;
    while (scanned < 5 && mdb_cursor_get(cursor, &key, &val, op) == MDB_SUCCESS) {
        ++scanned;
        op = MDB_NEXT;
    }
    mdb_cursor_close(cursor);

    MDB_stat st{};
    if (!check(mdb_stat(reader.get(), dbi, &st), "stat")) return false;
    std::printf("entries=%zu depth=%u page=%u leaf_pages=%zu sum=%lld scanned=%d\n", st.ms_entries,
                st.ms_depth, st.ms_psize, st.ms_leaf_pages, static_cast<long long>(sum), scanned);
    return st.ms_entries == rows && scanned == 5 && sum == 505'100;
}

}  // namespace kv

int main() {
    std::string dir = "/tmp/lmdb-demo-XXXXXX";
    if (mkdtemp(dir.data()) == nullptr) return 1;
    const bool ok = kv::run(dir);  // everything is closed when run returns
    const bool removed = std::remove((dir + "/data.mdb").c_str()) == 0 &&
                         std::remove((dir + "/lock.mdb").c_str()) == 0 && rmdir(dir.c_str()) == 0;
    if (!removed) std::fprintf(stderr, "temporary files left in %s\n", dir.c_str());
    return ok && removed ? 0 : 1;
}
```

Built in Compiler Explorer's CMake mode: LMDB 0.9.36's `mdb.c` and `midl.c` (from the `mdb.RE/0.9`
branch of the official mirror, github.com/LMDB/lmdb) compiled as a static library, the example
compiled with `-std=c++20 -Wall -Wextra -Wpedantic -Werror` and linked to it, on GCC 16.2 and Clang
23.1, then run; built and run again with ASan and UBSan on both. Output on all four runs:
10000 entries in a B+tree of depth 2 on 4096-byte pages, 124 leaf pages.

## 4. Mistakes

| Mistake | Consequence | Instead |
|---|---|---|
| RocksDB writes from the hot thread | a write stall sleeps or blocks the thread | writes on another thread, or `no_slowdown` and handle `Incomplete` |
| one block cache per column family or per database | memory budget multiplied, hit rate split | one shared cache object |
| Bloom filters expected to speed up range scans | whole-key filters are used only for point lookups | `prefix_extractor` adds prefix hashes that `Seek` can use (with `check_filter`) |
| `disableWAL` for speed | data lost on a process crash | keep the WAL; `sync=false` already avoids the per-write sync |
| following the "Basic Operations" wiki page for `DB::Open` on 11.x | does not compile | `std::unique_ptr<DB>` overloads |
| a long-lived LMDB read transaction (a cursor kept open for minutes) | the file grows: freed pages cannot be reused | short transactions; `mdb_txn_reset`/`renew` |
| keeping a pointer from `mdb_get` after the transaction | dangling pointer into a page that may be reused | copy before `reset` or `abort` |
| default LMDB map size | `MDB_MAP_FULL` at 10 MiB | set the map size for the data you will hold |
| LMDB on a network file system, or across `fork()` | locking and sync break | local disk; open after `fork` |
| unsorted keys with `MDB_APPEND` | `MDB_KEYEXIST` | sort first, or drop the flag |

## Sources

- RocksDB wiki (github.com/facebook/rocksdb/wiki): "Setup Options and Basic Tuning", "RocksDB
  Tuning Guide" (amplification factors), "Leveled Compaction" (dynamic level bytes, default since
  8.4), "Universal Compaction", "Write Stalls", "WAL Performance", "Block Cache", "RocksDB Bloom
  Filter", "Basic Operations" (synchronous writes, concurrency).
- RocksDB 11.13.2: `include/rocksdb/options.h`, `advanced_options.h`, `table.h`, `db.h`, `cache.h`,
  `filter_policy.h`, `status.h`, `README.md` (licence), `HISTORY.md` (9.11.0 and 11.0.0 `DB::Open`
  changes).
- LMDB 0.9.36 (github.com/LMDB/lmdb, branch `mdb.RE/0.9`): `libraries/liblmdb/lmdb.h`
  (introduction, caveats, `mdb_env_set_mapsize`, environment flags, `mdb_get`, `mdb_put` flags,
  `mdb_txn_reset`), `CHANGES`, `LICENSE`.
