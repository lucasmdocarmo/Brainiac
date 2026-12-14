# Keeping messaging and data clients off the hot thread

Checked on 2026-11-30 against the librdkafka 2.16.0 headers, documentation and source, the hiredis
1.5.1 and redis-plus-plus READMEs, the nats.c 3.15.0 README, the libzmq 4.3.5 manual pages, the
RocksDB wiki and 11.13.2 headers, `lmdb.h` (0.9.36), the PostgreSQL 19 libpq documentation and the
`perf-trace(1)` manual page. The example was compiled and run as stated next to it. `perf` and
`strace` were not executed here.

A client library for a broker or a database is built for throughput and convenience: it
allocates, takes locks, wakes its own threads and makes system calls. None of that belongs on a
thread whose latency is a requirement. This file is about the boundary between the two: what a
client call costs on the calling thread, the hand-off that replaces it, and how to prove that the
hot thread no longer pays.

## 1. What a call costs on the thread that makes it

Verified per library; "measure" means the documentation does not bound it.

| Call | What happens on the calling thread | Source |
|---|---|---|
| `rd_kafka_produce*` (librdkafka) | one `malloc` per message (payload and key copied into it with `RD_KAFKA_MSG_F_COPY`), the partition's lock, possibly a wake-up of the broker thread. Returns `RD_KAFKA_RESP_ERR__QUEUE_FULL` when `queue.buffering.max.messages`/`kbytes` is reached; blocks instead with `RD_KAFKA_MSG_F_BLOCK` | `rd_kafka_msg_new00` and `rd_kafka_toppar_enq_msg` in the 2.16.0 source; `rdkafka.h` |
| `rd_kafka_poll`, `rd_kafka_flush` | runs delivery-report, error and statistics callbacks on this thread; `flush` waits | `INTRODUCTION.md`, "Threads and callbacks" |
| `redisCommand` (hiredis, blocking context) | formats the command into a heap buffer, writes it, then reads until one reply is parsed: a full round trip | hiredis README, "Pipelining" |
| redis-plus-plus `Redis` with a pool | takes a connection from the pool; with `wait_timeout` at its default of 0 ms an empty pool blocks without limit | redis-plus-plus README |
| `natsConnection_Publish` (nats.c) | copies into the connection's buffer and returns; when the buffer is full the flush happens in this thread; with `natsOptions_SetSendAsap` every publish flushes | nats.c README, FAQ |
| `zmq_send` / cppzmq `send` | hands the message to libzmq; on a PUSH or DEALER socket at its high-water mark it blocks unless `ZMQ_DONTWAIT` is given | `zmq_socket(3)` |
| RocksDB `DB::Put`/`Write` | WAL append and memtable insert; during a write stall the writer sleeps (the wiki: "typically 1ms" per write under slowdown) or blocks indefinitely when writes are stopped, unless `WriteOptions::no_slowdown` | RocksDB wiki, "Write Stalls" |
| LMDB write transaction | one writer at a time (a lock shared across processes); `mdb_txn_commit` syncs to disk unless `MDB_NOSYNC`/`MDB_NOMETASYNC` | `lmdb.h` |
| `PQexec` / `PQexecPrepared` (libpq) | a full round trip, blocking | libpq documentation |

None of these is a defect: each is the right default for the library's purpose. The defect is
calling them from the hot thread.

## 2. The hand-off

```
hot thread ──copy fixed-size record──▶ SPSC ring ──▶ publisher thread ──▶ client ──▶ network
                (no lock, no malloc,                  batches, encodes,      (its own
                 no system call)                      calls the client,       threads)
                                                      serves its callbacks
```

Rules for the outbound direction:

- **The record is fixed-size and trivially copyable**: prices and quantities as scaled integers,
  identifiers as integers or fixed arrays. Pushing it is a copy into memory reserved at start-up.
  Never put a pointer to memory the hot thread will reuse into the ring.
- **One producer per ring.** Several hot threads get several rings, drained by one publisher or
  by one each. The queue choice and its proof are in
  `.claude/skills/cpp-lock-free-concurrency/references/queues.md`.
- **Decide what a full ring means, per data class, before it happens.** For a stream where only
  the latest value matters (a quote snapshot, a position gauge), drop or overwrite and count. For
  orders, fills and audit records, nothing may be lost silently: size the ring for the worst burst
  times the longest outage you accept, alarm at a high-water mark, and stop accepting new work
  (fail closed) when it is full. Blocking the hot thread is the one choice that is never right.
