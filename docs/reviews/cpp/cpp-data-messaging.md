# Log: cpp-data-messaging (new skill)

Written 2026-11-30. Files: `kit/.claude/skills/cpp-data-messaging/SKILL.md`, `NOTICE.md` and eleven
files under `references/`. This log records how the content was checked, the sources fetched per
file, what was compiled and run and where, what was not, the errors found in the inputs, and what
was left out because it could not be confirmed.

## 1. How it was checked

- Primary files were fetched with `curl` from the projects' repositories at the tag named (raw
  files: headers, `README.md`, `CONFIGURATION.md`, `INTRODUCTION.md`, `CHANGELOG.md`/`HISTORY.md`/
  `NEWS`, manual pages, wiki pages) and read as text; release versions and dates came from the
  GitHub releases and tags API. Documentation sites that are rendered pages (postgresql.org,
  redis.io, rabbitmq.com, protobuf.dev, capnproto.org, clickhouse.com, cassandra.apache.org,
  docs.datastax.com, mongodb.com, docs.influxdata.com, code.kx.com, flink and airflow
  documentation, llvm.org, cppreference, boost.org, abseil.io, man7.org, arXiv) were read through a
  fetch tool that returns quoted passages; only what those passages quote is stated, and where a
  page did not state something (for example a version number), the skill does not either, or the
  fact was taken from another primary source that does (release notes, headers).
- Version-sensitive statements carry their version. The state of each project (latest release,
  licence, archived or superseded) is dated 2026-11-30.
- Examples were compiled and run through the Compiler Explorer API: GCC 16.2 (`g162`), Clang 23.1
  (`clang2310`, libstdc++), MSVC 19.51 (`vcpp_v19_51_VS18_6_x64`, compile only), flags
  `-std=c++20 -Wall -Wextra -Wpedantic -Werror` with `-O2` (plain runs) or `-O1 -g` (sanitizer
  runs, `-fno-sanitize-recover=all` for ASan with UBSan), and `/std:c++20 /W4 /WX /permissive-
  /EHsc` on MSVC. The published code blocks were extracted from the finished reference files and
  compiled and run again, so what is in the kit is what was tested.
- Compiler Explorer's library list (218 entries on 2026-11-30) has simdjson (up to 5.0.2), Boost
  1.92, Abseil 20260817.0, oneTBB 2021.4, PEGTL 2.8.0 and trunk, and no protobuf, FlatBuffers,
  Cap'n Proto, librdkafka, libzmq or cppzmq, hiredis, folly, RocksDB, LMDB or libpq. Its execution
  environment allows 12 threads besides the main one (measured with a probe), which set the thread
  counts in the tests.
- How the `<!-- test: ... -->` comments before each code block are read: `run` = GCC 16.2 and Clang
  23.1 at `-O2`, run, plus MSVC compile; `asan` = both compilers with ASan and UBSan, run; `tsan` =
  both with ThreadSanitizer, run; `tsan-gcc` = GCC only; `simdjson`/`simdjson-asan` = both
  compilers with Compiler Explorer's simdjson 5.0.2, run; `hdr-<lib>` = both compilers against the
  library's real headers supplied as files, compile only; `cmake-<lib>` = Compiler Explorer's CMake
  mode with the library's sources, built and run.

## 2. Examples: 10 programs

