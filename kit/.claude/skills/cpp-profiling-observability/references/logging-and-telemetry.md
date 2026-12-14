# Logging, metrics and tracing that a hot path can afford

How to get information out of a latency-critical thread without that thread formatting, allocating,
locking or entering the kernel. Covers the logging libraries (Quill, NanoLog, spdlog, {fmt}), binary
logging with deferred formatting, metrics with atomics exported by another thread, OpenTelemetry C++,
prometheus-cpp, StatsD, and the back ends in outline. Versions and maintenance state are as found on
2026-11-27; the statements about what each library allocates or blocks on come from its source or
documentation at the version named. Six programs were compiled and run; two fragments could not be
and say so.

## 1. What telemetry costs a hot path

| Cost | Where it comes from | How to avoid it on the critical thread |
|---|---|---|
| formatting | turning integers and doubles into text, parsing the format string | pass the raw arguments; format on another thread or offline |
| allocation | building a `std::string`, a growing buffer, a span or attribute object | fixed-size records, preallocated queues |
| a lock | a mutex-protected queue or sink shared by threads | one single-producer queue per thread |
| a system call | `write`, `send`, a futex wake of the consumer, `clock_gettime` outside the vDSO | the consumer polls; I/O only on the consumer thread; a timestamp from the TSC |
| a page fault | first touch of a queue page or a newly grown buffer | allocate and touch the queue at start-up |
| cache traffic | counters or queue indices shared between cores | per-thread counters, indices on separate cache lines |
| an unbounded wait | back-pressure when the consumer is slow | drop and count, never block the hot thread |

The last row is a decision, not a detail. A logger or exporter that cannot keep up has two choices:
block the producer or lose data. A latency-critical thread must take "lose data, and say how much".
A thread whose records are an audit trail must take "block", and then it is not latency-critical.
Decide per thread and write it down.

Rules that follow:

- **Never log from the critical thread through a synchronous sink.** `printf`, `std::cout`,
  `std::ofstream` and a synchronous logger all end in a `write` on the calling thread.
- **Check the level before evaluating arguments.** Logging macros do this; a function that takes
  an already-built string does not.
- **Log events, not iterations.** State changes, errors, a sampled subset. One line per message at
  a million messages a second is a storage problem whatever the logger costs.
- **Rate-limit error paths.** A failure that repeats per message turns the cold path into the hot
  path and fills the queue. Count every occurrence, log the first and then one per interval.
- **Measure the logger in place**: the latency distribution of the hot path with logging on and
  off (`references/latency-measurement.md`), and the logger's own counter of dropped records.

## 2. Logging libraries

| Library | Version, date, licence | State | Where formatting happens | Queue between caller and writer | When the queue is full |
|---|---|---|---|---|---|
| Quill | 13.1.0, 2026-10-17, MIT | active | backend thread | one queue per logging thread; default unbounded, initial 128 KiB | configurable: `UnboundedBlocking` (default), `UnboundedDropping`, `BoundedBlocking`, `BoundedDropping` |
| spdlog (async mode) | 1.17.0, 2026-01-04, MIT | active | calling thread (into a buffer that is then queued) | one mutex-protected queue shared by all async loggers, sized by `init_thread_pool` | `block` (default), `overrun_oldest`, `discard_new` |
| NanoLog | no versioned release since the 2020 tag; last commit 2020-12-22 | inactive | offline, by a separate decoder | per-thread staging buffers, compacted binary output | see its paper; not examined |
| {fmt} | 12.2.1, 2026-11-07, MIT | active | wherever you call it | none: a formatting library, not a logger | not applicable |

Sources for the table: Quill's `FrontendOptions.h` and `BackendOptions.h` at v13.1.0; spdlog's
`logger.h`, `async_logger.h`, `details/thread_pool.h` and `details/mpmc_blocking_q.h` at v1.17.0;
the NanoLog README and repository history; the {fmt} repository.

### Quill

Quill is designed for this use: the logging thread copies the arguments into its own
single-producer queue, and a backend thread formats and writes. What its headers document at 13.1:

- The frontend is configured by a traits type. `queue_type` chooses between the four policies in
  the table; `initial_queue_capacity` is 128 KiB by default; an unbounded queue *reallocates* up to
  `unbounded_queue_max_capacity` (2 GiB), which is an allocation on the logging thread at an
  unpredictable moment; `huge_pages_policy` can back the queues with huge pages on Linux.
- The frontend options are meant to be one application-wide choice; mixing differently
  parameterised frontends is "not a supported configuration".
- The backend thread sleeps `sleep_duration` (100 µs by default) when idle; set it to zero to spin
  (optionally yielding), and pin it with `cpu_affinity` away from the critical cores. It checks
  timestamp ordering across queues with a short grace period and flushes sinks at an interval.
- The macro API (`LOG_INFO(logger, "...", args...)`) is the lowest-latency path according to the
  README; a macro-free API exists.

```cpp
// C++20, Quill 13.1 (header-only)
#include "quill/Backend.h"
#include "quill/Frontend.h"
#include "quill/LogMacros.h"
#include "quill/Logger.h"
#include "quill/sinks/FileSink.h"

#include <chrono>
#include <cstddef>
#include <cstdint>
#include <string_view>
#include <utility>

// One application-wide choice. A bounded queue never reallocates on the logging thread; when
// it is full the message is dropped and the backend reports how many were lost.
struct HotPathFrontendOptions : quill::FrontendOptions
{
    static constexpr quill::QueueType queue_type = quill::QueueType::BoundedDropping;
    static constexpr std::size_t initial_queue_capacity = 256U * 1024U;
};
using HotFrontend = quill::FrontendImpl<HotPathFrontendOptions>;
using HotLogger = quill::LoggerImpl<HotPathFrontendOptions>;

int main()
{
    quill::BackendOptions backend_options;
    backend_options.thread_name = "log-backend";
    backend_options.sleep_duration = std::chrono::microseconds{100};
    quill::Backend::start(backend_options);

    auto sink = HotFrontend::create_or_get_sink<quill::FileSink>("orders.log");
    HotLogger* logger = HotFrontend::create_or_get_logger("orders", std::move(sink));

    // Start-up, on the thread that will log: create this thread's queue now, so the first log
    // statement of the hot path does not pay for it.
    HotFrontend::preallocate();

    const std::uint64_t order_id = 42;
    const double price = 101.25;
    const std::string_view symbol = "ABCD";
    // Hot path: the arguments are copied into the thread's queue; formatting and the file write
    // happen on the backend thread.
    LOG_INFO(logger, "order {} {} at {}", order_id, symbol, price);

    logger->flush_log(); // blocks until the backend has written everything queued so far
    quill::Backend::stop();
}
```

