# Redis and Valkey from C++: hiredis, redis-plus-plus, libvalkey

Checked on 2026-11-30 against the Redis 8.12.0 `LICENSE.txt` and `README.md`, the Valkey 9.2.1
`README.md` and `COPYING`, the redis.io documentation (pipelining, Pub/Sub, `XADD`, `XREADGROUP`,
Lua scripting, client-side caching, "Diagnosing latency issues"), the hiredis 1.5.1 README and
sources, the redis-plus-plus README (1.3.15) and the libvalkey README. The example was built and
run as stated next to it; it talks to a stand-in server on loopback, not to Redis.

## 1. Servers and licences

| Server | Versions and licence (from the projects' own files) |
|---|---|
| Redis | 7.2.x and earlier: BSD 3-clause. 7.4.x to 7.8.x: your choice of RSALv2 or SSPLv1. 8.0 and later: your choice of RSALv2, SSPLv1 or AGPLv3. Latest release 8.12.0 (2026-11-22) |
| Valkey | "forked from the open source Redis project right before the transition to their new source available licenses"; BSD 3-clause; latest release 9.2.1 (2026-11-26) |

The licence choice is the organisation's, not the code's: check it before a server becomes a
dependency. The two servers share RESP and most commands, and diverge in new features: the Redis
documentation marks several recent stream options as Redis 8.4 to 8.10 additions (section 6); do
not assume Valkey has them, or the reverse, without its own documentation.

## 2. What costs time

- **Each command is a round trip** plus the server's work. "Redis uses a *mostly* single threaded
  design": one thread serves all requests, so a slow command (`KEYS`, or `SORT`, `LREM`, `SUNION`
  on large values) delays every other client. The documentation's advice:
  check each command's complexity, use `SCAN` instead of `KEYS`, watch `SLOWLOG` and the latency
  monitor.
- **Server-side causes of latency spikes** it documents: `fork` for RDB snapshots and AOF rewrites
  (page-table copy), transparent huge pages after a fork, swapping, AOF `fsync` policy
  (`appendfsync always` is "very slow"; `everysec` is "a good compromise"), and many keys expiring
  in the same second (the active expiry cycle repeats while more than 25% of sampled keys are
  expired). TTL jitter (`caching.md`) avoids the last one. These are operator settings; a service
  should know which ones its latency depends on.
- **`redis-cli --intrinsic-latency 100`**, run on the server host, measures how long the host itself
  keeps a process from running: the floor no Redis setting can beat.

## 3. Clients

