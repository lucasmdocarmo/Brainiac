# Verifying isolation: measuring noise and wake-up latency

A tuning change is finished when a measurement shows what it did. This file gives the tools that
measure what the kernel, the hardware and other tasks take from a CPU, how to read their output, and
two programs that take the same measurements from inside a C++ process.

Tool options were checked on 2026-11-27 against the `rtla` manual pages in the Linux 7.3 tree
(`Documentation/tools/rtla/`), the tracer documents (`Documentation/trace/`), `perf-sched.txt` in the
perf sources, and the manual pages shipped in rt-tests 2.11 (`cyclictest.8`, `hwlatdetect.8`, taken
from the release archive on kernel.org). The tools need root or tracing permissions and were not
executed here; the output lines shown in comments are from the kernel's own documents. The two C++
programs were compiled without warnings with GCC 16.2 and Clang 23.1
(`-std=c++20 -Wall -Wextra -Wpedantic -Werror -pthread -O2`) and run on Compiler Explorer (a shared
virtual machine, Linux 7.0), where they report plenty of noise: that is what they are for.

## 1. Two different questions

| Question | Applies to | Tool |
|---|---|---|
| How much of the CPU does a thread that never sleeps lose, and to what? | busy-polling threads on isolated CPUs | `rtla osnoise`, `rtla hwnoise`, the `noise` program below |
| How late does a thread that sleeps start running after its wake-up time? | timer-driven and interrupt-driven threads | `rtla timerlat`, `cyclictest`, the `periodic` program below |

They need different tuning (the first is isolation, the second is idle states, interrupt latency and
the scheduler), so measure the one that matches the thread's design. In both cases report the
distribution up to the maximum over a long run: an isolation defect that fires once a minute is
invisible in a ten-second test and in any average.

## 2. `rtla osnoise`: what interrupts a spinning thread

The osnoise tracer runs a kernel thread per CPU that reads the time in a loop with preemption,
softirqs and interrupts enabled. A gap between two reads above a threshold (5 microseconds by default)
is noise; the tracer attributes it by counting NMIs, interrupts, softirqs and threads that ran in the
gap, and counts as hardware noise any gap with no such event.

```bash
# Not executed here; root. Isolated CPUs 8-15, ten minutes, summary at the end.
rtla osnoise top -c 8-15 -d 10m -q
# Columns (from the tool's manual page):
#   CPU Period  Runtime  Noise  % CPU Aval  Max Noise  Max Single  HW  NMI  IRQ  Softirq  Thread
# Runtime and Noise are totals in microseconds; "% CPU Aval" is the share the thread kept;
# "Max Single" is the longest single interruption; the last five are counts by cause.

rtla osnoise top -c 8-15 -a 20        # automatic trace mode: stop at the first single noise above
                                      # 20 us and save the trace to osnoise_trace.txt
rtla osnoise hist -c 8-15 -d 10m      # histogram of the individual noise samples
```

Reading it:

- `IRQ` close to one per millisecond times the duration (on a 1000 Hz kernel) is the scheduler tick:
  the CPU is not in full-dynticks mode, or more than one task is runnable. Note that the osnoise
  thread is itself a task on the CPU; measure with the application stopped, or account for that.
- `Thread` counts are other tasks that ran: kernel workers, RCU threads, a stray user thread. The
  saved trace names them.
- `HW` with `NMI` at zero is time taken below the kernel: firmware. Confirm with `rtla hwnoise`.
- `-P` sets the scheduling policy of the measuring threads (`-P f:1` for `SCHED_FIFO` 1). The manual
  page's example reduces the runtime (`-r 900000`) when doing so, to avoid starving the tool itself.