| File | Program | GCC 16.2 | Clang 23.1 | MSVC 19.51 | Sanitizers |
|---|---|---|---|---|---|
| hot-path-hand-off.md | SPSC hand-off, publisher thread, drop-and-count, lagging fake client | compiled, ran | compiled, ran | compiled | ASan+UBSan and TSan on both: passed |
| caching.md | sharded LRU, single flight, TTL jitter, invalidation during load, allocation check | compiled, ran | compiled, ran | compiled | ASan+UBSan on both passed; TSan on GCC passed; on Clang see below |
| json-and-text-parsing.md | simdjson On-Demand trade decoder (simdjson 5.0.2) | compiled, ran | compiled, ran | not offered | ASan+UBSan on both: passed |
| json-and-text-parsing.md | resumable NATS protocol parser, every-split, byte-wise, malformed and 2,000 mutated inputs | compiled, ran | compiled, ran | compiled | ASan+UBSan on both: passed |
| kafka-librdkafka.md | producer (produceva, delivery reports, QUEUE_FULL retry, flush) and consumer (offset store after processing, eager/cooperative rebalance) | compiled against librdkafka 2.16.0 `rdkafka.h` | same | — | not linked, not run |
| zeromq-rabbitmq-nats.md | cppzmq PUSH/PULL over inproc with `DONTWAIT` and refusal counting | compiled against libzmq 4.3.5 `zmq.h` and cppzmq 4.11.0 `zmq.hpp` | same | — | not linked, not run |
| redis-valkey.md | hiredis pipeline against a loopback stand-in, RESP2/RESP3 reader fed in 3-byte chunks, protocol and connection errors | built with the hiredis 1.5.1 sources, ran | same | — | ASan+UBSan and TSan on both: passed |
| embedded-engines-rocksdb-lmdb.md | RocksDB options, write batch with `no_slowdown`, `PinnableSlice`, bounded scan | compiled against 51 RocksDB 11.13.2 headers | same | — | not linked, not run |
| embedded-engines-rocksdb-lmdb.md | LMDB bulk load with `MDB_APPEND`, reset/renew reads, cursor scan | built with the LMDB 0.9.36 sources, ran | same | — | ASan+UBSan on both: passed |
| sql-and-analytics-clients.md | libpq prepared insert in pipeline mode, `COPY`, chunked read | compiled against PostgreSQL 19 `libpq-fe.h` | same | — | not linked, not run |

How the two library builds were done: Compiler Explorer's CMake mode accepts several files. The
request held the example, the library's sources fetched from the tagged repository (hiredis 1.5.1:
`alloc.c`, `async.c`, `dict.c`, `hiredis.c`, `net.c`, `read.c`, `sds.c`, `sockcompat.c` and headers
including the vendored `ffc.h`; LMDB: `mdb.c`, `midl.c`, `lmdb.h`, `midl.h` from the `mdb.RE/0.9`
branch, version 0.9.36), and a `CMakeLists.txt` compiling the library as a static library with
warnings off and the example with the full warning set. The RocksDB headers came from the 11.13.2
release archive (only `include/rocksdb`, extracted into a separate scratch folder); the 51 headers
the example includes, directly or indirectly, were sent with it.

Findings while testing (not published as examples):

- GCC 16.2 reports `-Wmismatched-new-delete` when a replacement `operator new` that calls `malloc`
  and a replacement `operator delete` that calls `free` are both inlined into one function; keeping
  them out of line (`[[gnu::noinline]]`) avoids it. The cache example does this and says why.
- Clang 23.1's ThreadSanitizer runtime defines the global `operator new`; a program that replaces it
  fails to link under `-fsanitize=thread` ("multiple definition"). The cache example was therefore
  run under TSan on GCC, and on Clang in a copy without the counting replacement (passed). The skill
  says so next to the example.
- `rd_kafka_producev` with the `RD_KAFKA_V_*` macros: with `-Wpedantic -Werror`, Clang 23.1 rejects
  the statement expressions (`-Wgnu-statement-expression-from-macro-expansion`) even though the
  header was included as a system header; GCC 16.2 accepted the same code. This is why the skill
  uses `rd_kafka_produceva`.
- simdjson On-Demand kernel: a probe printed `SIMDJSON_BUILTIN_IMPLEMENTATION`, the type name of
  `simdjson::ondemand::parser` and `builtin_implementation()->name()`: without `-march` flags the
  kernel is `fallback`; with `-march=haswell` the type is `simdjson::haswell::ondemand::parser`
  while `builtin_implementation()` (defined in Compiler Explorer's prebuilt library) still says
  `fallback`. The DOM's runtime-selected implementation on that host was `icelake`.
- MSVC 19.51 ran out of compiler heap value-initialising a 2 MiB `std::array` member of the ring;
  the ring now allocates its slots once at construction, which is also what a real service does.
- The first version of the hand-off example made one Kafka-style message per batch; it was changed
  to one per event, which is what librdkafka expects (its batching is by `linger.ms`).
- Under ASan the parser example with 20,000 mutation rounds exceeded Compiler Explorer's time
  limit; 2,000 rounds are published.

Not compiled, because no generator or library is available there and an example would have to be
written blind: Protocol Buffers, FlatBuffers and Cap'n Proto code (each needs its schema compiler),
nats.c, AMQP-CPP, rabbitmq-c, Qpid Proton, redis-plus-plus, libvalkey, libpqxx, clickhouse-cpp, the
Cassandra drivers, the MongoDB driver, kdb+'s `k.h`. Those sections contain no code; every API name
they mention was checked in the library's header or documentation. Shell commands (`perf trace`,
`strace`, `redis-cli --intrinsic-latency`, `iostat`) and SQL statements (`EXPLAIN`, `CREATE INDEX`)
were not executed; their options and syntax were checked in the manuals cited.

