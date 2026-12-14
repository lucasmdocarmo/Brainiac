# Logging, metrics and traces without slowing the hot path

Telemetry is code that runs on every message. This file covers what it costs, how to keep
that cost off the latency-critical thread, and what each Rust library in common use does
underneath: `tracing` and `tracing-appender`, `log`, `ftlog`, `defmt`, `metrics` and its
Prometheus exporter, the `prometheus` and `prometheus-client` crates, OpenTelemetry with
`tracing-opentelemetry`, and StatsD through `cadence`.

Checked on 2026-11-30 against docs.rs for tracing 0.1.44, tracing-core 0.1.36,
tracing-appender 0.2.5 (documentation and the source of `non_blocking.rs`), log 0.4.35,
ftlog 0.2.18, metrics 0.25.1, metrics-exporter-prometheus 0.19.0 (these two re-checked on
2026-12-07, after their November releases), prometheus 0.14.0,
opentelemetry_sdk 0.33.1 and cadence 1.8.0; the READMEs of ftlog and defmt (the defmt
book); the Prometheus documentation (exposition formats, histograms and summaries); the
OpenTelemetry documentation (sampling); and crates.io. Three Rust programs were built and
run on the Rust Playground (stable 1.100.0, tracing 0.1.44 and tracing-subscriber 0.3.23 as
resolved there) and are clean under Clippy; the assembly comparison is from rustc 1.100.0 on
Compiler Explorer. Examples for crates the Playground does not have are prose, with every
name checked against docs.rs.

## 1. What telemetry costs on a hot path

| Cost | Where it comes from | What to do instead |
|---|---|---|
| Formatting | `format!`, `Display` and `Debug` impls, timestamps rendered as text: CPU time and usually an allocation | Send plain data; format on another thread |
| A system call per line | Writing to stdout, stderr or a file from the hot thread | A queue to a writer thread that batches |
| A lock | Every `Stdout` handle shares one buffer behind a mutex (std documentation); a shared logger or registry behind a `Mutex` | Thread-owned buffers and counters |
| Waiting on a full queue | A blocking send into a bounded channel | `try_send`, drop and count |
| Contended atomics | One counter incremented by every thread: each increment takes the cache line from the others | One counter per thread, summed by the reader |
| Lookups | A metric looked up by name and labels per event; a span with many fields | Register once and keep the handle; fields only where they pay |

The shape that follows, for logs and metrics alike: the hot thread writes plain values into
memory it owns or into a bounded queue it never waits on; another thread formats, aggregates
and exports. Losing a log line under overload is acceptable if it is counted; stalling the
hot thread is not.

## 2. Logging off the hot thread

The hot thread sends fixed-size records (`Copy`, no `String`, a raw timestamp) through a
bounded queue with `try_send`, and counts what does not fit. A logger thread formats and
writes in batches.