- **The publisher thread owns the client.** It calls the produce function, retries on the client's
  own back-pressure (librdkafka's `QUEUE_FULL`: serve callbacks with `rd_kafka_poll`, then retry),
  and serves the callbacks. Callbacks therefore never run on the hot thread.
- **One message per event; let the client batch.** librdkafka batches by `linger.ms` and
  `batch.size` per partition; hand-made batches inside one Kafka message lose per-key
  partitioning and per-message delivery reports.
- **Order is per ring and per partition.** If the consumer must see events in order, they go
  through one ring, one producer and, for Kafka, one key (`kafka-librdkafka.md`).
- **The publisher is not a hot thread.** It may back off when idle (a short sleep) instead of
  spinning; the cost is that much extra delivery delay after an idle spell. Pin it away from the
  hot cores (`.claude/skills/cpp-os-kernel-tuning/references/thread-setup-cpp.md`).
- **Shutdown drains**: stop the producer, drain the ring, then flush the client
  (`rd_kafka_flush`) with a time limit, and report what was not delivered.

The inbound direction mirrors it: the client's thread polls, decodes into fixed records and pushes
them into a ring that the hot thread drains. If the client tracks progress (a Kafka offset), the
publisher-side thread may only commit what the hot thread has finished with; the hot thread
reports that back through a second ring or one atomic counter per partition, and a restart
reprocesses from the last committed point, so processing must be idempotent.

### Compiled example

<!-- test: run, asan, tsan -->
```cpp
// C++20
// The hot thread never calls the messaging client. It copies a fixed-size record into a
// single-producer single-consumer ring and moves on; if the ring is full it drops the record and
// counts the drop instead of waiting. A publisher thread drains the ring in batches, encodes,
// hands each batch to the client and serves the client's callbacks.
#include <algorithm>
#include <array>
#include <atomic>
#include <bit>
#include <chrono>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <memory>
#include <span>
#include <thread>
#include <type_traits>

#ifdef _MSC_VER
#pragma warning(disable : 4324)  // padding added by alignas is intended
#endif

namespace demo {

// A fixed-size, trivially copyable record: pushing it is a copy of 32 bytes.
struct Event {
    std::uint64_t seq = 0;
    std::int64_t ts_ns = 0;
    std::int64_t price = 0;  // scaled integer, never a double
    std::int32_t qty = 0;
    std::uint32_t instrument = 0;
};
static_assert(std::is_trivially_copyable_v<Event> && sizeof(Event) == 32);

// Single producer, single consumer. Each side keeps a cached copy of the other side's index
// and reads the shared one only when the cache says full (producer) or empty (consumer).
// 64 is the cache-line size of current x86-64 parts; see cpp-lock-free-concurrency for the
// full treatment and the proof obligations.
template <class T, std::size_t Capacity>
class SpscRing {
    static_assert(std::has_single_bit(Capacity), "capacity must be a power of two");

public:
    bool try_push(const T& value) noexcept {
        const std::uint64_t head = head_.load(std::memory_order_relaxed);
        if (head - tail_cache_ == Capacity) {
            tail_cache_ = tail_.load(std::memory_order_acquire);
            if (head - tail_cache_ == Capacity) return false;
        }
        slots_[head & (Capacity - 1)] = value;
        head_.store(head + 1, std::memory_order_release);
        return true;
    }

    std::size_t pop_batch(std::span<T> out) noexcept {
        const std::uint64_t tail = tail_.load(std::memory_order_relaxed);
        if (head_cache_ == tail) {
            head_cache_ = head_.load(std::memory_order_acquire);
            if (head_cache_ == tail) return 0;
        }
        const std::size_t n = std::min<std::size_t>(out.size(), static_cast<std::size_t>(head_cache_ - tail));
        for (std::size_t i = 0; i < n; ++i) out[i] = slots_[(tail + i) & (Capacity - 1)];
        tail_.store(tail + n, std::memory_order_release);
        return n;
    }

private:
    alignas(64) std::atomic<std::uint64_t> head_{0};  // producer writes
    std::uint64_t tail_cache_ = 0;                     // producer only
    alignas(64) std::atomic<std::uint64_t> tail_{0};  // consumer writes
    std::uint64_t head_cache_ = 0;                     // consumer only
    std::unique_ptr<T[]> slots_ = std::make_unique<T[]>(Capacity);  // allocated once, at start-up
};

// Stands in for the messaging client (an rd_kafka_t, a zmq socket, a redisContext). Like a
// real client it has a bounded internal queue: produce() refuses when that queue is full, and
// poll() serves delivery reports, which frees space.
class FakeClient {
public:
    explicit FakeClient(std::size_t queue_limit) : limit_(queue_limit) {}

    bool produce(std::span<const std::byte> payload) {
        if (queued_ == limit_) return false;  // librdkafka: RD_KAFKA_RESP_ERR__QUEUE_FULL
        ++queued_;
        ++produced_;
        bytes_ += payload.size();
        return true;
    }
    // librdkafka: rd_kafka_poll(rk, 0) runs the delivery report callbacks that are ready.
    // Here at most four acknowledgements are ready per call, like a broker that lags.
    void poll() {
        const std::size_t ready = std::min<std::size_t>(queued_, 4);
        queued_ -= ready;
        delivered_ += ready;
    }
    void flush() {  // librdkafka: rd_kafka_flush(rk, timeout_ms) before shutdown
        while (queued_ != 0) poll();
    }
    std::uint64_t produced() const { return produced_; }
    std::uint64_t delivered() const { return delivered_; }
    std::uint64_t bytes() const { return bytes_; }

private:
    std::size_t limit_;
    std::size_t queued_ = 0;
    std::uint64_t produced_ = 0;
    std::uint64_t delivered_ = 0;
    std::uint64_t bytes_ = 0;
};

struct Counters {
    std::atomic<std::uint64_t> pushed{0};
    std::atomic<std::uint64_t> dropped{0};
    std::atomic<std::uint64_t> published{0};
    std::atomic<std::uint64_t> client_full{0};
    std::atomic<std::uint64_t> out_of_order{0};
};

// Fixed layout for the wire; a real system would use its schema's codec. The demo copies the
// bytes as they are, so it assumes a little-endian host.
inline std::span<const std::byte> encode(const Event& e, std::array<std::byte, sizeof(Event)>& out) {
    std::memcpy(out.data(), &e, sizeof e);
    return out;
}

template <std::size_t RingCapacity>
void publisher_loop(SpscRing<Event, RingCapacity>& ring, const std::atomic<bool>& stop,
                    FakeClient& client, Counters& counters, int stall_every) {
    constexpr std::size_t batch_max = 256;
    std::array<Event, batch_max> batch{};
    std::array<std::byte, sizeof(Event)> wire{};
    std::uint64_t last_seq = 0;
    int batches = 0;
    int idle = 0;
    for (;;) {
        // Read the stop flag before draining: if it was set, everything pushed before it is
        // visible, so an empty ring now means the producer is finished.
        const bool stopping = stop.load(std::memory_order_acquire);
        const std::size_t n = ring.pop_batch(batch);
        if (n == 0) {
            if (stopping) break;
            client.poll();
            // Not the hot thread: back off instead of burning a core. The price is up to one
            // back-off period of extra delivery delay after an idle spell.
            if (++idle > 64) std::this_thread::sleep_for(std::chrono::microseconds(50));
            continue;
        }
        idle = 0;
        for (std::size_t i = 0; i < n; ++i) {
            if (batch[i].seq <= last_seq) counters.out_of_order.fetch_add(1, std::memory_order_relaxed);
            last_seq = batch[i].seq;
        }
        for (std::size_t i = 0; i < n; ++i) {
            // One message per event; the client batches internally (linger.ms, batch.size).
            while (!client.produce(encode(batch[i], wire))) {  // its queue is full: serve, retry
                counters.client_full.fetch_add(1, std::memory_order_relaxed);
                client.poll();
            }
        }
        counters.published.fetch_add(n, std::memory_order_relaxed);
        client.poll();
        if (stall_every > 0 && ++batches % stall_every == 0) {
            std::this_thread::sleep_for(std::chrono::milliseconds(2));  // a broker hiccup
        }
    }
    client.flush();
}

template <std::size_t RingCapacity>
bool run(std::uint64_t events, int stall_every, std::size_t client_queue) {
    SpscRing<Event, RingCapacity> ring;
    std::atomic<bool> stop{false};
    Counters counters;
    FakeClient client(client_queue);

    std::thread publisher([&] { publisher_loop(ring, stop, client, counters, stall_every); });

    // The hot thread: no allocation, no lock, no system call per event.
    for (std::uint64_t seq = 1; seq <= events; ++seq) {
        const Event e{seq, static_cast<std::int64_t>(seq) * 1000, 10'000 + static_cast<std::int64_t>(seq % 7),
                      100, static_cast<std::uint32_t>(seq % 16)};
        if (ring.try_push(e)) {
            counters.pushed.fetch_add(1, std::memory_order_relaxed);
        } else {
            counters.dropped.fetch_add(1, std::memory_order_relaxed);  // never wait
        }
    }
    stop.store(true, std::memory_order_release);
    publisher.join();

    const std::uint64_t pushed = counters.pushed.load();
    const std::uint64_t dropped = counters.dropped.load();
    const std::uint64_t published = counters.published.load();
    std::printf("events=%llu pushed=%llu dropped=%llu published=%llu delivered=%llu client_full=%llu\n",
                static_cast<unsigned long long>(events), static_cast<unsigned long long>(pushed),
                static_cast<unsigned long long>(dropped), static_cast<unsigned long long>(published),
                static_cast<unsigned long long>(client.delivered()),
                static_cast<unsigned long long>(counters.client_full.load()));
    return pushed + dropped == events && published == pushed && client.produced() == published && client.delivered() == published &&
           client.bytes() == published * sizeof(Event) && counters.out_of_order.load() == 0;
}

}  // namespace demo

int main() {
    // A publisher with a large ring and no stalls.
    const bool steady = demo::run<65536>(200'000, 0, 4096);
    // A publisher that stalls every 20 batches with a small ring: the hot thread drops and
    // counts, and never blocks.
    const bool stalled = demo::run<1024>(200'000, 20, 8);
    if (!steady || !stalled) {
        std::puts("FAILED");
        return 1;
    }
    std::puts("hand-off checks passed");
    return 0;
}
```

Compiled without warnings and run on GCC 16.2, Clang 23.1 (`-std=c++20 -O2`) and MSVC 19.51, and
under ASan with UBSan and under ThreadSanitizer on GCC and Clang. In the second run the
publisher stalls and most events are dropped and counted, while the hot loop never waits; the exact
counts vary from run to run, the invariants checked at the end do not.

## 3. What to measure

| Claim | How to show it |
|---|---|
| the hot thread makes no system call per event | `perf trace -s -t <hot tid>` over a counted run: the summary per thread should not list `write`, `sendto`, `futex` or `epoll_wait` in proportion to events. `strace -c -f -p <pid>` counts the same on a test system. Both are the user's to run (`.claude/skills/cpp-profiling-observability/references/ebpf-and-tracing.md`) |
| it does not allocate | a counting replacement of `operator new` in a test that drives the hot path after warm-up (`.claude/skills/cpp-memory-allocators/references/allocation-cost-and-detection.md`); the cache example in `caching.md` shows the pattern |
| nothing is lost unnoticed | pushed + dropped = produced; published = pushed; delivered + failed = published at shutdown; each counter exported |
| the publisher keeps up | ring occupancy (high-water mark per interval) and the client's own queue length (`rd_kafka_outq_len`) as gauges |
| delivery latency | timestamp at push, at hand-over to the client, at delivery report; record the differences in a histogram (HdrHistogram) and report p50 to p99.99 and the maximum, not the mean. For Kafka, `statistics.interval.ms` adds `int_latency`, `outbuf_latency` and `rtt` per broker |
| the hot path's own latency did not change | the latency benchmark of the hot path, before and after, same machine and input (`.claude/skills/cpp-profiling-observability/references/latency-measurement.md`) |

## 4. Mistakes

| Mistake | Consequence | Instead |
|---|---|---|
| calling `produce`, `redisCommand`, `PQexec` or `Put` from the hot thread | allocation, locks and system calls on the latency path; a broker or disk hiccup becomes your tail | the hand-off above |
| blocking the hot thread when the ring is full | the outage of a downstream system stops the trading or control loop | drop and count, or fail closed, per data class |
| `RD_KAFKA_MSG_F_BLOCK` without a thread that calls `rd_kafka_poll` | `produce` blocks forever once the queue is full (the header's warning) | poll from the thread that owns the client, or do not use `F_BLOCK` |
| posting a `std::function` per message to a client's work queue from the hot thread | an allocation when the callable does not fit the small buffer | a fixed record in a ring |
| one ring shared by several producers without a multi-producer queue | lost or duplicated records | one SPSC ring per producer |
| committing consumer offsets when a message is handed to the hot thread rather than when it is processed | a crash loses messages that were acknowledged | report processed positions back; commit those |
| a publisher that spins on an empty ring on a shared core | burns the core the hot thread needs | back off, or pin it elsewhere |
| measuring only the mean enqueue time | the stalls are in the tail | percentiles to p99.99 and the maximum |

## Sources

- librdkafka 2.16.0: `src/rdkafka.h` (`RD_KAFKA_MSG_F_*`, `rd_kafka_produce`, `rd_kafka_poll`,
  `rd_kafka_flush`, `rd_kafka_outq_len`), `src/rdkafka_msg.c` (`rd_kafka_msg_new00`),
  `src/rdkafka_partition.c` (`rd_kafka_toppar_enq_msg`), `INTRODUCTION.md` ("Threads and
  callbacks", "Producer API", "Latency measurement"), `CONFIGURATION.md`.
- hiredis 1.5.1 `README.md`; redis-plus-plus `README.md` (connection pool options); nats.c 3.15.0
  `README.md` (FAQ on threading and flushing).
- libzmq 4.3.5 `doc/zmq_socket.txt`, `doc/zmq_setsockopt.txt`.
- RocksDB wiki "Write Stalls"; `include/rocksdb/options.h` (`WriteOptions`) at v11.13.2.
- LMDB 0.9.36 `lmdb.h`.
- PostgreSQL 19 documentation, "Command Execution Functions", "Pipeline Mode".
- `perf-trace(1)` (man7.org).
