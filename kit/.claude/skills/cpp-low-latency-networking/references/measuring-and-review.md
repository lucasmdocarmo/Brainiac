# Measuring network latency, counting system calls, and the review checklist

Checked on 2026-11-26 against `strace(1)` and `perf-trace(1)` (man7.org), the kernel's
`networking/timestamping`, and the other reference files of this skill. The program was compiled
without warnings and run on GCC 16.2 and Clang 23.1. Statistical method (warm-up, variance,
comparing two builds) and coordinated omission in general are in
`.claude/skills/low-latency-hpc-engineering/references/benchmarking-and-statistics.md`; this file
covers what is specific to network paths.

## 1. Say which latency

"Latency" without the two measurement points is not a number anyone can act on.

| Name | From | To | Taken with |
|---|---|---|---|
| wire-to-wire | the last bit of the inbound packet at the NIC | the first bit of the outbound packet at the NIC | hardware timestamps on both, or an external capture device on a tap or switch mirror port |
| stack-inclusive | kernel receive stamp (driver hands the packet to the stack) | kernel transmit stamp | `SO_TIMESTAMPING` software stamps, receive and transmit |
| application | after `recv` returns | before `send` is called | `clock_gettime(CLOCK_MONOTONIC)` or the TSC |
| time in socket buffer | kernel receive stamp | after `recv` returns | `SO_TIMESTAMPNS` against `CLOCK_REALTIME` |
| end-to-end | the venue's event time in the message | local processing done | needs clocks synchronised to the venue (PTP); otherwise it measures clock offset |

Rules:

- **Wire-to-wire is the number that competitors and venues see.** The application-level number
  leaves out the receive path (interrupt, stack, wake-up, time queued in the socket) and the
  transmit path (stack, qdisc, driver), which on a kernel stack are often larger than the
  application's own work.
- **Measure outside the system when the number matters**: a passive tap or a mirror port into a
  capture device with its own clock stamps both directions on one clock, with no observer effect
  on the host. Hardware timestamps on the host's NIC are the next best
  (`references/socket-tuning.md`, section 5).
- **Two clocks need synchronisation and an error bar.** A hardware stamp is in the NIC's clock;
  `CLOCK_REALTIME` is disciplined by NTP or PTP and can step; `CLOCK_MONOTONIC` cannot be compared
  across machines. State the synchronisation method and its accuracy next to any cross-clock number.
- **Match request and response by an identifier** (order ID, sequence number), not by order of
  arrival, and include the payload sizes: latency depends on size.
- **Break the total down**: receive stamp to `recv` return, decode, decision, encode, `send` call
  to transmit stamp. An improvement that cannot be attributed to a stage is usually noise.

## 2. Percentiles, load, and coordinated omission

- **Report the distribution**: p50, p90, p99, p99.9, p99.99 and the maximum, with the sample count.
  A p99.99 from 5,000 samples is one observation; say so or collect more.
- **Measure at the real message rate and in bursts.** An idle system measures cold caches and
  wake-ups; a saturated one measures queueing. Market data arrives in bursts, and the latency of
  the last message of a burst is the one that decides.
- **Coordinated omission.** A load generator that waits for each reply before sending the next
  request stops sending while the system is stalled, so the stall is recorded once instead of for
  every request it delayed. Send on a schedule and measure from the intended send time.
- **Record into a histogram with bounded error**, in memory, and print after the run. HdrHistogram
  (`HdrHistogram_c` for C and C++; its API and a compiled example are in
  `.claude/skills/cpp-profiling-observability/references/latency-measurement.md`) is the reference
  implementation; the example below uses a small built-in one so that it has no dependency. Never
  log per message on the measured path.
- **Keep the raw environment with the result**: kernel, NIC and driver versions, coalescing and
  offload settings, CPU isolation, the build's flags, the commit.

The program measures a UDP echo over loopback at a fixed request rate. It shows the method, not a
meaningful number: loopback has no NIC, and the machine it ran on is a shared virtual machine. Two
runs of the same binary there gave a p99 of 24.6 microseconds and of 393 microseconds, which is
the point of looking at tails and of controlling the environment.