```rust
//! Logging from a hot thread without formatting, allocating or blocking there:
//! the hot thread sends small fixed-size records through a bounded queue; a
//! logger thread formats and writes them. A full queue drops and counts.
#![forbid(unsafe_code)]

use std::io::{BufWriter, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{SyncSender, TrySendError, sync_channel};
use std::thread;
use std::time::Instant;

/// Everything the hot path may log: plain data, `Copy`, no `String`.
#[derive(Debug, Clone, Copy)]
enum Event {
    OrderAccepted {
        order_id: u64,
        price_ticks: i64,
        quantity: u32,
    },
    OrderRejected {
        order_id: u64,
        reason: RejectReason,
    },
    GapDetected {
        expected: u64,
        received: u64,
    },
}

#[derive(Debug, Clone, Copy)]
enum RejectReason {
    PriceBand,
    Throttled,
}

#[derive(Debug, Clone, Copy)]
struct Record {
    at: Instant,
    event: Event,
}

/// The hot thread's handle.
struct HotLog {
    queue: SyncSender<Record>,
    dropped: Arc<AtomicU64>,
}

impl HotLog {
    /// Never blocks. A record that does not fit is dropped and counted, and the
    /// count is reported, so the loss itself is visible.
    fn log(&self, event: Event) {
        let record = Record {
            at: Instant::now(),
            event,
        };
        if let Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) =
            self.queue.try_send(record)
        {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }
}

fn format_record<W: Write>(out: &mut W, start: Instant, record: &Record) -> std::io::Result<()> {
    let micros = record.at.saturating_duration_since(start).as_micros();
    match record.event {
        Event::OrderAccepted {
            order_id,
            price_ticks,
            quantity,
        } => writeln!(
            out,
            "{micros:>8}us order accepted id={order_id} price={price_ticks} qty={quantity}"
        ),
        Event::OrderRejected { order_id, reason } => {
            writeln!(
                out,
                "{micros:>8}us order rejected id={order_id} reason={reason:?}"
            )
        }
        Event::GapDetected { expected, received } => {
            writeln!(
                out,
                "{micros:>8}us sequence gap expected={expected} received={received}"
            )
        }
    }
}

fn main() -> std::io::Result<()> {
    const CAPACITY: usize = 1_024;
    let (queue, records) = sync_channel::<Record>(CAPACITY);
    let dropped = Arc::new(AtomicU64::new(0));
    let start = Instant::now();

    let logger = thread::spawn(move || -> std::io::Result<u64> {
        let stdout = std::io::stdout();
        let mut out = BufWriter::new(stdout.lock());
        let mut received = 0;
        for record in records {
            // This demonstration prints only the first five records.
            if received < 5 {
                format_record(&mut out, start, &record)?;
            }
            received += 1;
        }
        out.flush()?;
        Ok(received)
    });

    let log = HotLog {
        queue,
        dropped: Arc::clone(&dropped),
    };
    for i in 0..100_000_u64 {
        let event = match i % 50 {
            0 => Event::OrderRejected {
                order_id: i,
                reason: RejectReason::PriceBand,
            },
            1 => Event::OrderRejected {
                order_id: i,
                reason: RejectReason::Throttled,
            },
            2 => Event::GapDetected {
                expected: i,
                received: i + 3,
            },
            _ => Event::OrderAccepted {
                order_id: i,
                price_ticks: 10_050,
                quantity: 100,
            },
        };
        log.log(event);
    }
    drop(log); // closes the queue; the logger drains what is left and stops

    let received = logger.join().expect("logger thread finished")?;
    let lost = dropped.load(Ordering::Relaxed);
    println!(
        "received={received} dropped={lost} record size={} bytes",
        size_of::<Record>()
    );
    assert_eq!(received + lost, 100_000);
    Ok(())
}
```

One run on the Playground:

```text
      52us order rejected id=0 reason=PriceBand
      52us order rejected id=1 reason=Throttled
      52us sequence gap expected=2 received=5
      53us order accepted id=3 price=10050 qty=100
      53us order accepted id=4 price=10050 qty=100
received=98925 dropped=1075 record size=40 bytes
```

- **No allocation on the hot thread**: a variant of this program with a per-thread counting
  allocator recorded zero allocations on the producing thread over 100 000 `log` calls (std
  1.100). Measured, not documented: keep the assertion in a test.
- **Drops are data.** The hot loop here outruns the logger on purpose; the count of dropped
  records goes into the metrics, so an overloaded logger is visible instead of silent.
- **The lock is held by the logger for its whole life** (`stdout.lock()` inside a
  `BufWriter`). That is efficient, and it means any `println!` on another thread waits until
  the logger ends: in a first version of this example, `main` printed before dropping the
  queue and the program deadlocked. Give the logger its own file, or flush and release the
  lock between batches.
- **A single-producer ring** (`.claude/skills/rust-lock-free-concurrency/references/queues.md`)
  is the faster form of the same hand-off; a std `sync_channel` is the portable baseline.
- **The timestamp is raw** (`Instant`, or TSC ticks: `latency-measurement.md`) and converted
  by the logger.

## 3. `tracing`

`tracing` 0.1.44 (MIT, minimum Rust 1.65) records events and spans; subscribers and layers
(`tracing-subscriber` 0.3.23) decide what happens to them.

