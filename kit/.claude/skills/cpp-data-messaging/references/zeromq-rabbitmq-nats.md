# ZeroMQ, RabbitMQ, NATS, and where Flink and Airflow fit

Checked on 2026-11-30 against the libzmq 4.3.5 manual pages (`zmq(7)`, `zmq_socket(3)`,
`zmq_setsockopt(3)`, `zmq_ctx_set(3)`, `zmq_msg_init_data(3)`, `zmq_inproc(7)`, `zmq_ipc(7)`,
`zmq_pgm(7)`) and `NEWS`, the cppzmq 4.11.0 header and README, the RabbitMQ 4.4 documentation
("AMQP 1.0", "Consumer Acknowledgements and Publisher Confirms"), the AMQP-CPP 4.3.27, rabbitmq-c
0.18.1 and SimpleAmqpClient READMEs and licences, the Apache Qpid Proton README and C++
multithreading guide, the nats.c 3.15.0 README, and the Apache Flink 2.3 and Airflow 3.4
documentation. The ZeroMQ example was compiled against the headers as stated next to it; nothing
here was run against a broker.

Kafka has its own file (`kafka-librdkafka.md`). Aeron, the transport for your own components with
shared-memory IPC, reliable UDP, archive and cluster modules, is described in
`.claude/skills/cpp-low-latency-networking/references/wire-protocols-and-codecs.md`, section 7.

## 1. Which system for which job

| System | Model | Delivery | Use it for |
|---|---|---|---|
| ZeroMQ | a library: sockets with messaging patterns, no broker | none beyond TCP: messages queued in memory are lost if a process dies; PUB drops at the high-water mark | links between your own processes where you own both ends and loss handling |
| RabbitMQ | a broker: exchanges route to queues; AMQP 0-9-1 and AMQP 1.0 | at-least-once with manual acknowledgements and publisher confirms; redelivery possible | work queues, routing by rules, request/reply between services |
| NATS core | a broker with subject-based publish/subscribe | at-most-once | fan-out of transient data, request/reply |
| NATS JetStream | persistence on top of NATS | acknowledged, replayable streams; a key-value store on top | durable streams on the same system |
| Kafka | a replicated log partitioned by key | at-least-once; idempotent and transactional producers | event streams that are replayed, high volume, ordered per key |

None of the brokered systems belongs inside a microsecond budget: each adds at least a network hop
and the broker's own work. Use them for what the hot path produces or consumes, behind a hand-off
(`hot-path-hand-off.md`).

## 2. ZeroMQ: libzmq 4.3.5 and cppzmq 4.11.0

State: libzmq 4.3.5 (released 2023-10-09) is the latest release; with it the relicensing from
LGPL-3.0 (with exceptions) to the Mozilla Public License 2.0 was completed (`NEWS`). cppzmq 4.11.0
(2025-06-20) is the header-only C++ binding (`zmq.hpp`, `zmq_addon.hpp`) maintained in the same
GitHub organisation.

### Threads

- **A context is thread-safe; ordinary sockets are not.** "Applications MUST NOT use a _not_ thread
  safe socket from multiple threads under any circumstances." A socket may be handed to a newly
  created thread at start-up (with a full memory barrier, which thread creation provides); after
  that, one thread owns it. The thread-safe socket types (`ZMQ_CLIENT`, `ZMQ_SERVER`, `ZMQ_RADIO`,
  `ZMQ_DISH`, `ZMQ_SCATTER`, `ZMQ_GATHER`, ...) are draft API in 4.3.5: `zmq.h` defines them only
  under `ZMQ_BUILD_DRAFT_API`.
- **I/O threads**: the context's pool, `ZMQ_IO_THREADS`, default 1, set before any socket is created;
  `inproc` uses no I/O thread, so a context used only for `inproc` may have zero.
  `ZMQ_THREAD_AFFINITY_CPU_ADD` (Linux only) pins the I/O threads.
- **`zmq_poll`** multiplexes sockets and file descriptors; the manual calls it deprecated in favour
  of the draft `zmq_poller` API.

### Patterns and the high-water mark

Each socket queues up to `ZMQ_SNDHWM` / `ZMQ_RCVHWM` messages **per peer** (default 1000); the
manual warns the real limit "may be as much as 90% lower" depending on flow, and higher with TCP.
At the mark the socket is in the "mute" state, and what happens depends on the type:

