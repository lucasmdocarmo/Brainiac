# PostgreSQL from Rust: clients, round trips, pools, commits

Which client to use, how many network round trips each call costs and how to remove them,
how to size and configure a pool, and what a commit waits for. Checked on 2026-11-30
against the PostgreSQL 19 documentation (19 was released on 2026-11-19; 15 to 19 are
supported) and, where a version matters, the 17 and 18 pages; docs.rs tokio-postgres 0.7.18
(crate page, `Client`, `ToStatement`, `binary_copy::BinaryCopyInWriter`), sqlx 0.9.1
(crate page, README, `query!`, `PgConnectOptions`, `PoolOptions`), diesel 2.4.0,
diesel-async 0.10.0, deadpool-postgres 0.14.2 (`RecyclingMethod`, `ClientWrapper`) and
bb8 0.9.1; the crates.io API. The example was compiled as a library on the Rust Playground
(stable 1.100.1, tokio-postgres 0.7.18) and is clean under Clippy and rustfmt; it was not
run, because there is no PostgreSQL server there. SQL and server settings are quoted from
the documentation and were not executed. Re-checked on 2026-12-07: the versions in the
tables are the current releases (tokio-postgres 0.7.19, diesel 2.4.1, diesel-async 0.10.1,
deadpool-postgres 0.15.0 with the same recycling methods), and the example compiled again
against tokio-postgres 0.7.19.

Schema, indexes, partitioning, WAL settings and reading plans are in `database-design.md`.

## 1. The server model, and what it means for a client

- **A process per connection.** The server "starts ('forks') a new process for each
  connection" (tutorial, "Architectural Fundamentals"). Connections are expensive to open
  and each one holds a server process.
- **`max_connections` is small by default**: "typically 100", and the server "sizes certain
  resources based directly on" it, shared memory included.
- **Planning is per statement.** A prepared statement is planned with its parameter values
  ("custom plans") for its first five executions; then the server compares a generic plan's
  estimated cost and may switch to it (`PREPARE`, `plan_cache_mode`). A query that runs
  fast with some values and slowly with others can change behaviour on its sixth run.

So a Rust service holds few connections, keeps them open, prepares its statements once per
connection, and keeps each connection busy by pipelining.

## 2. Clients

| Crate | Version (date), MSRV | Model | Notes |
|---|---|---|---|
| `tokio-postgres` | 0.7.19 (2026-12-03), 1.85 | Async, "pipelined"; you write SQL; types through `ToSql`/`FromSql` | The connection object must be spawned to drive the socket. Lowest level, fewest surprises. `postgres` 0.19.15 is the synchronous wrapper |
| `sqlx` | 0.9.1 (2026-11-18), 1.94 | Async; Postgres and MySQL drivers "written in pure Rust using zero unsafe code"; built-in pool | `query!` checks SQL against a real schema at build time: `DATABASE_URL` must point at a database during the build, or a `.sqlx` directory produced by `cargo sqlx prepare` (offline mode) must exist. Each connection caches 100 prepared statements by default (LRU) |
| `diesel` | 2.4.1 (2026-12-04), 1.88 | Synchronous ORM and query builder; queries checked against a schema in Rust code | Blocking: from async code, run it on a blocking thread or use `diesel-async` |
| `diesel-async` | 0.10.1 (2026-12-04), 1.88 | Async connection types for diesel (`AsyncPgConnection`, `AsyncMysqlConnection`) | Same query builder |

Choose `tokio-postgres` where every round trip is accounted for; `sqlx` where compile-time
checked SQL is worth a database in the build (or a checked-in `.sqlx` directory kept current
with `cargo sqlx prepare --check` in CI); `diesel` where a typed query builder is wanted.

## 3. Round trips: prepare, pipeline, copy

From the tokio-postgres documentation:

- **A request is sent when its future is first polled**, and requests execute "in the
  order that they are first polled". Creating a future does nothing.
- **Passing a string costs three round trips.** `query("SELECT ...", params)` prepares,
  executes and closes an unnamed statement. Prepare once with `prepare` or `prepare_typed`
  and pass the `Statement`; or use `query_typed`, which supplies parameter types and "allows
  performing queries without three round trips".
- **Prepared statements belong to the connection that created them.** With a pool, cache
  them per connection: `deadpool_postgres::ClientWrapper::prepare_cached`, or sqlx's
  automatic statement cache.
