# Measuring latency: percentiles, coordinated omission, clocks, load generators

How to produce a latency number that can be trusted: what to record, with which clock, into which
structure, under which load, and for how long. Everything was checked on 2026-11-27 against the sources
listed at the end. The four programs are complete; the compilers and results are given next to each.

## 1. What to report

A latency requirement is a statement about a distribution, so report the distribution.

- **Percentiles up to the one the requirement names, and the maximum.** For a path with a bound,
  that is p50, p90, p99, p99.9, p99.99 and max, with the sample count next to them.
- **Never the mean alone, never a standard deviation as the spread.** Latency distributions have a
  long right tail and often several modes (fast path, cache miss, page fault, preemption). A mean
  hides the tail; a standard deviation assumes a shape the data does not have.
- **A percentile needs enough samples.** p99.99 is the value exceeded by 1 sample in 10 000. With
  100 000 samples only 10 lie beyond it, and the estimate moves with each of them. As a working rule
  collect at least 100 samples beyond the highest percentile you report (1 000 000 for p99.99), and
  always print the count. This is arithmetic, not a property of any tool.
- **Percentiles do not average.** The mean of the p99 of ten intervals, or of ten threads, is not
  the p99 of the whole. Merge the histograms, then take the percentile. This is why the recorder
  is a histogram and not a set of pre-computed quantiles.
- **The maximum is one sample.** Report it, investigate it, and do not gate a build on a single
  maximum from a shared machine; gate on a high percentile and alarm on the maximum (see
  `references/investigation-playbook.md`).
- **State the measurement points.** "Latency" from the first byte read from the socket to the last
  byte written is a different quantity from handler entry to handler exit. Queueing before the first
  timestamp is invisible unless the first timestamp is taken by something outside the process
  (a NIC hardware timestamp, a capture device, the load generator).

## 2. Coordinated omission

A load generator that sends the next request only after the previous answer has arrived is a *closed
loop*. When the system under test stalls, the generator stalls with it: it stops sending exactly
while the system is slow, so the slow period is represented by one sample instead of by all the
requests that would have arrived during it. The measurement and the system have coordinated to omit
the bad samples. The term is Gil Tene's; the wrk2 README and the k6 documentation both describe it
(sources at the end).

The effect is large. The program in section 3 simulates a service that answers in 100 µs and stalls
once for 500 ms, under a plan of one request per millisecond for ten seconds:

| How it was measured | Samples | p99 | p99.9 | Max |
|---|---|---|---|---|
| closed loop, service time as recorded | 9 501 | 0.100 ms | 0.100 ms | 500 ms |
| closed loop, back-filled with the expected interval | 10 000 | 400.6 ms | 492.8 ms | 500 ms |
| open loop, from the time each request was due | 10 000 | 411.0 ms | 492.8 ms | 500 ms |

(Output of the program, virtual time, identical on GCC 16.2 and Clang 23.1. Values are the upper edge
of a histogram bucket, hence 400.6 and not 400.) The closed loop reports a p99.9 of 0.1 ms for a
service that was unavailable for 5 % of the test.

Three ways to avoid it, in order of preference:

1. **Open-loop load.** Requests are issued on a schedule that does not depend on the answers, and
   each latency is counted from the time the request was *due*, not from the time it was actually
   sent. wrk2 does this for HTTP (`-R` sets the rate); so does any generator you write with a
   schedule of intended send times.
2. **Back-fill at recording time**, when the generator is closed-loop but had an intended rate:
   for a sample longer than the expected interval, also record the latencies the missing requests
   would have seen (`value - interval`, `value - 2*interval`, ... down to the interval). This is
   what HdrHistogram's `hdr_record_corrected_value` does and what `record_corrected` below does.
3. **Back-fill after the fact** on a recorded histogram
   (`hdr_add_while_correcting_for_coordinated_omission`).

Back-filling is an estimate: it assumes the missing requests would have arrived at exactly the
expected interval and been served in order. The table shows it close to the open-loop truth in a
simple case. Prefer the open loop.

The same omission happens inside a process. A thread that measures each loop iteration and is
descheduled for 2 ms records one long sample, not the work that queued behind it. If the consumer
of the measurement cares about queueing, timestamp the input when it arrives (or use the sender's
timestamp) and measure to completion.

## 3. A latency recorder

Requirements for something that runs on the measured path: fixed memory, no allocation, no lock, a
few instructions per sample, bounded relative error, mergeable. A log-linear histogram meets them.
Sorting a vector of samples does not: it allocates, it is O(n log n) at report time, and at one
million samples per second it grows by 8 MB per second.

The class below keeps 7 424 counters (58 KiB). Values under 128 are exact; above that a bucket is at
most 1/128 of the value wide, so a reported percentile is at most 0.8 % above the true sample. Which
unit the values are in is the caller's choice (nanoseconds here, TSC ticks if you convert later).