`rtla hwnoise` runs the same loop with interrupts disabled, so only NMIs and hardware or firmware
remain: `rtla hwnoise -c 8-15 -T 1 -d 10m -q` (threshold 1 microsecond, the manual page's example).

## 3. The `hwlat` tracer and `hwlatdetect`: firmware pauses

The hardware latency detector spins with interrupts disabled and looks for gaps in the time stamp
counter; anything it finds was an SMI or other hardware event (or an NMI, which it counts separately).
Its document says it should never be used in production: it takes a CPU for half of every second by
default (`width` 500000 of `window` 1000000 microseconds).

```bash
# Not executed here; root.
echo hwlat > /sys/kernel/tracing/current_tracer
echo 10 > /sys/kernel/tracing/tracing_thresh          # report gaps above 10 us (the default when 0)
cat /sys/kernel/tracing/trace                         # one line per gap found
cat /sys/kernel/tracing/tracing_max_latency           # largest gap seen, in microseconds
echo nop > /sys/kernel/tracing/current_tracer         # stop

# rt-tests wraps the same tracer:
hwlatdetect --duration=10m --threshold=10 --report=hwlat.txt
```

A machine that shows firmware pauses here cannot be fixed from the kernel or the application; see
section 4 of `power-memory-firmware.md`. On x86, `turbostat` has an `SMI` column and `cyclictest
--smi` counts SMIs on processors that have the counter.

## 4. `rtla timerlat` and `cyclictest`: wake-up latency

Both arm a periodic timer and measure how late the woken thread runs. `timerlat` is in the kernel and
reports two values per activation: the latency of the timer **interrupt** and the latency of the
**thread** it wakes, which separates "interrupts were disabled" from "the scheduler or another task
delayed it". `cyclictest` (rt-tests) is the older user-space tool and reports the thread latency.

```bash
# Not executed here; root.
rtla timerlat top -c 8-15 -d 30m -q
#   per CPU: IRQ Timer Latency (us) cur/min/avg/max | Thread Timer Latency (us) cur/min/avg/max
rtla timerlat top -c 8-15 -a 40       # automatic mode: stop and save the trace, with the stack,
                                      # at the first thread latency above 40 us
rtla timerlat hist -c 8-15 -d 30m     # histogram per CPU
#   -u (default) uses user-space threads, so the kernel-to-user return is included; -k kernel threads
#   -p <us> period; --dma-latency <us> holds a CPU latency QoS request for the run

# The invocation from the cyclictest manual page, adapted to pinned CPUs:
cyclictest --default-system --mlockall --smp --priority=98 --interval=250 --distance=0 \
           --secaligned --histogram=1000 --histfile=output.txt --duration=30m
#   --default-system: do not write 0 to /dev/cpu_dma_latency (cyclictest does by default)
#   -a <cpus> runs the threads on a chosen set; -q prints only the summary; --json=<file>
```

Rules for a measurement that means something:

- Run it **with the production workload and background load present**. An idle machine has the best
  cache state and the worst idle-state wake-ups; neither is what production sees.
- Run for hours, and keep the histogram and the maximum, not the average. State the duration with the
  result.
- Keep the tool's own settings from hiding the problem: its priority (`timerlat` threads default to
  `SCHED_FIFO` 95 for user threads), its QoS request and its affinity are part of the result. Measure
  at the priority and with the idle-state settings the application will have.
- When the automatic mode stops on an outlier, the saved trace is the diagnosis: it shows what ran or
  had interrupts off just before.

## 5. Scheduler and interrupt evidence

```bash
# Read-only files:
cat /proc/interrupts                    # per-CPU counts per interrupt; read twice and subtract
cat /proc/softirqs                      # the same for softirq classes (TIMER, NET_RX, RCU, SCHED, ...)
grep ctxt /proc/<pid>/task/<tid>/status # voluntary_ctxt_switches / nonvoluntary_ctxt_switches of one thread
cat /proc/<pid>/task/<tid>/schedstat    # time on CPU, time waiting on a run queue, number of timeslices

# Needs perf with scheduler tracepoints (root or perf_event_paranoid allowing it). Not executed here.
perf sched record -- sleep 30           # record scheduling events system-wide
perf sched latency --sort max           # per task: runtime, count, average and maximum wait for a CPU
perf sched timehist                     # per switch: wait time, scheduling delay, run time
perf sched map                          # which task ran on which CPU over time
```

In `/proc/interrupts` the rows with names are architecture interrupts: `LOC` the local timer, `NMI`,
`RES` rescheduling IPIs, `CAL` function-call IPIs, `TLB` shootdowns. On a correctly isolated CPU
running one busy thread, the per-interval differences for that CPU's column should be near zero for
every row; with `nohz_full` and a single runnable task, `LOC` must stop growing at the tick rate (the
residual 1 Hz tick runs on a housekeeping CPU). Any device interrupt row that moves is an affinity that
was missed.