## 3. Sources fetched, per file

Each reference file ends with its own list. Summary:

- `hot-path-hand-off.md`: librdkafka 2.16.0 `rdkafka.h`, `rdkafka_msg.c` (`rd_kafka_msg_new00`:
  one `rd_malloc` per message), `rdkafka_partition.c` (`rd_kafka_toppar_enq_msg`: partition lock),
  `INTRODUCTION.md`; hiredis, redis-plus-plus and nats.c READMEs; `zmq_socket(3)`; RocksDB "Write
  Stalls"; `lmdb.h`; libpq documentation; `perf-trace(1)`.
- `serialization-formats.md`: FlatBuffers 25.12.19 docs and headers; Cap'n Proto 1.5.0 headers,
  language reference, install page; protobuf 36.2 `arena.h`, `coded_stream.h`, `version.json`;
  protobuf.dev arena guide, proto3 guide, editions overview.
- `json-and-text-parsing.md`: simdjson 5.3.0 docs and headers; NATS protocol documentation; nats.c
  3.15.0 `src/parser.c`; PEGTL 4.0.2 changelog and install guide; ANTLR 4.13.2 `cpp-target.md`;
  tree-sitter README; LLVM ORC documentation; cppreference.
- `kafka-librdkafka.md`: librdkafka 2.16.0 `README.md`, `INTRODUCTION.md`, `CONFIGURATION.md`,
  `CHANGELOG.md`, `rdkafka.h`, `rdkafka.c`, `rdkafka_broker.c` (thread creation); modern-cpp-kafka
  README, `KafkaClient.h`, repository metadata; Kafka downloads page.
- `zeromq-rabbitmq-nats.md`: libzmq 4.3.5 manual pages, `zmq.h`, `NEWS`; cppzmq 4.11.0 `zmq.hpp`,
  README, LICENSE; RabbitMQ 4.4 docs; AMQP-CPP, rabbitmq-c, SimpleAmqpClient READMEs and licences;
  Qpid Proton README and `cpp/docs/mt.md`; nats.c README; Flink 2.3 and Airflow 3.4 docs.
- `redis-valkey.md`: Redis 8.12.0 `LICENSE.txt` and README; Valkey 9.2.1 README and COPYING;
  redis.io pages (pipelining, Pub/Sub, `XADD`, `XREADGROUP`, Lua scripting, client-side caching,
  latency, persistence); hiredis 1.5.1 sources; redis-plus-plus README and LICENSE; libvalkey README.
- `embedded-engines-rocksdb-lmdb.md`: RocksDB wiki (nine pages), RocksDB 11.13.2 headers, README,
  HISTORY; LMDB 0.9.36 `lmdb.h`, `CHANGES`, `LICENSE`.
- `sql-and-analytics-clients.md`: PostgreSQL 19 docs (pipeline mode, chunked rows, COPY functions,
  threading, `PREPARE`), release notes 17.0 and 18.0, `libpq-fe.h`; PgBouncer reference; libpqxx
  8.0.2 files; TimescaleDB README and LICENSE; clickhouse-cpp 2.6.2 README and headers; ClickHouse
  insert-strategy guide.
- `other-data-stores.md`: Apache Cassandra C/C++ driver README; DataStax C++ driver 2.17 topics;
  ScyllaDB `cpp-driver`, `cpp-rs-driver`, `scylladb` READMEs; Seastar README and tutorial; MongoDB
  C++ driver docs; InfluxDB 3 Core README and write API docs; KX C client and architecture pages.
