# ZeroMQ, RabbitMQ, NATS, and where Flink and Airflow fit

The other messaging systems in common use from Rust: what each is, which crate to use and
its state, what blocks or drops under load, and the delivery guarantee you actually get.
Checked on 2026-11-30 against: api.zeromq.org (`zmq(7)`, `zmq_socket(3)`,
`zmq_setsockopt(3)`), the libzmq release list, docs.rs and READMEs for `zmq` 0.10.0,
`zeromq` 0.7.0 and `tmq` 0.5.0; rabbitmq.com documentation for RabbitMQ 4.4 (consumer
acknowledgements and publisher confirms, consumer prefetch, quorum queues, streams; release
list showing 4.4.1), docs.rs `lapin` 4.13.0 and `amqprs` 2.1.5; docs.nats.io (core NATS,
JetStream, streams) and docs.rs `async-nats` 0.53.0; flink.apache.org and
airflow.apache.org (Airflow 3.4.0 documentation); the crates.io API and each repository's
commit feed for versions and activity. No code here is compiled: none of these crates is
on the Rust Playground. Re-checked on 2026-12-07: crate versions unchanged, libzmq 4.3.5
and RabbitMQ 4.4.1 still the latest releases, and the quotations on the high-water mark,
mute states, confirms, prefetch, quorum queues and NATS buffers read again at their sources.

Aeron (and its Rust bindings, of which `rusteron` is the maintained one) is covered with
the other market-data transports in
`.claude/skills/rust-async-io-networking/references/protocols-and-codecs.md`.

## 1. ZeroMQ

ZeroMQ is a messaging *library*, not a broker: "a high-performance asynchronous messaging
library" with socket patterns (request-reply, publish-subscribe, pipeline, and others) over
TCP, IPC, in-process, PGM multicast and other transports (`zmq(7)`). There is no server to
run; each process links the library.

| Crate | Version (date) | What it is | State |
|---|---|---|---|
| `zmq` | 0.10.0 (2022-11-04) | Bindings to libzmq; "follows the C API closely, so it is not very idiomatic" | No release since 2022; last repository commit 2025-05-30. libzmq itself last released 4.3.5 (2023-10-09), with commits in 2026 |
| `tmq` | 0.5.0 (2024-10-01) | Tokio integration over the `zmq` crate: request/reply, publish/subscribe, dealer/router, push/pull | Repository active (2026-10) |
| `zeromq` (repository `zeromq/zmq.rs`) | 0.7.0 (2026-10-27), MSRV 1.89 | A native Rust implementation of the ZMTP protocol, async (Tokio by default) | "This codebase does not implement all of ZeroMQ's feature set": TCP and IPC transports, REQ/REP/DEALER/ROUTER, PUB/SUB/XPUB/XSUB, PUSH/PULL. No PGM, no in-process transport |

Rules from the libzmq manual pages that decide latency and loss:

- **One socket, one thread.** "Individual 0MQ sockets are not thread safe" (`zmq(7)`); using
  one "from multiple threads under any circumstances" is undefined behaviour
  (`zmq_socket(3)`). The `zmq` crate encodes this: `Socket` is `Send` and not `Sync`. Move a
  socket to the thread that uses it; share the `Context`, which is thread-safe.
- **The high-water mark decides what happens under load.** `ZMQ_SNDHWM` (default 1 000
  messages, per peer) is a hard limit, and the manual warns the real limit "may be as much as
  90% lower". When it is reached the socket enters a "mute" state whose action depends on
  the type: a `PUB` socket drops messages for that subscriber and "shall never block"; a
  `PUSH` socket blocks ("messages are not discarded"); `SUB` drops. A latency-critical
  publisher uses PUB and counts drops at the subscriber with sequence numbers; a pipeline
  that must not lose work uses PUSH and must not be called from a thread that cannot block.
- **Latest value only**: `ZMQ_CONFLATE` keeps a single message in the queue (the last one),
  ignores the high-water marks and does not support multi-part messages. Useful for
  prices where only the newest matters.