**What a disabled event costs.** Each macro call site registers once with the subscribers and
caches their combined interest: never, sometimes or always (`tracing_core::callsite`). After
that, a call site whose interest is "never" is a check of the cached value. On top of that,
the crate features `max_level_*` and `release_max_level_*` set `STATIC_MAX_LEVEL`, and call
sites above it are not present in the binary at all (`tracing::level_filters`). The `log`
records that `tracing` can also emit are controlled by the `log` crate's own features.

```rust
//! `tracing` on a path that must stay cheap: a level filter fixed at start-up,
//! spans at batch level, and work for a message done only when it is enabled.
#![forbid(unsafe_code)]

use std::sync::atomic::{AtomicU32, Ordering};
use tracing::{Level, debug, info, info_span, instrument};
use tracing_subscriber::filter::LevelFilter;

/// Counts how often a field value was computed.
static FIELD_EVALUATIONS: AtomicU32 = AtomicU32::new(0);

fn costly_field(legs: &[u32]) -> u32 {
    FIELD_EVALUATIONS.fetch_add(1, Ordering::Relaxed);
    legs.iter().copied().max().unwrap_or(0)
}

/// One span per batch, not per order: every span is work for every layer.
#[instrument(level = "info", skip_all, fields(batch = batch_id, orders = legs_per_order.len()))]
fn process_batch(batch_id: u64, legs_per_order: &[Vec<u32>]) -> u64 {
    let mut filled = 0;
    for legs in legs_per_order {
        filled += u64::from(legs.iter().sum::<u32>());
        // DEBUG is disabled below, so this field expression is not evaluated.
        debug!(largest_leg = costly_field(legs), "order processed");
        // Work done *before* a macro runs regardless of the level; guard it.
        if tracing::enabled!(Level::DEBUG) {
            let summary = format!("{legs:?}");
            debug!(%summary, "order legs");
        }
    }
    info!(filled, "batch done");
    filled
}

fn main() {
    tracing_subscriber::fmt()
        .with_max_level(LevelFilter::INFO)
        .with_ansi(false)
        .with_target(false)
        .without_time()
        .init();

    let orders = vec![vec![1, 2, 3]; 3];
    let total = info_span!("session", venue = "test").in_scope(|| process_batch(7, &orders));
    assert_eq!(total, 18);
    assert_eq!(FIELD_EVALUATIONS.load(Ordering::Relaxed), 0);
    println!(
        "disabled debug fields evaluated: {}",
        FIELD_EVALUATIONS.load(Ordering::Relaxed)
    );
}
```

Output:

```text
 INFO session{venue="test"}:process_batch{batch=7 orders=3}: batch done filled=18
disabled debug fields evaluated: 0
```

- **`#[instrument]` records every argument by default**, with `Debug` for types that are not
  `tracing` values (its documentation). On a hot function that formats every argument on
  every call; `skip_all` plus the `fields` you need is the controlled form.
- **The field expression of a disabled event was not evaluated** in this run (tracing
  0.1.44). Work done before the macro, such as the `format!` above, runs whatever the level:
  guard it with `tracing::enabled!`.
- **Formatting happens on the thread that emits the event.** Subscribers and layers are
  called synchronously by the macro; the `fmt` layer hands its writer an already formatted
  line (the `tracing-appender` source below copies that line into a `Vec` in `write`). A
  non-blocking writer moves only the write.
- **Libraries** should leave the static level features to the application: the `log` crate's
  documentation says these features are global and cannot be changed once set.

### `tracing-appender`'s non-blocking writer (0.2.5)

From its documentation and source (`non_blocking.rs`):

- `tracing_appender::non_blocking(writer)` returns a `NonBlocking` writer and a
  `WorkerGuard`, and starts a worker thread that performs the writes.
- The queue is a bounded crossbeam channel of `DEFAULT_BUFFERED_LINES_LIMIT` = 128 000 lines.
- **Lossy by default.** Each write copies the formatted line into a new `Vec<u8>` and
  `try_send`s it; when the queue is full the line is dropped and an error counter is
  incremented (`NonBlocking::error_counter().dropped_lines()`: export it).
  `NonBlockingBuilder::lossy(false)` makes the writer block instead, which puts the hot
  thread back at the mercy of the disk.