- `database-design.md`: PostgreSQL 19 docs (multicolumn, covering and partial indexes, BRIN,
  partitioning, asynchronous commit, `EXPLAIN`, "Using EXPLAIN", `PREPARE`); release notes 18.0;
  PgBouncer; RocksDB wiki; `lmdb.h`; redis.io latency and persistence; InfluxDB write API;
  ClickHouse sparse primary index and insert guides; Cassandra data-modelling introduction.
- `caching.md`: Abseil container guide; Boost.Unordered concurrent containers and 1.83 release
  notes; folly `ConcurrentHashMap.h`, `EvictingCacheMap.h`; oneTBB 2023.2.0 headers; CacheLib
  README, `MMTinyLFU.h`, `MMLru.h`; PostgreSQL buffer README; TinyLFU paper (arXiv and ACM ToS
  record); Vattani et al., PVLDB 2015 (record); Caffeine wiki; Redis client-side caching reference;
  MurmurHash3 source; cppreference (`std::hash`, `std::pmr::unsynchronized_pool_resource`).

## 4. Errors and stale statements found in the inputs

### Books

- **Software Architecture with C++** (Ostrowski, Gaczkowski, 2021), chapter 12: lists RabbitMQ
  together with Qpid and ActiveMQ as AMQP implementations and says an application using AMQP
  "should be possible to migrate" to them or to managed services. RabbitMQ's classic protocol is
  AMQP 0-9-1, a different protocol from AMQP 1.0; RabbitMQ supports AMQP 1.0 natively only since
  4.0 (RabbitMQ documentation). The skill states the two protocols separately.
- Same book: "Apache SQS" in the Redis section; SQS is Amazon's service, not an Apache project.
- Same book, chapter 4: the cache-aside update is described as removing the record from the cache
  and then updating the database, without the race in which a concurrent reader repopulates the
  cache with the old value; the skill describes the race and its fixes (`caching.md`, sections 2
  and 6), consistent with the race Redis documents for client-side caching.
- Same book: "Apache Kafka and ZeroMQ should yield low latency" and ZeroMQ "advocated as providing
  zero latency" are unquantified; not repeated.
- **Introduction to C++ for Financial Engineers** (Duffy, 2006), section 2.8: converts values to
  strings with `std::stringstream` for transfer to a database. Not wrong, but on a data path the
  locale-independent, non-allocating, non-throwing `std::to_chars` (C++17, cppreference) is the
  tool; the skill uses it.
- **Learning Boost C++ Libraries** (2015) predates Boost.Unordered's open-addressing containers
  (`boost::concurrent_flat_map` arrived in 1.83); not an error, outdated for this purpose.
- **C++ High Performance, 2nd ed.**: nothing incorrect found in the hash-table chapter read.

### Skill pack (`low-level-programming/interpreters`)

- Calls computed `goto` the "fastest portable approach" while its own note says `&&label` is a
  GCC/Clang extension, not standard: it is not portable.
- `references/benchmarks.md` gives relative speeds (computed goto "1.5–3×", direct threading
  "2–4×", native JIT "10–100×") sourced only to "various academic papers and LuaJIT blog posts":
  unsourced numbers, not carried over; the skill says to measure dispatch with `perf` instead.