```cpp
// C++20
#include <algorithm>
#include <array>
#include <bit>
#include <cassert>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <limits>
#include <memory>

// Fixed-memory latency histogram. Values below 128 have a bucket each; above that every
// power-of-two range is split into 128 buckets, so a bucket is at most 1/128 (0.8 %) of the
// value wide. Recording is an index computation and one increment: no allocation, no lock,
// no branch that depends on earlier samples. One instance per thread; merge off the hot path.
class LatencyHistogram
{
public:
    static constexpr int sub_bucket_bits = 7;
    static constexpr std::uint64_t sub_bucket_count = 1ULL << sub_bucket_bits; // 128
    static constexpr std::size_t bucket_count = (64 - sub_bucket_bits + 1) * sub_bucket_count; // 7424

    void record(std::uint64_t value) noexcept
    {
        ++counts_[index_of(value)];
        ++total_;
        min_ = std::min(min_, value);
        max_ = std::max(max_, value);
    }

    // For a measurement taken by a closed loop that was meant to issue one operation every
    // `expected_interval`: a sample longer than the interval hid the operations that should
    // have started while it was in progress. Add the latencies they would have seen.
    void record_corrected(std::uint64_t value, std::uint64_t expected_interval) noexcept
    {
        record(value);
        if (expected_interval == 0 || value <= expected_interval)
        {
            return;
        }
        for (std::uint64_t missing = value - expected_interval; missing >= expected_interval;
             missing -= expected_interval)
        {
            record(missing);
        }
    }

    void merge(const LatencyHistogram& other) noexcept
    {
        for (std::size_t i = 0; i < bucket_count; ++i)
        {
            counts_[i] += other.counts_[i];
        }
        total_ += other.total_;
        min_ = std::min(min_, other.min_);
        max_ = std::max(max_, other.max_);
    }

    [[nodiscard]] std::uint64_t count() const noexcept { return total_; }
    [[nodiscard]] std::uint64_t min() const noexcept { return total_ == 0 ? 0 : min_; }
    [[nodiscard]] std::uint64_t max() const noexcept { return max_; }

    // Smallest recorded bucket such that at least `percentile` percent of the samples are at or
    // below it; reported as the highest value the bucket can hold, never above the true maximum.
    [[nodiscard]] std::uint64_t value_at_percentile(double percentile) const noexcept
    {
        if (total_ == 0)
        {
            return 0;
        }
        const double clamped = std::clamp(percentile, 0.0, 100.0);
        const auto wanted = static_cast<std::uint64_t>(std::ceil(clamped / 100.0 * static_cast<double>(total_)));
        const std::uint64_t target = std::max<std::uint64_t>(wanted, 1);
        std::uint64_t seen = 0;
        for (std::size_t i = 0; i < bucket_count; ++i)
        {
            seen += counts_[i];
            if (seen >= target)
            {
                return std::min(highest_value_of(i), max_);
            }
        }
        return max_;
    }

    [[nodiscard]] static constexpr std::size_t index_of(std::uint64_t value) noexcept
    {
        if (value < sub_bucket_count)
        {
            return static_cast<std::size_t>(value);
        }
        const int shift = std::bit_width(value) - (sub_bucket_bits + 1); // value >> shift is in [128, 255]
        const std::uint64_t group = static_cast<std::uint64_t>(shift) + 1;
        return static_cast<std::size_t>(group * sub_bucket_count + ((value >> shift) - sub_bucket_count));
    }

    [[nodiscard]] static constexpr std::uint64_t highest_value_of(std::size_t index) noexcept
    {
        if (index < sub_bucket_count)
        {
            return index;
        }
        const std::uint64_t shift = index / sub_bucket_count - 1;
        const std::uint64_t lowest = (index % sub_bucket_count + sub_bucket_count) << shift;
        return lowest + ((1ULL << shift) - 1);
    }

private:
    std::array<std::uint64_t, bucket_count> counts_{};
    std::uint64_t total_ = 0;
    std::uint64_t min_ = std::numeric_limits<std::uint64_t>::max();
    std::uint64_t max_ = 0;
};

static_assert(LatencyHistogram::index_of(127) == 127);
static_assert(LatencyHistogram::index_of(128) == 128);
static_assert(LatencyHistogram::index_of(255) == 255);
static_assert(LatencyHistogram::index_of(256) == 256 && LatencyHistogram::index_of(257) == 256);
static_assert(LatencyHistogram::highest_value_of(256) == 257);
static_assert(LatencyHistogram::index_of(std::numeric_limits<std::uint64_t>::max()) ==
              LatencyHistogram::bucket_count - 1);

namespace
{
void print(const char* name, const LatencyHistogram& h)
{
    std::printf("%-28s n=%-6llu p50=%-8llu p99=%-9llu p99.9=%-9llu p99.99=%-9llu max=%llu\n", name,
                static_cast<unsigned long long>(h.count()),
                static_cast<unsigned long long>(h.value_at_percentile(50.0)),
                static_cast<unsigned long long>(h.value_at_percentile(99.0)),
                static_cast<unsigned long long>(h.value_at_percentile(99.9)),
                static_cast<unsigned long long>(h.value_at_percentile(99.99)),
                static_cast<unsigned long long>(h.max()));
}
} // namespace

// A simulation in virtual time (nanoseconds), so the result is the same on every machine.
// The plan is one request per millisecond for ten seconds. The service answers in 100 us,
// except that it stalls once for 500 ms.
int main()
{
    constexpr std::uint64_t interval = 1'000'000;
    constexpr std::uint64_t service_time = 100'000;
    constexpr std::uint64_t stall = 500'000'000;
    constexpr int planned = 10'000;
    constexpr int stalled_request = 5'000;

    auto closed_loop = std::make_unique<LatencyHistogram>(); // waits for each answer; times send to answer
    auto corrected = std::make_unique<LatencyHistogram>();   // same samples, back-filled
    auto open_loop = std::make_unique<LatencyHistogram>();   // times from the planned send time

    // Closed loop: the next request is sent when the previous one has answered and its slot has
    // come. While the service is stalled the tester sends nothing, so it issues fewer requests.
    std::uint64_t now = 0;
    int sent_by_closed_loop = 0;
    for (std::uint64_t slot = 0; slot < static_cast<std::uint64_t>(planned) * interval;)
    {
        now = std::max(now, slot);
        const bool stalls = slot == static_cast<std::uint64_t>(stalled_request) * interval;
        const std::uint64_t latency = stalls ? stall : service_time;
        closed_loop->record(latency);
        corrected->record_corrected(latency, interval);
        now += latency;
        ++sent_by_closed_loop;
        slot += interval;
        while (slot < now) // the slots that passed while the tester was blocked are skipped
        {
            slot += interval;
        }
    }

    // Open loop: every planned request is issued; a request whose slot fell inside the stall waits
    // for the service and its latency counts from the time it was due.
    std::uint64_t service_free_at = 0;
    for (int i = 0; i < planned; ++i)
    {
        const std::uint64_t due = static_cast<std::uint64_t>(i) * interval;
        const std::uint64_t start = std::max(due, service_free_at);
        const std::uint64_t duration = i == stalled_request ? stall : service_time;
        service_free_at = start + duration;
        open_loop->record(service_free_at - due);
    }

    print("closed loop, as measured", *closed_loop);
    print("closed loop, corrected", *corrected);
    print("open loop, from due time", *open_loop);

    // The closed loop saw one slow request in about 9500; its p99 is the service time.
    assert(sent_by_closed_loop < planned);
    assert(closed_loop->value_at_percentile(99.0) <= service_time + service_time / 100);
    // In truth about 5 % of the planned requests were delayed by the stall.
    assert(open_loop->count() == static_cast<std::uint64_t>(planned));
    assert(open_loop->value_at_percentile(99.0) > 400'000'000);
    assert(corrected->value_at_percentile(99.0) > 400'000'000);
    assert(open_loop->max() == stall && closed_loop->max() == stall);

    // Per-thread histograms are combined after the run, off the measured path.
    auto merged = std::make_unique<LatencyHistogram>();
    merged->merge(*corrected);
    merged->merge(*open_loop);
    assert(merged->count() == corrected->count() + open_loop->count());
    assert(merged->min() == service_time && merged->max() == stall);
    return sent_by_closed_loop < planned ? 0 : 1;
}
```

