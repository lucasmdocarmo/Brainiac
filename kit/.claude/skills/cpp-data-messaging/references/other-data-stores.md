# Cassandra and ScyllaDB, MongoDB, InfluxDB 3, kdb+: clients from C++, in outline

Checked on 2026-11-30 against the Apache Cassandra C/C++ driver README and the DataStax C++ driver
2.17 "Topics" page, the ScyllaDB `cpp-driver` and `cpp-rs-driver` READMEs, the Seastar README and
tutorial, the MongoDB C++ driver documentation (connection pools, `mongocxx::instance`), the InfluxDB
3 Core README and documentation (write API), and KX's documentation (C/C++ interface, architecture).
There is no example in this file: none of these client libraries is offered by Compiler Explorer,
and each section is short enough that the official examples serve better. Versions are the latest
seen on GitHub or the vendor's site on 2026-11-30.

## 1. Cassandra and ScyllaDB

| Item | State |
|---|---|
| Apache Cassandra C/C++ driver | the former DataStax driver, now at github.com/apache/cassandra-cpp-driver (the old DataStax URL redirects there). Latest release 2.17.1, 2023-10-27. Depends on libuv, OpenSSL and zlib. Asynchronous API with futures, prepared and batch statements, connection pooling, request pipelining |
| ScyllaDB C/C++ driver (`scylladb/cpp-driver`) | a shard-aware fork of the DataStax driver; its README now says it "is now superseded by ScyllaDB CPP-RS Driver and no longer maintained" |
| ScyllaDB CPP RS driver (`scylladb/cpp-rs-driver`) | 1.1.3, 2026-09-15: a C API over ScyllaDB's Rust driver, "API-compatible with both ScyllaDB and Datastax C/C++ Driver", a drop-in replacement "with some minor limitations"; the README still calls it "work in progress" |

Threading in the DataStax-compatible API (2.17 documentation): "A `CassSession` is designed to be
used concurrently from multiple threads", `CassFuture` is thread-safe, and other functions that
modify an object are not. Each session has I/O threads (by default one per CPU core,
`cass_cluster_set_num_threads_io`) that do the network work; results come back as futures you wait
on, poll or attach a callback to. On a latency path: a dedicated thread owns the session work,
uses prepared statements, keeps requests in flight asynchronously, and never waits on a future
from the hot thread.

ScyllaDB itself is "API-compatible with Apache Cassandra" (its README) and is built in C++ on
Seastar, which "powers ScyllaDB" and "runs one thread per core (a *shard*) and partitions memory
between them", with futures and
coroutines instead of blocking calls (Seastar README and tutorial; the framework is covered in
`.claude/skills/cpp-low-latency-networking/references/asio-coroutines-frameworks.md`).

Data-model rules that decide latency in both: the partition key decides which nodes (and, in
ScyllaDB, which shard) serve a query, so a query that names its full partition key reaches one
replica set, and one without it touches every node; partitions that grow without bound (all events
of one instrument forever) become hot and slow, so time-bucket the partition key
(`database-design.md`, section 7).

## 2. MongoDB: mongo-cxx-driver

The C++ driver (github.com/mongodb/mongo-cxx-driver; r4.6.2, 2026-11-03; documentation for the
v4.x line):

- A `mongocxx::instance` must be created before any other driver object and must "remain alive for
  as long as any other MongoDB objects are in scope"; create it at the start of `main`.
- `mongocxx::client` is "Not thread-safe". `mongocxx::pool` is thread-safe and "recommended for
  multi-threaded applications": each thread calls `pool.acquire()` and gets a client that returns
  to the pool when it goes out of scope. `maxPoolSize` defaults to 100; when it is reached,
  `acquire()` blocks until a client is returned.

A blocking `acquire` is a wait on the calling thread: size the pool for the threads that use it,
and keep the hot thread out of it.

## 3. InfluxDB 3