Compiled without warnings on Clang 23.1 (`-std=c++20 -O2 -Wall -Wextra -Wpedantic -Werror`) and on
GCC 16.2 against Quill 13.1.0 on Compiler Explorer, and run on both. On GCC the build with `-O2`
exceeded the service's time limit and `-O1` was used; the final revision (2026-11-30) re-ran it with
`-O1` on Clang and `-O0` on GCC, because both `-O2` builds then exceeded the limit. The library is
header-only and template-heavy, which is itself a cost (build time) to weigh.

For a critical thread use a bounded dropping queue sized from the worst burst between two backend
wake-ups, call `preallocate()` on that thread at start-up, and export the count of dropped messages.
What still runs on the logging thread: the level check, a timestamp read, and a copy of each
argument. Arguments are copied into the queue, so a long string argument is a long copy; log an
identifier instead. The README's latency tables are the author's measurements on the author's hardware; measure
on yours.

### spdlog in asynchronous mode

spdlog's asynchronous mode moves the *sink I/O* off the caller. It does not move the formatting: `logger::log_` formats the message into a buffer on the
calling thread and enqueues that buffer. The queue (`mpmc_blocking_queue`) is guarded by a
`std::mutex` with condition variables, shared by every thread that logs through the pool. So on the
calling thread there is formatting, a possible allocation when the message outgrows the buffer's
inline storage, a lock, and a wake-up of the worker.

```cpp
// C++20, spdlog 1.15
#include "spdlog/async.h"
#include "spdlog/sinks/basic_file_sink.h"
#include "spdlog/spdlog.h"

#include <cstddef>
#include <memory>

int main()
{
    // One queue of 8192 slots shared by every async logger, one worker thread.
    constexpr std::size_t queue_slots = 8192;
    spdlog::init_thread_pool(queue_slots, 1);

    auto sink = std::make_shared<spdlog::sinks::basic_file_sink_mt>("service.log", true);
    // overrun_oldest: a full queue overwrites the oldest message instead of blocking the caller.
    auto logger = std::make_shared<spdlog::async_logger>(
        "service", sink, spdlog::thread_pool(), spdlog::async_overflow_policy::overrun_oldest);
    logger->set_level(spdlog::level::info);
    spdlog::register_logger(logger);

    logger->info("order {} at {}", 42, 101.25);
    logger->debug("not formatted: the level check comes first");

    spdlog::shutdown(); // drains the queue and joins the worker
}
```

Compiled without warnings and run on GCC 16.2 and Clang 23.1 against spdlog 1.15.2, the newest
version on Compiler Explorer (the current release is 1.17.0; the calls used are in its README
unchanged).

Use spdlog's async mode for the parts of a service where tens of microseconds do not matter and its
ecosystem of sinks does. With the default `block` policy a full queue stops the caller; choose
`overrun_oldest` or `discard_new` if the caller must not wait, and watch
`thread_pool()->overrun_counter()` / `discard_counter()` (present in `thread_pool.h`). It is not the
tool for a thread with a microsecond budget.

### NanoLog

NanoLog (Stanford PlatformLab) introduced the technique the next section describes: extract the
static part of each log statement at compile time, write only the dynamic arguments at run time into
a compact binary log, and reconstruct text offline with a decoder. Its README reports a median of
about 7 ns per log call from the authors' measurements, and the design is documented in a USENIX
ATC 2018 paper. The repository has had no commit since 2020-12-22: treat it as a reference for the
design, not as a dependency for new work without reviewing its state yourself.

### {fmt} and `std::format`

{fmt} is the formatting engine under Quill and spdlog and the origin of `std::format` (C++20). For a
path that must produce text itself (a protocol field, a rare diagnostic), format into a fixed buffer:

```cpp
// C++20, {fmt} 12
#include <fmt/compile.h>
#include <fmt/format.h>

#include <array>
#include <cstdio>
#include <string_view>

int main()
{
    std::array<char, 64> buffer{};
    // format_to_n never writes past the buffer and never allocates; `size` is the length the
    // full output would have had, so truncation is detectable.
    const auto result =
        fmt::format_to_n(buffer.data(), buffer.size(), FMT_COMPILE("{} {:.2f} {}"), 42, 101.25, "ABCD");
    const bool truncated = result.size > buffer.size();
    const std::string_view text{buffer.data(), truncated ? buffer.size() : result.size};
    const bool written = std::fwrite(text.data(), 1, text.size(), stdout) == text.size() &&
                         std::fputc('\n', stdout) != EOF;
    return truncated || !written ? 1 : 0;
}
```

Compiled without warnings and run on GCC 16.2 and Clang 23.1 against {fmt} 12.0.0 on Compiler
Explorer (output `42 101.25 ABCD`).

- `fmt::format_to_n` and `std::format_to_n` (C++20) write at most `n` characters into storage you
  own and report the full length, so truncation is detectable. `fmt::format` and `std::format`
  return a `std::string`: an allocation unless the result fits the small-string buffer.
- `FMT_COMPILE` turns the format string into code at compile time, removing the run-time parse.
  `std::format` (C++20) checks its format string at compile time.
- Floating-point formatting is the expensive conversion. Carry prices as integer ticks on the hot
  path and convert when a human reads them.
