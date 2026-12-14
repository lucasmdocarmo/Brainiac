# Apache Kafka from C++: librdkafka

Checked on 2026-11-30 against librdkafka 2.16.0 (`README.md`, `INTRODUCTION.md`, `CONFIGURATION.md`,
`CHANGELOG.md`, `src/rdkafka.h` and parts of its source), the modern-cpp-kafka repository and
`include/kafka/KafkaClient.h`, and the Apache Kafka download page. Defaults quoted below are those of
librdkafka 2.16.0's `CONFIGURATION.md`; check the file of the version you build with. The example
was compiled against `rdkafka.h` as stated next to it; it was not run (it needs a broker).

## 1. The state of things on 2026-11-30

| Item | State |
|---|---|
| Apache Kafka | 4.4.0, released 2026-10-22 (kafka.apache.org downloads) |
| librdkafka | 2.16.0, released 2026-10-06; 2-clause BSD; a C API (`rdkafka.h`, ABI-stable) and a C++ API (`rdkafkacpp.h`) |
| modern-cpp-kafka (Morgan Stanley) | header-only C++17 wrapper over librdkafka's C API; the GitHub repository is archived; last release v2024.07.03, stated compatible with librdkafka 2.4.0. Do not start new code on it |

From C++, use librdkafka's C API with small RAII wrappers (the example) or its C++ API. The C API is
the one whose ABI is guaranteed and the one every option and callback is documented for.

## 2. Threads and callbacks

- librdkafka runs its own threads: a main thread per client handle and a thread per broker object
  (`thrd_create` in `rd_kafka_new` and in the broker setup, 2.16.0 source). All network I/O happens
  there.
- "The API is completely thread-safe": any application thread may call it.
- Callbacks run **in the thread that calls `rd_kafka_poll`, `rd_kafka_consumer_poll`,
  `rd_kafka_flush`** or another function that serves the queue: delivery reports (`dr_msg_cb`),
  `error_cb`, `stats_cb`, `throttle_cb`, rebalance callbacks. Two callbacks are the exception and can
  run in any librdkafka thread at any time: `log_cb` (unless `log.queue=true` routes logs to a queue
  you poll) and `partitioner_cb`, which must not call librdkafka or block.
- So one thread owns the client and calls `poll`; the hot thread never does
  (`hot-path-hand-off.md`).

## 3. Producer

### What `produce` does

`rd_kafka_produce`, `rd_kafka_producev` and `rd_kafka_produceva` are non-blocking: they build a
message (one `malloc` per message, holding the payload too with `RD_KAFKA_MSG_F_COPY`), put it on
the partition's queue under that partition's lock, and return. Without `RD_KAFKA_MSG_F_COPY` or
`RD_KAFKA_MSG_F_FREE` the payload pointer is kept until the delivery report, so the memory must
stay untouched until then. When `queue.buffering.max.messages` (default 100000) or
`queue.buffering.max.kbytes` (default 1048576) is reached, produce fails with
`RD_KAFKA_RESP_ERR__QUEUE_FULL`: that is the back-pressure signal. `RD_KAFKA_MSG_F_BLOCK` blocks
instead, and the header warns that it blocks forever if nothing calls `rd_kafka_poll`.

In C++, prefer `rd_kafka_produceva` (an array of `rd_kafka_vu_t`) over `rd_kafka_producev`: the
`RD_KAFKA_V_*` macros of the latter expand to GNU statement expressions with GCC and Clang (their
type checks, on unless `LIBRDKAFKA_TYPECHECKS` is defined to 0). Checked here: with `-Wpedantic
-Werror`, Clang 23.1 rejects them (`-Wgnu-statement-expression-from-macro-expansion`) even when
`rdkafka.h` is included as a system header; GCC 16.2 accepted the same code.

### Batching, the latency dial