Compiled without warnings (`-std=c++20 -O2 -Wall -Wextra -Wpedantic -Werror`) and run on GCC 16.2 and
Clang 23.1, run again under ASan and UBSan on both, and compiled and run on MSVC 19.51
(`/std:c++20 /W4 /WX /permissive-`) with the same output. Its output is the table in section 2. The
`assert`s only read the histograms, so a build with `NDEBUG` (re-run on all three) changes nothing
but the checks.

Notes on using it:

- **One instance per thread**, written only by that thread, merged by a reporting thread after the
  run or at an interval. Shared counters would put cache-line transfers on the path being measured.
  If a reporter must read while the writer runs, swap between two instances at interval boundaries
  (the writer picks up a pointer at the top of each iteration) instead of making the counters atomic.
- The 58 KiB do not fit in a 32 KiB or 48 KiB L1 data cache, but a run touches only the buckets its
  values fall in, usually a few cache lines. If the recorder shows in a profile, record raw
  timestamps into a preallocated ring and build the histogram on another thread.
- `value_at_percentile` reports the upper edge of the bucket. That is the conservative side for a
  requirement of the form "p99 below X".

## 4. HdrHistogram_c

HdrHistogram is the reference implementation of this idea (Gil Tene; the C port is by Mike Barker).
HdrHistogram_c 0.12.1 (2026-10-20, BSD-2-Clause or public domain) is what wrk2 embeds. The parts of
the API used in practice, from `include/hdr/hdr_histogram.h` at tag 0.12.1:

| Function | What its header says |
|---|---|
| `hdr_init(lowest, highest, significant_figures, &h)` | allocates; `lowest` >= 1, `significant_figures` 1 to 5; returns 0, `EINVAL` or `ENOMEM` |
| `hdr_record_value(h, v)` | returns `false` when `v` is above the highest trackable value and was not recorded |
| `hdr_record_value_capped(h, v)` | records the highest trackable value instead of rejecting |
| `hdr_record_corrected_value(h, v, expected_interval)` | records `v` and back-fills for coordinated omission |
| `hdr_record_value_atomic(h, v)` and the other `_atomic` forms | atomic recording; the header warns that the whole structure may look inconsistent while it is being written |
| `hdr_add(to, from)` | merges; returns the number of values dropped |
| `hdr_add_while_correcting_for_coordinated_omission(to, from, expected_interval)` | merges with back-fill |
| `hdr_value_at_percentile(h, p)`, `hdr_value_at_percentiles(...)` | value at a percentile, 0 when empty |
| `hdr_min`, `hdr_max`, `hdr_mean`, `hdr_stddev`, `hdr_total_count` | summary values |
| `hdr_get_memory_size(h)` | bytes used |
| `hdr_reset(h)`, `hdr_close(h)` | clear; free |

The repository also contains an interval recorder and a compressed log codec (which needs zlib);
its README describes building the core alone, which is what was done here. Neither extra was
exercised.

```cpp
// C++20, HdrHistogram_c 0.12
#include <hdr/hdr_histogram.h>

#include <array>
#include <cinttypes>
#include <cstdint>
#include <cstdio>
#include <memory>

namespace
{
struct HistogramCloser
{
    void operator()(hdr_histogram* h) const noexcept { hdr_close(h); }
};
using Histogram = std::unique_ptr<hdr_histogram, HistogramCloser>;

// 1 ns to 1 hour with 3 significant digits. hdr_init allocates: call it at start-up.
[[nodiscard]] Histogram make_histogram()
{
    hdr_histogram* raw = nullptr;
    constexpr std::int64_t one_hour_ns = 3'600'000'000'000;
    if (hdr_init(1, one_hour_ns, 3, &raw) != 0)
    {
        return nullptr;
    }
    return Histogram{raw};
}
} // namespace

int main()
{
    Histogram raw = make_histogram();
    Histogram corrected = make_histogram();
    if (!raw || !corrected)
    {
        return 1;
    }
    std::printf("footprint: %zu bytes per histogram\n", hdr_get_memory_size(raw.get()));

    // A closed-loop tester that meant to send one request per millisecond: 9500 answers in
    // 100 us and one answer after 500 ms, during which it sent nothing.
    constexpr std::int64_t interval_ns = 1'000'000;
    // hdr_record_value returns false for a value above the highest trackable one: check it,
    // or use hdr_record_value_capped, so the largest outliers are not lost silently.
    for (int i = 0; i < 9500; ++i)
    {
        if (!hdr_record_value(raw.get(), 100'000) ||
            !hdr_record_corrected_value(corrected.get(), 100'000, interval_ns))
        {
            return 1;
        }
    }
    if (!hdr_record_value(raw.get(), 500'000'000) ||
        !hdr_record_corrected_value(corrected.get(), 500'000'000, interval_ns))
    {
        return 1;
    }

    constexpr std::array<double, 5> percentiles{50.0, 99.0, 99.9, 99.99, 100.0};
    for (const double p : percentiles)
    {
        std::printf("p%-6g raw=%12" PRId64 " ns   corrected=%12" PRId64 " ns\n", p,
                    hdr_value_at_percentile(raw.get(), p), hdr_value_at_percentile(corrected.get(), p));
    }
    std::printf("count raw=%" PRId64 " corrected=%" PRId64 " max=%" PRId64 "\n", hdr_total_count(raw.get()),
                hdr_total_count(corrected.get()), hdr_max(corrected.get()));

    // Merging per-thread histograms after a run.
    Histogram total = make_histogram();
    if (!total)
    {
        return 1;
    }
    const std::int64_t lost = hdr_add(total.get(), raw.get()) + hdr_add(total.get(), corrected.get());

    const bool as_expected = hdr_value_at_percentile(raw.get(), 99.0) < 101'000 &&
                             hdr_value_at_percentile(corrected.get(), 99.0) > 400'000'000 &&
                             hdr_total_count(corrected.get()) == 10'000 && lost == 0;
    return as_expected ? 0 : 1;
}
```