The kernel's isolation document gives a direct recipe with tracefs: enable `sched_switch` and the
`irq_vectors` events, run the workload for ten seconds, and read
`/sys/kernel/tracing/per_cpu/cpu<N>/trace`. On an undisturbed CPU the document's sample shows only the
switch into the workload and, ten seconds later, the rescheduling interrupt that ends the run. Finer events (`workqueue`, `timer`, `tick_stop`) identify what did disturb it.
The same data can be collected with a BPF program; `kernel-side-programming.md` has one that counts
how often a process's threads were displaced.

## 6. The same measurements from inside the process

A production service cannot run `rtla` continuously, but it can run these two loops: one on a spare
isolated CPU as a permanent noise monitor, the other as the measurement around its own periodic work.
Both record without allocating.

### Noise seen by a spinning thread

```cpp
// C++20
// Linux: measure what interrupts a busy thread, from inside the process. The thread spins
// reading the clock; a gap between two consecutive reads that is far above the usual one is
// time during which something else used the CPU (an interrupt, another thread, the kernel,
// firmware). /proc/interrupts and the context-switch counters then say what it was.
#include <sched.h>
#include <sys/resource.h>
#include <time.h>

#include <algorithm>
#include <cstdint>
#include <cstdio>
#include <fstream>
#include <map>
#include <sstream>
#include <string>

[[nodiscard]] std::int64_t now_nanos() {
    timespec value{};
    clock_gettime(CLOCK_MONOTONIC, &value);            // vDSO: no system call with a TSC clocksource
    return static_cast<std::int64_t>(value.tv_sec) * 1'000'000'000 + value.tv_nsec;
}

// Interrupt counts of one CPU, keyed by the first column of /proc/interrupts (the IRQ number
// or a name such as LOC for the local timer, RES for rescheduling IPIs, TLB for shootdowns).
[[nodiscard]] std::map<std::string, std::uint64_t> interrupts_on(int cpu) {
    std::map<std::string, std::uint64_t> counts;
    std::ifstream file("/proc/interrupts");
    std::string line;
    std::getline(file, line);                          // header: one column per online CPU
    std::istringstream header(line);
    int column = -1;
    int index = 0;
    for (std::string name; header >> name; ++index) {
        if (name == "CPU" + std::to_string(cpu)) {
            column = index;
        }
    }
    if (column < 0) {
        return counts;
    }
    while (std::getline(file, line)) {
        std::istringstream fields(line);
        std::string label;
        fields >> label;
        if (!label.empty() && label.back() == ':') {
            label.pop_back();
        }
        std::uint64_t value = 0;
        bool found = true;
        for (int skip = 0; skip <= column; ++skip) {
            if (!(fields >> value)) {                  // summary rows have fewer columns
                found = false;
                break;
            }
        }
        if (found) {
            counts[label] = value;
        }
    }
    return counts;
}

int main() {
    const int cpu = sched_getcpu();
    constexpr std::int64_t run_nanos = 500'000'000;    // observation window: 0.5 s
    constexpr std::int64_t threshold_nanos = 2'000;    // report gaps above 2 microseconds

    rusage before{};
    getrusage(RUSAGE_THREAD, &before);
    const auto irq_before = interrupts_on(cpu);

    std::uint64_t reads = 0;
    std::uint64_t gaps = 0;
    std::int64_t lost_nanos = 0;
    std::int64_t longest_nanos = 0;
    const std::int64_t start = now_nanos();
    std::int64_t previous = start;
    while (previous - start < run_nanos) {
        const std::int64_t current = now_nanos();
        const std::int64_t gap = current - previous;
        if (gap > threshold_nanos) {
            ++gaps;
            lost_nanos += gap;
            longest_nanos = std::max(longest_nanos, gap);
        }
        previous = current;
        ++reads;
    }

    rusage after{};
    getrusage(RUSAGE_THREAD, &after);
    const auto irq_after = interrupts_on(cpu);

    std::printf("cpu %d (moved: %s), %llu clock reads, %.0f ns per read on average\n", cpu,
                sched_getcpu() == cpu ? "no" : "yes", static_cast<unsigned long long>(reads),
                static_cast<double>(previous - start) / static_cast<double>(reads));
    std::printf("gaps above %lld ns: %llu, longest %lld ns, total %.3f%% of the window\n",
                static_cast<long long>(threshold_nanos), static_cast<unsigned long long>(gaps),
                static_cast<long long>(longest_nanos),
                100.0 * static_cast<double>(lost_nanos) / static_cast<double>(previous - start));
    std::printf("context switches: %ld involuntary, %ld voluntary\n", after.ru_nivcsw - before.ru_nivcsw,
                after.ru_nvcsw - before.ru_nvcsw);
    for (const auto& [label, count] : irq_after) {
        const auto earlier = irq_before.find(label);
        const std::uint64_t delta = count - (earlier == irq_before.end() ? 0 : earlier->second);
        if (delta != 0) {
            std::printf("interrupt %s fired %llu times on this CPU\n", label.c_str(),
                        static_cast<unsigned long long>(delta));
        }
    }
    return 0;
}
```