| Socket | At the high-water mark |
|---|---|
| `ZMQ_PUB`, `ZMQ_XPUB` | drops the message for that subscriber; send never blocks (`ZMQ_XPUB_NODROP` makes XPUB return `EAGAIN` instead) |
| `ZMQ_PUSH`, `ZMQ_DEALER`, `ZMQ_REQ`, `ZMQ_PAIR` | blocks the sender (or `EAGAIN` with `ZMQ_DONTWAIT`) |
| `ZMQ_ROUTER` | drops, unless `ZMQ_ROUTER_MANDATORY` is set (then blocks or `EAGAIN`, and unroutable messages fail with `EHOSTUNREACH`) |

So a fast publisher with a slow subscriber loses data silently on PUB/SUB, and a fast PUSH stalls
its sender. On a latency path, send with `ZMQ_DONTWAIT` and count the refusals, as the example does.
Sequence numbers in the payload are how a subscriber detects what PUB dropped.

Other options that matter:

- `ZMQ_LINGER`, default -1 (infinite): `zmq_ctx_term` blocks until pending messages are sent. Set a
  bounded linger on sockets whose pending output may be dropped at shutdown, or shutdown hangs on a
  dead peer.
- `ZMQ_IMMEDIATE`: queue only to completed connections, so that round-robin patterns do not fill
  queues for peers that are not there.
- `ZMQ_CONFLATE`: keep only the last message (no multipart): the "latest value" pattern.
- `ZMQ_SNDBUF`/`ZMQ_RCVBUF` set the kernel buffers (`-1` leaves the OS default).

### Transports

| Endpoint | What it is | Notes |
|---|---|---|
| `inproc://name` | between threads of one context, through memory | no I/O thread; since 4.0 connect may come before bind |
| `ipc://path` | Unix domain sockets | only on systems with them |
| `tcp://host:port` | TCP | the general case |
| `pgm://`, `epgm://` | reliable multicast (PGM, RFC 3208; EPGM inside UDP) | PUB and SUB only; rate-limited by `ZMQ_RATE`; raw `pgm` needs privileges; requires a libzmq built with OpenPGM |

### Copies

`zmq_msg_init_data` takes ownership of a buffer without copying it and calls your free function
when done, "from an arbitrary thread", so that function must be thread-safe. cppzmq's
`message_t(void* data, size_t size, free_fn* ffn, void* hint)` wraps it. `send(zmq::buffer(...))`
copies. For small messages the copy is cheaper than the bookkeeping; measure before switching.

### Example

<!-- test: hdr-zmq -->
```cpp
// C++20
// ZeroMQ through cppzmq 4.11 on libzmq 4.3.5: each socket is created, used and closed by one
// thread; the sender never blocks (DONTWAIT) and counts what the high-water mark refused; the
// receiver reuses one message object. Compiled against zmq.h and zmq.hpp; needs libzmq to run.
#include <zmq.hpp>

#include <array>
#include <atomic>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <thread>

struct Tick {
    std::uint64_t seq;
    std::int64_t price;
};

int main() {
    zmq::context_t context(1);  // one I/O thread; inproc itself uses none
    std::atomic<std::uint64_t> refused{0};
    constexpr std::uint64_t count = 100'000;

    // Since libzmq 4.0 an inproc connect may precede the bind; binding first works everywhere.
    zmq::socket_t pull(context, zmq::socket_type::pull);
    pull.set(zmq::sockopt::rcvhwm, 10'000);
    pull.bind("inproc://ticks");

    std::thread sender([&context, &refused] {
        zmq::socket_t push(context, zmq::socket_type::push);  // created in the thread that uses it
        push.set(zmq::sockopt::sndhwm, 10'000);  // messages queued per peer before refusing
        push.connect("inproc://ticks");
        for (std::uint64_t seq = 1; seq <= count; ++seq) {
            const Tick t{seq, 10'000 + static_cast<std::int64_t>(seq % 7)};
            // PUSH blocks at the high-water mark; DONTWAIT turns that into an empty result.
            const zmq::send_result_t sent = push.send(zmq::buffer(&t, sizeof t), zmq::send_flags::dontwait);
            if (!sent) refused.fetch_add(1, std::memory_order_relaxed);
        }
        // End marker, sent blocking so that it is not refused. Without ZMQ_SNDTIMEO a blocking
        // send either succeeds or throws zmq::error_t; it never returns the empty result.
        const Tick end{0, 0};
        (void)push.send(zmq::buffer(&end, sizeof end), zmq::send_flags::none);
    });

    zmq::message_t msg;  // reused: rebuilt by each recv
    std::uint64_t received = 0;
    std::uint64_t last = 0;
    bool ordered = true;
    for (;;) {
        const zmq::recv_result_t got = pull.recv(msg, zmq::recv_flags::none);
        if (!got || msg.size() != sizeof(Tick)) break;
        Tick t;
        std::memcpy(&t, msg.data(), sizeof t);  // never cast the buffer to Tick*
        if (t.seq == 0) break;
        ordered = ordered && t.seq > last;
        last = t.seq;
        ++received;
    }
    sender.join();
    std::printf("received=%llu refused=%llu ordered=%d\n", static_cast<unsigned long long>(received),
                static_cast<unsigned long long>(refused.load()), ordered ? 1 : 0);
    return received + refused.load() == count && ordered ? 0 : 1;
}
```