| Property | Default (2.16.0) | Meaning |
|---|---|---|
| `linger.ms` (alias `queue.buffering.max.ms`) | 5 | how long to wait for a batch to fill per partition |
| `batch.num.messages` | 10000 | messages per batch |
| `batch.size` | 1000000 | bytes per batch, protocol framing included |
| `compression.codec` / `compression.type` | none | `gzip`, `snappy`, `lz4`, `zstd`; applied per batch, so larger batches compress better |
| `compression.level` | -1 | codec default; higher costs more CPU |
| `sticky.partitioning.linger.ms` | 10 | how long messages without a key stick to one partition, so that they batch |
| `socket.nagle.disable` | true | `TCP_NODELAY` on broker sockets; the default since 2.10.0 (before, Nagle was on) |

`INTRODUCTION.md` states the trade-off precisely: at low rates a lower `linger.ms` lowers latency;
"for higher throughput applications, latency will typically be lower using a higher `linger.ms`",
because fewer, larger requests cost the broker less per message; `linger.ms=0` or `0.1` sends as
soon as possible at the price of more requests. The setting is a measured choice at your real rate,
not a constant.

### Delivery guarantees

| Property | Default | Notes |
|---|---|---|
| `acks` (`request.required.acks`) | -1 (`all`) | the leader waits for all in-sync replicas; with fewer than the topic's `min.insync.replicas` the request fails |
| `enable.idempotence` | false | when true: no duplicates and no reordering per partition from retries. It sets `max.in.flight.requests.per.connection` to 5 (must be ≤ 5), `retries` to `INT32_MAX`, `acks` to `all`; an explicit conflicting value makes `rd_kafka_new` fail |
| `message.timeout.ms` (`delivery.timeout.ms`) | 300000 | local limit for delivery including retries; then the delivery report carries an error |
| `retries` | `INT32_MAX` | retries are internal and invisible; without idempotence they can reorder messages when more than one request is in flight |
| `enable.gapless.guarantee` | false | experimental; with idempotence, a failure that would leave a gap becomes fatal |
| `transactional.id` | unset | enables the transactional producer (`rd_kafka_init_transactions`, `begin`, `send_offsets_to_transaction`, `commit`, `abort`); a second instance with the same id fences the first with `RD_KAFKA_RESP_ERR__FENCED` |

What each guarantee covers:

- **Idempotence** gives exactly-once *writes* per partition from one producer session, in order. It
  "does NOT cover the exactly-once consumer case". The application should not retry a message
  itself; a failed delivery report means retries were exhausted.
- **Transactions** (KIP-98) make a read-process-write cycle atomic within Kafka: output messages and
  input offsets commit together, and consumers with `isolation.level=read_committed` (the default)
  do not see aborted output. Effects outside Kafka still need idempotence or deduplication of their
  own (`.claude/skills/advanced-cpp-engineering/references/distributed-systems.md`).
- **Ordering is per partition.** Keys choose partitions; to keep per-key order, keep the key.
  Do not mix explicit partitions and partitioner-chosen ones on an idempotent producer.
- **Fatal errors** arrive as `RD_KAFKA_RESP_ERR__FATAL` in `error_cb`; `rd_kafka_fatal_error`
  gives the cause; the instance must be destroyed and recreated.

### Partitioning across languages

The default `partitioner` is `consistent_random`: CRC32 of the key (empty and null keys random).
The Java producer's default corresponds to `murmur2_random`. A C++ producer and a Java producer
writing the same keys to the same topic therefore send a key to different partitions unless one of
them is configured to match the other; per-key order across both is then lost.

### Shutdown

`rd_kafka_flush(rk, timeout)` sends what is queued (ignoring `linger.ms`) and serves the delivery
reports; then destroy topics, then the handle. Messages still queued at `rd_kafka_destroy` are
dropped. `rd_kafka_outq_len` tells how many remain.

## 4. Consumer

### The poll loop and group membership

- Call `rd_kafka_consumer_poll` at least every `max.poll.interval.ms` (default 300000); otherwise the
  member is considered failed and its partitions are reassigned. Long processing therefore happens
  in another thread, with the poll loop still running and, if needed,
  `rd_kafka_pause_partitions` on the partitions whose work is backed up.