- **No delivery guarantee across failures.** Queued messages live in process memory and
  are gone if the process dies. Sockets reconnect to peers by themselves
  (`ZMQ_RECONNECT_IVL`), but nothing acknowledges or replays what was lost in between.
  Sequence numbers and a recovery path are the application's job, as for UDP market data.

## 2. RabbitMQ (AMQP 0-9-1)

| Crate | Version (date) | What it is |
|---|---|---|
| `lapin` | 4.13.0 (2026-11-21), MSRV 1.89 | "An async AMQP 0-9-1 client library targeting RabbitMQ", runtime-agnostic (Tokio by default, smol, async-global-executor). One `Connection` per process, many cheap `Channel`s over it; `basic_publish` returns a `PublisherConfirm` future that resolves once the broker confirms, after `confirm_select` |
| `amqprs` | 2.1.5 (2026-03-19), MSRV 1.71 | AMQP 0-9-1 client "compatible with RabbitMQ", Tokio only, callback traits for connection and channel events |
| `rabbitmq-stream-client` | 0.11.0 (2026-03-18) | Client for RabbitMQ's binary stream protocol (repository under the `rabbitmq` organisation) |

What the RabbitMQ documentation says about the settings that matter:

- **Publisher confirms or nothing.** Without them a publisher cannot know a message reached
  the broker. AMQP transactions also give that guarantee but "decrease throughput by a
  factor of 250"; confirms were introduced to avoid that. In confirm mode the broker
  acknowledges by sequence number (the delivery tag), optionally for "all messages up to and
  including" one: keep many publishes in flight and match the confirmations, rather than
  waiting for each one.
- **Manual consumer acknowledgements with a bounded prefetch.** Automatic acknowledgement is
  "fire-and-forget": a message is lost if the consumer's connection closes before it is
  processed, and the documentation calls the mode "unsafe and not suitable for all
  workloads". `basic.qos` sets the prefetch, the maximum of unacknowledged deliveries on a
  channel; 0 means unlimited, which grows the consumer's memory without bound. The
  documentation says values from 100 to 300 "usually offer optimal throughput", that a
  prefetch of 1 is the most conservative and "will significantly reduce throughput", and that
  quorum queues cap prefetch at 2 000. Acknowledge in batches with `multiple`.
- **Replicated queues are quorum queues.** They are Raft-based and "should be considered the
  default choice when needing a replicated" queue; classic queue mirroring "was removed
  starting with RabbitMQ 4.0".
- **Streams for log-style workloads.** Streams are append-only, persistent, replicated logs
  read non-destructively; the documentation "highly" recommends the dedicated binary stream
  protocol and its clients for throughput. For fan-out and replay where Kafka would be the
  alternative, a RabbitMQ stream with the stream client is the comparable tool.

## 3. NATS

| Crate | Version (date) | What it is |
|---|---|---|
| `async-nats` | 0.53.0 (2026-11-17), MSRV 1.89, Apache-2.0 | The maintained Rust client (repository `nats-io/nats.rs`): core NATS, JetStream, key-value and object store |
| `nats` | 0.26.0 | The synchronous client; its successor's documentation says it "is deprecated and no longer actively maintained" |

- **Core NATS is at-most-once.** "A message reaches every interested subscriber that's
  connected at the moment of publish, at most once"; nothing is stored. Right for values
  superseded by the next one (a live price, a cache invalidation).
- **JetStream adds persistence and at-least-once.** A stream stores messages on subjects;
  a consumer tracks progress; a message not acknowledged in time is redelivered.
  Duplicates from a retried publish are rejected within the stream's duplicate window
  when the publisher sets the `Nats-Msg-Id` header (two minutes in the documentation's
  default stream).
- **Bounded buffers in the client, with loss when full.** `ConnectOptions::client_capacity`
  sets the channel that carries commands from `Client` handles to the connection (default
  2 048); `subscription_capacity` bounds each subscriber's buffer (default 65 536 messages),
  and "exceeding it will trigger slow consumer error callback and drop messages". A
  subscriber that falls behind loses messages; watch the slow-consumer events.