- **So the calling thread still formats and allocates** (one `Vec` per line): fine for an
  application thread, not zero-cost for a hot one.
- **The guard flushes on drop**, with time limits in the source: 100 ms to hand the shutdown
  message to the worker, then up to 1 s for the worker to finish. Bind it to a named variable
  in `main` (`let _guard = ...`, not `let _ = ...`, which drops it at once). With
  `panic = "abort"` or `std::process::exit` the guard never drops and queued lines are lost.

## 4. `log`, `ftlog` and `defmt`

- **`log` 0.4.35** is the facade most crates use. With no logger installed the documentation
  puts the overhead at "an integer load, comparison and jump"; `max_level_*` and
  `release_max_level_*` features remove call sites from the binary (applications only, as
  above). The cost of an enabled call is the logger's: choose a logger whose write path is
  asynchronous, or route `log` records into `tracing` and its writer.
- **`ftlog` 0.2.18** (2026-08-18, MIT or Apache-2.0) is a `log` backend that sends messages to
  a dedicated logger thread, "computing as little as possible" in the calling thread. Its
  default channel is `bounded(100_000, false)`: when full, messages are discarded; `true`
  blocks the caller instead; `unbounded()` exists and its documentation warns about memory.
  `limit=N` writes at most one message per call site every N milliseconds and reports how
  many it discarded. The guard it returns flushes when dropped. Its README compares nanoseconds
  per call against `env_logger` on an Apple M1 Pro and an AMD EPYC 7T83 with Rust
  1.67.0-nightly, without describing thread counts or method; where formatting happens is not
  documented. Measure it in your process.
- **`defmt` 1.2.0** is for microcontrollers: format strings are interned at compile time, the
  device sends indices and raw values, and the host formats them using the ELF file
  (`probe-rs`, `defmt-print`). Transports: `defmt-rtt`, `defmt-itm`, `defmt-semihosting`. Its
  book notes the idea could apply to larger machines, which is the same deferred formatting
  as section 2.

## 5. Metrics

### Counters and histograms a hot thread can afford

