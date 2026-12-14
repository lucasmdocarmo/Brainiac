# Kafka from Rust: rdkafka and rskafka

How the Rust Kafka clients work underneath, which settings decide latency, durability and
ordering, and how to consume without losing or duplicating work. Checked on 2026-11-30
against: docs.rs rdkafka 0.40.0 (2026-11-21) and its README and source; librdkafka 2.16.0,
the version that rdkafka-sys 4.11.1+2.16.0 builds, through its `CONFIGURATION.md` and
`INTRODUCTION.md` at tag v2.16.0; the Apache Kafka 4.4 documentation (design, producer
configuration), Kafka 4.4.0 being the current release (2026-10-22); and the rskafka 0.6.0
README. No code here is compiled: neither crate is on the Rust Playground, and rdkafka
needs librdkafka built from C sources. Every name used was checked on docs.rs. Re-checked on
2026-12-07: every default in the tables below against `CONFIGURATION.md` at v2.16.0 (still
the latest librdkafka release; rdkafka-sys 4.11.1+2.16.0 of 2026-11-29 builds it), the
rdkafka 0.40.0 pages, and the Kafka 4.4 design page.

## 1. rdkafka is librdkafka

`rdkafka` is a safe Rust layer over the C library librdkafka. By default it compiles the
bundled librdkafka sources and links them statically; features select CMake for that build
(`cmake-build`, which its README encourages), linking the system library instead
(`dynamic-linking`), and optional dependencies (`ssl`, `gssapi`, `zstd-pkg-config`,
`curl`). Building therefore needs a C toolchain, `make` and the optional system libraries:
a build-system decision for the repository.

What that means at run time, from librdkafka's `INTRODUCTION.md`:

- **librdkafka is multi-threaded.** It runs internal threads of its own; the API is
  thread-safe; results come back through a poll-based interface (delivery reports, errors,
  statistics, throttle events are served by `rd_kafka_poll` and functions that serve
  queues).
- **Callbacks run on the thread that polls.** A slow delivery callback delays everything
  else that poll serves. `log_cb` and a custom partitioner may be called from any thread.

The Rust types map onto that model (rdkafka `producer` and `consumer` module docs):

| Type | Who polls | What a call costs the caller |
|---|---|---|
| `BaseProducer` | You must call `poll` regularly; otherwise the queue fills and `send` returns `QueueFull` | `send` enqueues and returns at once, or returns the record with the error |
| `ThreadedProducer` | A dedicated thread polls | Same `send` |
| `FutureProducer` | An internal thread polls; cheap to clone | A future per message; `send` retries for up to `queue_timeout` while the queue is full (`Timeout::After(Duration::ZERO)` never waits); `send_result` fails at once instead |
| `BaseConsumer` | `poll(timeout)`; zero `Duration` does not block | Returns `BorrowedMessage<'_>` |
| `StreamConsumer` | Extracting from `stream()` or `recv()` polls | `recv` is documented as cancellation safe |

Per message, on the calling thread (rdkafka 0.40.0 source, `base_producer.rs`): `send`
builds a `CString` from the topic name, an allocation, and calls `rd_kafka_producev` with
`RD_KAFKA_MSG_F_COPY`, so librdkafka copies the key and payload into its own memory before
`send` returns. A failed `FutureProducer` delivery returns "a copy of the original message".
On the consumer side `BorrowedMessage` is zero-copy: it points into librdkafka's buffer and
is "removed from the consumer buffer once" dropped. Holding many of them fills the
consumer's memory and stalls it; `detach()` makes an owned copy and "requires memory
allocation".

The consequence for a latency-critical thread is in `off-the-hot-thread.md`: it does not
call `send`. It writes a fixed-size record; a producer thread encodes and sends.

## 2. Producer settings

Defaults from librdkafka 2.16.0 `CONFIGURATION.md`, and for comparison the Java client in
Kafka 4.4 where it was checked. The Java defaults matter when Rust and Java producers share
topics.