Compiled without warnings on GCC 16.2 and Clang 23.1 (`-std=c++20 -Wall -Wextra -Wpedantic
-Werror -O2`) against `zmq.h` from libzmq 4.3.5 and `zmq.hpp` from cppzmq 4.11.0, supplied as files
to Compiler Explorer. Not linked and not run: Compiler Explorer has no libzmq. Each call was checked
in the two headers and the manual pages.

## 3. RabbitMQ: the broker and its C and C++ clients

The broker (documentation version 4.4) speaks AMQP 0-9-1 and, natively since RabbitMQ 4.0, AMQP 1.0;
AMQP 1.0 is "the more modern protocol" and recommended for new applications. They are different
protocols: a client library speaks one of them.

Delivery rules from the broker's documentation:

- **Consumer acknowledgements**: automatic acknowledgement is "fire-and-forget" and "should be
  considered unsafe"; use manual acknowledgements with a bounded prefetch (`basic.qos`). A prefetch
  of 0 means no limit, and unacknowledged messages then accumulate in the consumer's memory.
- **Publisher confirms** (`confirm.select`): the broker acknowledges a message once it has handled
  it; for persistent messages to durable queues that means written to disk, and for quorum queues
  accepted by a quorum of replicas. Without confirms a publisher cannot know a message arrived.
- **Redelivery**: a message can be delivered again (the `redeliver` flag), possibly to another
  consumer, so consumers must be idempotent.