- The JIT example maps memory `PROT_READ | PROT_WRITE | PROT_EXEC` and mentions `mprotect` only for
  macOS: writable and executable at once, which hardening guidance avoids (not relevant to this
  skill's content beyond the dispatch remark).

### Library documentation (primary sources that disagree with their own code or newer pages)

- **librdkafka `INTRODUCTION.md`**, "Configuration" example: after a failed `rd_kafka_new`, it calls
  `rd_kafka_conf_destroy(rk)`, passing the null client handle instead of `conf`. On failure the
  configuration still belongs to the caller; the example in the skill destroys `conf`.
- **modern-cpp-kafka `README.md`**, "Thread Model": states that with `enable.manual.events.poll=false`
  callbacks run in the thread that calls `pollEvents`, and with `true` in the background thread. Its
  own section "About `enable.manual.events.poll`" and `include/kafka/KafkaClient.h`
  (`isWithAutoEventsPolling() { return !_enableManualEventsPoll; }`, the poll thread created only
  then) say the opposite. The repository is archived.
- **hiredis `README.md`**, "Reply parsing API": "The parser limits the level of nesting for multi
  bulk payloads to 7". In 1.5.1 the limit is the reader's `maxdepth`, default
  `REDIS_READER_MAX_REPLY_DEPTH` = 1024 (`read.h`, `read.c`), as a later README section says.
- **clickhouse-cpp `README.md`**, "Batch Insertion": `auto col1 = block[0]->As<ColumnUInt64>();
  col1.Append(1);` does not compile: `As<T>()` returns `std::shared_ptr<T>` (`columns/column.h`).
- **RocksDB wiki**, "Basic Operations": opens the database with `rocksdb::DB* db; DB::Open(options,
  path, &db)`; the `DB**` overloads were removed in 11.0.0 (`HISTORY.md`). "Setup Options and Basic
  Tuning" recommends turning on `level_compaction_dynamic_level_bytes` and
  `optimize_filters_for_memory`, which are now defaults (since 8.4, and in 11.13.2's `table.h`).
- **simdjson `doc/performance.md`**, "Server Loops": the capacity examples do not compile as
  written (`parser.allocate(1000*1000)` without a semicolon; `padded_string json` declared twice).
- **libpqxx 8.0.2 `connection.hxx`**: says the server plans a prepared statement when it is prepared,
  without the parameter values. PostgreSQL's `PREPARE` documentation: with `plan_cache_mode = auto`
  the first five executions use custom plans with the actual values, then a generic plan is used
  only if its estimated cost is not much higher.

### Master guideline

Checked against the projects: modern-cpp-kafka is archived (the guideline offers it as a C++
option; the skill says not to start new code on it); SimpleAmqpClient has had no release since
2020; the guideline's "zero-copy batching" for Kafka holds only for the payload (librdkafka still
allocates a message per produce unless the payload is copied into that same allocation); ScyllaDB
is "API-compatible with Apache Cassandra" (its README), which the skill quotes instead of
"drop-in replacement". The cloud vendor's messaging services listed in Parts V and VII were left
out, as the brief requires.

## 5. Left out or marked

Nothing in the skill is marked "unconfirmed". Left out because no primary source confirmed it:
ZeroMQ WebSocket transport (the Software Architecture book mentions it; libzmq 4.3.5's `zmq(7)`
transport list does not), the book's claim that RabbitMQ "was designed with vertical scaling in
mind", which features Valkey shares with Redis 8.x, InfluxDB line-protocol escaping details (the
skill points to the reference), shard-awareness of `cpp-rs-driver`, the version of Boost that added
`unordered_flat_map`, and every throughput or latency figure quoted by project READMEs or vendor
pages (librdkafka's messages per second, Redis's pipelining factor and network latencies, Cap'n
Proto's "infinity times faster", TimescaleDB's compression ratio). One statement says explicitly
that the documentation is silent: what Redis loses with `appendfsync everysec` when only the server
process crashes.

## 6. For the coordinator

- Root files to update: `README.md`, `CHANGELOG.md`, `docs/roadmap.md`, `braniac-cpp.json` and
  `kit/.claude/.claude-plugin/plugin.json` (new skill `cpp-data-messaging`).
- `THIRD-PARTY-NOTICES.md`: the cache example contains MurmurHash3's `fmix64` finalizer (public
  domain, attribution in the code); no other third-party text or code is in the kit.
- `eng/check-kit.sh`: no exception needed; the check passes with this skill.

## Final revision (2026-11-30)

A second, independent pass over `SKILL.md`, `NOTICE.md` and the eleven reference files, read start
to end, with extra weight on library APIs, defaults and versions.

### Changes

