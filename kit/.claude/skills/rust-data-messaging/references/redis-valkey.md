# Redis and Valkey from Rust

What the server does with your commands, how the Rust clients send them, and which
features (pipelines, RESP3, Streams, scripts) change latency and delivery. Checked on
2026-11-30 against: redis.io documentation (pipelining, the RESP protocol specification,
Streams, Pub/Sub, scripting with Lua, diagnosing latency, the latency monitor, `SLOWLOG
GET`, client-side caching) and its licence page; valkey.io and the Valkey README; docs.rs
redis 1.8.3 (crate page, `aio::MultiplexedConnection`, `aio::AsyncPushSender`,
`AsyncConnectionConfig`); the fred README; the crates.io API and repository commit feeds.
No code here is compiled: the `redis` crate is not on the Rust Playground, and there is no
server there. Commands and calls were checked against the documentation named. Re-checked
on 2026-12-07 against redis 1.8.4 (same quotations), the licence page and the Streams page.

## 1. Redis, Valkey and their licences

The Rust client does not care which server it talks to; your legal review does.

| Server versions | Licence (redis.io licence page, Valkey README) |
|---|---|
| Redis 7.2.x and earlier | BSD-3-Clause |
| Redis Community Edition 7.4.x to 7.8.x | RSALv2 or SSPLv1 (Redis's own page says neither is an open source licence) |
| Redis 8 and later ("Redis Open Source") | RSALv2, SSPLv1 or AGPLv3, at the user's choice |
| Valkey | BSD; "forked from the open source Redis project right before the transition to their new source available licenses"; backed by the Linux Foundation; 9.2.1 released 2026-11-26 |

Which server and licence a product may use is the user's and their legal team's decision.

## 2. What the server costs you

From the redis.io latency documentation:

- **Commands run one at a time.** Redis uses "a mostly single threaded design": one slow
  command delays every client behind it. The documented example is `KEYS` in production;
  any O(N) command on a large key does the same.
- **Scripts and functions block the server.** "While executing the script, all server
  activities are blocked during its entire runtime." A script that loops over a large
  structure is a stall for everyone. Load scripts once and call them with `EVALSHA` (the
  script cache "is always volatile", so handle the "not found" reply by loading again).
- **Persistence forks.** Writing an RDB snapshot or rewriting the AOF forks the process,
  and the fork itself runs on the main thread and takes time that grows with the memory
  size. `INFO` reports the last one as `latest_fork_usec`.
- **The machine adds latency of its own.** The documentation tells operators to disable
  transparent huge pages and to measure the host's own floor with
  `redis-cli --intrinsic-latency 100` on the server. Both are the machine owner's actions.

How to see it (the user runs these):

| Question | Command | Note |
|---|---|---|
| Which commands are slow? | `SLOWLOG GET` after `CONFIG SET slowlog-log-slower-than <microseconds>` | Measures execution only, "not ... talking with the client, sending the reply" |
| What caused a spike? | `CONFIG SET latency-monitor-threshold 100`, then `LATENCY LATEST`, `LATENCY DOCTOR` | The latency monitor records named events (`command`, `fast-command`, `fork` and others) slower than the threshold, in milliseconds |
| What is the floor of this host? | `redis-cli --intrinsic-latency 100` on the server | Anything the server does is on top of this |

## 3. The `redis` crate (redis-rs)

`redis` 1.8.4 (2026-12-06), BSD-3-Clause, MSRV 1.88, repository active; 2.0 is in release
candidates (2.0.0-rc.5 of 2026-12-05 asks for Rust 1.96), so read its upgrade notes before
moving. Async support
through features `tokio-comp` or `smol-comp`; `cluster-async` for Redis Cluster;
`connection-manager` for automatic reconnection.

- **One multiplexed connection, not a pool, for async code.** The documentation: a
  `MultiplexedConnection` "is cheap to clone and can be used safely concurrently from
  multiple threads, so a single connection can be easily reused"; "connection pooling isn't
  necessary". Requests from all clones share one socket. Synchronous connections need a pool
  (feature `r2d2`).
- **Dropping a request future does not cancel the command.** The connection is
  cancellation-safe, "but this doesn't mean that the actual request sent to the server is
  cancelled". A time-out on your side does not undo a write on the server.
- **Timeouts exist by default since 1.0.** The upgrade notes: "Async connections now have
  default timeouts"; blocking commands (`BLPOP`, `XREADGROUP ... BLOCK`) need them adjusted
  through `AsyncConnectionConfig::set_response_timeout`. Tests with a paused Tokio clock
  need them disabled.
- **Pipelines** batch commands into one write: `redis::pipe().cmd(...).ignore().cmd(...)
  .query_async(&mut con)`; `.atomic()` wraps the batch in `MULTI`/`EXEC`. A pipeline returns
  a collection of results "even when there's only a single response".
- **RESP3** is selected in the URL (`redis://host/?protocol=resp3`) and needs a Redis or
  Valkey 6 or later server. It brings typed replies and push messages on the same
  connection, so Pub/Sub no longer needs a second connection. Pushes arrive through an
  `AsyncPushSender` set with `AsyncConnectionConfig::set_push_sender`; the trait's
  documentation says "the sender must send without blocking, otherwise it will block the
  sending connection", and the documented examples use unbounded channels. Drain that
  channel promptly and watch its length, or a slow reader stalls or grows memory.
- **Client-side caching** (`cache-aio`) is marked experimental.
- **TCP options** (`TCP_NODELAY`, keepalive) are set through `io::tcp::TcpSettings` on the
  connection info.

`fred` 10.1.0 (2025-02-27, MIT) is the other full-featured async client (pipelining,
RESP3, clustering). Its repository shows no commit after the date of that release. Treat it
as unmaintained unless that changes, and prefer `redis` for new code.

## 4. Pipelining: what it saves and what it costs

From the redis.io pipelining page:

- **It saves round trips and system calls.** Without pipelining each command pays a network
  round trip; with it "many commands are usually read with a single `read()` system call,
  and multiple replies are delivered with a single `write()`". The page reports throughput
  growing "almost linearly with longer pipelines" up to about ten times its baseline in the
  author's test; your gain depends on the round trip and the command mix.
- **It costs server memory.** "The server will be forced to queue the replies, using
  memory": send large pipelines in batches (the page uses 10 000 commands as its example),
  read the replies, then send the next batch.
- **Pipelining is not atomic.** Other clients' commands can interleave; use `.atomic()`
  (`MULTI`/`EXEC`) or a script when the group must apply as one.

## 5. Delivery: Pub/Sub against Streams

- **Pub/Sub is at-most-once.** "If the subscriber is unable to handle the message (for
  example, due to an error or a network disconnect) the message is forever lost" (Pub/Sub
  page). Use it for notifications that the next message supersedes.
