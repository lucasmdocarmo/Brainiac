# PostgreSQL (libpq, libpqxx), TimescaleDB and ClickHouse from C++

Checked on 2026-11-30 against the PostgreSQL 19 documentation (libpq "Pipeline Mode", "Retrieving
Query Results in Chunks", "Functions Associated with the COPY Command", "Behavior in Threaded
Programs", `PREPARE`) and the 17.0 and 18.0 release notes, the PostgreSQL 19 `libpq-fe.h`, the
PgBouncer configuration reference, libpqxx 8.0.2 (`README.md`, `NEWS`, `pipeline.hxx`,
`stream_to.hxx`, `connection.hxx`), the TimescaleDB README and `LICENSE`, the clickhouse-cpp 2.6.2
README and headers, and ClickHouse's "Selecting an insert strategy". The libpq example was compiled
against the header as stated next to it; it needs a server to run.

Database design (indexes, partitioning, WAL settings, `EXPLAIN`) is in `database-design.md`.

## 1. libpq

### Connections and threads

- A connection is a server process; keep connections long-lived and few, and pool them
  (`database-design.md`, section 5).
- "As of version 17, libpq is always reentrant and thread-safe", with one restriction: no two
  threads may use the same `PGconn` at the same time. One connection per thread, or a pool that
  hands a connection to one thread at a time. A `PGresult` is read-only after creation and may be
  passed between threads. `PQrequestCancel` and `PQoidStatus` are not thread-safe; libpq 17 added
  a cancellation API that supports blocking and non-blocking, encrypted cancel requests.
- Through PgBouncer in transaction pooling mode, each transaction may run on a different server
  connection, so session state does not survive between transactions. Protocol-level named prepared
  statements are tracked by PgBouncer when `max_prepared_statements` is non-zero (200 by default in
  the current reference); SQL-level `PREPARE` is passed through and not tracked.

### Prepared statements

`PQprepare` once per connection, then `PQexecPrepared` or `PQsendQueryPrepared` with parameters:
the statement is parsed once and parameters never need quoting (the only safe way to pass input,
`.claude/rules/cpp/security.md`). Planning: with `plan_cache_mode = auto` (the default) the server
plans the first five executions with the actual parameter values (custom plans), then switches to a
generic plan only if its estimated cost is not much higher; `force_custom_plan` and
`force_generic_plan` override that. Prepared statements live as long as the session. (The
`connection.hxx` comment in libpqxx 8.0.2 says the server plans "when you prepare it" without the
parameter values, which does not match this documented behaviour.)

Text-format parameters are NUL-terminated strings (their lengths are ignored); format numbers with
`std::to_chars` into fixed buffers so that binding allocates nothing (the example).

### Pipeline mode (libpq 14 and later)

Pipeline mode sends many queries before reading any result: "most useful when the server is distant
[...] and also when many small operations are being performed in rapid succession". It is a
client-side feature and "works on any server that supports the v3 extended query protocol". Rules:

- Enter with `PQenterPipelineMode`; send with the extended-protocol functions only
  (`PQsendQueryParams`, `PQsendPrepare`, `PQsendQueryPrepared`, ...): `PQsendQuery`, strings with
  several statements and `COPY` are not allowed.
- Mark a synchronisation point with `PQpipelineSync` (sends it and flushes) or, since libpq 17,
  `PQsendPipelineSync` (does not flush). `PQsendFlushRequest` asks the server to flush its output.
- Results come back in order, each followed by a NULL from `PQgetResult`; the sync point produces a
  `PGRES_PIPELINE_SYNC` result.
- After an error, the server "does not execute any subsequent command in the queue until the next
  synchronization point"; each skipped command reports `PGRES_PIPELINE_ABORTED`. With the implicit
  transaction (no `BEGIN` in the pipeline), operations that already ran are rolled back too, so a
  batch between two syncs succeeds or fails as a whole and can be retried. Work is committed only
  when its result has been received, not when it was sent.
- "It is best to use pipeline mode with libpq in non-blocking mode. If used in blocking mode it is
  possible for a client/server deadlock to occur": the client blocks sending queries while the
  server blocks sending results nobody reads, once both directions' buffers are full. Blocking mode
  is safe only while a batch and its results fit in the buffers; otherwise `PQsetnonblocking`,
  `PQflush` and a poll loop that reads results (`PQconsumeInput`, `PQisBusy`, `PQgetResult`) while
  still sending.
- It costs memory on both sides for the queued work.

### COPY

`COPY ... FROM STDIN` streams rows in one command: `PQputCopyData` (1 queued, 0 buffers full in
non-blocking mode, -1 error), `PQputCopyEnd`, then `PQgetResult` for the command's final status. No
other command can run on the connection during a `COPY`. In text format, values are tab-separated
and lines end in newline; data containing tabs, newlines or backslashes must be escaped (the example
assumes symbols validated upstream).

### Large results

By default libpq collects a whole result in memory before returning it. Single-row mode
(`PQsetSingleRowMode`) or, since libpq 17, chunked mode (`PQsetChunkedRowsMode(conn, n)`) returns
rows as they arrive; the call must come immediately after the send. Rows already returned may be
followed by `PGRES_FATAL_ERROR`; the application must then discard what it did with them.

### Example

<!-- test: hdr-libpq -->
```cpp
// C++20
// libpq from C++: a prepared insert sent as a pipeline (one round trip per batch instead of one
// per row), a bulk load with COPY, and a large read in chunked-rows mode. Needs the libpq of
// PostgreSQL 17 or later (chunked mode); compiled against the PostgreSQL 19 libpq-fe.h.
// Table: CREATE TABLE ticks (symbol text NOT NULL, ts_us bigint NOT NULL, price_e8 bigint NOT NULL);
#include <libpq-fe.h>

#include <charconv>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <memory>
#include <span>
#include <string>
#include <string_view>
#include <system_error>

#if !defined(LIBPQ_HAS_PIPELINING) || !defined(LIBPQ_HAS_CHUNK_MODE)
#error "needs libpq from PostgreSQL 17 or later"
#endif

namespace pg {

struct ConnDeleter {
    void operator()(PGconn* c) const noexcept { PQfinish(c); }
};
struct ResultDeleter {
    void operator()(PGresult* r) const noexcept { PQclear(r); }
};
using Conn = std::unique_ptr<PGconn, ConnDeleter>;
using Result = std::unique_ptr<PGresult, ResultDeleter>;

struct Tick {
    std::string_view symbol;  // validated upstream: short, no tab, newline or backslash
    std::int64_t ts_us;
    std::int64_t price_e8;
};

// Text-format parameters written into fixed buffers: no allocation per row. Text parameters
// are NUL-terminated strings (their lengths are ignored), hence the copies.
struct Params {
    char symbol[16]{};
    char ts[24]{};
    char px[24]{};
    const char* values[3] = {symbol, ts, px};

    bool set(const Tick& t) {
        if (t.symbol.size() >= sizeof symbol) return false;
        std::memcpy(symbol, t.symbol.data(), t.symbol.size());
        symbol[t.symbol.size()] = '\0';
        const auto a = std::to_chars(ts, ts + sizeof ts - 1, t.ts_us);
        const auto b = std::to_chars(px, px + sizeof px - 1, t.price_e8);
        if (a.ec != std::errc{} || b.ec != std::errc{}) return false;
        *a.ptr = '\0';
        *b.ptr = '\0';
        return true;
    }
};

// Parsed and planned once per connection, executed many times.
bool prepare(PGconn* c) {
    const Result r(PQprepare(c, "insert_tick", "INSERT INTO ticks(symbol, ts_us, price_e8) VALUES ($1, $2, $3)",
                             3, nullptr));
    if (PQresultStatus(r.get()) != PGRES_COMMAND_OK) {
        std::fprintf(stderr, "prepare: %s", PQerrorMessage(c));
        return false;
    }
    return true;
}

// Sends the whole batch, one sync, then reads every result. Blocking mode is safe only while
// the batch's queries and results fit in the socket buffers (see the text); for unbounded
// streams use non-blocking mode and read results while still sending.
bool insert_pipelined(PGconn* c, std::span<const Tick> batch) {
    if (PQenterPipelineMode(c) != 1) return false;
    Params p;
    for (const Tick& t : batch) {
        if (!p.set(t) || PQsendQueryPrepared(c, "insert_tick", 3, p.values, nullptr, nullptr, 0) != 1) {
            std::fprintf(stderr, "send: %s", PQerrorMessage(c));
            // PQexitPipelineMode fails while results are pending, and the queries already sent
            // have pending results: the connection stays in pipeline mode, so discard it.
            return false;
        }
    }
    if (PQpipelineSync(c) != 1) return false;  // the sync point; also flushes the send buffer

    bool ok = true;
    for (std::size_t i = 0; i < batch.size(); ++i) {
        const Result r(PQgetResult(c));  // this query's result...
        const ExecStatusType st = PQresultStatus(r.get());
        if (st == PGRES_PIPELINE_ABORTED) {
            ok = false;  // not executed: an earlier query in the batch failed
        } else if (st != PGRES_COMMAND_OK) {
            std::fprintf(stderr, "insert: %s", PQresultErrorMessage(r.get()));
            ok = false;
        }
        const Result end(PQgetResult(c));  // ...then NULL, which ends that query's results
    }
    const Result sync(PQgetResult(c));
    if (PQresultStatus(sync.get()) != PGRES_PIPELINE_SYNC) ok = false;
    return PQexitPipelineMode(c) == 1 && ok;
}

// COPY streams all rows in one command; the text format is tab-separated, one row per line.
bool copy_in(PGconn* c, std::span<const Tick> rows) {
    {
        const Result r(PQexec(c, "COPY ticks(symbol, ts_us, price_e8) FROM STDIN"));
        if (PQresultStatus(r.get()) != PGRES_COPY_IN) {
            std::fprintf(stderr, "copy: %s", PQerrorMessage(c));
            return false;
        }
    }
    std::string line;
    line.reserve(64);
    for (const Tick& t : rows) {
        char num[24];
        line.assign(t.symbol);
        line += '\t';
        line.append(num, std::to_chars(num, num + sizeof num, t.ts_us).ptr);
        line += '\t';
        line.append(num, std::to_chars(num, num + sizeof num, t.price_e8).ptr);
        line += '\n';
        if (PQputCopyData(c, line.data(), static_cast<int>(line.size())) != 1) {
            std::fprintf(stderr, "copy data: %s", PQerrorMessage(c));
            return false;
        }
    }
    if (PQputCopyEnd(c, nullptr) != 1) return false;
    bool ok = false;
    while (PGresult* raw = PQgetResult(c)) {  // the COPY's final status, then NULL
        const Result r(raw);
        ok = PQresultStatus(r.get()) == PGRES_COMMAND_OK;
    }
    return ok;
}

// Reads a large result 1000 rows at a time instead of holding all of it in memory.
long long read_chunked(PGconn* c) {
    if (PQsendQuery(c, "SELECT price_e8 FROM ticks ORDER BY ts_us") != 1) return -1;
    if (PQsetChunkedRowsMode(c, 1000) != 1) return -1;  // must come right after the send
    long long rows = 0;
    bool failed = false;
    while (PGresult* raw = PQgetResult(c)) {
        const Result r(raw);
        switch (PQresultStatus(r.get())) {
            case PGRES_TUPLES_CHUNK: rows += PQntuples(r.get()); break;  // process this chunk
            case PGRES_TUPLES_OK: break;                                  // zero-row end marker
            default: failed = true;  // chunks already processed belong to a failed query
        }
    }
    return failed ? -1 : rows;
}

}  // namespace pg

int main(int argc, char** argv) {
    if (argc < 2) {
        std::printf("usage: %s 'host=... dbname=... user=...'\n", argv[0]);
        return 0;
    }
    const pg::Conn conn(PQconnectdb(argv[1]));
    if (PQstatus(conn.get()) != CONNECTION_OK) {
        std::fprintf(stderr, "connect: %s", PQerrorMessage(conn.get()));
        return 1;
    }
    if (!pg::prepare(conn.get())) return 1;
    const pg::Tick batch[] = {{"BTCUSD", 1'700'000'000'000'000, 4'437'800'000'000},
                              {"ETHUSD", 1'700'000'000'000'001, 230'000'000'000}};
    if (!pg::insert_pipelined(conn.get(), batch) || !pg::copy_in(conn.get(), batch)) return 1;
    const long long rows = pg::read_chunked(conn.get());
    if (rows < 0) return 1;  // the query failed, possibly after some chunks were processed
    std::printf("rows read: %lld\n", rows);
    return 0;
}
```

Compiled without warnings on GCC 16.2 and Clang 23.1 (`-std=c++20 -Wall -Wextra -Wpedantic -Werror
-O2`) against `libpq-fe.h` and `postgres_ext.h` from the `REL_19_STABLE` branch, supplied as files to
Compiler Explorer. Not linked and not run: Compiler Explorer has no libpq, and the program needs a
server. The `LIBPQ_HAS_*` macros it tests are the header's own feature tests.

## 2. libpqxx 8

libpqxx (github.com/jtv/libpqxx; 8.0.2, 2026-07-18) is the C++ API for PostgreSQL. 8.0 requires
C++20 and PostgreSQL 11 or later, and changed the exception hierarchy, iterators and row/field
lifetimes (see its `UPGRADING.md` when moving from 7.x).

- `pqxx::stream_to` writes rows "in bulk" over COPY; it must be completed before the transaction
  commits or aborts.
- `pqxx::pipeline` queues queries and retrieves results later, but it predates libpq's pipeline
  mode: its header carries "TODO: libpq 14 introduced a similar 'pipeline mode.' Replace with
  that." Do not assume it has libpq pipeline semantics.
- Prepared statements are defined on the connection (`connection::prepare`) and executed through
  the transaction.

## 3. TimescaleDB

TimescaleDB (github.com/timescale/timescaledb; 2.32.1, 2026-11-19) is a PostgreSQL extension, so the
client side is libpq or libpqxx as above. From its README:

- A **hypertable** partitions a table into time-based chunks.
- The **columnstore** stores chunks in columnar, compressed form for analytical queries.
- **Continuous aggregates** refresh incrementally, only for data that changed, unlike PostgreSQL
  materialized views, which are rebuilt in full.
- Licensing: code outside the `tsl` directory is Apache-2.0; code inside it is under the Timescale
  License, built into separate shared objects whose names contain `-tsl`. Check which features you
  use against the licence your organisation accepts.

For ingest the PostgreSQL rules apply unchanged: batches through `COPY` or pipelined prepared
inserts, not one autocommitted row per round trip.

## 4. ClickHouse: clickhouse-cpp

clickhouse-cpp (github.com/ClickHouse/clickhouse-cpp; 2.6.2, 2026-06-10; Apache-2.0) speaks
ClickHouse's native protocol and needs C++17.

- "`Client` instance is NOT thread-safe": one per thread.
- Data moves as columnar `Block`s of typed columns (`ColumnUInt64`, `ColumnString`, ...).
  `Client::Insert(table, block)` sends a block; `BeginInsert(query)`, `SendInsertBlock(block)`,
  `EndInsert()` stream several blocks under one `INSERT`. `Column::As<T>()` returns a
  `std::shared_ptr<T>` from a `dynamic_pointer_cast` (null on a type mismatch), so the README's
  `col1.Append(1)` on that result does not compile; it is `col1->Append(1)`.
- `ClientOptions::SetCompressionMethod` selects LZ4 or ZSTD for the native protocol (none by
  default).

What the server side asks for (ClickHouse, "Selecting an insert strategy"):

- Insert in batches "of at least 1,000 rows, and ideally between 10,000–100,000 rows", about one
  insert per second: each insert creates a part on disk, and many small parts mean merge load and
  "too many parts" errors.
- Or let the server batch: `async_insert=1` with `wait_for_async_insert=1`, which acknowledges only
  after the buffered data is flushed. `wait_for_async_insert=0` acknowledges before the data is
  persisted; use it "only if your workload can tolerate data loss".
- The Native format (what clickhouse-cpp uses) is the most efficient: column-oriented, little
  parsing on the server.

From a latency-sensitive service, the hot path fills a ring; a writer thread accumulates rows into
column blocks and inserts a block when it reaches the batch size or a time limit, whichever comes
first.

## 5. Mistakes

| Mistake | Consequence | Instead |
|---|---|---|
| one `PGconn` used by two threads | corrupted protocol state | one connection per thread at a time |
| string-built SQL with values in it | injection; a new plan per statement | prepared statements with parameters |
| a round trip per row | latency = rows × RTT | pipeline mode, `COPY`, or multi-row inserts |
| pipeline mode in blocking mode with unbounded batches | client/server deadlock when buffers fill | bound the batch, or non-blocking with a poll loop |
| `PQsendQuery` inside a pipeline | rejected | extended-protocol functions |
| reading a huge result with plain `PQgetResult` | the whole result in client memory | chunked or single-row mode |
| assuming `pqxx::pipeline` is libpq pipeline mode | wrong expectations about protocol and errors | libpq directly for pipeline mode |
| SQL-level `PREPARE` through PgBouncer transaction pooling | the statement is missing on the next transaction's server connection | protocol-level prepared statements with `max_prepared_statements` |
| tiny, frequent ClickHouse inserts | too many parts, merge pressure, errors | batches of 10,000 to 100,000 rows, or `async_insert` with `wait_for_async_insert=1` |
| sharing a clickhouse-cpp `Client` between threads | undefined behaviour | one client per thread |

## Sources

- PostgreSQL 19 documentation: "Pipeline Mode", "Retrieving Query Results in Chunks", "Functions
  Associated with the COPY Command", "Behavior in Threaded Programs", `PREPARE`; release notes 17.0
  (`PQsetChunkedRowsMode`, `PQsendPipelineSync`, new cancel API) and 18.0; `src/interfaces/libpq/libpq-fe.h`
  on `REL_19_STABLE` (`LIBPQ_HAS_*` macros).
- PgBouncer configuration reference (`pool_mode`, `max_prepared_statements`).
- libpqxx 8.0.2: `README.md`, `NEWS`, `include/pqxx/pipeline.hxx`, `include/pqxx/stream_to.hxx`,
  `include/pqxx/connection.hxx`.
- TimescaleDB: `README.md`, `LICENSE`; release data from the GitHub repository.
- clickhouse-cpp 2.6.2: `README.md`, `LICENSE`, `clickhouse/client.h`, `clickhouse/columns/column.h`.
- ClickHouse documentation, "Selecting an insert strategy".