| Client | State on 2026-11-30 | Threading and I/O |
|---|---|---|
| AMQP-CPP (CopernicaMarketingSoftware) | 4.3.27 (2024-10-25), Apache-2.0, C++17, AMQP 0-9-1 | does no I/O itself: you implement `ConnectionHandler::onData` and feed it bytes, or use the TCP module with an adapter for libev, libuv, libevent or Boost.Asio (the README says the quality of the Asio adapter "is however debatable"). "Fully asynchronous", no blocking calls; the TCP module uses a thread for DNS lookups. **Heartbeats are disabled by default** (the server's proposal is vetoed): a dead connection is then not detected until the next write; enable them in `onNegotiate` |
| rabbitmq-c (alanxz) | 0.18.1 (2026-10-12), MIT, C, AMQP 0-9-1 | "You cannot share a socket, an `amqp_connection_state_t`, or a channel between threads": one connection per thread |
| SimpleAmqpClient (alanxz) | 2.5.1 (2020-08-03), MIT, C++ over rabbitmq-c, needs Boost | blocking, aimed at "simple single-threaded" applications; no release since 2020 |
| Apache Qpid Proton | AMQP 1.0 toolkit, C core with a C++ binding (`proton::container`) | the container runs connections on a thread pool and serialises callbacks per connection; objects of a connection may be used only from its callbacks or through its `proton::work_queue`, which takes a `std::function` per work item |

For a latency-sensitive producer: the publisher thread owns the connection, publishes with confirms,
and keeps a bounded window of unconfirmed messages; the hot thread only fills a ring. A
`std::function` posted per message to a Proton work queue may allocate; batch the work per call
instead.

## 4. NATS: nats.c 3.15.0

The official C client (released 2026-11-16, Apache-2.0); C++ code uses it directly. From its README:

- **Threads**: each connection has a reader thread (not created when an external event loop drives
  the connection) and a flusher thread (not created with `natsOptions_SetSendAsap`); each
  asynchronous subscription has a dispatch thread, or a shared pool sized with
  `nats_SetMessageDeliveryPoolSize`. A subscription's messages are always dispatched in order from
  one thread.
- **Publishing copies into the connection's buffer** and returns; the flusher thread sends it.
  When the buffer is full, the flush happens in the publishing thread. `natsOptions_SetSendAsap`
  flushes on every publish: lower latency for request/reply, more system calls.
- **A successful publish does not mean delivery**: the message may still be in the buffer.
- **Slow consumers**: a subscription's pending queue has limits; when it is full the client drops
  messages and reports through the error handler. `natsSubscription_SetPendingLimits` sets them;
  `-1` for both means unbounded memory.
- **JetStream** (client 3.0.0 and later, server 2.2.0 and later) adds persistence, acknowledged
  consumption and a key-value store (`kvStore_*`).

## 5. Apache Flink and Apache Airflow: where C++ meets them

- **Flink** (2.3.0, 2026-06-25) is "a framework and distributed processing engine for stateful
  computations over unbounded and bounded data streams", on the JVM, with the DataStream API and
  the Table API and SQL; Python enters through user-defined functions. There is no C++ API. Its
  checkpoints give exactly-once effects on Flink's own state ("every event will affect the state
  being managed by Flink exactly once"); end to end, that needs replayable sources and
  transactional or idempotent sinks. C++ meets Flink through a log in between: C++ producers write
  Kafka topics that Flink jobs read, and C++ services consume what Flink writes, with
  `isolation.level=read_committed` when Flink's Kafka sink is transactional.
- **Airflow** (3.4.0) is "an open-source platform for developing, scheduling, and monitoring
  workflows", defined in Python, for batch workflows with "a clear start and end". C++ meets it as a
  task that runs a binary or a container on a schedule (end-of-day risk, reconciliation, data
  loads). Such a binary should be safe to re-run (idempotent), report success only by its exit
  status, and log to standard output. Airflow is never on a latency path.

## 6. Mistakes

| Mistake | Consequence | Instead |
|---|---|---|
| sharing a ZeroMQ socket between threads | undefined behaviour | one socket per thread; `inproc` between threads |
| relying on PUB/SUB to deliver everything | silent drops at the high-water mark or during reconnection | sequence numbers and gap detection, or a persistent system |
| a blocking PUSH send on a latency path | the sender stalls when the receiver is slow | `ZMQ_DONTWAIT` and a counted refusal |
| default `ZMQ_LINGER` (-1) with peers that may be gone | `zmq_ctx_term` hangs at shutdown | a bounded linger |
| AMQP-CPP with default heartbeats in a long-lived service | a dead connection goes unnoticed | enable heartbeats in `onNegotiate` |
| RabbitMQ consumers with automatic acknowledgement or prefetch 0 | lost messages, or unbounded memory | manual acks, bounded prefetch |
| publishing to RabbitMQ without confirms | no evidence that a message arrived | publisher confirms with a bounded window |
| one rabbitmq-c connection shared by threads | corrupted protocol state | a connection per thread |
| assuming an AMQP 0-9-1 application moves unchanged to an AMQP 1.0 broker | different protocol, different client | choose the protocol and the client together |
| treating a successful `natsConnection_Publish` as delivered | data still in the client buffer is lost on a crash | JetStream with acknowledgements when it must arrive |
| unbounded NATS pending limits | memory grows with a slow handler | bounded limits plus the slow-consumer error handler |

## Sources

- libzmq 4.3.5 (github.com/zeromq/libzmq, tag v4.3.5): `doc/zmq.txt` (thread safety, transports,
  `zmq_poll` deprecation), `doc/zmq_socket.txt` (socket types, mute-state actions, thread-safe
  types), `doc/zmq_setsockopt.txt` (`ZMQ_SNDHWM`, `ZMQ_RCVHWM`, `ZMQ_LINGER`, `ZMQ_IMMEDIATE`,
  `ZMQ_CONFLATE`, `ZMQ_XPUB_NODROP`, `ZMQ_SNDBUF`), `doc/zmq_ctx_set.txt`
  (`ZMQ_IO_THREADS`, `ZMQ_THREAD_AFFINITY_CPU_ADD`), `doc/zmq_msg_init_data.txt`,
  `doc/zmq_inproc.txt`, `doc/zmq_ipc.txt`, `doc/zmq_pgm.txt`, `include/zmq.h`, `NEWS`.
- cppzmq 4.11.0: `zmq.hpp`, `README.md`.
- RabbitMQ documentation (version 4.4): "AMQP 1.0", "Consumer Acknowledgements and Publisher
  Confirms".
- AMQP-CPP 4.3.27 `README.md` and `LICENSE`; rabbitmq-c 0.18.1 `README.md`; SimpleAmqpClient
  `README.md` and `LICENSE-MIT`; release data from the GitHub repositories.
- Apache Qpid Proton: `README.md`, `cpp/README.md`, `cpp/docs/mt.md`.
- nats.c 3.15.0 `README.md` (JetStream, KeyValue, FAQ on threads, flushing, slow consumers).
- Apache Flink 2.3 documentation (overview; "Fault Tolerance via State Snapshots"); Flink
  downloads page. Apache Airflow 3.4.0 documentation (overview).