```cpp
// C++20
// Round-trip latency of a UDP echo over loopback, measured from the intended send time of each
// request (so a stall is charged to every request it delays) into a fixed-size histogram.
#include <arpa/inet.h>
#include <netinet/in.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <unistd.h>

#include <array>
#include <atomic>
#include <bit>
#include <chrono>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <thread>

namespace {

void require(bool ok, const char* what) {
    if (!ok) {
        std::perror(what);
        std::abort();
    }
}

// close(2) releases the descriptor even when it reports an error, and must not be retried; the
// failure is reported rather than dropped.
void close_fd(int fd) {
    if (::close(fd) != 0) std::perror("close");
}

// Buckets with 16 linear steps per power of two: relative error below 1/16 at any magnitude,
// no allocation, constant-time recording. HdrHistogram does the same with configurable precision.
class Histogram {
public:
    void record(std::uint64_t value) noexcept {
        ++counts_[index_of(value)];
        ++total_;
        if (value > maximum_) maximum_ = value;
    }

    // The smallest bucket upper bound that covers at least the given fraction of the samples.
    [[nodiscard]] std::uint64_t percentile(double fraction) const noexcept {
        const auto wanted = static_cast<std::uint64_t>(fraction * static_cast<double>(total_));
        std::uint64_t seen = 0;
        for (std::size_t i = 0; i < counts_.size(); ++i) {
            seen += counts_[i];
            if (seen >= wanted && seen != 0) return upper_bound_of(i);
        }
        return maximum_;
    }

    [[nodiscard]] std::uint64_t maximum() const noexcept { return maximum_; }
    [[nodiscard]] std::uint64_t count() const noexcept { return total_; }

private:
    static constexpr unsigned sub_bits = 4;  // 16 sub-buckets
    static constexpr std::size_t buckets = (64 - sub_bits + 1) << sub_bits;

    static std::size_t index_of(std::uint64_t value) noexcept {
        if (value < (1U << sub_bits)) return static_cast<std::size_t>(value);
        const unsigned top = static_cast<unsigned>(std::bit_width(value)) - 1;  // position of the highest set bit
        const unsigned shift = top - sub_bits;
        return ((static_cast<std::size_t>(shift) + 1) << sub_bits) + ((value >> shift) & ((1U << sub_bits) - 1));
    }

    static std::uint64_t upper_bound_of(std::size_t index) noexcept {
        if (index < (1U << sub_bits)) return index;
        const std::size_t shift = (index >> sub_bits) - 1;
        const std::uint64_t base = (std::uint64_t{1} << sub_bits) | (index & ((1U << sub_bits) - 1));
        return ((base + 1) << shift) - 1;
    }

    std::array<std::uint64_t, buckets> counts_{};
    std::uint64_t total_ = 0;
    std::uint64_t maximum_ = 0;
};

int bound_udp_socket(sockaddr_in& address) {
    const int fd = ::socket(AF_INET, SOCK_DGRAM | SOCK_CLOEXEC, 0);
    require(fd >= 0, "socket");
    address = sockaddr_in{};
    address.sin_family = AF_INET;
    address.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    require(::bind(fd, reinterpret_cast<const sockaddr*>(&address), sizeof address) == 0, "bind");
    socklen_t size = sizeof address;
    require(::getsockname(fd, reinterpret_cast<sockaddr*>(&address), &size) == 0, "getsockname");
    const timeval timeout{1, 0};  // so that neither side can hang the test
    require(::setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &timeout, sizeof timeout) == 0, "SO_RCVTIMEO");
    return fd;
}

}  // namespace

int main() {
    using Clock = std::chrono::steady_clock;  // monotonic; normally clock_gettime in the vDSO (section 3 table)
    constexpr int requests = 5000;
    constexpr auto interval = std::chrono::microseconds(100);  // the offered load: 10,000 requests per second

    sockaddr_in server_address{};
    sockaddr_in client_address{};
    const int server = bound_udp_socket(server_address);
    const int client = bound_udp_socket(client_address);

    std::atomic<bool> stop{false};
    std::thread echo([&] {
        std::array<char, 64> buffer{};
        while (!stop.load(std::memory_order_relaxed)) {
            sockaddr_in from{};
            socklen_t size = sizeof from;
            const ssize_t n = ::recvfrom(server, buffer.data(), buffer.size(), 0, reinterpret_cast<sockaddr*>(&from), &size);
            if (n > 0) ::sendto(server, buffer.data(), static_cast<std::size_t>(n), 0, reinterpret_cast<const sockaddr*>(&from), size);
        }
    });

    Histogram histogram;
    std::array<char, 32> payload{};
    const Clock::time_point start = Clock::now();
    for (int i = 0; i < requests; ++i) {
        const Clock::time_point intended = start + i * interval;
        while (Clock::now() < intended) {
        }  // busy wait: sleeping would add the timer's and the scheduler's latency to the pacing
        require(::sendto(client, payload.data(), payload.size(), 0, reinterpret_cast<const sockaddr*>(&server_address),
                         sizeof server_address) == static_cast<ssize_t>(payload.size()), "sendto");
        require(::recv(client, payload.data(), payload.size(), 0) == static_cast<ssize_t>(payload.size()), "recv");
        // Measured from when the request should have been sent, not from when it was: if the
        // previous reply was late, this request started late and that delay is part of its latency.
        const auto latency = std::chrono::duration_cast<std::chrono::nanoseconds>(Clock::now() - intended);
        histogram.record(static_cast<std::uint64_t>(latency.count()));
    }
    stop.store(true, std::memory_order_relaxed);
    echo.join();  // returns within the receive time-out
    close_fd(client);
    close_fd(server);

    std::printf("samples %llu\n", static_cast<unsigned long long>(histogram.count()));
    for (const double fraction : {0.50, 0.90, 0.99, 0.999, 0.9999}) {
        std::printf("p%-7.4g %10llu ns\n", fraction * 100, static_cast<unsigned long long>(histogram.percentile(fraction)));
    }
    std::printf("max      %10llu ns\n", static_cast<unsigned long long>(histogram.maximum()));
    const bool ordered = histogram.percentile(0.5) <= histogram.percentile(0.99) &&
                         histogram.percentile(0.99) <= histogram.percentile(0.9999);
    return histogram.count() == static_cast<std::uint64_t>(requests) && ordered ? 0 : 1;
}
```