- `std::to_chars` (C++17) is the lowest-level, locale-independent, non-allocating conversion; the
  StatsD client in section 6 uses it.

## 3. Binary logging with deferred formatting

When no library fits the budget, the technique is small enough to own: a fixed-size plain record per
event, a single-producer single-consumer ring per producing thread, and a consumer that formats or
simply writes the binary records to disk for an offline decoder.

```cpp
// C++20
#include <array>
#include <atomic>
#include <bit>
#include <chrono>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <memory>
#include <thread>
#include <type_traits>

#ifdef _MSC_VER
#pragma warning(disable : 4324) // "structure was padded due to alignment specifier": the padding is intended
#endif

// Deferred formatting. The hot thread stores a fixed-size binary record: an event id, a
// timestamp and raw argument bytes. Text is produced later by another thread. The hot side is
// two loads, a 64-byte copy and one store: no allocation, no lock, no system call, no formatting.

enum class Event : std::uint32_t
{
    order_accepted,
    order_rejected,
};

struct OrderAccepted
{
    std::uint64_t order_id;
    std::int64_t price_ticks;
    std::uint32_t quantity;
};

struct OrderRejected
{
    std::uint64_t order_id;
    std::uint32_t reason;
};

struct Record
{
    std::uint64_t timestamp_ns;
    Event event;
    std::uint32_t size;
    std::array<std::byte, 48> payload;
};
static_assert(sizeof(Record) == 64 && std::is_trivially_copyable_v<Record>);

// Single-producer single-consumer ring of records. Capacity is a power of two.
template <std::size_t Capacity>
class RecordRing
{
    static_assert(std::has_single_bit(Capacity));

public:
    // Producer thread only. False means the ring is full: the record is dropped and counted.
    [[nodiscard]] bool try_push(const Record& record) noexcept
    {
        const std::uint64_t head = head_.load(std::memory_order_relaxed);
        if (head - cached_tail_ == Capacity)
        {
            cached_tail_ = tail_.load(std::memory_order_acquire);
            if (head - cached_tail_ == Capacity)
            {
                dropped_.fetch_add(1, std::memory_order_relaxed);
                return false;
            }
        }
        slots_[head & (Capacity - 1)] = record;
        head_.store(head + 1, std::memory_order_release);
        return true;
    }

    // Consumer thread only.
    [[nodiscard]] bool try_pop(Record& out) noexcept
    {
        const std::uint64_t tail = tail_.load(std::memory_order_relaxed);
        if (tail == head_.load(std::memory_order_acquire))
        {
            return false;
        }
        out = slots_[tail & (Capacity - 1)];
        tail_.store(tail + 1, std::memory_order_release);
        return true;
    }

    [[nodiscard]] std::uint64_t dropped() const noexcept { return dropped_.load(std::memory_order_relaxed); }

private:
    // Producer and consumer indices on separate cache lines, so one side's writes do not
    // invalidate the line the other side reads on every call.
    alignas(64) std::atomic<std::uint64_t> head_{0};
    std::uint64_t cached_tail_ = 0; // producer's copy of tail_: saves a shared load per push
    alignas(64) std::atomic<std::uint64_t> tail_{0};
    alignas(64) std::atomic<std::uint64_t> dropped_{0};
    alignas(64) std::array<Record, Capacity> slots_{};
};

template <typename Payload>
[[nodiscard]] Record make_record(Event event, std::uint64_t timestamp_ns, const Payload& payload) noexcept
{
    static_assert(std::is_trivially_copyable_v<Payload> && sizeof(Payload) <= sizeof(Record::payload));
    Record record{};
    record.timestamp_ns = timestamp_ns;
    record.event = event;
    record.size = sizeof(Payload);
    std::memcpy(record.payload.data(), &payload, sizeof(Payload));
    return record;
}

// Cold side: the only place that knows how an event reads as text.
std::size_t format_record(const Record& record, char* out, std::size_t capacity) noexcept
{
    int written = 0;
    switch (record.event)
    {
    case Event::order_accepted:
    {
        OrderAccepted p{};
        std::memcpy(&p, record.payload.data(), sizeof(p));
        written = std::snprintf(out, capacity, "%llu accepted id=%llu price_ticks=%lld qty=%u\n",
                                static_cast<unsigned long long>(record.timestamp_ns),
                                static_cast<unsigned long long>(p.order_id), static_cast<long long>(p.price_ticks),
                                p.quantity);
        break;
    }
    case Event::order_rejected:
    {
        OrderRejected p{};
        std::memcpy(&p, record.payload.data(), sizeof(p));
        written = std::snprintf(out, capacity, "%llu rejected id=%llu reason=%u\n",
                                static_cast<unsigned long long>(record.timestamp_ns),
                                static_cast<unsigned long long>(p.order_id), p.reason);
        break;
    }
    }
    if (written < 0)
    {
        return 0;
    }
    return static_cast<std::size_t>(written) < capacity ? static_cast<std::size_t>(written) : capacity - 1;
}

int main()
{
    constexpr std::size_t capacity = 1024;
    constexpr std::uint64_t to_send = 20'000;
    auto ring = std::make_unique<RecordRing<capacity>>();
    std::atomic<bool> producer_done{false};
    std::uint64_t formatted = 0;
    std::uint64_t bytes = 0;

    std::thread writer([&] {
        std::array<char, 256> line{};
        Record record{};
        for (;;)
        {
            if (ring->try_pop(record))
            {
                bytes += format_record(record, line.data(), line.size()); // a real writer appends to a file here
                ++formatted;
            }
            else if (producer_done.load(std::memory_order_acquire))
            {
                if (!ring->try_pop(record)) // nothing arrived between the two checks
                {
                    break;
                }
                bytes += format_record(record, line.data(), line.size());
                ++formatted;
            }
            else
            {
                std::this_thread::yield();
            }
        }
    });

    std::uint64_t accepted_pushes = 0;
    for (std::uint64_t i = 0; i < to_send; ++i)
    {
        // A real hot path takes the timestamp from the clock it already reads for the event.
        const auto now = static_cast<std::uint64_t>(std::chrono::steady_clock::now().time_since_epoch().count());
        const Record record = (i % 16 == 0)
                                  ? make_record(Event::order_rejected, now, OrderRejected{i, 3})
                                  : make_record(Event::order_accepted, now,
                                                OrderAccepted{i, 1'012'500, static_cast<std::uint32_t>(i % 100 + 1)});
        if (ring->try_push(record))
        {
            ++accepted_pushes;
        }
    }
    producer_done.store(true, std::memory_order_release);
    writer.join();

    std::printf("pushed=%llu dropped=%llu formatted=%llu text_bytes=%llu\n",
                static_cast<unsigned long long>(accepted_pushes), static_cast<unsigned long long>(ring->dropped()),
                static_cast<unsigned long long>(formatted), static_cast<unsigned long long>(bytes));
    const bool consistent = accepted_pushes + ring->dropped() == to_send && formatted == accepted_pushes;
    return consistent ? 0 : 1;
}
```