| File and place | Was | Is now | Source |
|---|---|---|---|
| `json-and-text-parsing.md`, section 4 and the parser's `Limits` | "the server's `max_control_line` defaults to 1024 bytes"; `max_control_line = 1024` as the parser's default | nats-server's default is 4096 bytes (`MAX_CONTROL_LINE_SIZE = 4096` in `server/const.go`; "4KB" in the server's configuration reference); the client-protocol page still says 1024, and the text says so. The parser's default is 4096 (the test sets 1024 explicitly, so its results are unchanged); sources list updated | nats-server `server/const.go` (main); docs.nats.io "Configuring NATS Server" and "Client Protocol" |
| `caching.md`, section 8 | lock contention per shard with "`perf lock` or `perf c2c`" | a contended `std::mutex` shows as `futex` waits (`perf trace -s`, off-CPU profiles); `perf lock` covers kernel lock types, not user-space mutexes; `perf c2c` for the shard's cache lines | `FACTS.md` ("`perf lock` covers kernel lock types, not user-space mutexes") |
| `kafka-librdkafka.md`, example | `rd_kafka_poll_set_consumer(rk);` and `rd_kafka_consumer_close(rk);` with their `rd_kafka_resp_err_t` results ignored | both checked: a failed queue redirection fails `make_consumer`, a failed close is reported | `rdkafka.h` 2.16.0 (both return `rd_kafka_resp_err_t`); `.claude/rules/error-handling.md` |
| `redis-valkey.md`, example | the stand-in server's `write` (one call, result discarded) and `close` results ignored; `close(listener)` ignored; an early `return 1` after the server thread started left a joinable `std::thread` (which calls `std::terminate`) | `write` loops until every byte is sent; every `close` is checked; the server reports through a `clean` flag that `main` checks; the early return detaches the waiting thread | `.claude/rules/error-handling.md`; `write(2)` (partial writes); cppreference `std::thread::~thread` |
| `embedded-engines-rocksdb-lmdb.md`, LMDB example | `(void)std::remove(...)` twice and `(void)rmdir(...)` | the clean-up results decide the exit status, and a failure is reported | `.claude/rules/error-handling.md` |
| `sql-and-analytics-clients.md`, libpq example | `(void)PQexitPipelineMode(c);` on the send-error path; `main` printed `read_chunked`'s -1 and returned 0 | the error path explains that `PQexitPipelineMode` returns 0 while results are pending (the queries already sent have pending results), so the connection is discarded; `main` returns 1 when the chunked read fails | PostgreSQL 19 "Pipeline Mode" (`PQexitPipelineMode`: "If the current statement isn't finished processing, or `PQgetResult` has not been called to collect results from all previously sent query, returns 0") |
| `zeromq-rabbitmq-nats.md`, example | the blocking send of the end marker discarded its `send_result_t` with no explanation | a comment says why the empty result cannot occur: without `ZMQ_SNDTIMEO` a blocking send succeeds or throws `zmq::error_t` | cppzmq 4.11.0 `zmq.hpp` (`send` returns an empty optional only on `EAGAIN`, otherwise throws) |
| `json-and-text-parsing.md`, section 3; `NOTICE.md` | "Not compiled on MSVC (Compiler Explorer offers simdjson for GCC and Clang only)"; this log, section 2: "not offered" | Compiler Explorer offers simdjson 5.0.2 for MSVC too: `simdjson.h` itself raises C4100 and C4244 at `/W4 /WX`, and with its headers treated as external (`/external:anglebrackets /external:W0`) the example compiled without warnings and ran | Compiler Explorer, MSVC 19.51, 2026-11-30 |
| `caching.md`, `hot-path-hand-off.md`, `json-and-text-parsing.md`, notes after the examples | "compiled on MSVC 19.51" | compiled and run on MSVC 19.51; for the cache, the allocation check also holds on the Microsoft STL | Compiler Explorer runs below |
| `SKILL.md`, "Related skills" | skills named without paths | each as `.claude/skills/<name>/SKILL.md` | `REVISE.md` item 6 |
| `SKILL.md`, opening; `NOTICE.md` | the runnable programs "run on two compilers"; MSVC compile only | adds that the hand-off, cache, protocol-parser and simdjson programs were also compiled and run with MSVC 19.51 (Compiler Explorer executes MSVC builds) | this pass (below) |

### Re-verified and found correct (no change)