```rust
//! Hot-path metrics without locks, system calls or allocation: each hot thread
//! owns its counters and latency buckets; an exporter thread reads them and
//! renders the Prometheus text format.
#![forbid(unsafe_code)]

use std::fmt::Write as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

/// Upper bounds of the latency buckets, in microseconds.
const BOUNDS_US: [u64; 5] = [5, 10, 25, 50, 100];

/// One hot thread's metrics, on cache lines of their own (128 bytes: the
/// adjacent-line pair that x86-64 prefetchers fetch together).
#[repr(align(128))]
#[derive(Default)]
struct ThreadMetrics {
    orders: AtomicU64,
    /// Count per bucket, not cumulative; the last slot is "above every bound".
    buckets: [AtomicU64; BOUNDS_US.len() + 1],
    latency_sum_us: AtomicU64,
}

impl ThreadMetrics {
    /// Exactly one thread writes each `ThreadMetrics`, so an increment is a
    /// relaxed load and a relaxed store: no locked read-modify-write.
    fn add(counter: &AtomicU64, by: u64) {
        counter.store(
            counter.load(Ordering::Relaxed).wrapping_add(by),
            Ordering::Relaxed,
        );
    }

    fn order_done(&self, latency_us: u64) {
        let slot = BOUNDS_US
            .iter()
            .position(|&bound| latency_us <= bound)
            .unwrap_or(BOUNDS_US.len());
        Self::add(&self.orders, 1);
        Self::add(&self.buckets[slot], 1);
        Self::add(&self.latency_sum_us, latency_us);
    }
}

/// Renders every thread's metrics. Each value is read separately, so the
/// buckets and the sum may be from slightly different instants; `_count` is
/// computed from the buckets read, so it always equals the `+Inf` bucket.
// Writing to a `String` cannot fail, so the `fmt::Result`s below are discarded.
fn render(all: &[ThreadMetrics], out: &mut String) {
    out.clear();
    out.push_str("# TYPE orders_total counter\n");
    for (thread, m) in all.iter().enumerate() {
        let _ = writeln!(
            out,
            "orders_total{{thread=\"{thread}\"}} {}",
            m.orders.load(Ordering::Relaxed)
        );
    }
    out.push_str("# TYPE order_latency_microseconds histogram\n");
    for (thread, m) in all.iter().enumerate() {
        let mut cumulative = 0;
        for (slot, bucket) in m.buckets.iter().enumerate() {
            cumulative += bucket.load(Ordering::Relaxed);
            let _ = match BOUNDS_US.get(slot) {
                Some(bound) => writeln!(
                    out,
                    "order_latency_microseconds_bucket{{thread=\"{thread}\",le=\"{bound}\"}} {cumulative}"
                ),
                None => writeln!(
                    out,
                    "order_latency_microseconds_bucket{{thread=\"{thread}\",le=\"+Inf\"}} {cumulative}"
                ),
            };
        }
        let sum = m.latency_sum_us.load(Ordering::Relaxed);
        let _ = writeln!(
            out,
            "order_latency_microseconds_sum{{thread=\"{thread}\"}} {sum}"
        );
        let _ = writeln!(
            out,
            "order_latency_microseconds_count{{thread=\"{thread}\"}} {cumulative}"
        );
    }
}

fn main() {
    const HOT_THREADS: usize = 2;
    const ORDERS: u64 = 200_000;
    let metrics: Arc<[ThreadMetrics]> =
        (0..HOT_THREADS).map(|_| ThreadMetrics::default()).collect();
    let stop = Arc::new(AtomicBool::new(false));

    let exporter = {
        let (metrics, stop) = (Arc::clone(&metrics), Arc::clone(&stop));
        thread::spawn(move || {
            let mut page = String::with_capacity(4096); // reused for every scrape
            let mut scrapes = 0;
            while !stop.load(Ordering::Acquire) {
                render(&metrics, &mut page);
                scrapes += 1;
                thread::sleep(Duration::from_millis(5)); // a real exporter serves HTTP here
            }
            render(&metrics, &mut page); // final values, after the hot threads stopped
            (page, scrapes)
        })
    };

    let hot: Vec<_> = (0..HOT_THREADS)
        .map(|index| {
            let metrics = Arc::clone(&metrics);
            thread::spawn(move || {
                let mine = &metrics[index];
                for i in 0..ORDERS {
                    let salt = u64::try_from(index).expect("small index");
                    let latency_us = 3 + (i * 7 + salt) % 120; // stand-in for a measurement
                    mine.order_done(latency_us);
                }
            })
        })
        .collect();
    for handle in hot {
        handle.join().expect("hot thread finished");
    }
    stop.store(true, Ordering::Release);
    let (page, scrapes) = exporter.join().expect("exporter finished");

    print!("{page}");
    println!("# {scrapes} scrapes while the hot threads ran");
    assert!(page.contains(&format!("orders_total{{thread=\"1\"}} {ORDERS}")));
    assert!(page.contains(&format!(
        "order_latency_microseconds_count{{thread=\"0\"}} {ORDERS}"
    )));
}
```

The first lines of its output:

```text
# TYPE orders_total counter
orders_total{thread="0"} 200000
orders_total{thread="1"} 200000
# TYPE order_latency_microseconds histogram
order_latency_microseconds_bucket{thread="0",le="5"} 4999
order_latency_microseconds_bucket{thread="0",le="10"} 13334
```

- **Single writer, no locked instruction.** rustc 1.100.0 at `-C opt-level=3` compiles
  `fetch_add(1, Relaxed)` to `lock inc qword ptr [rdi]` on x86-64 and to a call to the
  outlined helper `__aarch64_ldadd8_relax` on the default AArch64 target, while the
  load-and-store increment is a plain `inc qword ptr [rdi]`, or `ldr`, `add`, `str`. This is
  correct only while exactly one thread writes the counter; the reader still sees each
  counter's values in modification order, because all accesses are atomic. The cost of a
  locked instruction is in `.claude/skills/advanced-rust-engineering/references/low-latency-and-tail.md`.