Built together with `src/hdr_histogram.c` of tag 0.12.1 (the library is not in Compiler Explorer's
library list, so the source file was sent with the example through its CMake mode), with
`-std=c++20 -Wall -Wextra -Wpedantic -Werror`, and run on GCC 16.2 and Clang 23.1. Output on both:
a footprint of 270 440 bytes per histogram for 1 ns to 1 hour at three digits; raw p99 100 031 ns,
corrected p99 400 031 743 ns; counts 9 501 and 10 000.

What to watch:

- **The range is fixed at `hdr_init`.** A value above it is rejected by `hdr_record_value`: check
  the result, or use the capped form, otherwise the worst outliers vanish from the report.
- **The footprint follows the range and the digits**: 270 KiB here. Do not put one per connection.
- **`hdr_init` allocates**; create every histogram at start-up.
- **The plain recording functions are not thread-safe.** Use one histogram per thread and `hdr_add`,
  or the `_atomic` functions with their caveat.

## 5. Timing sources

### What the clocks are (Linux)

From clock_gettime(2):

| Clock | Meaning | Use |
|---|---|---|
| `CLOCK_REALTIME` | wall-clock time; can jump when the time is set and is slewed by NTP | timestamps that leave the machine |
| `CLOCK_MONOTONIC` | cannot be set; not affected by discontinuous jumps of the system time, but affected by the frequency adjustments of NTP and `adjtime`; does not count suspend | intervals; what `std::chrono::steady_clock` is expected to map to (check your library) |
| `CLOCK_MONOTONIC_RAW` | Linux 2.6.28; raw hardware-based time, not subject to frequency adjustments | calibrating another counter; comparing against the hardware rate |
| `CLOCK_BOOTTIME` | Linux 2.6.39; like `CLOCK_MONOTONIC` and also counts suspend | timeouts that must survive suspend |
| `CLOCK_MONOTONIC_COARSE`, `CLOCK_REALTIME_COARSE` | Linux 2.6.32; "faster but less precise" | coarse timestamps where a tick of resolution is enough |
| `CLOCK_THREAD_CPUTIME_ID`, `CLOCK_PROCESS_CPUTIME_ID` | CPU time consumed by the thread or process | on-CPU time; excludes waiting |
| `CLOCK_TAI` | Linux 3.10; wall clock without leap-second steps | timestamping across leap seconds |

`CLOCK_MONOTONIC` versus `_RAW` for latency: over an interval of microseconds the difference is far
below what either can resolve; over minutes NTP slewing changes `CLOCK_MONOTONIC`'s rate slightly.
Use `CLOCK_MONOTONIC` for intervals you compare with other machines' clocks and `_RAW` when
calibrating the TSC, so that the calibration does not inherit a slew that is in force at that moment.

### The vDSO, and when it is not used

On x86-64 the kernel maps a small shared object, the vDSO, into every process. It exports
`__vdso_clock_gettime`, `__vdso_gettimeofday`, `__vdso_time` and `__vdso_getcpu` (the list in
vdso(7)), and in current kernels also `__vdso_clock_getres` and `__vdso_getrandom`
(`arch/x86/entry/vdso/vdso64/vdso64.lds.S` at Linux 7.3); glibc's `clock_gettime` calls it: the time is computed in user
space from data the kernel publishes, with no system call. That holds only while the kernel's current
clock source can be read from user space. With a clock source that needs the kernel (common in
virtual machines, or after the kernel has marked the TSC unstable), every call becomes a real system
call.

The program below measured this on 2026-11-27 on two Compiler Explorer hosts (x86-64 Linux, shared
virtual machines, so read the numbers as an illustration, not a reference):

| Clock | Host A, ns per call | Host B, ns per call |
|---|---|---|
| `CLOCK_REALTIME` | 27.0 | 584.2 |
| `CLOCK_MONOTONIC` | 27.3 | 609.8 |
| `CLOCK_MONOTONIC_RAW` | 27.8 | 595.4 |
| `CLOCK_MONOTONIC_COARSE` (resolution 1 ms) | 10.3 | 4.6 |
| `CLOCK_THREAD_CPUTIME_ID` | 363.8 | 676.5 |

Host B is twenty times slower for the same call: its timing calls enter the kernel. Check the target
before designing around a "cheap" clock:

```bash
# not executed here
cat /sys/devices/system/clocksource/clocksource0/current_clocksource      # tsc is the fast case on x86
cat /sys/devices/system/clocksource/clocksource0/available_clocksource
strace -c -e trace=clock_gettime,gettimeofday ./app                        # any calls counted = not using the vDSO
```