- `rd_kafka_poll_set_consumer` routes the main queue to the consumer queue, so that one poll serves
  messages, rebalances and other events.
- A consumed message's payload is owned by librdkafka and shares a buffer with the other messages
  of its fetch: holding one `rd_kafka_message_t` keeps the whole buffer alive. Copy what you keep;
  destroy messages promptly.
- `rd_kafka_consumer_close` revokes the assignment, commits stored offsets and leaves the group;
  then `rd_kafka_destroy`.

### Offsets: at-least-once without surprises

- `enable.auto.commit` (default true) commits in the background every `auto.commit.interval.ms`
  (default 5000) whatever is in the in-memory offset store.
- `enable.auto.offset.store` (default true) stores the offset of each message as soon as it is
  returned to the application, which can commit a message that was never processed if the process
  dies. The documented fix: set `enable.auto.offset.store=false` and call
  `rd_kafka_offsets_store` or `rd_kafka_offset_store_message` after processing; auto-commit then
  commits only what was processed. Only greater offsets are committed.
- Processing must be idempotent: after a crash or a rebalance, messages after the last committed
  offset are delivered again.
- `auto.offset.reset` (default `largest`, that is the latest offset) decides where a group without
  a committed offset starts.

### Rebalancing

| Setting | Behaviour |
|---|---|
| `partition.assignment.strategy` default `range,roundrobin` | eager: every rebalance revokes all partitions, then assigns; the rebalance callback uses `rd_kafka_assign` |
| `cooperative-sticky` | incremental: only partitions that move are revoked; the callback uses `rd_kafka_incremental_assign` and `rd_kafka_incremental_unassign`; cooperative and eager strategies must not be mixed in one group |
| `group.protocol=consumer` (KIP-848) | production-ready since librdkafka 2.12.0, needs brokers 4.0 or later, not the default (`classic` is). The broker computes assignments; `partition.assignment.strategy`, `session.timeout.ms` and `heartbeat.interval.ms` no longer apply (`group.remote.assignor` and broker settings do); only incremental assignment; regex subscriptions are evaluated by the broker and must match the whole topic name |
| `group.instance.id` | static membership: a restart within `session.timeout.ms` (default 45000) does not trigger a rebalance |

The rebalance callback in the example checks `rd_kafka_rebalance_protocol()` ("EAGER" or
"COOPERATIVE", or NULL on error) and handles both.

### Fetch settings that affect latency

| Property | Default | Effect |
|---|---|---|
| `fetch.wait.max.ms` | 500 | how long the broker may wait to fill `fetch.min.bytes` |
| `fetch.min.bytes` | 1 | the broker answers as soon as one byte is available |
| `queued.min.messages` | 100000 | per-partition prefetch target |
| `queued.max.messages.kbytes` | 65536 | prefetch memory cap (for the whole consumer queue with the high-level consumer) |
| `fetch.queue.backoff.ms` | 1000 | delay before fetching again when the prefetch thresholds are exceeded; the documentation warns of "long (~1s) delays between messages" if the thresholds are set low and this is not lowered too |
| `isolation.level` | `read_committed` | transactional messages appear only once committed |

### Other consumption interfaces

- `rd_kafka_consume_batch_queue` and friends must not be called concurrently on one consumer
  (`INTRODUCTION.md`, "Note on Batch consume APIs").
- Share groups ("Queues for Kafka", KIP-932) let several consumers read the same partition with
  per-record acknowledgement: a preview in librdkafka 2.16.0, C API only (`rd_kafka_share_*`),
  brokers 4.2.0 or later, "not recommended for production use".

## 5. Example: producer and consumer through the C API