- **Separate cache lines per writer**, so that the hot threads do not take lines from each
  other; the alignment choice is explained in
  `.claude/skills/rust-lock-free-concurrency/references/false-sharing.md`.
- **The text format** follows the Prometheus exposition rules: a `TYPE` line before the
  first sample of a metric; histogram buckets named `_bucket` with an `le` label, in
  increasing order of `le`; a required `le="+Inf"` bucket equal to `_count`; and `_sum`.
- **Fixed buckets** are cheap and aggregate across threads and instances, but their
  resolution is the bucket width. For precise percentiles in-process, use the HDR recorder of
  `latency-measurement.md` and export its percentiles or buckets from the reporter thread.

### The `metrics` facade and its Prometheus exporter

- **`metrics` 0.25.1**: `counter!`, `gauge!` and `histogram!` register and return a handle
  (`Counter`, `Gauge`, `Histogram`); histograms take `f64` values. Without an installed
  recorder the macros use a no-op one, documented as an atomic load and a comparison. Keys
  and labels use clone-on-write strings, which avoid allocation for static strings. Call the
  macro once, keep the handle, and verify with the counting allocator that the call you make
  per event does not allocate with the recorder you install.
- **`metrics-exporter-prometheus` 0.19.0**: histograms are exported as **summaries** by
  default, with the quantiles 0, 0.5, 0.9, 0.95, 0.99, 0.999 and 1 over a rolling window of
  three buckets of 20 seconds; `set_buckets` or `set_buckets_for_metric` export true
  histograms instead. Histogram data must be drained by the upkeep task, which `install`
  starts and `install_recorder` leaves to the caller (`run_upkeep`), or memory grows. The
  HTTP listener defaults to `0.0.0.0:9000`, every interface: choose the address on purpose.
  When `install` is called outside a Tokio runtime, the exporter starts a thread with a
  single-threaded Tokio runtime.
- **Summaries cannot be aggregated** across instances (Prometheus documentation,
  "Histograms and summaries"); histograms can, and the documentation recommends native
  histograms where available. A p99 per instance is not a p99 of the service.

### `prometheus` and `prometheus-client`

- **`prometheus` 0.14.0** (TiKV project, Apache-2.0, last release 2025-03-27): the
  `prometheus::local` module has unsynchronised metrics for a single thread
  (`LocalIntCounter`, `LocalHistogram`) that accumulate locally and are flushed into the
  shared metric: the crate's own form of the per-thread pattern above.
- **`prometheus-client` 0.26.0** (2026-11-11, Apache-2.0 or MIT) is maintained under the
  Prometheus organisation and implements the OpenMetrics format.

## 6. Traces: OpenTelemetry and `tracing-opentelemetry`

Versions: `opentelemetry`, `opentelemetry_sdk` and `opentelemetry-otlp` 0.33.1 (2026-10-09,
Apache-2.0, minimum Rust 1.75), `tracing-opentelemetry` 0.34.0 (bridges `tracing` spans into
OpenTelemetry). Under Cargo's SemVer rules a 0.x minor release may break the API: pin the
versions together and read the changelogs on every upgrade.

The batch span processor (`opentelemetry_sdk` 0.33.1):

| Setting | Default | Environment variable | Note |
|---|---|---|---|
| Queue size | 2048 spans | `OTEL_BSP_MAX_QUEUE_SIZE` | When the queue is full, spans are dropped |
| Scheduled delay | 5000 ms | `OTEL_BSP_SCHEDULE_DELAY` | |
| Batch size | 512 spans | `OTEL_BSP_MAX_EXPORT_BATCH_SIZE` | |
| Export timeout | 30 000 ms | `OTEL_BSP_EXPORT_TIMEOUT` | Behind the experimental async-runtime feature |

- It exports from a **dedicated background thread**, so the application thread only hands
  the finished span over. Programmatic settings override the environment.
- **Shutdown** exports what is buffered; call it before exit. On a Tokio current-thread
  runtime, a blocking `shutdown()` on the main thread can deadlock: call it from another
  thread or `spawn_blocking`. The `grpc-tonic` exporter needs the provider created inside a
  Tokio runtime.