- **Streams persist messages** and support at-least-once delivery with consumer groups:
  `XADD` appends (O(1)), `XREADGROUP` reads for a group member, `XACK` acknowledges, and the
  group's pending entries list holds what was delivered and not acknowledged; `XAUTOCLAIM`
  hands stuck entries to another consumer. The Streams page notes that since Redis 8.6
  streams also support idempotent production to suppress duplicates from retried `XADD`s.
- **Trim approximately.** Exact `MAXLEN` trimming is expensive because streams are stored as
  macro nodes in a radix tree; `XADD key MAXLEN ~ 1000 * ...` trims only whole nodes and
  keeps at least the number given, which the documentation calls "much more efficient, and
  it is usually what you want".

## 6. Rules

1. **Nothing slow on the server.** No `KEYS`, no unbounded `HGETALL`/`SMEMBERS`/`LRANGE`
   on large keys, no long scripts; `SCAN` families and bounded ranges instead. Check
   `SLOWLOG` after every release.
2. **One multiplexed connection per server per process** (or a few, measured), created at
   start-up; never connect per request.
3. **Pipeline independent commands** and bound pipeline size; `MULTI`/`EXEC` only where
   atomicity is required.
4. **Set timeouts deliberately**, and remember a timed-out write may still have happened:
   writes must be idempotent or carry an idempotency key.
5. **Pub/Sub for hints, Streams for data** that must not be lost.
6. **The client runs off the hot thread.** A cache in Redis is an L2 behind an in-process
   L1 (`caching.md`); a latency-critical thread reads the L1 or a snapshot, never the
   network.
7. **Know your server's licence and version** before you depend on a feature that exists
   only in one of Redis 8.x or Valkey 9.x.

## Sources

- redis.io: "Redis pipelining", "Redis serialization protocol specification", "Redis
  Streams", "Redis Pub/Sub", "Scripting with Lua", "Diagnosing latency issues", "Redis
  latency monitoring", `SLOWLOG GET`, "Client-side caching", "Licenses".
- valkey.io (home page, release list) and the Valkey README (repository
  `valkey-io/valkey`).
- docs.rs redis 1.8.3: crate page (connection handling, features, RESP3, pipelining,
  upgrade notes), `aio::MultiplexedConnection`, `aio::AsyncPushSender`,
  `AsyncConnectionConfig`.
- fred README (repository `aembke/fred.rs`) and its commit feed; crates.io API.