## 3. Counting system calls and context switches

The target for a hot path is a known, small number of system calls per message (zero with a bypass
stack or `SQPOLL`, one or two with batching) and no involuntary context switches.

- **`strace -c -f -p <pid>`** attaches, counts calls per system call, and prints the table on
  interrupt (`-c` is `--summary-only`; `-w` / `--summary-wall-clock` reports wall-clock instead
  of system time; `-f` follows threads; `-e trace=%network` restricts to network calls). `strace`
  uses `ptrace` and slows the traced process severely: use it for counts on a test system, never
  for timing, and never on production order flow.
- **`perf trace -s -p <pid>`** shows a per-thread summary of system calls with count, minimum,
  average and maximum time and relative standard deviation (`-S` adds the summary to the full
  trace; `--syscalls`, `-e`, `--max-stack` refine it). It uses tracepoints, with much lower
  overhead than `strace`, and usually needs privileges.
- **`perf stat -e context-switches,cpu-migrations,page-faults -p <pid> -- sleep 10`** gives the
  counts that should be zero or near zero for a pinned, pre-faulted hot thread.
  `/proc/<pid>/task/<tid>/status` shows `voluntary_ctxt_switches` and
  `nonvoluntary_ctxt_switches` per thread: voluntary ones mean the thread blocked, involuntary
  ones mean it was preempted.
- Divide by the number of messages handled in the interval. "3.02 system calls per message" is a
  result; "epoll_wait is high in the profile" is not.

What to do with the result:

| Observation | Likely cause | Direction |
|---|---|---|
| one `epoll_wait`, one `recv`, one `send` per message | readiness loop without batching | drain until `EAGAIN`; `recvmmsg`; io_uring batching |
| `epoll_ctl` per message | re-arming with `EPOLLONESHOT` or toggling `EPOLLOUT` | edge-triggered, registered once |
| `futex` calls on the I/O thread | a mutex, a condition variable, or an allocator lock | remove the lock from the path; single-producer queues |
| `write` to a log descriptor | synchronous logging | hand log records to another thread |
| `clock_gettime` appearing as a system call | the vDSO is not in use (unusual clock source, some virtual machines) | check the clock source; use the TSC with care (`.claude/skills/cpp-profiling-observability/references/latency-measurement.md`, section 5) |
| `mmap`, `brk`, `munmap`, page faults | allocation on the path | `.claude/skills/cpp-memory-allocators/SKILL.md` |
| involuntary context switches | another thread on the core, or the scheduler tick | isolation and affinity (machine settings, `.claude/skills/cpp-os-kernel-tuning/SKILL.md`) |
| many voluntary switches on a "spinning" thread | the loop blocks somewhere | find the blocking call with `perf trace` |

## 4. Review checklist for a network hot path

Receive side:

- [ ] The path from "packet available" to "message decoded" has a stated number of system calls,
      and a measurement (`perf trace -s`) agrees.
- [ ] Sockets are non-blocking; every read loop ends on `EAGAIN` (edge-triggered) or is bounded
      per turn with a ready list; `EINTR` is handled; a zero-length read on TCP closes the session.
- [ ] No allocation per message: buffers come from a pool or a ring sized at start-up; a counting
      `operator new` test covers the decode path.
- [ ] Every length, count and offset from the wire is checked against the bytes received before
      use. The decoder has a fuzz target run with ASan and UBSan.
- [ ] Bytes become values through `memcpy` or `bit_cast` with explicit byte order; no
      `reinterpret_cast` to message structs; layouts are pinned by `static_assert`.
- [ ] Sequence numbers are checked before a message is applied; gaps, duplicates and recoveries
      are counted and exported; state touched by a gap is marked stale.
- [ ] Multicast: the socket is bound to the group, `IP_MULTICAST_ALL` is 0, the join names the
      interface, A and B have separate sockets and counters.
- [ ] Drops are observable at each layer: NIC, socket (`SO_RXQ_OVFL`), application.

Send side:

- [ ] One `send` per message (or one `writev`); `TCP_NODELAY` set and verified; no header and body
      in separate calls.
- [ ] Partial writes and `EAGAIN` are handled without blocking the thread, and there is a policy
      for a peer that does not read (bounded queue, then disconnect).
- [ ] `MSG_NOSIGNAL` or `SIGPIPE` ignored.
- [ ] The message is encoded into a preallocated buffer; no string building, no `std::format` to
      `std::string`, no locale-dependent conversions.
- [ ] The session layer's bookkeeping (sequence numbers, resend store) does not write to disk
      synchronously on the send path.

Threading and placement:

- [ ] One thread owns each socket and each ring; hand-offs between threads use bounded
      single-producer queues; no mutex is taken on the path.
- [ ] The thread is pinned; its core, the NIC queue's interrupt (or polling) and the NIC are on
      the same NUMA node; the placement is logged at start-up.
- [ ] If the thread spins, the core is dedicated and isolated, and the cost (a core, power) is
      accepted in the design. If it blocks, the wake-up latency is in the budget.
- [ ] Coroutines on the path are long-lived; frames come from a pool or are counted; no reference
      parameter outlives its referent.

Configuration and operations:

- [ ] Every socket option is checked for success and read back; requested and applied values are
      logged.
- [ ] The service states which machine settings it depends on (buffer limits, busy-poll sysctls,
      coalescing, flow rules, huge pages) and fails or warns at start-up when they are missing.
- [ ] io_uring or a bypass library is probed at start-up, and the fallback, if any, is visible in
      metrics rather than silent.
- [ ] Time-outs, heartbeats and reconnect logic exist and are tested, including a stalled peer.
- [ ] Protocol recovery (resend requests, snapshots, session resets) is tested with injected loss.

Evidence:

- [ ] Latency is reported as percentiles to p99.99 and the maximum, between named points, at the
      real rate and under burst, with the environment recorded.
- [ ] The load generator sends on a schedule (no coordinated omission).
- [ ] The change is compared with the previous build on the same machine and settings, more than
      once.

## 5. Common wrong conclusions

| Claim | Why it does not follow | What to do |
|---|---|---|
| "The handler takes 2 microseconds, so latency is 2 microseconds" | the receive and transmit paths and queueing are not in that number | measure wire-to-wire or with kernel stamps |
| "io_uring is faster than epoll" | depends on batching, features and kernel; with one operation per call it is not | compare both on the workload |
| "Busy polling halved the median" | the tail may be unchanged or worse on a shared core | look at p99.9 and the maximum, and at the core's isolation |
| "Zero copy must be faster" | page pinning and notifications cost more than copying small messages | measure at the real message size |
| "No drops: the application saw every sequence number" | the B feed may be filling holes in A | per-feed gap counters |
| "Average latency improved 10%" | an average hides a worse tail | percentiles, same load, several runs |
| "It passed on loopback" | no NIC, no driver, no interrupts, no real MTU | test on the target NIC and switch |

## Sources

- man7.org: `strace(1)` (`-c`, `-w`, `-f`, `-e trace=%network`), `perf-trace(1)` (`-s`, `-S`,
  `--syscalls`, `--max-stack`), `socket(7)`.
- docs.kernel.org: `networking/timestamping`.
- This skill's other reference files for the mechanisms named in the checklist.