One run on Compiler Explorer (a two-CPU shared virtual machine) printed 630 gaps in half a second, 426
local-timer interrupts and 10 involuntary context switches, and reported that the thread had been
moved to the other CPU, which is what happens to a thread that is not pinned.
On an isolated `nohz_full` CPU the target is zero gaps, zero switches and no interrupt row moving. The
program does not pin itself so that it can be started on the CPU under test with `taskset -c <cpu>`.

### Wake-up lateness of a periodic thread

```cpp
// C++20
// Linux: a periodic loop on absolute deadlines with clock_nanosleep, recording how late each
// wake-up was. This is the measurement cyclictest makes, inside the application.
#include <sys/prctl.h>
#include <sys/resource.h>
#include <time.h>

#include <algorithm>
#include <array>
#include <cerrno>
#include <cstdint>
#include <cstdio>
#include <cstring>

constexpr std::int64_t nanos_per_second = 1'000'000'000;

[[nodiscard]] std::int64_t to_nanos(const timespec& value) {
    return static_cast<std::int64_t>(value.tv_sec) * nanos_per_second + value.tv_nsec;
}

void add_nanos(timespec& value, std::int64_t nanos) {
    value.tv_nsec += nanos;
    while (value.tv_nsec >= nanos_per_second) {
        value.tv_nsec -= nanos_per_second;
        ++value.tv_sec;
    }
}

// Fixed-size histogram of wake-up lateness in microseconds: no allocation while recording.
// The last bucket collects everything at or above its index; the true maximum is kept apart.
class LatenessHistogram {
public:
    void record(std::int64_t nanos) {
        const std::int64_t micros = std::max<std::int64_t>(nanos, 0) / 1000;
        const auto bucket = static_cast<std::size_t>(std::min<std::int64_t>(micros, buckets_.size() - 1));
        ++buckets_[bucket];
        ++count_;
        max_nanos_ = std::max(max_nanos_, nanos);
    }

    // Smallest bucket value such that at least `quantile` of the samples are at or below it.
    [[nodiscard]] std::size_t percentile_micros(double quantile) const {
        const auto wanted = static_cast<std::uint64_t>(quantile * static_cast<double>(count_));
        std::uint64_t seen = 0;
        for (std::size_t bucket = 0; bucket < buckets_.size(); ++bucket) {
            seen += buckets_[bucket];
            if (seen >= wanted) {
                return bucket;
            }
        }
        return buckets_.size() - 1;
    }

    [[nodiscard]] std::int64_t max_nanos() const { return max_nanos_; }
    [[nodiscard]] std::uint64_t count() const { return count_; }

private:
    std::array<std::uint64_t, 10'000> buckets_{};   // 0 to 9999 microseconds
    std::uint64_t count_ = 0;
    std::int64_t max_nanos_ = 0;
};

int main() {
    // Timer slack delays the wake-up of threads under a normal policy so that the kernel can
    // group timer expirations (default 50 microseconds). 1 ns asks for the minimum; the value is
    // not used for threads under a real-time policy.
    if (prctl(PR_SET_TIMERSLACK, 1UL, 0UL, 0UL, 0UL) != 0) {
        std::printf("PR_SET_TIMERSLACK: %s\n", std::strerror(errno));
    }

    constexpr std::int64_t period_nanos = 500'000;    // 2 kHz
    constexpr int cycles = 2'000;                     // one second
    static LatenessHistogram histogram;               // static: not on the stack, zero-initialised

    rusage before{};
    getrusage(RUSAGE_THREAD, &before);

    timespec next{};
    clock_gettime(CLOCK_MONOTONIC, &next);
    for (int cycle = 0; cycle < cycles; ++cycle) {
        add_nanos(next, period_nanos);
        // Absolute deadline: a late wake-up does not shift the following deadlines, so the
        // period does not drift. clock_nanosleep returns the error number; EINTR means a signal
        // handler ran and the sleep is simply repeated with the same deadline.
        while (clock_nanosleep(CLOCK_MONOTONIC, TIMER_ABSTIME, &next, nullptr) == EINTR) {
        }
        timespec now{};
        clock_gettime(CLOCK_MONOTONIC, &now);
        histogram.record(to_nanos(now) - to_nanos(next));
        // ... the periodic work goes here; it must finish before `next + period` ...
    }

    rusage after{};
    getrusage(RUSAGE_THREAD, &after);
    std::printf("samples %llu\n", static_cast<unsigned long long>(histogram.count()));
    std::printf("wake-up lateness: p50 %zu us, p99 %zu us, p99.9 %zu us, max %.1f us\n",
                histogram.percentile_micros(0.50), histogram.percentile_micros(0.99),
                histogram.percentile_micros(0.999), static_cast<double>(histogram.max_nanos()) / 1000.0);
    std::printf("involuntary context switches during the loop: %ld\n", after.ru_nivcsw - before.ru_nivcsw);
    return 0;
}
```