`CLOCK_THREAD_CPUTIME_ID` was a system call on both hosts: do not read it on a hot path. Inside a
time namespace (time_namespaces(7)) `CLOCK_MONOTONIC` and `CLOCK_BOOTTIME` carry a per-namespace
offset; intervals are unaffected.

### RDTSC

The time-stamp counter is read without leaving user space and without the vDSO's arithmetic. It is
the right tool for intervals of tens of nanoseconds, with conditions:

- **Invariant TSC.** CPUID leaf 0x80000007, EDX bit 8 says the counter runs at a constant rate in
  all power states (the Linux kernel sets its `constant_tsc` and `nonstop_tsc` flags from this bit;
  see `/proc/cpuinfo`). Without it, do not use the TSC as a clock.
- **It counts at a fixed reference rate, not at the core's current frequency.** Ticks are time, not
  cycles executed. For cycles executed use a performance counter
  (`references/profilers-and-instrumentation.md`).
- **It is not ordered with the surrounding instructions.** Intel's instruction reference says
  `RDTSC` is not serializing and does not necessarily wait for previous instructions; `RDTSCP` waits
  until all previous instructions have executed, but later instructions may begin before the read.
  The documented recipe is `LFENCE; RDTSC` at the start of an interval and `RDTSCP; LFENCE` at the
  end. On AMD processors check the vendor's documentation for `LFENCE` being dispatch-serializing on
  your model (not verified here).
- **Calibrate ticks to nanoseconds** against `CLOCK_MONOTONIC_RAW` over tens of milliseconds at
  start-up, and re-check during long runs: your calibration is a measurement with error, and a
  drift of 1 part in 10^5 is 1 µs after 100 ms.
- **Across cores and sockets** two reads on different cores are comparable only if the counters
  agree. The kernel checks the TSC at boot and with a run-time watchdog and marks it unstable when
  it fails (kernel parameter `tsc=`): `current_clocksource` reading `tsc` on the target is the
  evidence that the kernel trusts it. Pin the measuring thread anyway.
- **In a virtual machine** the TSC may be offset, scaled or trapped by the hypervisor. Measure the
  cost of the read before relying on it.
- **Subtract the timer's own cost**, or at least know it: the program reports the shortest interval
  the begin/end pair can measure.

```cpp
// C++20, Linux, x86-64
#include <cpuid.h>
#include <time.h>
#include <x86intrin.h>

#include <algorithm>
#include <array>
#include <cstdint>
#include <cstdio>

namespace
{
[[nodiscard]] std::uint64_t now_ns(clockid_t clock) noexcept
{
    timespec ts{};
    clock_gettime(clock, &ts);
    return static_cast<std::uint64_t>(ts.tv_sec) * 1'000'000'000ULL + static_cast<std::uint64_t>(ts.tv_nsec);
}

// CPUID leaf 0x80000007, EDX bit 8: the TSC runs at a constant rate in every P-, C- and T-state.
[[nodiscard]] bool has_invariant_tsc() noexcept
{
    unsigned eax = 0;
    unsigned ebx = 0;
    unsigned ecx = 0;
    unsigned edx = 0;
    if (__get_cpuid(0x80000007U, &eax, &ebx, &ecx, &edx) == 0)
    {
        return false;
    }
    return (edx & (1U << 8)) != 0;
}

// RDTSC does not wait for earlier instructions to finish. LFENCE before it keeps earlier work
// out of the start of the interval. RDTSCP waits for earlier instructions itself; LFENCE after
// it keeps later work from starting before the counter has been read.
[[nodiscard]] std::uint64_t tsc_begin() noexcept
{
    _mm_lfence();
    return __rdtsc();
}

[[nodiscard]] std::uint64_t tsc_end() noexcept
{
    unsigned aux = 0;
    const std::uint64_t t = __rdtscp(&aux);
    _mm_lfence();
    return t;
}

// Nanoseconds per call of clock_gettime for one clock: the best of several batches.
[[nodiscard]] double cost_ns(clockid_t clock) noexcept
{
    constexpr int calls = 100'000;
    double best = 1e9;
    std::uint64_t sink = 0;
    for (int batch = 0; batch < 5; ++batch)
    {
        const std::uint64_t start = now_ns(CLOCK_MONOTONIC_RAW);
        for (int i = 0; i < calls; ++i)
        {
            sink += now_ns(clock);
        }
        const std::uint64_t stop = now_ns(CLOCK_MONOTONIC_RAW);
        best = std::min(best, static_cast<double>(stop - start) / calls);
    }
    return sink != 0 ? best : 0.0;
}
} // namespace

int main()
{
    struct Named
    {
        clockid_t id;
        const char* name;
    };
    constexpr std::array<Named, 5> clocks{{{CLOCK_REALTIME, "CLOCK_REALTIME"},
                                           {CLOCK_MONOTONIC, "CLOCK_MONOTONIC"},
                                           {CLOCK_MONOTONIC_RAW, "CLOCK_MONOTONIC_RAW"},
                                           {CLOCK_MONOTONIC_COARSE, "CLOCK_MONOTONIC_COARSE"},
                                           {CLOCK_THREAD_CPUTIME_ID, "CLOCK_THREAD_CPUTIME_ID"}}};
    for (const Named& c : clocks)
    {
        timespec res{};
        clock_getres(c.id, &res);
        std::printf("%-24s resolution %9ld ns   cost %7.1f ns per call\n", c.name, res.tv_nsec, cost_ns(c.id));
    }

    std::printf("invariant TSC: %s\n", has_invariant_tsc() ? "yes" : "no");

    // Calibrate the TSC against CLOCK_MONOTONIC_RAW over about 50 ms.
    const std::uint64_t ns0 = now_ns(CLOCK_MONOTONIC_RAW);
    const std::uint64_t tsc0 = tsc_begin();
    std::uint64_t ns1 = ns0;
    while (ns1 - ns0 < 50'000'000ULL)
    {
        ns1 = now_ns(CLOCK_MONOTONIC_RAW);
    }
    const std::uint64_t tsc1 = tsc_end();
    const double ticks_per_ns = static_cast<double>(tsc1 - tsc0) / static_cast<double>(ns1 - ns0);
    std::printf("TSC: %.4f ticks per ns (about %.0f MHz)\n", ticks_per_ns, ticks_per_ns * 1000.0);

    // The cost of the timer itself: the smallest interval it can report.
    std::uint64_t floor_ticks = ~0ULL;
    for (int i = 0; i < 10'000; ++i)
    {
        const std::uint64_t a = tsc_begin();
        const std::uint64_t b = tsc_end();
        floor_ticks = std::min(floor_ticks, b - a);
    }
    std::printf("empty interval: %llu ticks (%.1f ns)\n", static_cast<unsigned long long>(floor_ticks),
                static_cast<double>(floor_ticks) / ticks_per_ns);
    return ticks_per_ns > 0.0 ? 0 : 1;
}
```