Compiled without warnings on GCC 16.2, Clang 23.1 (`-std=c++20 -O2 -Wall -Wextra -Wpedantic -Werror
-pthread`) and MSVC 19.51 (`/std:c++20 /W4 /WX /permissive-`) and run on all three; run again under
ThreadSanitizer and under ASan with UBSan on GCC and Clang, without findings. A run on the two-CPU
sandbox pushed 4 438 of 20 000 records and dropped the rest (the MSVC run: 1 024): the producer in this demonstration does nothing
but log, so it outruns a consumer that formats. That is the designed behaviour, and the reason the
drop counter exists.

Design notes:

- **The record is trivially copyable and has a fixed size** (64 bytes: one cache line). Payloads
  are copied with `memcpy` in and out, which is the well-defined way to move object
  representations.
- **One ring per producer thread.** A multi-producer queue would put a contended atomic on the hot
  path. The ring's memory-ordering argument is the standard SPSC one: each index is written by one
  side with `release` and read by the other with `acquire`
  (`.claude/skills/cpp-lock-free-concurrency/references/queues.md`).
- **`alignas(64)`** assumes 64-byte lines, right for x86-64. The portable constant and its caveats
  are in `.claude/skills/cpp-lock-free-concurrency/references/false-sharing.md`.
- **The consumer polls** (here with `yield`; in production a pinned thread with a short sleep or a
  spin). The producer never wakes it, so the producer makes no system call.
- **Timestamps**: take them from the clock the path already reads; an extra `clock_gettime` per
  record can cost more than the rest of the logging call.
- **Text only if someone reads it.** Writing the 64-byte records straight to a file and decoding
  them with a tool that shares the event table is cheaper again and loses nothing. Version the
  record layout: the decoder must know which build wrote the file.
- **Strings**: log an identifier of a string interned at start-up. A variable-length field forces
  either truncation into the fixed payload or a second, variable-size ring.
- **Crash safety**: records still in the ring die with the process. If the last records before a
  crash matter most, map the ring from a file or shared memory so that another process or a
  post-mortem tool can read it.

## 4. Metrics from a hot path

A metric update must be an increment of memory the thread already owns. Everything else (labels,
text, HTTP, UDP) belongs to a management thread.