<!-- test: hdr-rdkafka -->
```cpp
// C++20
// librdkafka from C++ through its C API: an idempotent producer used only by a publisher thread,
// and a consumer that stores an offset only after the message has been processed
// (at-least-once). Compiled against librdkafka 2.16.0's rdkafka.h; needs a broker to run.
#include <librdkafka/rdkafka.h>

#include <array>
#include <atomic>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <memory>
#include <span>
#include <string_view>

namespace kafka {

struct HandleDeleter {
    void operator()(rd_kafka_t* rk) const noexcept { rd_kafka_destroy(rk); }
};
struct ConfDeleter {
    void operator()(rd_kafka_conf_t* conf) const noexcept { rd_kafka_conf_destroy(conf); }
};
struct MessageDeleter {
    void operator()(rd_kafka_message_t* m) const noexcept { rd_kafka_message_destroy(m); }
};
struct ErrorDeleter {
    void operator()(rd_kafka_error_t* e) const noexcept { rd_kafka_error_destroy(e); }
};
using Handle = std::unique_ptr<rd_kafka_t, HandleDeleter>;
using Conf = std::unique_ptr<rd_kafka_conf_t, ConfDeleter>;
using Message = std::unique_ptr<rd_kafka_message_t, MessageDeleter>;
using ErrorPtr = std::unique_ptr<rd_kafka_error_t, ErrorDeleter>;

struct Setting {
    const char* name;
    const char* value;
};

// Applies every setting and reports the first one librdkafka rejects.
bool configure(rd_kafka_conf_t* conf, std::span<const Setting> settings) {
    std::array<char, 512> err{};
    for (const Setting& s : settings) {
        if (rd_kafka_conf_set(conf, s.name, s.value, err.data(), err.size()) != RD_KAFKA_CONF_OK) {
            std::fprintf(stderr, "config %s: %s\n", s.name, err.data());
            return false;
        }
    }
    return true;
}

struct DeliveryCounters {
    std::atomic<std::uint64_t> delivered{0};
    std::atomic<std::uint64_t> failed{0};
};

// Runs inside rd_kafka_poll() or rd_kafka_flush(), on the thread that calls them: the publisher
// thread here, never the hot thread.
void on_delivery(rd_kafka_t* rk, const rd_kafka_message_t* m, void* /*opaque*/) {
    auto* counters = static_cast<DeliveryCounters*>(rd_kafka_opaque(rk));
    if (m->err != RD_KAFKA_RESP_ERR_NO_ERROR) {
        counters->failed.fetch_add(1, std::memory_order_relaxed);  // retries are exhausted
    } else {
        counters->delivered.fetch_add(1, std::memory_order_relaxed);
    }
}

Handle make_producer(const char* brokers, DeliveryCounters& counters) {
    Conf conf(rd_kafka_conf_new());
    const Setting settings[] = {
        {"bootstrap.servers", brokers},
        {"enable.idempotence", "true"},  // implies acks=all, retries, max.in.flight <= 5
        {"linger.ms", "1"},              // the batching delay: the latency/throughput dial
        {"compression.type", "lz4"},
        {"queue.buffering.max.messages", "200000"},
        {"statistics.interval.ms", "10000"},  // feeds int_latency, outbuf_latency, rtt
    };
    if (!configure(conf.get(), settings)) return nullptr;
    rd_kafka_conf_set_dr_msg_cb(conf.get(), on_delivery);
    rd_kafka_conf_set_opaque(conf.get(), &counters);

    std::array<char, 512> err{};
    rd_kafka_t* rk = rd_kafka_new(RD_KAFKA_PRODUCER, conf.get(), err.data(), err.size());
    if (rk == nullptr) {
        std::fprintf(stderr, "producer: %s\n", err.data());
        return nullptr;  // on failure the configuration is still ours; Conf destroys it
    }
    (void)conf.release();  // on success rd_kafka_new owns the configuration
    return Handle(rk);
}

// Called by the publisher thread for each record it drained from the hot thread's ring.
// RD_KAFKA_MSG_F_COPY: librdkafka copies the payload, so the caller's buffer is free on return.
// rd_kafka_produceva takes an array instead of the va-arg macros of rd_kafka_producev, whose
// statement expressions Clang rejects in C++ under -Wpedantic -Werror. The const_casts are
// needed because rd_kafka_vu_t stores void*; with RD_KAFKA_MSG_F_COPY nothing is written.
bool publish(rd_kafka_t* rk, const char* topic, std::string_view key, std::span<const std::byte> payload) {
    for (;;) {
        rd_kafka_vu_t vu[4]{};
        vu[0].vtype = RD_KAFKA_VTYPE_TOPIC;
        vu[0].u.cstr = topic;
        vu[1].vtype = RD_KAFKA_VTYPE_KEY;  // same key, same partition: per-key order
        vu[1].u.mem.ptr = const_cast<char*>(key.data());
        vu[1].u.mem.size = key.size();
        vu[2].vtype = RD_KAFKA_VTYPE_VALUE;
        vu[2].u.mem.ptr = const_cast<std::byte*>(payload.data());
        vu[2].u.mem.size = payload.size();
        vu[3].vtype = RD_KAFKA_VTYPE_MSGFLAGS;
        vu[3].u.i = RD_KAFKA_MSG_F_COPY;
        const ErrorPtr error(rd_kafka_produceva(rk, vu, 4));
        if (!error) return true;
        if (rd_kafka_error_code(error.get()) != RD_KAFKA_RESP_ERR__QUEUE_FULL) {
            std::fprintf(stderr, "produce: %s\n", rd_kafka_error_string(error.get()));
            return false;
        }
        rd_kafka_poll(rk, 10);  // the local queue is full: serve delivery reports, then retry
    }
}

void shutdown_producer(rd_kafka_t* rk) {
    if (rd_kafka_flush(rk, 10'000) != RD_KAFKA_RESP_ERR_NO_ERROR) {
        std::fprintf(stderr, "%d messages not delivered at shutdown\n", rd_kafka_outq_len(rk));
    }
}

// Cooperative assignors hand over only the partitions that move; eager ones revoke everything.
void on_rebalance(rd_kafka_t* rk, rd_kafka_resp_err_t err, rd_kafka_topic_partition_list_t* parts,
                  void* /*opaque*/) {
    const char* protocol = rd_kafka_rebalance_protocol(rk);  // NULL on error
    const bool cooperative = protocol != nullptr && std::string_view(protocol) == "COOPERATIVE";
    ErrorPtr error;
    rd_kafka_resp_err_t code = RD_KAFKA_RESP_ERR_NO_ERROR;
    if (err == RD_KAFKA_RESP_ERR__ASSIGN_PARTITIONS) {
        if (cooperative) error.reset(rd_kafka_incremental_assign(rk, parts));
        else code = rd_kafka_assign(rk, parts);
    } else if (err == RD_KAFKA_RESP_ERR__REVOKE_PARTITIONS) {
        // Finish or hand off in-flight work for these partitions before giving them up.
        if (cooperative) error.reset(rd_kafka_incremental_unassign(rk, parts));
        else code = rd_kafka_assign(rk, nullptr);
    } else {
        code = rd_kafka_assign(rk, nullptr);  // unknown rebalance error: resynchronise state
    }
    if (error) std::fprintf(stderr, "rebalance: %s\n", rd_kafka_error_string(error.get()));
    if (code != RD_KAFKA_RESP_ERR_NO_ERROR) std::fprintf(stderr, "rebalance: %s\n", rd_kafka_err2str(code));
}

Handle make_consumer(const char* brokers, const char* group) {
    Conf conf(rd_kafka_conf_new());
    const Setting settings[] = {
        {"bootstrap.servers", brokers},
        {"group.id", group},
        {"enable.auto.commit", "true"},         // commits in the background what was stored...
        {"enable.auto.offset.store", "false"},  // ...and only this code stores, after processing
        {"auto.offset.reset", "earliest"},
        {"partition.assignment.strategy", "cooperative-sticky"},
    };
    if (!configure(conf.get(), settings)) return nullptr;
    rd_kafka_conf_set_rebalance_cb(conf.get(), on_rebalance);

    std::array<char, 512> err{};
    rd_kafka_t* rk = rd_kafka_new(RD_KAFKA_CONSUMER, conf.get(), err.data(), err.size());
    if (rk == nullptr) {
        std::fprintf(stderr, "consumer: %s\n", err.data());
        return nullptr;
    }
    (void)conf.release();
    Handle handle(rk);
    // One queue: consumer_poll also serves rebalance events.
    if (const rd_kafka_resp_err_t routed = rd_kafka_poll_set_consumer(rk); routed != RD_KAFKA_RESP_ERR_NO_ERROR) {
        std::fprintf(stderr, "consumer queue: %s\n", rd_kafka_err2str(routed));
        return nullptr;  // the handle is destroyed on the way out
    }
    return handle;
}

template <class Process>  // bool(std::span<const std::byte>): true once the effect is durable
void consume(rd_kafka_t* rk, const char* topic, const std::atomic<bool>& stop, Process&& process) {
    rd_kafka_topic_partition_list_t* topics = rd_kafka_topic_partition_list_new(1);
    rd_kafka_topic_partition_list_add(topics, topic, RD_KAFKA_PARTITION_UA);
    const rd_kafka_resp_err_t sub = rd_kafka_subscribe(rk, topics);
    rd_kafka_topic_partition_list_destroy(topics);
    if (sub != RD_KAFKA_RESP_ERR_NO_ERROR) return;

    while (!stop.load(std::memory_order_relaxed)) {
        // Must be called at least every max.poll.interval.ms or the group evicts this member:
        // long processing belongs on another thread, with this loop still polling.
        const Message m(rd_kafka_consumer_poll(rk, 100));
        if (!m) continue;
        if (m->err != RD_KAFKA_RESP_ERR_NO_ERROR) {
            std::fprintf(stderr, "consume: %s\n", rd_kafka_message_errstr(m.get()));
            continue;
        }
        const std::span<const std::byte> payload(static_cast<const std::byte*>(m->payload), m->len);
        if (process(payload)) {
            // Stored offsets are committed by the background auto-commit.
            if (const ErrorPtr error{rd_kafka_offset_store_message(m.get())}) {
                std::fprintf(stderr, "offset store: %s\n", rd_kafka_error_string(error.get()));
            }
        }
        // A message whose processing failed is not stored: after a restart or a rebalance it
        // is delivered again. Processing must therefore be idempotent.
    }
    // Revokes, commits the stored offsets, leaves the group; the caller destroys the handle
    // whatever the result.
    if (const rd_kafka_resp_err_t closed = rd_kafka_consumer_close(rk); closed != RD_KAFKA_RESP_ERR_NO_ERROR) {
        std::fprintf(stderr, "consumer close: %s\n", rd_kafka_err2str(closed));
    }
}

}  // namespace kafka

int main(int argc, char** argv) {
    if (argc < 3) {
        std::printf("usage: %s produce|consume <brokers>\n", argv[0]);
        return 0;
    }
    const std::string_view mode = argv[1];
    if (mode == "produce") {
        kafka::DeliveryCounters counters;
        const kafka::Handle producer = kafka::make_producer(argv[2], counters);
        if (!producer) return 1;
        const std::array<std::byte, 4> payload{std::byte{1}, std::byte{2}, std::byte{3}, std::byte{4}};
        for (int i = 0; i < 1000; ++i) {
            if (!kafka::publish(producer.get(), "trades", "BTCUSD", payload)) return 1;
            rd_kafka_poll(producer.get(), 0);  // serve delivery reports without blocking
        }
        kafka::shutdown_producer(producer.get());
        std::printf("delivered=%llu failed=%llu\n",
                    static_cast<unsigned long long>(counters.delivered.load()),
                    static_cast<unsigned long long>(counters.failed.load()));
    } else {
        const kafka::Handle consumer = kafka::make_consumer(argv[2], "risk-engine");
        if (!consumer) return 1;
        std::atomic<bool> stop{false};
        kafka::consume(consumer.get(), "trades", stop, [](std::span<const std::byte> p) { return !p.empty(); });
    }
    return 0;
}
```