Compiled without warnings on GCC 16.2 and Clang 23.1 (`-std=c++20 -O2 -Wall -Wextra -Wpedantic
-Werror`) and run on Compiler Explorer; it is the source of the table above. Both hosts reported an
invariant TSC, 2.90 and 2.30 ticks per nanosecond, and an empty interval of 36 and 28 ticks (about
12 ns). The program is for x86-64 with GCC or Clang (`<cpuid.h>` and `<x86intrin.h>` are theirs); it
was not ported to MSVC or to AArch64.

### `std::chrono`

`std::chrono::steady_clock` is the portable interval clock: the standard guarantees only that it
never goes backwards and that its ticks are of constant length. Which operating-system clock it
reads, and its resolution, are implementation details: verify them on the target with a program
like the one above before using it for sub-microsecond work. `high_resolution_clock` is allowed to
be an alias of `system_clock`, which can jump: do not use it for intervals.
`.claude/skills/cpp-stl/SKILL.md` covers the library side.

### Windows and macOS

Not verified for this skill beyond the standard library: on Windows the interval clock is
`QueryPerformanceCounter`, on macOS `mach_absolute_time` or `clock_gettime_nsec_np`. Check the
platform documentation before relying on their cost or resolution.

## 6. Load generators

### wrk2

wrk2 (Gil Tene) is wrk modified to produce a constant-throughput load and to record latency with
HdrHistogram, measured from the time each request should have been sent. `-R` (requests per second)
sets the rate; `--latency` prints the corrected percentile distribution; `-U` / `--u_latency` prints
the uncorrected one as well, which is useful exactly once, to see the difference. Example from its
README: `wrk -t2 -c100 -d30s -R2000 --latency http://127.0.0.1:80/index.html` (not executed here; the
built binary is called `wrk`).

State of the project: no tagged release, last commit 2019-09-24. Treat it as the reference for the
method and a usable tool for HTTP; for any other protocol write an open-loop generator (below).

### k6

k6 (Grafana Labs; v1.8.3 of 2026-11-13 and v2.4.0 of 2026-11-12 are the current releases of its two
lines) is scripted in JavaScript and documents two families of executors:

- **closed model** (`constant-vus`, `ramping-vus`, `per-vu-iterations`, `shared-iterations`): an
  iteration starts when the previous one of that virtual user finishes. The documentation names
  the drawback: response time influences throughput, "known as coordinated omission".
- **open model** (`constant-arrival-rate`, `ramping-arrival-rate`): iterations start at the
  configured rate independently of responses, as long as virtual users are available.