InfluxDB 3 Core (github.com/influxdata/influxdb; v3.12.3, 2026-11-23; MIT or Apache-2.0 at the user's
choice) is written in Rust on Apache Arrow, DataFusion and Parquet; Enterprise adds high
availability, read replicas and historical-query features. The documentation lists official v3
client libraries for C#, Go, Java, JavaScript, Python and Rust; there is none for C++. From C++:

- write over HTTP to `/api/v3/write_lp?db=...` in line protocol, with `precision` set explicitly
  rather than inferred (`auto` is the default);
- `accept_partial` (default true) writes the valid lines of a request and rejects the others with
  status 400: check the response, or a partly failed batch goes unnoticed;
- `no_sync=true` acknowledges a write before the WAL is persisted, which "increases the risk of data
  loss in case of a crash before WAL persistence";
- batch many lines per request from a writer thread; concurrent requests raise throughput.

## 4. kdb+

kdb+ (KX; commercial) is a column-oriented database programmed in q. Its C interface, from KX's
"C client for q" documentation:

- Include `k.h` (from the KxSystems/kdb repository) and link `c.o` (or `e.o`, which adds TLS through
  OpenSSL); define `KXVER=3` for kdb+ 3.0 and later.
- Connect with `khpu(host, port, credentials)` (or `khpun` with a timeout, `khpunc` with
  capabilities such as TLS; read the credentials from the environment or a secret store, never
  from source, `.claude/rules/cpp/security.md`); a result above 0 is a handle, 0 an authentication error, negative
  values other errors. Close with `kclose`.
- `k(handle, "query", args..., (K)0)` is synchronous for a positive handle and asynchronous for a
  negative one. A NULL result is a network error; a result of type -128 is a q error with its text
  in `r->s`.
- Reference counting is manual: objects you create start with one reference you own (`r0` to
  release); arguments passed to `k()` are released by the call (`r1` first if you still need them);
  never `r0` the result of an asynchronous call.
- Threads: K objects must be freed on the thread that allocated them; call `m9()` before a thread
  ends; call `setm(1)` on the main thread before starting threads that create symbols.

In KX's reference architecture ("kdb+tick"), a feed handler sends messages to a tickerplant, which
logs them to a file; a real-time database holds the day's data and at end of day writes it to the
historical database. A C++ feed handler is the
usual place where C++ meets kdb+: it decodes the venue's feed and publishes to the tickerplant
asynchronously (negative handle), from a thread that is not the decoding hot thread.

## 5. Mistakes

| Mistake | Consequence | Instead |
|---|---|---|
| starting new code on `scylladb/cpp-driver` | unmaintained, by its own README | `cpp-rs-driver`, or the Apache Cassandra driver for Cassandra |
| waiting on a `CassFuture` from the hot thread | the network round trip is on the latency path | callbacks or a dedicated thread |
| queries without the full partition key | every node is queried | model tables around the queries' keys |
| one `mongocxx::client` shared by threads | undefined behaviour | `mongocxx::pool`, one acquired client per thread |
| InfluxDB writes with `accept_partial` left on and the response ignored | rejected lines are lost silently | check every response |
| synchronous `k()` calls from a feed handler's decode thread | each call waits for kdb+ | asynchronous publishing from a separate thread |
| freeing a K object on another thread | breaks kdb+'s per-thread memory pools | free on the allocating thread; `m9()` at thread exit |

## Sources

- Apache Cassandra C/C++ driver `README.md` (github.com/apache/cassandra-cpp-driver) and release
  data; DataStax C/C++ driver 2.17 documentation, "Topics" (thread safety, I/O threads).
- ScyllaDB `cpp-driver` and `cpp-rs-driver` `README.md`; Seastar `README.md`, `doc/tutorial.md`.
- MongoDB C++ driver documentation (v4.x): "Create a Connection Pool", "Create a Driver
  Instance"; release data from github.com/mongodb/mongo-cxx-driver.
- InfluxDB 3 Core `README.md`; InfluxDB 3 Core documentation: overview, "Use the v3 write_lp API".
- KX documentation: "C client for q" (code.kx.com/q/interfaces/c-client-for-q/), "Architecture".