| Property | librdkafka 2.16.0 default | Java client, Kafka 4.4 | What it controls |
|---|---|---|---|
| `linger.ms` (alias `queue.buffering.max.ms`) | 5 | 5 (changed from 0 in Kafka 4.0) | How long to wait for more messages before building a batch |
| `batch.num.messages` | 10 000 | (no equivalent) | Maximum messages in one MessageSet |
| `batch.size` | 1 000 000 bytes | 16 384 bytes | librdkafka: maximum MessageSet size including framing. Java: the per-partition batch buffer. Same name, different meaning |
| `compression.codec` (alias `compression.type`) | `none`; also `gzip`, `snappy`, `lz4`, `zstd` | | Applied per batch: larger batches compress better |
| `acks` (alias `request.required.acks`) | `-1` (all in-sync replicas) | `all` | `0`: no response; `1`: leader only; `all`: committed to the ISR, and fails if fewer than `min.insync.replicas` are in it |
| `enable.idempotence` | `false` | `true` when no conflicting setting | Exactly-once writes per partition, in order |
| `max.in.flight.requests.per.connection` | 1 000 000 | | Set to 5 automatically with idempotence |
| `retries` (alias `message.send.max.retries`) | 2 147 483 647 | | "retrying may cause reordering unless `enable.idempotence` is set" |
| `message.timeout.ms` (alias `delivery.timeout.ms`) | 300 000 | | Total local time for delivery, retries included |
| `queue.buffering.max.messages` | 100 000 | | Producer queue limit in messages (0 disables it) |
| `queue.buffering.max.kbytes` | 1 048 576 | | Producer queue limit in KiB; takes priority over the message limit |
| `socket.nagle.disable` | `true` | | `TCP_NODELAY` on broker sockets |
| `partitioner` | `consistent_random` (CRC32 of the key) | | `murmur2_random` is "functionally equivalent to the default partitioner in the Java Producer" (librdkafka) |

Three consequences:

- **The same key lands on different partitions** from a librdkafka producer and a Java
  producer unless the Rust side sets `partitioner=murmur2_random`. Per-key ordering across
  mixed producers depends on it.
- **Idempotence is off by default in librdkafka** and on by default in the Java client. With
  `enable.idempotence=true` librdkafka sets `max.in.flight.requests.per.connection=5`,
  `retries=INT32_MAX`, `acks=all` and `queuing.strategy=fifo` itself, and refuses to create
  the producer if you set an incompatible value explicitly (for example `acks=1`). Its
  guarantees are a single write per message and ordering; it "does NOT cover the
  exactly-once consumer case".
- **Durability and latency are one setting.** `acks=all` waits for the in-sync replicas;
  the Kafka design documentation says waiting for the commit "can take on the order of 10
  ms". `acks=1` loses acknowledged messages if the leader fails before followers copy them
  (producer configuration docs). Decide per topic and write the decision down.

### Latency against throughput

From librdkafka's "Performance" section:

- `linger.ms` is the property that page names first and calls the most important for
  performance tuning. For low latency, set it "to the maximum permitted producer-side
  latency"; "0 or 0.1" sends as
  soon as possible, at the price of smaller batches and more per-message overhead on
  producer, broker and consumer.
- Under high load the opposite can hold: "For higher throughput applications, latency will
  typically be lower using a higher `linger.ms` due to larger batches", because fewer,
  larger requests load the broker less. 5 ms is its "good general purpose setting"; at
  least 50 ms for maximum throughput.

So `linger.ms=0` is not automatically the low-latency choice: measure the tail at the
production message rate.

### Seeing where producer latency goes

Enable statistics (`statistics.interval.ms`, granularity 1 000 ms, off by default) and
receive them in rdkafka through `ClientContext::stats` (parsed) or `stats_raw`. librdkafka
documents the fields that split latency:

| Statistic | Time from | to | High values point to |
|---|---|---|---|
| `brokers[].int_latency` | `produce()` | the message being in a request | CPU contention in the producer |
| `brokers[].outbuf_latency` | request enqueued | written to the socket | CPU contention or network congestion |
| `brokers[].rtt` | written to the socket | response received | broker load or network |
| `brokers[].throttle` | | | broker quotas |
| `topics[].batchsize`, `batchcnt` | | | batches too small: raise `linger.ms` |

End to end, librdkafka recommends synchronised clocks and the message's `CreateTime`
timestamp read on the consumer.

## 3. Consumers