```javascript
// k6 script: open-model load with thresholds. Checked against the k6 documentation; not executed here.
import http from 'k6/http';

export const options = {
  scenarios: {
    steady: {
      executor: 'constant-arrival-rate',
      rate: 2000,            // iterations started per timeUnit
      timeUnit: '1s',
      duration: '10m',
      preAllocatedVUs: 200,  // allocate before the test: allocation during it disturbs the rate
      maxVUs: 1000,
    },
  },
  thresholds: {
    http_req_duration: ['p(99) < 20', { threshold: 'p(99.9) < 100', abortOnFail: true }],
    dropped_iterations: ['count == 0'],
  },
};

export default function () {
  http.get('http://127.0.0.1:8080/quote');
}
```

Two things to know before trusting its percentiles for a low-latency service:

- `http_req_duration` is the time of the request itself (sending, waiting, receiving), counted from
  when k6 sent it. When the arrival-rate executor runs out of virtual users, the iterations that
  could not start are not delayed and measured; they are counted in `dropped_iterations`. A run
  with dropped iterations has omitted samples: gate on that metric as above.
- k6 measures from user space in a garbage-collected runtime, in milliseconds. It is the right tool
  for service-level tests, soak tests and thresholds in CI. It is not an instrument for
  microsecond-level latency: for that, measure inside the process or on the wire.

Its guide on test types describes the soak test as an average-load test whose plateau lasts hours
or days, to expose degradation and resource exhaustion over time.

### Writing your own

For a binary protocol the generator is usually written in-house. The rules are the same:

- a schedule of intended send times fixed before the run (constant rate, or recorded production
  timestamps), never "send, wait, send";
- latency counted from the intended time;
- the generator on other cores, preferably another machine, than the system under test, with its
  own latency checked (run it against a trivial echo to find its floor);
- a warm-up that is discarded, a steady state long enough for the highest percentile reported,
  and the sample count in the report.

## 7. Soak tests

A soak test answers what a ten-minute run cannot: does anything grow, drift or wrap.

- **Duration**: long enough to cover every periodic activity (log rotation, session renewal,
  compaction, daily jobs) at least twice.
- **Record over time, not only at the end**: latency percentiles per interval (one histogram per
  minute, kept), resident set size and bytes in use (to tell a leak from fragmentation; see
  `.claude/skills/cpp-memory-allocators/references/review-checklist.md`), file descriptors, thread
  count, queue depths, counters of dropped log and metric records, page faults and context
  switches per interval.
- **Pass criteria written before the run**: every series reaches a plateau; the percentiles of the
  last hour are within the tolerance of the first steady hour; no counter that should be zero is
  non-zero.
- **Keep the per-interval histograms.** A regression that appears after six hours is diagnosed
  from the interval where the distribution changed.

## 8. Checklist

- [ ] Percentiles to the required level, the maximum and the sample count are reported together.
- [ ] The load is open-loop, or the recording is corrected and says so.
- [ ] Latency is counted from the intended send or arrival time.
- [ ] The clock was checked on the target: vDSO in use, or TSC invariant and calibrated.
- [ ] The cost of the timestamp pair is known and is small against the interval measured.
- [ ] One histogram per thread; merged, not averaged.
- [ ] Warm-up excluded; steady state long enough for the highest percentile.
- [ ] The generator's own floor was measured.
- [ ] A soak run exists with pass criteria written down.

## Sources

- HdrHistogram: https://hdrhistogram.github.io/HdrHistogram/ ; HdrHistogram_c repository, tag 0.12.1,
  `include/hdr/hdr_histogram.h` and `src/hdr_histogram.c`: https://github.com/HdrHistogram/HdrHistogram_c
- wrk2 README (coordinated omission, `-R`, `--latency`, `--u_latency`): https://github.com/giltene/wrk2
- k6 documentation: open and closed models, constant-arrival-rate executor, dropped iterations,
  thresholds, built-in metrics, soak testing: https://grafana.com/docs/k6/latest/ ; releases:
  https://github.com/grafana/k6/releases
- Linux man-pages: clock_gettime(2), vdso(7), time_namespaces(7): https://man7.org/linux/man-pages/ ;
  the exported vDSO symbols at Linux 7.3: `arch/x86/entry/vdso/vdso64/vdso64.lds.S` (kernel tree)
- Linux kernel: `arch/x86/kernel/cpu/intel.c` (invariant TSC from CPUID 0x80000007 EDX bit 8);
  kernel parameters (`clocksource=`): https://docs.kernel.org/admin-guide/kernel-parameters.html
- Intel 64 and IA-32 Architectures Software Developer's Manual, volume 2, RDTSC and RDTSCP (read
  through the transcription at https://www.felixcloutier.com/x86/rdtsc and /rdtscp)
- C++ working draft, [time.clock.steady], [time.clock.hires]: https://eel.is/c++draft/time.clock