```cpp
// C++20
#include <array>
#include <atomic>
#include <bit>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <string>
#include <thread>
#include <vector>

#ifdef _MSC_VER
#pragma warning(disable : 4324) // "structure was padded due to alignment specifier": the padding is intended
#endif

// Metrics for a hot path: the worker only increments its own cache-line-aligned atomics with
// relaxed ordering. A management thread reads all shards, sums them and builds the text that a
// scraper fetches. Workers never format, never lock and never share a written cache line.

inline constexpr std::size_t cache_line = 64; // x86-64; see the note in the text on other targets
inline constexpr std::size_t max_workers = 8;

// Upper bounds of the latency buckets, in nanoseconds. Powers of two: the bucket of a value is
// found with bit_width, without a search.
inline constexpr std::size_t bucket_count = 24; // up to 2^23 ns (8.4 ms), then +Inf

struct alignas(cache_line) WorkerMetrics
{
    std::atomic<std::uint64_t> requests{0};
    std::atomic<std::uint64_t> errors{0};
    std::atomic<std::uint64_t> latency_sum_ns{0};
    std::array<std::atomic<std::uint64_t>, bucket_count + 1> latency_bucket{};

    // Hot path. On x86-64 each fetch_add is one locked add on a line this core already owns.
    void observe(std::uint64_t latency_ns, bool failed) noexcept
    {
        requests.fetch_add(1, std::memory_order_relaxed);
        if (failed)
        {
            errors.fetch_add(1, std::memory_order_relaxed);
        }
        latency_sum_ns.fetch_add(latency_ns, std::memory_order_relaxed);
        // Bucket i holds values up to 2^i ns: the smallest i with latency_ns <= 2^i.
        const std::size_t index = latency_ns <= 1 ? 0 : static_cast<std::size_t>(std::bit_width(latency_ns - 1));
        latency_bucket[index < bucket_count ? index : bucket_count].fetch_add(1, std::memory_order_relaxed);
    }
};
static_assert(alignof(WorkerMetrics) == cache_line && sizeof(WorkerMetrics) % cache_line == 0);

struct Snapshot
{
    std::uint64_t requests = 0;
    std::uint64_t errors = 0;
    std::uint64_t latency_sum_ns = 0;
    std::array<std::uint64_t, bucket_count + 1> latency_bucket{};
};

// Management thread. The snapshot is not one instant across counters: each value is exact for
// some moment, and a counter read a little later can be ahead of one read earlier.
[[nodiscard]] Snapshot collect(const std::array<WorkerMetrics, max_workers>& shards) noexcept
{
    Snapshot total;
    for (const WorkerMetrics& shard : shards)
    {
        total.requests += shard.requests.load(std::memory_order_relaxed);
        total.errors += shard.errors.load(std::memory_order_relaxed);
        total.latency_sum_ns += shard.latency_sum_ns.load(std::memory_order_relaxed);
        for (std::size_t i = 0; i <= bucket_count; ++i)
        {
            total.latency_bucket[i] += shard.latency_bucket[i].load(std::memory_order_relaxed);
        }
    }
    return total;
}

// Prometheus text exposition format: a histogram is cumulative buckets with an "le" label,
// a "+Inf" bucket equal to the count, a _sum and a _count.
[[nodiscard]] std::string to_prometheus_text(const Snapshot& s)
{
    std::string out;
    out.reserve(4096);
    out += "# TYPE app_requests_total counter\napp_requests_total " + std::to_string(s.requests) + "\n";
    out += "# TYPE app_request_errors_total counter\napp_request_errors_total " + std::to_string(s.errors) + "\n";
    out += "# TYPE app_request_duration_seconds histogram\n";
    std::uint64_t cumulative = 0;
    for (std::size_t i = 0; i < bucket_count; ++i)
    {
        cumulative += s.latency_bucket[i];
        std::array<char, 96> line{};
        const double upper_seconds = static_cast<double>(1ULL << i) / 1e9;
        const int n = std::snprintf(line.data(), line.size(), "app_request_duration_seconds_bucket{le=\"%.9g\"} %llu\n",
                                    upper_seconds, static_cast<unsigned long long>(cumulative));
        out.append(line.data(), n > 0 ? static_cast<std::size_t>(n) : 0);
    }
    cumulative += s.latency_bucket[bucket_count];
    out += "app_request_duration_seconds_bucket{le=\"+Inf\"} " + std::to_string(cumulative) + "\n";
    std::array<char, 96> sum_line{};
    const int n = std::snprintf(sum_line.data(), sum_line.size(), "app_request_duration_seconds_sum %.9f\n",
                                static_cast<double>(s.latency_sum_ns) / 1e9);
    out.append(sum_line.data(), n > 0 ? static_cast<std::size_t>(n) : 0);
    out += "app_request_duration_seconds_count " + std::to_string(cumulative) + "\n";
    return out;
}

int main()
{
    static std::array<WorkerMetrics, max_workers> shards; // static storage: aligned, zero-initialised
    constexpr std::size_t workers = 4;
    constexpr std::uint64_t per_worker = 100'000;

    std::vector<std::thread> threads;
    threads.reserve(workers);
    for (std::size_t w = 0; w < workers; ++w)
    {
        threads.emplace_back([w] {
            WorkerMetrics& mine = shards[w];
            for (std::uint64_t i = 0; i < per_worker; ++i)
            {
                mine.observe(800 + (i % 7) * 400, i % 1000 == 0);
            }
        });
    }
    const Snapshot during = collect(shards); // safe while the workers run
    for (std::thread& t : threads)
    {
        t.join();
    }
    const Snapshot final_state = collect(shards);
    const std::string text = to_prometheus_text(final_state);
    const bool written = std::fwrite(text.data(), 1, text.size(), stdout) == text.size();

    const bool ok = written && final_state.requests == workers * per_worker &&
                    final_state.errors == workers * (per_worker / 1000) && during.requests <= final_state.requests;
    return ok ? 0 : 1;
}
```

Compiled without warnings and run on GCC 16.2, Clang 23.1 and MSVC 19.51, and run again under
ThreadSanitizer and under ASan with UBSan on GCC and Clang, without findings.

- **Per-thread shards** remove contention; the reader pays by summing. A single shared
  `std::atomic` counter incremented from several cores moves its cache line between them on every
  update.
- **`memory_order_relaxed`** is correct here because each counter is an independent statistic: no
  other data is published through it. The snapshot is not atomic across counters, and the example
  says so; if two values must be consistent (a sum and its count for an exact mean), accept the
  small skew or use a sequence lock.
- **A relaxed `fetch_add` is still an atomic read-modify-write.** On a thread that is the only
  writer, `store(load() + 1)` with relaxed ordering is a plain increment and is still safe for
  concurrent readers. Measure before choosing; the difference is a locked instruction per update.
- **Histogram buckets fixed at compile time**, found without a search. Power-of-two bounds make the
  index a bit operation; they also make the resolution a factor of two, which is enough for an
  alert and not enough for a latency report. For the report, keep a full-resolution histogram
  (`references/latency-measurement.md`) and export chosen percentiles as gauges.
- **Cumulative buckets with an `le` label, `+Inf`, `_sum` and `_count`** are the Prometheus classic
  histogram format, which lets the server aggregate across instances.

### Prometheus

Prometheus pulls: it scrapes a text page over HTTP at an interval. The serving thread is a
management thread; the hot path never sees the scrape.

From the Prometheus documentation:

- Use a **histogram** when the values must be aggregated across instances or the quantile chosen
  later; a **summary** computes quantiles in the client and is "not aggregatable".
- The error of a quantile estimated from a classic histogram "is limited by the width of the
  bucket" it falls in: put bucket bounds near the thresholds you alert on.
- **Native histograms** hold count, sum and a dynamic set of buckets in one sample; the
  specification says they are supported as a stable feature starting with Prometheus v3.8.0.
- Averages of percentiles across instances are meaningless (same reason as in
  `references/latency-measurement.md`): aggregate buckets, then compute the quantile.

**prometheus-cpp** (1.3.0, 2024-11-03, MIT; last commit 2026-09-26) is the usual client. What its
source shows at v1.3.0:

- `Counter::Increment` and `Gauge` updates are an atomic operation on a `double` (a `fetch_add`
  where the library supports atomic floating-point arithmetic, otherwise a compare-exchange loop);
- `Histogram::Observe` takes a `std::mutex`;
- `Family::Add(labels)` takes a mutex and inserts into a map: an allocation.