- **`publish` hands the message to the client's command channel**; `flush` waits until
  buffered messages are sent, and `drain` stops new publishes, drains subscriptions,
  flushes and closes. Core NATS has no acknowledgement from the server to wait for.

## 4. AMQP 1.0

`fe2o3-amqp` 0.18.4 (2026-10-21) is "a rust implementation of AMQP 1.0 protocol based on
serde and tokio". AMQP 1.0 is a different protocol from RabbitMQ's AMQP 0-9-1; use it when
the broker you must talk to speaks 1.0, and check the broker's own client guidance first.

## 5. Flink and Airflow: what they are, and where Rust meets them

- **Apache Flink** is "a framework and distributed processing engine for stateful
  computations over unbounded and bounded data streams", with exactly-once state
  consistency, event-time processing and checkpoints (flink.apache.org). Its APIs are the
  DataStream API (Java), SQL and the Table API; the documentation also gives Python
  examples. There is no Rust API:
  a Rust service meets Flink through the systems Flink reads and writes, usually Kafka
  topics. Flink's Kafka connector offers `AT_LEAST_ONCE` and `EXACTLY_ONCE` delivery
  guarantees; with exactly-once, downstream Rust consumers must read with
  `isolation.level=read_committed` (librdkafka's default, `kafka.md`) to see only committed
  results. The connector commits its Kafka transaction "on a checkpoint", so a
  read-committed consumer sees results only after the next checkpoint: the checkpoint
  interval is part of the end-to-end latency. Windowed aggregation and complex event
  processing over a stream are what Flink is for; per-message microsecond decisions are
  not.
- **Apache Airflow** (3.4.0) is "an open-source platform for developing, scheduling, and
  monitoring workflows", defined in Python, for batch-oriented pipelines: end-of-day jobs,
  reconciliation, model training. It is not a streaming system. A Rust program runs inside a
  workflow as a task: a command the task executes, or a container started by the
  `KubernetesPodOperator` of the Kubernetes provider. Give such a program a clear exit code,
  outputs that are safe to write twice (a task can be configured to retry) and its inputs
  as arguments.

## 6. Choosing

| Need | Choose |
|---|---|
| Brokerless, lowest overhead between processes you control; loss acceptable or handled by sequence numbers | ZeroMQ (`zmq`/`tmq` for libzmq's features, `zeromq` for pure Rust) |
| Replayable, partitioned log; consumer groups; long retention | Kafka (`kafka.md`) or RabbitMQ streams |
| Work queues with routing, dead-lettering, per-message acknowledgement | RabbitMQ with quorum queues (`lapin`) |
| Lightweight pub/sub, request-reply, optional persistence | NATS (`async-nats`), JetStream when messages must survive |
| Market data over UDP multicast or shared memory | Aeron, or the venue's own feed (async-io skill) |

Whatever the choice, the client runs off the hot thread (`off-the-hot-thread.md`), every
queue between them is bounded, and every place a system may drop a message (PUB at the
high-water mark, a NATS slow consumer, an auto-acknowledged RabbitMQ delivery) has a
counter.

## Sources

- api.zeromq.org: `zmq` (thread safety, transports), `zmq_socket` (thread safety, mute-state
  actions per socket type), `zmq_setsockopt` (`ZMQ_SNDHWM`, `ZMQ_CONFLATE`); libzmq GitHub
  releases.
- READMEs and docs.rs: `zmq` 0.10.0 (`Socket` auto traits), `zeromq` 0.7.0, `tmq` 0.5.0,
  `lapin` 4.13.0 (crate page, `Channel`), `amqprs` 2.1.5, `async-nats` 0.53.0 (crate page,
  `ConnectOptions`, `Client`), `fe2o3-amqp` 0.18.4.
- rabbitmq.com (4.4): "Consumer Acknowledgements and Publisher Confirms", "Consumer
  Prefetch", "Quorum Queues", "Streams and Superstreams"; release information.
- docs.nats.io: "Core NATS", "JetStream", "Streams".
- flink.apache.org (home, "Applications"), Flink Kafka connector documentation;
  airflow.apache.org ("What is Airflow?", Kubernetes provider operators).
- crates.io API and repository commit feeds for versions, dates and activity.