Compiled without warnings on GCC 16.2 and Clang 23.1 (`-std=c++20 -Wall -Wextra -Wpedantic
-Werror -O2`) against `rdkafka.h` from librdkafka 2.16.0, supplied as a file to Compiler Explorer.
Not linked and not run: Compiler Explorer has no librdkafka, and the program needs a broker. Each
call and its ownership rule was checked in `rdkafka.h`.

## 6. Measuring

- **End to end**: the documentation recommends synchronised clocks and the message timestamp
  (`CreateTime`, the topic's default `log.message.timestamp.type`) compared at the consumer.
  Record the difference in a histogram; percentiles to p99.99 and the maximum.
- **Where producer latency goes**: with `statistics.interval.ms` set and a `stats_cb`, the JSON per
  broker has `int_latency` (produce to batch: high values point to CPU contention, so check
  involuntary context switches), `outbuf_latency` (queued request to socket), `rtt` (socket to
  response: broker or network) and `throttle`; per topic, `batchsize` and `batchcnt` show whether
  batches are as large as intended.
- **Debug contexts**: `debug=msg` logs batch accumulation (sizes per MessageSet).
- **Back-pressure**: count `QUEUE_FULL` returns and watch `rd_kafka_outq_len`.

## 7. Mistakes

| Mistake | Consequence | Instead |
|---|---|---|
| producing from the hot thread | `malloc`, a lock and possible wake-ups per message on the latency path | hand off to a publisher thread |
| never calling `rd_kafka_poll` on a producer | delivery reports never run; with `F_BLOCK`, produce blocks forever | poll from the owning thread |
| destroying the producer without `rd_kafka_flush` | queued and in-flight messages are dropped | flush with a time limit, report what is left |
| retrying failed deliveries in application code | duplicates and reordering | let librdkafka retry; enable idempotence |
| auto offset store with slow or asynchronous processing | a crash skips messages that were never processed | `enable.auto.offset.store=false`, store after processing |
| long processing inside the poll loop | `max.poll.interval.ms` exceeded, rebalance, duplicates | poll continuously; process elsewhere; pause partitions |
| `rd_kafka_assign` in a cooperative rebalance callback | an inconsistent assignment | `rd_kafka_incremental_assign`/`unassign`, chosen by `rd_kafka_rebalance_protocol()` |
| holding consumed messages for later | the fetch buffer they share stays in memory | copy out, destroy |
| C++ and Java producers on one keyed topic with default partitioners | the same key lands in different partitions | configure `partitioner=murmur2_random` (or the Java side to match) |
| freeing the configuration after a successful `rd_kafka_new`, or leaking it after a failed one | double free or leak | the handle owns it on success; you still own it on failure |
| `RD_KAFKA_V_*` macros in C++ built with Clang and `-Wpedantic -Werror` | the build fails on statement expressions | `rd_kafka_produceva` |

## Sources

- librdkafka 2.16.0 (github.com/confluentinc/librdkafka, tag v2.16.0): `README.md` (licence,
  features), `INTRODUCTION.md` (performance, latency measurement, compression, message reliability,
  idempotent and transactional producer, termination, threads and callbacks, producer API, offset
  management, consumer groups, KIP-848, batch consume note, share consumers), `CONFIGURATION.md`
  (every property and default quoted), `CHANGELOG.md` (2.10.0: Nagle disabled by default; 2.12.0:
  KIP-848 GA), `src/rdkafka.h` (produce flags and functions, `rd_kafka_produceva`,
  `rd_kafka_vu_t`, rebalance callback contract, `rd_kafka_rebalance_protocol`, offset store,
  transactional API), `src/rdkafka_msg.c`, `src/rdkafka.c`, `src/rdkafka_broker.c`.
- modern-cpp-kafka (github.com/morganstanley/modern-cpp-kafka): `README.md`,
  `include/kafka/KafkaClient.h`; repository metadata (archived).
- Apache Kafka downloads page (kafka.apache.org/community/downloads).