- librdkafka 2.16.0 `CONFIGURATION.md`, every default quoted in `kafka-librdkafka.md`:
  `linger.ms` 5, `batch.num.messages` 10000, `batch.size` 1000000, `compression.codec` none,
  `compression.level` -1, `sticky.partitioning.linger.ms` 10, `socket.nagle.disable` true, `acks`
  -1, `enable.idempotence` false, `message.timeout.ms` 300000, `retries` 2147483647,
  `enable.gapless.guarantee` false, `queue.buffering.max.messages` 100000,
  `queue.buffering.max.kbytes` 1048576, `max.poll.interval.ms` 300000, `enable.auto.commit` true,
  `auto.commit.interval.ms` 5000, `enable.auto.offset.store` true, `auto.offset.reset` largest,
  `partition.assignment.strategy` range,roundrobin, `session.timeout.ms` 45000,
  `fetch.wait.max.ms` 500, `fetch.min.bytes` 1, `queued.min.messages` 100000,
  `queued.max.messages.kbytes` 65536, `fetch.queue.backoff.ms` 1000, `isolation.level`
  read_committed, `partitioner` consistent_random, `group.protocol` classic. `CHANGELOG.md`: Nagle
  disabled by default in 2.10.0, KIP-848 "production-ready" from 2.12.0, the share consumer a
  preview in 2.16.0. Apache Kafka 4.4.0 released 2026-10-22 (downloads page).
- simdjson 5.3.0 released 22 November; PEGTL 4.0.0 (2026-06-07, Boost Software License, the
  migration guide) and 4.0.2 (2026-09-21) from its `doc/Changelog.md`; nats.c 3.15.0 (16 November);
  rabbitmq-c 0.18.1 (12 October); the NATS protocol page (operation names case-insensitive).
- RocksDB wiki "Write Stalls" ("typically 1ms" per write under slowdown, indefinite block when
  stopped, `no_slowdown` returns `Status::Incomplete()`); CacheLib `MMTinyLFU.h` (window 1% of the
  cache, counters halved); oneTBB 2023.2.0 is the latest release; Redis `README.md` at 8.12.0
  (licences: 7.2.x and earlier BSD-3, 7.4.x to 7.8.x RSALv2 or SSPLv1, 8.0.x and later
  RSALv2/SSPLv1/AGPLv3).
- libpqxx 8.0.2 `README.md` and `NEWS` (C++20, PostgreSQL 11 or better, new exception hierarchy
  and iterators); PostgreSQL 19 pipeline-mode page.
- Protocol Buffers: `version.json` at v36.2 (2026-09-17, C++ runtime 7.36.2; 37.0 is at rc3, not
  released); `default_recursion_limit_` "100 by default"; protobuf.dev editions overview ("The
  latest released edition is 2024").
- `FACTS.md` items used here agree: hiredis `maxdepth` 1024, Clang's rejection of the
  `RD_KAFKA_V_*` macros under `-Wpedantic -Werror`, librdkafka's partitioner and idempotence
  defaults, modern-cpp-kafka archived, simdjson On-Demand's fallback kernel without `-march`,
  PostgreSQL 18's `BUFFERS` with `ANALYZE`.

### Compiled and run

- Every tagged block with the skill's own runner (`c11-data-messaging/cx.js`): hand-off (GCC and
  Clang run, ASan with UBSan, ThreadSanitizer), cache (run, ASan with UBSan, TSan on GCC), simdjson
  decoder (simdjson 5.0.2, run and under the sanitizers), NATS parser (run, ASan with UBSan),
  librdkafka, cppzmq, RocksDB and libpq programs against their real headers (compile only): 0
  failures.
- The hiredis program (hiredis 1.5.1 sources, CMake mode) on GCC and Clang, plain, with ASan and
  UBSan and with TSan, and the LMDB program (LMDB 0.9.36 sources) plain and with ASan and UBSan: all
  passed, with the outputs quoted in the files (200 of 200 pipelined replies; 10000 entries, depth
  2, 124 leaf pages).
- MSVC 19.51: the hand-off (both scenarios, all invariants), the cache (every check, including no `operator new` after warm-up) and the NATS parser (15,931 splits, 2,000 mutated inputs) compiled with `/W4 /WX` and ran with exit 0; the simdjson decoder compiled with simdjson 5.0.2 and `/external:anglebrackets /external:W0` and ran with exit 0.

### Left open

Nothing is marked unconfirmed.