- **Pipelining is automatic when futures are polled concurrently** (`join`, `try_join_all`):
  all requests are written before the first reply is read. The server still executes them
  one after another; what disappears is the client and server waiting on each other.
- **Pipelined statements are independent unless you group them.** The protocol
  documentation warns that later queries "will already be in flight" when an earlier one
  fails. If a group of writes must succeed or fail together, run them in a transaction
  (`Client::transaction`; it rolls back unless `commit` is called).
- **COPY for bulk data.** The documentation's "Populating a Database" page: COPY "incurs
  significantly less overhead for large data loads" and is "almost always faster than using
  INSERT, even if PREPARE is used and multiple insertions are batched into a single
  transaction". tokio-postgres streams COPY input through `copy_in`; `BinaryCopyInWriter`
  writes rows in the binary COPY format. A copy that is not finished explicitly is aborted.

```rust
// Library crate: compiled, not run (there is no PostgreSQL server on the Playground).
//! tokio-postgres 0.7: statements prepared once, independent queries pipelined on one
//! connection, and bulk loading with binary COPY.
#![forbid(unsafe_code)]

use std::pin::pin;

use futures::future::{try_join, try_join_all};
use tokio_postgres::binary_copy::BinaryCopyInWriter;
use tokio_postgres::types::Type;
use tokio_postgres::{Client, Error, Statement};

/// Statements prepared once per connection. Passing a `&str` instead makes every call
/// prepare, execute and close: three round trips (tokio-postgres documentation).
pub struct Statements {
    last_price: Statement,
    insert_tick: Statement,
}

pub async fn prepare(client: &Client) -> Result<Statements, Error> {
    // Both preparations are in flight at once: they are pipelined.
    let (last_price, insert_tick) = try_join(
        client.prepare_typed(
            "SELECT price FROM ticks WHERE symbol = $1 ORDER BY ts DESC LIMIT 1",
            &[Type::TEXT],
        ),
        client.prepare_typed(
            "INSERT INTO ticks (ts, symbol, price) VALUES ($1, $2, $3)",
            &[Type::INT8, Type::TEXT, Type::INT8],
        ),
    )
    .await?;
    Ok(Statements {
        last_price,
        insert_tick,
    })
}

/// One query per symbol, all sent before the first answer is read. The server still
/// runs them one after another; what disappears is the wait between them.
pub async fn last_prices(
    client: &Client,
    st: &Statements,
    symbols: &[&str],
) -> Result<Vec<Option<i64>>, Error> {
    let queries = symbols
        .iter()
        // The parameter array lives inside each future, so it outlives the call.
        .map(|s| async move { client.query_opt(&st.last_price, &[s]).await });
    let rows = try_join_all(queries).await?;
    Ok(rows
        .into_iter()
        .map(|row| row.map(|r| r.get::<_, i64>(0)))
        .collect())
}

/// A handful of inserts, pipelined. For thousands of rows use `copy_ticks`.
pub async fn insert_few(
    client: &Client,
    st: &Statements,
    ticks: &[(i64, &str, i64)],
) -> Result<u64, Error> {
    let inserts = ticks.iter().map(|(ts, symbol, price)| async move {
        client.execute(&st.insert_tick, &[ts, symbol, price]).await
    });
    Ok(try_join_all(inserts).await?.into_iter().sum())
}

/// Bulk load with COPY in the binary format: one statement, rows streamed to the server.
pub async fn copy_ticks(client: &Client, ticks: &[(i64, &str, i64)]) -> Result<u64, Error> {
    let sink = client
        .copy_in("COPY ticks (ts, symbol, price) FROM STDIN (FORMAT binary)")
        .await?;
    let mut writer = pin!(BinaryCopyInWriter::new(
        sink,
        &[Type::INT8, Type::TEXT, Type::INT8]
    ));
    for (ts, symbol, price) in ticks {
        writer.as_mut().write(&[ts, symbol, price]).await?;
    }
    // Without `finish` the copy is aborted when the writer is dropped.
    writer.finish().await
}
```

libpq's pipeline mode documentation adds the judgement that applies to any client: it helps
most "when the server is distant" and "many small operations are being performed in rapid
succession"; it does not help when each step needs the previous step's result. Then move the
logic to the server (one statement, a function, or `INSERT ... ON CONFLICT`) instead of a
read-modify-write cycle over the network.

## 4. Pools