**Delivery semantics** (Kafka design documentation, "Message Delivery Semantics"): store the
position before processing and a crash loses messages (at-most-once); process before storing
and a crash repeats them (at-least-once, Kafka's default); exactly-once is available for
Kafka-to-Kafka processing with a transactional producer that commits the consumer's offsets
in the same transaction, read by consumers with `isolation.level=read_committed`. Writing to
another system exactly once "requires cooperation with such systems": store the offset in
the same transaction as the output, or make the write idempotent by key.

**At-least-once with librdkafka**, as its `INTRODUCTION.md` describes it: automatic commits
run in a background thread and may commit an offset before your processing finished. Set
`enable.auto.offset.store=false`, store each offset after the message is processed
(`Consumer::store_offset_from_message` in rdkafka), and leave `enable.auto.commit=true` so
stored offsets are committed every `auto.commit.interval.ms` (default 5 000). Only offsets
greater than the last committed one are committed.

**Settings that bite** (librdkafka 2.16.0 defaults):

| Property | Default | Note |
|---|---|---|
| `max.poll.interval.ms` | 300 000 | Not polling for this long makes the consumer leave the group and triggers a rebalance. Slow processing belongs on another thread, with offsets stored when it finishes |
| `session.timeout.ms` | 45 000 | Classic protocol failure detection |
| `isolation.level` | `read_committed` | The Kafka design page calls `read_uncommitted` the default of its (Java) consumer; librdkafka's default differs |
| `fetch.wait.max.ms` | 500 | How long the broker may wait to fill `fetch.min.bytes` (default 1) |
| `queued.min.messages` / `queued.max.messages.kbytes` | 100 000 / 65 536 | Local prefetch queue |
| `fetch.queue.backoff.ms` | 1 000 | The documentation warns it "may need to be decreased" when the queue thresholds are set low and you see "long (~1s) delays" |
| `check.crcs` | `false` | CRC check of consumed messages, at "slightly increased CPU usage" |
| `auto.offset.reset` | `largest` | `error` makes a missing committed offset visible instead of silently skipping or replaying |

**Rebalancing.** With the classic protocol, `partition.assignment.strategy` defaults to
`range,roundrobin`; `cooperative-sticky` moves only the partitions that must move, and
cooperative and eager strategies "must not be mixed" in one group. librdkafka 2.16.0 also
implements the KIP-848 protocol (`group.protocol=consumer`; the default is still `classic`,
documented as changing "in next releases"): assignment is done by the broker
(`group.remote.assignor`), and heartbeat and session timing move to broker configuration.
In rdkafka, `ConsumerContext::pre_rebalance`, `post_rebalance` and `commit_callback` are the
hooks for flushing work and storing offsets around a rebalance.

**Per-partition processing.** `StreamConsumer::split_partition_queue` moves a partition's
newly fetched messages to their own stream (`StreamPartitionQueue`), which can be consumed
on its own task with that partition's order intact. Its documentation recommends
calling it before the first `recv` (messages already buffered still arrive through
`StreamConsumer::recv`) and requires awaiting `StreamConsumer::recv` periodically even when
every partition is split, because that call also serves the consumer's events.

## 4. rskafka

`rskafka` 0.6.0 (2025-03-20; repository active in November 2026) is a pure Rust client
whose README describes "a minimal Kafka implementation for simple workloads that wish to use
Kafka as a distributed write-ahead log". It has "no support for offset tracking, consumer
groups, transactions" and "no built-in buffering, aggregation, linger timeouts"; it gives
independent write streams per partition. The README says it was originally used by InfluxDB
3.0 "but no longer is". Choose it when you want exactly that: explicit per-partition
produce and fetch, offsets managed by your application, no C dependency. Otherwise use
rdkafka.

## 5. Rules

1. **Producers live on their own thread or task**, fed by a bounded queue of fixed-size
   records (`off-the-hot-thread.md`). Never call `send` from a latency-critical thread.
2. **Set `acks`, `enable.idempotence`, `linger.ms`, `compression.codec` and `partitioner`
   explicitly** in code or configuration, with the reason. Defaults differ between clients.
3. **Never ignore a delivery report.** Count failures per topic and treat a timeout
   (`message.timeout.ms`) as a lost message unless idempotence and the application's own
   retry prove otherwise.
4. **Bound the producer queue for your memory**, not the default 1 GiB, and decide what the
   feeding queue does when it is full.
5. **Store offsets after processing.** `enable.auto.offset.store=false`; handlers idempotent
   by key, because at-least-once means duplicates after a crash or rebalance.
6. **Keep the poll loop fast.** Processing longer than `max.poll.interval.ms` evicts the
   consumer; drop `BorrowedMessage`s promptly.
7. **Measure with librdkafka's statistics and end-to-end timestamps**, as histograms, at the
   production rate.

## Sources

- docs.rs rdkafka 0.40.0: crate page, `producer` module, `BaseProducer`, `ThreadedProducer`,
  `FutureProducer`, `consumer::StreamConsumer`, `consumer::BaseConsumer`,
  `message::BorrowedMessage`, `ClientContext`, `ConsumerContext`, `Consumer`; README; source
  `src/producer/base_producer.rs` at tag v0.40.0.
- librdkafka v2.16.0: `CONFIGURATION.md`, `INTRODUCTION.md` ("Performance", "Low latency",
  "Latency measurement", "Idempotent Producer", "Threads and callbacks", "Offset
  management", KIP-848 section).
- Apache Kafka 4.4 documentation: "Design" ("Message Delivery Semantics", "Using
  Transactions"), "Producer Configs" (`linger.ms`, `batch.size`, `acks`,
  `enable.idempotence`); kafka.apache.org downloads page (4.4.0).
- rskafka README (repository `influxdata/rskafka`); crates.io API for versions and dates.