- **Sampling.** The SDK samplers decide when a span starts (head sampling): `AlwaysOn`,
  `AlwaysOff`, `TraceIdRatioBased(f)`, `ParentBased(...)`, and `JaegerRemote` behind a
  feature. Tail sampling, deciding after seeing a whole trace, is done outside the process,
  for example by the OpenTelemetry Collector's tail sampling processor (contrib); the
  OpenTelemetry documentation notes that a tail sampler must be a stateful system able to
  hold a large amount of data.
- **On a hot path**: a span per message is work and memory for every layer and exporter.
  Trace at the request or batch level, sample at the head with a ratio, keep the hot
  thread's own timing in the HDR recorder, and attach exemplars or IDs to the slow cases
  only. Measure the cost of the tracing layer with the latency test, enabled against
  disabled.

## 7. StatsD and DogStatsD: `cadence`

`cadence` 1.8.0 (Apache-2.0 or MIT) is a StatsD client with Datadog's extensions (tags,
distributions; value packing needs certain Datadog agent versions, per its documentation).
Sinks decide how metrics leave the process:

| Sink | Behaviour | Hot-path fit |
|---|---|---|
| `UdpMetricSink` | One UDP send per metric | A system call per metric on the calling thread |
| `BufferedUdpMetricSink` | Batches into a buffer, sends when full | Fewer system calls; metrics wait until the buffer fills |
| `QueuingMetricSink` | Wraps another sink; a background thread emits | **Unbounded by default**, which can grow until memory runs out; `with_capacity` bounds it, and a full queue makes the emit fail |
| `UnixMetricSink`, `BufferedUnixMetricSink` | Unix datagram socket to a local agent | Same trade-offs as UDP |
| `NopMetricSink`, `SpyMetricSink` | Discard; send to a channel for tests | |

For a hot thread: a bounded `QueuingMetricSink` around a buffered sink, `try_send` style
error handling (`StatsdClient::with_error_handler` for the rest), and a counter of failed
emits. Better still, aggregate in-process as in section 5 and emit once per interval.

## 8. Back ends, in outline

Prometheus scrapes metrics over HTTP; Grafana draws dashboards over Prometheus and other
stores, among them Grafana's own Loki (log aggregation) and Tempo (distributed tracing
back end); the Elastic stack indexes logs; Datadog and Dynatrace are commercial APM
services. None of them is part of the hot path if the process
follows sections 2 and 5: what the process controls is how much it emits, how often, and on
which thread. Check each back end's own documentation for the ingestion protocol it expects
(Prometheus text or OpenMetrics, OTLP, StatsD) before choosing the client crate.

## Sources

- docs.rs: tracing 0.1.44 (`level_filters`, `attr.instrument`), tracing-core 0.1.36
  (`callsite`), tracing-appender 0.2.5 (`non_blocking`, and `src/non_blocking.rs`:
  `DEFAULT_BUFFERED_LINES_LIMIT`, lossy default, `to_vec` per write, `WorkerGuard::drop`
  timeouts), log 0.4.35 (crate page), ftlog 0.2.18, metrics 0.25.1,
  metrics-exporter-prometheus 0.19.0 (crate page and `PrometheusBuilder`), prometheus 0.14.0
  (`local`), opentelemetry_sdk 0.33.1 (`BatchSpanProcessor`, `BatchConfigBuilder`,
  `Sampler`), cadence 1.8.0.
- READMEs: nonconvextech/ftlog; the defmt book, "Introduction" (defmt.ferrous-systems.com).
- prometheus.io: "Exposition formats" (text format 0.0.4), "Histograms and summaries".
- opentelemetry.io: "Sampling".
- doc.rust-lang.org: `std::io::Stdout` (shared buffer behind a mutex), as cited by
  `.claude/rules/rust/hot-path.md`.
- Compiler Explorer, rustc 1.100.0, `--edition=2024 -C opt-level=3`, targets
  `x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu`.
- crates.io API for versions, dates, licences and minimum Rust versions.