| Pool | Version (date) | What its documentation says |
|---|---|---|
| `deadpool-postgres` | 0.15.0 (2026-12-02) | A pool for tokio-postgres with a per-connection statement cache. Recycling: `Fast` (the default) only checks `Client::is_closed()`; `Verified` also runs a test query ("slower"); `Clean` runs `CLOSE ALL`, `RESET ALL`, `UNLISTEN *` and other statements to return a pristine session |
| `bb8` | 0.9.1 (2025-11-24) | A generic async pool "originally based on r2d2"; `bb8-postgres` 0.9.0 (2024-12-09) adapts tokio-postgres |
| sqlx `Pool` | 0.9.1 | `test_before_acquire` "Defaults to true": an idle connection is pinged before it is handed out, a round trip on every acquire. `acquire_timeout` caps the total wait. `connect_lazy` opens no connection until one is needed, so the first queries pay for connecting |

Rules for pools:

1. **Size the pool from the server's budget**: the sum of every process's pool maximum must
   stay under `max_connections` with room for administration. Then measure throughput and
   tail latency at a few sizes; record the time spent waiting to acquire a connection as
   its own histogram.
2. **Warm the pool at start-up** (a minimum size, connected eagerly) so the first requests
   do not pay for connecting.
3. **Decide the health check.** A ping per acquire (sqlx's default) costs a round trip; a
   cheap check (deadpool's `Fast`) costs an error on the first query after a dead
   connection. Pick per service and write it down.
4. **Never hold a pooled connection across unrelated waiting** (a network call to another
   service, a long computation): it starves other tasks of connections.

## 5. What a commit waits for

- **A commit waits for its WAL to reach disk** unless told otherwise: `synchronous_commit`
  defaults to `on`. For a transaction whose loss after a crash is acceptable,
  `SET LOCAL synchronous_commit TO OFF` returns before the flush. The documentation
  describes the risk as "data loss, not data corruption", bounded by three times
  `wal_writer_delay` (200 ms by default).
- **`fsync = off` is a different thing**: it risks "unrecoverable data corruption" and is
  only for databases you can recreate.
- **Commit fewer times.** Each separately committed insert makes the server do "a lot of
  work for each row" ("Disable Autocommit" in "Populating a Database"): batch rows into one
  transaction, or use COPY.
- **Group commit** (`commit_delay`, `commit_siblings`) trades a delay of up to
  `commit_delay` per flush for more transactions per flush under load. It is a server
  setting for the database owner.

Details and the other WAL settings: `database-design.md`.

## 6. Rules

1. **Prepared statements, once per connection**, or `query_typed`; never a bare SQL string
   in a loop.
2. **Pipeline independent queries** with `join`; a transaction where they must stand or fall
   together.
3. **COPY for bulk loads**; batched transactions for streams of inserts.
4. **A bounded, warmed pool** sized from `max_connections`, with acquire time measured.
5. **Every query has a deadline** on the client (`tokio::time::timeout`) and on the server
   (`statement_timeout`, off by default). Stopping a running query is a separate protocol
   request sent over a new connection ("Canceling Requests in Progress");
   `Client::cancel_token` builds one. Do not assume that dropping the future stopped the
   work on the server.
6. **The database call is never on the hot thread** (`off-the-hot-thread.md`).

## Sources

- PostgreSQL 19 documentation: "Architectural Fundamentals", `max_connections`
  (Connections and Authentication), `PREPARE` and `plan_cache_mode`, "Populating a
  Database", "Asynchronous Commit", "WAL Configuration" (`synchronous_commit`,
  `wal_writer_delay`, `commit_delay`, `fsync`), libpq "Pipeline Mode", frontend/backend
  protocol "Message Flow" (Pipelining, COPY); versioning policy page.
- docs.rs: tokio-postgres 0.7.18 (crate page: behaviour and pipelining; `Client::prepare`,
  `query`, `query_typed`, `copy_in`, `transaction`, `cancel_token`; `ToStatement`;
  `binary_copy::BinaryCopyInWriter`), sqlx 0.9.1 (crate page, `query!` requirements and
  offline mode, `PgConnectOptions::statement_cache_capacity`, `PoolOptions`), diesel 2.4.0,
  diesel-async 0.10.0, deadpool-postgres 0.14.2 (crate page, `RecyclingMethod`,
  `ClientWrapper::prepare_cached`), bb8 0.9.1.
- sqlx README (repository `launchbadge/sqlx`); crates.io API.