| Client | State on 2026-11-30 | What matters |
|---|---|---|
| hiredis (github.com/redis/hiredis) | 1.5.1 (2026-11-19), BSD 3-clause, C | "A `redisContext` is not thread-safe", nor is a `redisAsyncContext`: one per thread. Blocking API, asynchronous API with adapters (libev, libevent, libuv, ...), and the reply parser on its own (`redisReader`). Sets `TCP_NODELAY` on TCP connections (`net.c`). RESP3 types supported; with a context, RESP3 push messages are intercepted and freed by a default handler unless you install one (`REDIS_OPT_NO_PUSH_AUTOFREE`, `push_cb`). Allocators can be replaced with `hiredisSetAllocators` |
| redis-plus-plus (github.com/sewenew/redis-plus-plus) | 1.3.15 (2025-07-23), Apache-2.0, C++ over hiredis | built as C++17 by default since 1.3.0, and the application must use the same standard; "thread safe unless otherwise stated" (`Pipeline`, `Transaction` and `Subscriber` are not); RESP2 unless `ConnectionOptions::resp = 3`; connection pool `size` defaults to 1 and `wait_timeout` to 0 ms, "which means wait forever"; `Redis::pipeline()` opens a new connection each time unless called as `pipeline(false)`, which takes one from the pool and can deadlock the pool (the README's own example) |
| libvalkey (github.com/valkey-io/libvalkey) | official C client for Valkey, C99, RESP2 and RESP3, standalone and cluster modes, synchronous and asynchronous | works with "any server that uses the RESP protocol"; a migration guide from hiredis exists in its documentation |

On a latency path the client is owned by one thread that is not the hot thread
(`hot-path-hand-off.md`); the hot thread reads its own copy of the data (`caching.md`).

## 4. Pipelining and batching

- **Why**: without pipelining every command pays a round trip and the server pays a `read` and a
  `write` system call for each; with it, many commands share one `write` on the client and one
  `read` on the server. In hiredis: `redisAppendCommandArgv` (or `redisAppendCommand`) several
  times, then `redisGetReply` once per command. The asynchronous API pipelines by construction.
- **Bound the batch**: the server queues the replies in memory until they are read; the
  documentation suggests batches "for instance 10k commands", read the replies, then send the next.
- **Prefer aggregate commands** (`MSET`, `MGET`, variadic forms) where they exist, then pipelining,
  then sequences of round trips (the latency page's order). A pipeline is not atomic; `MULTI`/`EXEC`
  is, and a Lua script is, while also allowing read-compute-write without a round trip.
- **Use the argv forms** (`redisAppendCommandArgv`, `redisCommandArgv`): arguments are
  length-delimited and binary-safe, and no format string is built from data
  (`.claude/rules/cpp/security.md`).

## 5. Pub/Sub

- "Redis' Pub/Sub exhibits *at-most-once* message delivery semantics": a subscriber that is
  disconnected or slow loses messages for good. Use Streams when a message must not be lost.
- With RESP2 a subscribed connection may only issue (P|S)SUBSCRIBE, (P|S)UNSUBSCRIBE, PING, RESET
  and QUIT; with RESP3 it may issue any command, pushes arriving in between.
- Channels ignore database numbers. A client subscribed to a channel and to a matching pattern
  receives the message twice.
- Sharded Pub/Sub (Redis 7.0: `SSUBSCRIBE`, `SPUBLISH`) keeps a message inside the shard that owns
  its slot instead of propagating it to every node of a cluster.

## 6. Streams

- `XADD` is O(1), plus O(N) for the entries it trims. `MAXLEN` or `MINID` with `~` trims
  approximately, "more efficient", possibly leaving a few more entries than the threshold; `LIMIT`
  bounds the work per call (by default 100 times the entries per macro node).
- **Consumer groups**: `XREADGROUP GROUP g c ... STREAMS s >` returns entries never delivered to
  the group and records them in the group's Pending Entries List (PEL) until `XACK`. Reading with an
  ID such as `0` instead of `>` returns this consumer's pending entries: the documented recovery
  after a crash is to read from `0` until nothing is pending, then switch to `>`.
- **Failed consumers**: `XAUTOCLAIM` (and `XCLAIM`) transfer entries that stayed pending longer than
  a given idle time to another consumer. Delivery is at-least-once: processing must be idempotent.
- `NOACK` skips the PEL ("equivalent to acknowledging the message when it is read"), for data that
  may be lost.
- Trimming or `XDEL` can delete entries still in a PEL; reading them back returns the ID with a null
  payload.
- Redis-only additions documented on redis.io: `XREADGROUP ... CLAIM` (8.4), `XNACK` (8.8),
  `MAXCOUNT` and `MAXSIZE` (8.10), `XADD ... IDMP`/`IDMPAUTO` idempotent production (8.6), and
  the `KEEPREF`/`DELREF`/`ACKED` trimming conditions.

## 7. Lua scripts and Functions

- "Redis guarantees the script's atomic execution. While executing the script, all server
  activities are blocked": a slow script is a latency spike for every client. `SCRIPT KILL` can stop
  only a script that has not written.
- Every key a script touches must be passed in `KEYS`, for correctness in a cluster; never compute
  key names inside the script.
- The script cache "is always volatile" (restart, failover, `SCRIPT FLUSH`): call `EVALSHA` and
  handle `NOSCRIPT` by loading the script and retrying. In a pipeline a `NOSCRIPT` cannot be
  handled in place, so load scripts with `SCRIPT LOAD` before pipelining `EVALSHA`.
- Eval scripts are "not named, versioned, or persisted"; Redis 7.0 added Functions, which extend
  the server itself with named code, as the alternative.

## 8. Example: pipelining and the reply parser with hiredis

<!-- test: cmake-hiredis -->
```cpp
// C++20
// hiredis 1.5 from C++: RAII for its objects, a pipeline that writes N commands before reading
// N replies, and its RESP reader fed in small chunks (RESP2 and RESP3 types). A loopback stand-in
// for the server makes the pipeline observable: it counts how many reads it needed.
#include <hiredis/hiredis.h>

#include <arpa/inet.h>
#include <netinet/in.h>
#include <sys/socket.h>
#include <unistd.h>

#include <algorithm>
#include <array>
#include <cstddef>
#include <cstdio>
#include <cstring>
#include <functional>
#include <iterator>
#include <memory>
#include <string>
#include <string_view>
#include <thread>
#include <vector>

namespace redis {

struct ContextDeleter {
    void operator()(redisContext* c) const noexcept { redisFree(c); }
};
struct ReaderDeleter {
    void operator()(redisReader* r) const noexcept { redisReaderFree(r); }
};
struct ReplyDeleter {
    void operator()(redisReply* r) const noexcept { freeReplyObject(r); }
};
using Context = std::unique_ptr<redisContext, ContextDeleter>;
using Reader = std::unique_ptr<redisReader, ReaderDeleter>;
using Reply = std::unique_ptr<redisReply, ReplyDeleter>;

// One write for all commands, then one reply per command, in order. Returns how many replies
// were +OK. Arguments go through the argv form: binary-safe, no format string.
int set_pipelined(redisContext* c, const std::vector<std::pair<std::string, std::string>>& kv) {
    for (const auto& [key, value] : kv) {
        const char* argv[3] = {"SET", key.c_str(), value.c_str()};
        const std::size_t len[3] = {3, key.size(), value.size()};
        if (redisAppendCommandArgv(c, 3, argv, len) != REDIS_OK) return -1;
    }
    int ok = 0;
    for (std::size_t i = 0; i < kv.size(); ++i) {
        void* raw = nullptr;
        if (redisGetReply(c, &raw) != REDIS_OK) return -1;  // c->errstr says why
        const Reply reply(static_cast<redisReply*>(raw));
        if (reply->type == REDIS_REPLY_STATUS && std::string_view(reply->str, reply->len) == "OK") ++ok;
    }
    return ok;
}

}  // namespace redis

// A stand-in for the server: accepts one connection, reads until it has seen `expected`
// commands (it counts the '*' that starts each RESP array; the test data has no other '*'),
// then answers +OK to each, writing until every byte is sent. `clean` reports whether every
// system call succeeded.
static void fake_server(int listener, int expected, int& reads, bool& clean) {
    const int fd = ::accept(listener, nullptr, nullptr);
    if (fd < 0) return;
    std::array<char, 65536> buf{};
    int seen = 0;
    while (seen < expected) {
        const ssize_t n = ::read(fd, buf.data(), buf.size());
        if (n <= 0) break;
        ++reads;
        for (ssize_t i = 0; i < n; ++i) seen += buf[static_cast<std::size_t>(i)] == '*' ? 1 : 0;
    }
    std::string replies;
    for (int i = 0; i < seen; ++i) replies += "+OK\r\n";
    std::size_t sent = 0;
    while (sent < replies.size()) {  // write may send fewer bytes than asked
        const ssize_t n = ::write(fd, replies.data() + sent, replies.size() - sent);
        if (n <= 0) break;
        sent += static_cast<std::size_t>(n);
    }
    const bool closed = ::close(fd) == 0;
    clean = seen == expected && sent == replies.size() && closed;
}

int main() {
    // 1. Pipelining against the loopback stand-in.
    const int listener = ::socket(AF_INET, SOCK_STREAM, 0);
    sockaddr_in addr{};
    addr.sin_family = AF_INET;
    addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    socklen_t addr_len = sizeof addr;
    if (listener < 0 || ::bind(listener, reinterpret_cast<sockaddr*>(&addr), sizeof addr) != 0 ||
        ::listen(listener, 1) != 0 || ::getsockname(listener, reinterpret_cast<sockaddr*>(&addr), &addr_len) != 0) {
        return 1;
    }
    constexpr int commands = 200;
    int server_reads = 0;
    bool server_clean = false;
    std::thread server(fake_server, listener, commands, std::ref(server_reads), std::ref(server_clean));

    const timeval timeout{1, 0};
    const redis::Context c(redisConnectWithTimeout("127.0.0.1", ntohs(addr.sin_port), timeout));
    if (!c || c->err) {
        std::printf("connect failed: %s\n", c ? c->errstr : "out of memory");
        server.detach();  // it still waits in accept; a joinable std::thread would call terminate
        return 1;
    }
    std::vector<std::pair<std::string, std::string>> kv;
    for (int i = 0; i < commands; ++i) kv.emplace_back("px:" + std::to_string(i), std::to_string(10'000 + i));
    const int ok = redis::set_pipelined(c.get(), kv);
    server.join();
    if (::close(listener) != 0) return 1;
    std::printf("pipeline: %d of %d replies OK, server needed %d read(s)\n", ok, commands, server_reads);
    if (ok != commands || !server_clean) return 1;

    // 2. The reply parser on its own, fed three bytes at a time: RESP2 and RESP3 types.
    const std::string_view wire =
        "+OK\r\n"
        ":42\r\n"
        "$5\r\nhello\r\n"
        "%2\r\n+bid\r\n:100\r\n+ask\r\n:101\r\n"     // RESP3 map
        ">3\r\n+message\r\n+quotes\r\n+tick\r\n"     // RESP3 push (pub/sub, invalidation)
        "_\r\n"                                       // RESP3 null
        ",3.5\r\n"                                    // RESP3 double
        "#t\r\n";                                     // RESP3 boolean
    const int expected_types[] = {REDIS_REPLY_STATUS, REDIS_REPLY_INTEGER, REDIS_REPLY_STRING,
                                  REDIS_REPLY_MAP,    REDIS_REPLY_PUSH,    REDIS_REPLY_NIL,
                                  REDIS_REPLY_DOUBLE, REDIS_REPLY_BOOL};
    const redis::Reader reader(redisReaderCreate());
    std::size_t parsed = 0;
    for (std::size_t at = 0; at < wire.size(); at += 3) {
        const std::size_t n = std::min<std::size_t>(3, wire.size() - at);
        if (redisReaderFeed(reader.get(), wire.data() + at, n) != REDIS_OK) return 1;  // copies
        for (;;) {
            void* raw = nullptr;
            if (redisReaderGetReply(reader.get(), &raw) != REDIS_OK) return 1;
            if (raw == nullptr) break;  // incomplete: wait for more bytes
            const redis::Reply reply(static_cast<redisReply*>(raw));
            if (parsed >= std::size(expected_types) || reply->type != expected_types[parsed]) return 1;
            if (reply->type == REDIS_REPLY_MAP && reply->elements != 4) return 1;  // key, value, ...
            ++parsed;
        }
    }
    std::printf("reader: %zu replies from %zu bytes\n", parsed, wire.size());
    if (parsed != std::size(expected_types)) return 1;

    // 3. A protocol error is final for that reader (and for a context, the connection).
    const redis::Reader bad(redisReaderCreate());
    const std::string_view junk = "?what\r\n";
    void* raw = nullptr;
    if (redisReaderFeed(bad.get(), junk.data(), junk.size()) != REDIS_OK ||
        redisReaderGetReply(bad.get(), &raw) != REDIS_ERR || raw != nullptr) {
        return 1;
    }
    std::printf("protocol error: %s\n", bad->errstr);

    // 4. Connection failure is reported in the context, not by a null pointer.
    const redis::Context refused(redisConnectWithTimeout("127.0.0.1", 1, timeout));
    std::printf("connect to closed port: err=%d (%s)\n", refused ? refused->err : -1,
                refused ? refused->errstr : "null");
    return refused && refused->err != 0 ? 0 : 1;
}
```

Built in Compiler Explorer's CMake mode: the hiredis 1.5.1 sources (`alloc.c`, `async.c`,
`hiredis.c`, `net.c`, `read.c`, `sds.c`, `sockcompat.c` and their headers, including the vendored
`ffc.h`) compiled as a static library, the example compiled with `-std=c++20 -Wall -Wextra
-Wpedantic -Werror` and linked to it, on GCC 16.2 and Clang 23.1, then run; built and run again
with ASan and UBSan, and with ThreadSanitizer (the stand-in server runs on a second thread), on
both. The stand-in server read all 200 pipelined commands in one `read`
in these runs (the count depends on TCP timing, so the program prints it rather than checking it).
Section 2 of the reader feeds a RESP3 push into the bare reader; on a context, the default push
handler would have consumed it.

## 9. Mistakes

| Mistake | Consequence | Instead |
|---|---|---|
| one `redisContext` shared by threads | corrupted protocol state | one context per thread, or the async API on one event loop |
| a round trip per command in a loop | latency = commands × RTT | pipeline, or aggregate commands |
| unbounded pipelines | server memory for queued replies | batches |
| `KEYS` in production | blocks the server for the whole key space | `SCAN` |
| Pub/Sub for data that must arrive | lost on disconnect or slowness | Streams with consumer groups and `XACK` |
| acknowledging a stream entry before processing it | a crash loses it | `XACK` after the effect is durable; recover from `0` at start-up |
| key names built inside a Lua script | wrong results or errors in a cluster | pass every key in `KEYS` |
| assuming `EVALSHA` always finds the script | `NOSCRIPT` after a restart or failover | `SCRIPT LOAD` and retry on `NOSCRIPT` |
| redis-plus-plus pool with default `wait_timeout` | a caller blocks forever when the pool is empty | a positive `wait_timeout`, a pool sized for the threads |
| `redis.pipeline()` per batch | a new connection per batch | create once and reuse, or `pipeline(false)` with care |
| all keys given the same TTL at load time | an active-expiry storm in one second | TTL jitter |
| assuming Redis 8 stream features exist in Valkey | commands fail on the other server | check the server's own documentation |

## Sources

- Redis 8.12.0 `LICENSE.txt` and `README.md` (licensing per version); Valkey 9.2.1 `README.md` and
  `COPYING`; release data from the GitHub repositories.
- redis.io: "Redis pipelining", "Redis Pub/sub", `XADD`, `XREADGROUP`, "Scripting with Lua",
  "Client-side caching reference", "Diagnosing latency issues".
- hiredis 1.5.1: `README.md` (thread safety, pipelining, reply parsing API, reader limits, RESP3
  push handling, allocator injection), `read.h`, `read.c` (`maxdepth`), `net.c`
  (`redisSetTcpNoDelay`), `hiredis.h`, `alloc.h`, `COPYING`.
- redis-plus-plus `README.md` (1.3.15) and `LICENSE`.
- libvalkey `README.md`.