So: obtain every `Counter&` at start-up and keep the reference; never call `Add` with labels on a
hot path; do not call `Histogram::Observe` from a critical thread. Either keep your own atomics as
above and copy them into prometheus-cpp objects from the management thread, or serve the text
format yourself.

```cpp
// prometheus-cpp 1.3: not compiled here (the library is not available on the compile service).
// Calls as in the project's README: BuildCounter, Registry, Exposer.
#include <prometheus/counter.h>
#include <prometheus/exposer.h>
#include <prometheus/registry.h>

#include <memory>

int main()
{
    prometheus::Exposer exposer{"127.0.0.1:9100"}; // HTTP server threads owned by the library
    auto registry = std::make_shared<prometheus::Registry>();
    auto& family = prometheus::BuildCounter().Name("app_orders_total").Help("Orders handled").Register(*registry);
    // Start-up: resolve each label set once and keep the reference.
    prometheus::Counter& accepted = family.Add({{"result", "accepted"}});
    prometheus::Counter& rejected = family.Add({{"result", "rejected"}});
    exposer.RegisterCollectable(registry);

    accepted.Increment(); // an atomic update of a double: acceptable on a warm path
    rejected.Increment();
}
```

### StatsD and DogStatsD

StatsD is push over UDP: one text line per sample, `<name>:<value>|<type>`, several lines per
datagram separated by newlines. Types in the StatsD documentation: `c` counter, `g` gauge, `ms`
timer, `s` set; `|@0.1` declares a sample rate. DogStatsD (Datadog's agent) extends the line to
`<METRIC_NAME>:<VALUE>|<TYPE>|@<SAMPLE_RATE>|#<TAG_KEY_1>:<TAG_VALUE_1>,<TAG_2>` and adds `h`
(histogram) and `d` (distribution).

UDP makes the client simple and lossy: no connection, no back-pressure, no delivery report. It still
costs a system call per datagram, so the pattern is the same as for logs: the hot thread updates
counters; a management thread turns them into lines, batches lines into datagrams and sends.

```cpp
// C++20, Linux
#include <arpa/inet.h>
#include <netinet/in.h>
#include <sys/socket.h>
#include <unistd.h>

#include <array>
#include <cerrno>
#include <charconv>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <string_view>
#include <system_error>

// StatsD line protocol over UDP: "<name>:<value>|<type>", one metric per line, several lines
// per datagram. Types used here: c (counter), g (gauge), ms (timer). Lines are batched in a
// fixed buffer and sent with MSG_DONTWAIT; a datagram the kernel cannot take is dropped and
// counted, so a slow or absent agent never blocks the caller.
class StatsdClient
{
public:
    StatsdClient(const char* ipv4, std::uint16_t port) noexcept
    {
        fd_ = socket(AF_INET, SOCK_DGRAM | SOCK_CLOEXEC, 0);
        if (fd_ == -1)
        {
            return;
        }
        sockaddr_in agent{};
        agent.sin_family = AF_INET;
        agent.sin_port = htons(port);
        // connect() on a UDP socket only records the destination: later send() calls skip the
        // per-call address lookup, and ICMP errors come back as ECONNREFUSED on a later send.
        if (inet_pton(AF_INET, ipv4, &agent.sin_addr) != 1 ||
            connect(fd_, reinterpret_cast<const sockaddr*>(&agent), sizeof(agent)) == -1)
        {
            close_socket();
        }
    }
    ~StatsdClient()
    {
        flush();
        close_socket();
    }
    StatsdClient(const StatsdClient&) = delete;
    StatsdClient& operator=(const StatsdClient&) = delete;
    StatsdClient(StatsdClient&&) = delete;
    StatsdClient& operator=(StatsdClient&&) = delete;

    void count(std::string_view name, std::int64_t delta) noexcept { append(name, delta, "c"); }
    void gauge(std::string_view name, std::int64_t value) noexcept { append(name, value, "g"); }
    void timing_ms(std::string_view name, std::int64_t milliseconds) noexcept { append(name, milliseconds, "ms"); }

    // One system call per datagram. Call it from the thread that owns the client, on a timer or
    // when the buffer fills; not from a latency-critical thread.
    void flush() noexcept
    {
        if (used_ == 0)
        {
            return;
        }
        if (fd_ == -1 || send(fd_, buffer_.data(), used_, MSG_DONTWAIT | MSG_NOSIGNAL) == -1)
        {
            ++dropped_datagrams_;
        }
        else
        {
            ++sent_datagrams_;
        }
        used_ = 0;
    }

    [[nodiscard]] std::uint64_t sent_datagrams() const noexcept { return sent_datagrams_; }
    [[nodiscard]] std::uint64_t dropped_datagrams() const noexcept { return dropped_datagrams_; }

private:
    // close(2) releases the descriptor even when it reports an error and must not be retried; the
    // failure is reported, not dropped.
    void close_socket() noexcept
    {
        if (fd_ != -1 && close(fd_) != 0)
        {
            std::perror("close");
        }
        fd_ = -1;
    }

    void append(std::string_view name, std::int64_t value, std::string_view type) noexcept
    {
        constexpr std::size_t max_digits = 20;
        const std::size_t needed = name.size() + 1 + max_digits + 1 + type.size() + 1;
        if (needed > buffer_.size())
        {
            return; // a name this long is a programming error; never split a line
        }
        if (used_ + needed > buffer_.size())
        {
            flush();
        }
        char* p = buffer_.data() + used_;
        p = std::copy(name.begin(), name.end(), p);
        *p++ = ':';
        const std::to_chars_result r = std::to_chars(p, p + max_digits, value);
        if (r.ec != std::errc{})
        {
            return;
        }
        p = r.ptr;
        *p++ = '|';
        p = std::copy(type.begin(), type.end(), p);
        *p++ = '\n';
        used_ = static_cast<std::size_t>(p - buffer_.data());
    }

    // 1432 bytes: an Ethernet MTU of 1500 minus the IPv4 and UDP headers and room for
    // encapsulation, so a datagram is not fragmented on an ordinary network.
    std::array<char, 1432> buffer_{};
    std::size_t used_ = 0;
    int fd_ = -1;
    std::uint64_t sent_datagrams_ = 0;
    std::uint64_t dropped_datagrams_ = 0;
};

int main()
{
    StatsdClient statsd("127.0.0.1", 8125);
    for (int i = 0; i < 1000; ++i)
    {
        statsd.count("orders.accepted", 1);
        statsd.timing_ms("orders.latency", 3 + i % 5);
    }
    statsd.gauge("orders.queue_depth", 17);
    statsd.flush();
    // With no agent listening the datagrams are refused or discarded; either way no call blocked.
    std::printf("datagrams sent=%llu dropped=%llu\n", static_cast<unsigned long long>(statsd.sent_datagrams()),
                static_cast<unsigned long long>(statsd.dropped_datagrams()));
    return statsd.sent_datagrams() + statsd.dropped_datagrams() > 0 ? 0 : 1;
}
```

Compiled without warnings on GCC 16.2 and Clang 23.1 (`-std=c++20 -O2 -Wall -Wextra -Wpedantic
-Werror`) and run on Compiler Explorer with no agent listening: 15 datagrams accepted and 14 refused
by the loopback interface, none blocking. Linux only (BSD sockets with `MSG_DONTWAIT` and
`MSG_NOSIGNAL`).

- The datagram size follows the StatsD documentation's guidance to stay within the network's MTU
  (it suggests 1432 bytes for Fast Ethernet, 8932 with jumbo frames, 512 across the internet).
- A send that fails is counted, not retried: metrics are samples.
- The timer type sends one line per observation, and the server computes the percentiles. At high
  rates send a sampled subset with `@rate`, or aggregate into a histogram in the process and send
  the percentiles as gauges. Server-side percentiles of a sampled stream are estimates.
- Metric names and tag values with unbounded cardinality (an order id, a client address) multiply
  series in the back end: tag with small fixed sets only.

## 5. OpenTelemetry C++

opentelemetry-cpp 1.30.0 (2026-10-22, Apache-2.0) implements the OpenTelemetry API and SDK for
traces, metrics and logs; the project's status page lists all three signals as stable for C++, and
the README lists C++14, C++17, C++20 and C++23 as supported. Exporters include OTLP over gRPC and
HTTP.

It is infrastructure for *request-level* observability across services. It was not designed for the
inside of a microsecond path, and the source shows why:

- `Tracer::StartSpan` returns a `nostd::shared_ptr<Span>`: a span is a heap object with shared
  ownership.
- With the batch processor, ending a span moves it into a bounded queue. From
  `batch_span_processor.cc` at v1.30.0: if the queue is full the span is dropped with a warning
  log, and when the queue is at least half full or a batch is ready the code notifies the worker
  thread through a condition variable, which can be a system call.
- Defaults from the specification and the SDK's environment variables: queue 2048 spans
  (`OTEL_BSP_MAX_QUEUE_SIZE`), export every 5000 ms (`OTEL_BSP_SCHEDULE_DELAY`), batches of 512
  (`OTEL_BSP_MAX_EXPORT_BATCH_SIZE`), export timeout 30000 ms (`OTEL_BSP_EXPORT_TIMEOUT`). The
  specification states that spans are dropped once the queue is full.
- The simple processor exports on the calling thread when a span ends: never on a latency-critical
  thread.

How to use it around a hot path:

1. **Trace at the edge, not in the core.** One span per request or session at the gateway; inside
   the core, carry the trace id in the message and record stage timestamps in the binary log
   (section 3). A background thread can turn slow or sampled records into spans afterwards.
2. **Sample.** The built-in samplers in the specification are AlwaysOn, AlwaysOff,
   TraceIdRatioBased and ParentBased; the default is `ParentBased(root=AlwaysOn)`. Head sampling
   (the decision at the root) bounds the cost; tail sampling (keep the slow or failed traces) is
   done in a collector after the fact and needs every span exported first.
3. **Batch, with a queue sized for the burst, and alarm on drops.**
4. **Create tracers and instruments at start-up**, and keep attribute sets small and fixed.
5. **Metrics**: OpenTelemetry instruments have the same constraint as prometheus-cpp objects:
   check what the synchronous `Add`/`Record` call does in the SDK version you use before calling it
   from a critical thread, or keep your own atomics and report them through an observable
   (asynchronous) instrument, whose callback runs when the SDK collects.

```cpp
// opentelemetry-cpp 1.30: not compiled here (the library is not available on the compile service).
// Every call was checked against the headers and examples/otlp/grpc_main.cc at tag v1.30.0.
#include "opentelemetry/exporters/otlp/otlp_grpc_exporter_factory.h"
#include "opentelemetry/exporters/otlp/otlp_grpc_exporter_options.h"
#include "opentelemetry/sdk/resource/resource.h"
#include "opentelemetry/sdk/trace/batch_span_processor_factory.h"
#include "opentelemetry/sdk/trace/batch_span_processor_options.h"
#include "opentelemetry/sdk/trace/provider.h"
#include "opentelemetry/sdk/trace/samplers/parent_factory.h"
#include "opentelemetry/sdk/trace/samplers/trace_id_ratio_factory.h"
#include "opentelemetry/sdk/trace/tracer_provider.h"
#include "opentelemetry/sdk/trace/tracer_provider_factory.h"
#include "opentelemetry/trace/tracer_provider.h"

#include <chrono>
#include <memory>
#include <utility>

namespace trace_sdk = opentelemetry::sdk::trace;
namespace otlp = opentelemetry::exporter::otlp;

int main()
{
    otlp::OtlpGrpcExporterOptions exporter_options;
    exporter_options.endpoint = "localhost:4317";
    auto exporter = otlp::OtlpGrpcExporterFactory::Create(exporter_options);

    trace_sdk::BatchSpanProcessorOptions batch;
    batch.max_queue_size = 8192;                                // sized for the burst; a full queue drops spans
    batch.schedule_delay_millis = std::chrono::milliseconds{1000};
    batch.max_export_batch_size = 512;
    auto processor = trace_sdk::BatchSpanProcessorFactory::Create(std::move(exporter), batch);

    // Keep 1 % of new traces; follow the caller's decision when there is a parent.
    std::shared_ptr<trace_sdk::Sampler> root = trace_sdk::TraceIdRatioBasedSamplerFactory::Create(0.01);
    auto sampler = trace_sdk::ParentBasedSamplerFactory::Create(root);

    const auto resource = opentelemetry::sdk::resource::Resource::Create({{"service.name", "order-gateway"}});
    std::shared_ptr<trace_sdk::TracerProvider> provider =
        trace_sdk::TracerProviderFactory::Create(std::move(processor), resource, std::move(sampler));
    const std::shared_ptr<opentelemetry::trace::TracerProvider> api_provider = provider;
    trace_sdk::Provider::SetTracerProvider(api_provider);

    auto tracer = api_provider->GetTracer("order-gateway", "1.0.0"); // once, at start-up
    {
        auto span = tracer->StartSpan("handle_request");            // allocates: edge of the system only
        auto scope = opentelemetry::trace::Tracer::WithActiveSpan(span);
        span->SetAttribute("order.count", 3);
        span->End();
    }

    const bool flushed = provider->ForceFlush(); // false: spans were not exported in time
    provider.reset();
    trace_sdk::Provider::SetTracerProvider(std::shared_ptr<opentelemetry::trace::TracerProvider>{});
    return flushed ? 0 : 1;
}
```

## 6. Back ends in outline

What each product's own documentation says it is. No performance or cost statement is made about any
of them.

| Product | Its own description | Reached from a C++ service by |
|---|---|---|
| Prometheus | pull-based metrics server with its own query language | serving the text exposition format (section 4) |
| Grafana | dashboards over data sources such as Prometheus, Loki and Tempo | nothing in the service; it reads the stores |
| Grafana Loki | "a set of open source components that can be composed into a fully featured logging stack" | shipping log files with an agent |
| Grafana Tempo | "an open-source, easy-to-use, and high-scale distributed tracing backend" | OTLP from the OpenTelemetry SDK or a collector |
| Elastic Stack | "comprised of Elasticsearch, Kibana, Beats, and Logstash (also known as the ELK Stack)"; Elasticsearch is "a distributed, JSON-based search and analytics engine" | shipping log files with an agent; OTLP |
| Datadog | commercial monitoring service; its agent accepts DogStatsD datagrams | DogStatsD over UDP (section 4), OTLP |
| Dynatrace | commercial monitoring service; its documentation lists ingestion of OpenTelemetry metrics and a StatsD client through OneAgent and ActiveGate | OTLP, StatsD |

The integration rule is the same for all of them: the service writes local files and updates local
counters; agents and exporters on other threads or other processes do the shipping. A back end that
is slow or unreachable must never be able to slow the hot path, so there must be no synchronous call
from the hot path to anything that talks to it.

## 7. Checklist

- [ ] The critical thread's logging call formats nothing, allocates nothing, takes no lock and
      makes no system call. Verified with `perf trace -s` on that thread and a counting
      `operator new` in a test (`.claude/skills/cpp-memory-allocators/SKILL.md`).
- [ ] The queue between the thread and the writer is single-producer, bounded, preallocated and
      pre-touched.
- [ ] A full queue drops and counts. The drop counter is exported and alarmed.
- [ ] The writer, the metrics server and every exporter run on cores the critical threads do not
      use.
- [ ] Metric updates are increments of per-thread memory; labelled lookups happen at start-up.
- [ ] Error paths are rate-limited.
- [ ] No secrets, tokens, message bodies or personal data in logs or span attributes
      (`.claude/brainiac/BRAINIAC.md`).
- [ ] The latency distribution of the hot path was measured with telemetry on and off.

## Sources

- Quill v13.1.0: README, CHANGELOG, `include/quill/core/FrontendOptions.h`,
  `include/quill/backend/BackendOptions.h`: https://github.com/odygrd/quill
- spdlog v1.17.0: README, `include/spdlog/logger.h`, `async.h`, `async_logger.h`,
  `details/thread_pool.h`, `details/mpmc_blocking_q.h`: https://github.com/gabime/spdlog
- NanoLog README and commit history: https://github.com/PlatformLab/NanoLog
- {fmt}: https://github.com/fmtlib/fmt ; `std::format_to_n`, `std::to_chars`: https://en.cppreference.com/w/cpp/utility/format/format_to_n ,
  https://en.cppreference.com/w/cpp/utility/to_chars
- prometheus-cpp v1.3.0: README, `core/src/counter.cc`, `gauge.cc`, `histogram.cc`, `family.cc`:
  https://github.com/jupp0r/prometheus-cpp
- Prometheus: metric types, histograms and summaries, native histograms specification:
  https://prometheus.io/docs/
- StatsD metric types: https://github.com/statsd/statsd/blob/master/docs/metric_types.md ; DogStatsD
  datagram format: https://docs.datadoghq.com/developers/dogstatsd/datagram_shell/
- opentelemetry-cpp v1.30.0: README, `sdk/src/trace/batch_span_processor.cc`, SDK and API headers,
  `examples/otlp/grpc_main.cc`: https://github.com/open-telemetry/opentelemetry-cpp ; OpenTelemetry
  specification, trace SDK and SDK environment variables: https://opentelemetry.io/docs/specs/otel/ ;
  C++ status: https://opentelemetry.io/docs/languages/cpp/
- Grafana Loki and Tempo documentation front pages: https://grafana.com/docs/ ; Elastic Stack:
  https://www.elastic.co/elastic-stack ; Dynatrace metric ingestion: https://docs.dynatrace.com/docs/ingest-from/extend-dynatrace/extend-metrics