Two runs on Compiler Explorer under the default policy: p50 6 and 14 microseconds, p99 11 and 219,
maximum 15 and 1508. The spread between two runs of one second each on the same machine is the point:
a one-second sample says nothing about the tail.

Notes on the method:

- Sleeping until an **absolute** time and measuring against that time is what makes the result free of
  coordinated omission for the timer itself: a late cycle is charged its full lateness and does not
  push the following deadlines back. For request latency the same idea applies to the intended send
  time; `.claude/skills/cpp-profiling-observability/references/latency-measurement.md` covers
HdrHistogram and corrected recording.
- The fixed array is enough for a demonstration. For production use a real HDR histogram (bounded
  relative error over a wide range) and export it from another thread.
- Timer slack is 50 microseconds by default for threads under a normal policy and is not applied to
  real-time threads (prctl documentation). Forgetting it makes a normal-policy measurement look worse
  than the scheduler is.
- The absolute values on a shared virtual machine are meaningless; the program is for the target.

## 7. What "verified" means

For each isolated CPU, with the production workload running, over a run of hours:

1. `rtla osnoise` (or the in-process monitor): maximum single noise and counts by cause, with every
   cause either removed or explained.
2. `rtla hwnoise` or `hwlat` once per hardware and firmware version: no firmware pause above the
   budget.
3. For threads that sleep: `rtla timerlat` or `cyclictest` histogram with the maximum inside the
   budget, taken with production settings.
4. `/proc/interrupts` difference for the CPU: no device interrupt, tick as expected.
5. The application's own counters: zero page faults (`getrusage`, `perf stat -e page-faults`), zero
   involuntary context switches, zero system calls in the steady state where the design says so
   (`perf stat -e raw_syscalls:sys_enter -t <tid>`).

Keep the commands and their output with the release. When the kernel, the firmware or the hardware
changes, run them again: none of these properties survives an upgrade by default.

## Sources

Linux 7.3: `Documentation/tools/rtla/rtla-osnoise.rst`, `rtla-osnoise-top.rst`, `rtla-hwnoise.rst`,
`rtla-timerlat.rst`, `rtla-timerlat-top.rst`, `rtla-timerlat-hist.rst`, `common_options.txt`,
`common_osnoise_options.txt`, `common_timerlat_options.txt`; `Documentation/trace/osnoise-tracer.rst`,
`timerlat-tracer.rst`, `hwlat_detector.rst`; `Documentation/admin-guide/cpu-isolation.rst`;
`Documentation/filesystems/proc.rst`; `tools/perf/Documentation/perf-sched.txt`;
`tools/power/x86/turbostat/turbostat.8`. rt-tests 2.11 (kernel.org release archive):
`src/cyclictest/cyclictest.8`, `src/hwlatdetect/hwlatdetect.8`. man-pages: clock_nanosleep(2),
getrusage(2), PR_SET_TIMERSLACK(2const).
