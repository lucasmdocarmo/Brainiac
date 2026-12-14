# Socket options for latency: exact names, levels and semantics

Checked on 2026-11-26 against `tcp(7)`, `socket(7)`, `udp(7)`, `ip(7)`, `recvmmsg(2)` (man-pages,
man7.org) and the kernel documents `networking/napi`, `networking/msg_zerocopy`,
`networking/timestamping` and `admin-guide/sysctl/net`. Three programs were compiled without
warnings and run on GCC 16.2 and Clang 23.1 (Compiler Explorer, Linux 7.0). Every option here is
Linux; where a man page says "should not be used in code intended to be portable", so does the table.

Options are per socket and are set by the program. The sysctls and limits mentioned
(`net.core.rmem_max`, `net.core.busy_read`, ...) are machine settings: describe the requirement,
and let the administrator apply it.

## 1. The options

| Option | Level | Since | Semantics from the man page |
|---|---|---|---|
| `TCP_NODELAY` | `IPPROTO_TCP` | | disables the Nagle algorithm: segments are "sent as soon as possible, even if there is only a small amount of data". Overridden by `TCP_CORK`, but setting it forces a flush of pending output even when corked |
| `TCP_QUICKACK` | `IPPROTO_TCP` | 2.4.4 | acknowledgements are sent immediately instead of delayed. "This flag is not permanent": the stack enters and leaves quickack mode by itself afterwards. Not portable |
| `TCP_CORK` | `IPPROTO_TCP` | 2.2 | do not send partial frames; queued data goes out when the option is cleared. There is a 200 millisecond ceiling, after which queued data is sent anyway. Not portable |
| `SO_BUSY_POLL` | `SOL_SOCKET` | 3.11 | approximate time in microseconds to busy poll on a blocking receive when there is no data. Raising the value needs `CAP_NET_ADMIN`. Default from `net.core.busy_read`. Works only when the socket last received from a device that supports it. "Will increase both CPU utilization and power usage" |
| `SO_REUSEPORT` | `SOL_SOCKET` | 3.9 | several `AF_INET` or `AF_INET6` sockets may bind the same address and port. Must be set on every socket, the first included, before `bind`; all must have the same effective UID. TCP: one listener per thread, with the kernel spreading connections. UDP: datagrams are spread across the sockets |
| `SO_ATTACH_REUSEPORT_CBPF`, `_EBPF` | `SOL_SOCKET` | | a BPF program chooses the socket of the reuseport group, for example by CPU or by receive queue |
| `SO_RCVBUF` | `SOL_SOCKET` | | maximum receive buffer in bytes. "The kernel doubles this value (to allow space for bookkeeping overhead)" and `getsockopt` returns the doubled value. The request is capped at `net.core.rmem_max`. Minimum (doubled) 256 |
| `SO_SNDBUF` | `SOL_SOCKET` | | the same for sending; capped at `net.core.wmem_max`; minimum (doubled) 2048 |
| `SO_RCVBUFFORCE`, `SO_SNDBUFFORCE` | `SOL_SOCKET` | 2.6.14 | as above without the cap, for a process with `CAP_NET_ADMIN` |
| `SO_INCOMING_CPU` | `SOL_SOCKET` | get 3.19, set 4.4 | reading returns the CPU that handled the socket's packets; setting associates the socket with a CPU, for one listener per receive queue |
| `SO_INCOMING_NAPI_ID` | `SOL_SOCKET` | 4.12 | the NAPI ID of the receive queue the last packet came from; used to group sockets by queue for busy polling |
| `SO_RXQ_OVFL` | `SOL_SOCKET` | 2.6.33 | each received message carries a 32-bit count of packets the socket has dropped since creation |
| `SO_TIMESTAMP`, `SO_TIMESTAMPNS` | `SOL_SOCKET` | NS: 2.6.22 | receive time of each datagram as a control message (`SCM_TIMESTAMP` with a `timeval`, `SCM_TIMESTAMPNS` with a `timespec`), clock `CLOCK_REALTIME`. The two are mutually exclusive on one socket |
| `SO_TIMESTAMPING` | `SOL_SOCKET` | | a bit mask of `SOF_TIMESTAMPING_*` flags: software and hardware stamps, receive and transmit (section 5) |
| `SO_ZEROCOPY` | `SOL_SOCKET` | | opt-in required before `MSG_ZEROCOPY` is honoured on `send` (section 4) |
| `UDP_SEGMENT` | `IPPROTO_UDP` (`SOL_UDP`) | 4.18 | segmentation offload: one large `send` is split into datagrams of the given size as late as possible |
| `UDP_GRO` | `IPPROTO_UDP` (`SOL_UDP`) | 5.0 | receive offload: several datagrams arrive as one buffer with a control message giving the segment size. Not portable |

The first program sets the main options and reads each back, because what the kernel applied is
not always what was asked for. On the test machine `SO_RCVBUF` of 262144 read back as 524288, with
`rmem_max` at 4194304.

```cpp
// C++20
// Set the latency-related socket options and read each one back: what was asked for is not
// always what the kernel applied. Linux only.
#include <arpa/inet.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <sys/socket.h>
#include <unistd.h>

#include <algorithm>
#include <cerrno>
#include <cstdio>
#include <cstring>

namespace {

// Returns the value read back after setting it, or -errno if the set failed.
int set_and_get(int fd, int level, int name, int value) {
    if (::setsockopt(fd, level, name, &value, sizeof value) != 0) return -errno;
    int applied = 0;
    socklen_t size = sizeof applied;
    if (::getsockopt(fd, level, name, &applied, &size) != 0) return -errno;
    return applied;
}

void report(const char* name, int requested, int applied) {
    if (applied < 0) {
        std::printf("%-16s requested %7d  failed: %s\n", name, requested, std::strerror(-applied));
    } else {
        std::printf("%-16s requested %7d  applied %7d\n", name, requested, applied);
    }
}

long read_limit(const char* path) {
    long value = -1;
    if (std::FILE* file = std::fopen(path, "r")) {
        if (std::fscanf(file, "%ld", &value) != 1) value = -1;
        static_cast<void>(std::fclose(file));  // read-only stream: nothing is lost if closing fails
    }
    return value;
}

// close(2) releases the descriptor even when it reports an error, and must not be retried; the
// failure is reported rather than dropped.
void close_fd(int fd) {
    if (::close(fd) != 0) std::perror("close");
}

}  // namespace

int main() {
    const int tcp = ::socket(AF_INET, SOCK_STREAM | SOCK_CLOEXEC, 0);
    const int udp_a = ::socket(AF_INET, SOCK_DGRAM | SOCK_CLOEXEC, 0);
    const int udp_b = ::socket(AF_INET, SOCK_DGRAM | SOCK_CLOEXEC, 0);
    if (tcp < 0 || udp_a < 0 || udp_b < 0) return 1;
    bool ok = true;

    // Nagle off: small writes leave at once. Level IPPROTO_TCP.
    const int nodelay = set_and_get(tcp, IPPROTO_TCP, TCP_NODELAY, 1);
    report("TCP_NODELAY", 1, nodelay);
    ok = ok && nodelay == 1;

    // Quick acknowledgements: a request, not a setting. The stack may leave the mode again,
    // so code that depends on it sets it again after each receive.
    report("TCP_QUICKACK", 1, set_and_get(tcp, IPPROTO_TCP, TCP_QUICKACK, 1));

    // Buffers: the kernel doubles the value it is given and caps the request at rmem_max / wmem_max.
    const int wanted = 256 * 1024;
    const int receive_buffer = set_and_get(udp_a, SOL_SOCKET, SO_RCVBUF, wanted);
    report("SO_RCVBUF", wanted, receive_buffer);
    const long rmem_max = read_limit("/proc/sys/net/core/rmem_max");
    if (rmem_max > 0) {
        const long expected = 2 * std::min<long>(wanted, rmem_max);
        std::printf("%-16s rmem_max %ld, so expected %ld\n", "", rmem_max, expected);
        ok = ok && receive_buffer == expected;
    }
    report("SO_SNDBUF", wanted, set_and_get(tcp, SOL_SOCKET, SO_SNDBUF, wanted));

    // Busy polling on blocking receives, in microseconds. Raising it needs CAP_NET_ADMIN.
    report("SO_BUSY_POLL", 50, set_and_get(udp_a, SOL_SOCKET, SO_BUSY_POLL, 50));

    // SO_REUSEPORT on every socket, before bind: both may then bind the same address and port.
    report("SO_REUSEPORT a", 1, set_and_get(udp_a, SOL_SOCKET, SO_REUSEPORT, 1));
    report("SO_REUSEPORT b", 1, set_and_get(udp_b, SOL_SOCKET, SO_REUSEPORT, 1));
    sockaddr_in address{};
    address.sin_family = AF_INET;
    address.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    address.sin_port = 0;
    socklen_t size = sizeof address;
    const bool first = ::bind(udp_a, reinterpret_cast<const sockaddr*>(&address), sizeof address) == 0 &&
                       ::getsockname(udp_a, reinterpret_cast<sockaddr*>(&address), &size) == 0;
    const bool second = ::bind(udp_b, reinterpret_cast<const sockaddr*>(&address), sizeof address) == 0;
    std::printf("two sockets bound to port %d: %s\n", ntohs(address.sin_port), first && second ? "yes" : "no");
    ok = ok && first && second;

    // The CPU that last handled a packet for this socket (readable since Linux 3.19).
    int cpu = -1;
    socklen_t cpu_size = sizeof cpu;
    if (::getsockopt(udp_a, SOL_SOCKET, SO_INCOMING_CPU, &cpu, &cpu_size) == 0) {
        std::printf("%-16s %d\n", "SO_INCOMING_CPU", cpu);
    }

    close_fd(tcp);
    close_fd(udp_a);
    close_fd(udp_b);
    return ok ? 0 : 1;
}
```

## 2. TCP: Nagle, delayed acknowledgements, corking

- **`TCP_NODELAY` is the default choice for request/response and order traffic.** With Nagle on, a
  small segment waits while earlier data is unacknowledged; combined with the peer's delayed
  acknowledgement the wait becomes visible as a stall.
- **`TCP_NODELAY` makes every `send` a packet.** A message written with several small `send` calls
  becomes several packets. Build the message in one buffer and send once, or use `writev` or
  `sendmsg` with several `iovec`s. `MSG_MORE` on all but the last call, or `TCP_CORK`, are the
  alternatives when the pieces come from different places.
- **`TCP_QUICKACK` does not stay set.** Code that needs immediate acknowledgements sets it again
  after each receive. It helps the peer's sender (its window and Nagle state advance sooner); it
  does nothing for this side's own sends.
- **`tcp_autocorking`** (sysctl, default on, Linux 3.14) coalesces small writes when a previous
  packet of the flow is still queued in the qdisc or the device. It only acts when the device queue
  is already busy.
- **`tcp_slow_start_after_idle`** (sysctl, default on) resets the congestion window after an idle
  period of one retransmission timeout. A connection that sends in bursts after quiet periods
  restarts from a small window each time; whether to turn it off is a machine setting to agree
  with the network owner.
- **`tcp_low_latency`** has been ignored since Linux 4.14 (`tcp(7)`); advice to set it is stale.

## 3. Busy polling and busy-spin receive loops

An idle blocked receive costs, when the packet arrives: the interrupt, the softirq that runs the
stack, the wake-up of the thread, and the scheduler bringing it onto a CPU with cold caches. Two
different techniques remove parts of that.

**Application busy spin.** The thread never blocks: it calls a non-blocking `recv`, `recvmmsg` or
`epoll_wait(..., 0)` in a loop. The wake-up and the scheduler leave the path. The packet still
travels through interrupt and softirq, usually on another core.

**Kernel busy polling (NAPI busy poll).** The receiving system call itself polls the NIC queue "before
the device interrupt fires" (kernel NAPI documentation), so the stack runs in the application's
thread and on its core. It is enabled by:

- `SO_BUSY_POLL` on the socket (preferred by the kernel documentation over the global sysctl), or
  `net.core.busy_read` as the default for all sockets (the documentation suggests 50 if set
  globally);
- `net.core.busy_poll` for `poll` and `select`, in microseconds (suggested: 50 for several
  sockets, 100 for several hundred; "for more than that you probably want to use epoll"). Only
  sockets with `SO_BUSY_POLL` set are polled;
- for epoll: the same sysctl, or per epoll instance with the `EPIOCSPARAMS` ioctl and
  `struct epoll_params` (`busy_poll_usecs`, `busy_poll_budget`, `prefer_busy_poll`; Linux 6.9 and
  glibc 2.40, `ioctl_eventpoll(2)`). All descriptors in the epoll instance must have the same NAPI
  ID; group them with `SO_INCOMING_NAPI_ID` or a reuseport BPF program;
- for io_uring: `io_uring_register_napi` (Linux 6.9);
- `SO_PREFER_BUSY_POLL` and `SO_BUSY_POLL_BUDGET` (Linux 5.11; the constants first appear in
  `include/uapi/asm-generic/socket.h` at v5.11): the application pledges to poll regularly and
  the driver keeps its interrupts masked; the pledge lapses if `gro_flush_timeout` passes without
  a poll;
- IRQ suspension (Linux 6.13): with `prefer_busy_poll` set through `EPIOCSPARAMS` and the per-NAPI
  `irq-suspend-timeout` set through netlink by the administrator, device interrupts stay suspended
  while each `epoll_wait` keeps returning events; the timeout restarts them if the application
  stalls, and `gro_flush_timeout` with `napi_defer_hard_irqs` take over when a wait finds nothing.

What it costs, to be stated in any design that uses it:

- **A full core at 100% whether or not there is traffic**, with the power and heat that implies,
  and no signal from CPU utilisation any more. Monitor the loop itself (iterations, empty polls).
- **It needs the core to itself.** A spinning thread that is preempted has worse tails than a
  blocking one. Isolating the core and moving interrupts away are machine settings
  (`.claude/skills/cpp-os-kernel-tuning/references/linux-cpu-isolation.md`).
- **Sibling hyper-threads share the physical core.** A spinning thread slows its sibling; a pause
  instruction in the empty-poll branch (`_mm_pause` on x86) reduces that.
- **The kernel documentation's own caveat**: "production uses of NAPI busy polling are not well
  known". Measure the latency distribution with and without it on the target NIC.

Polling an AF_XDP socket, an ef_vi event queue or a DPDK port is the same idea with the kernel
stack removed (`references/kernel-bypass.md`).

## 4. `MSG_ZEROCOPY`

`MSG_ZEROCOPY` lets `send` transmit from the user's pages instead of copying them into kernel
buffers (TCP, UDP and VSOCK). From the kernel document:

1. **Opt in** with `setsockopt(fd, SOL_SOCKET, SO_ZEROCOPY, &one, sizeof one)`.
2. **Pass `MSG_ZEROCOPY`** to `send`, `sendto`, `sendmsg` or `sendmmsg`. Failure is `ENOBUFS` when
   the socket exceeds its `optmem` limit or the user's locked-page limit.
3. **Wait for the completion notification** on the socket's error queue (`recvmsg` with
   `MSG_ERRQUEUE`) before reusing the buffer. The notification is a `sock_extended_err` with
   `ee_errno` 0 and `ee_origin` `SO_EE_ORIGIN_ZEROCOPY`, in a control message of level `SOL_IP`,
   type `IP_RECVERR` (the IPv6 equivalents for IPv6). `ee_info` and `ee_data` are the inclusive
   range of send calls completed, counted per socket from 0 in a 32-bit counter. Notifications are
   coalesced, and may arrive out of order after retransmissions.

When it loses:

- **Small sends.** "It replaces per byte copy cost with page accounting and completion
  notification overhead. As a result, MSG_ZEROCOPY is generally only effective at writes over
  around 10 KB" (kernel document). Market-data and order messages are far below that.
- **When the kernel copies anyway**: devices without scatter-gather, packets that need a private
  copy (for example to compute a checksum in software), and every packet looped to a local socket,
  a packet socket (a running `tcpdump`) or a tun device. The notification then carries
  `SO_EE_CODE_ZEROCOPY_COPIED` in `ee_code`, and the document's advice is to stop passing the flag
  on that socket: a deferred copy is slower than an immediate one.
- **A zerocopy completion is not a transmit completion.** It says the pages are released, not
  that the data is on the wire.
- **The buffer is shared with the kernel until the notification.** Overwriting it changes the data
  in flight, including retransmissions.

The program sends 32 KiB over loopback and reads the notification. On loopback the result is always
"copied", which is the documented behaviour and shows the fallback signal.

```cpp
// C++20
// MSG_ZEROCOPY on a TCP socket: send, then read the completion notification from the socket's
// error queue. Over loopback the kernel copies anyway and says so. Linux only.
#include <arpa/inet.h>
#include <linux/errqueue.h>
#include <netinet/in.h>
#include <poll.h>
#include <sys/socket.h>
#include <unistd.h>

#include <array>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <vector>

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

struct Completion {
    bool found = false;
    unsigned first = 0;   // first send call covered by this notification
    unsigned last = 0;    // last one (inclusive)
    bool copied = false;  // the kernel fell back to copying
};

// Reads one notification. The error queue never blocks; it returns EAGAIN when empty.
Completion read_completion(int fd) {
    alignas(cmsghdr) std::array<char, 128> control{};
    msghdr message{};
    message.msg_control = control.data();
    message.msg_controllen = control.size();
    Completion completion;
    if (::recvmsg(fd, &message, MSG_ERRQUEUE) < 0) return completion;
    for (cmsghdr* header = CMSG_FIRSTHDR(&message); header != nullptr; header = CMSG_NXTHDR(&message, header)) {
        if (header->cmsg_level != SOL_IP || header->cmsg_type != IP_RECVERR) continue;
        sock_extended_err error{};
        std::memcpy(&error, CMSG_DATA(header), sizeof error);  // control data is bytes, not an object
        if (error.ee_errno != 0 || error.ee_origin != SO_EE_ORIGIN_ZEROCOPY) continue;
        completion.found = true;
        completion.first = error.ee_info;
        completion.last = error.ee_data;
        completion.copied = (error.ee_code & SO_EE_CODE_ZEROCOPY_COPIED) != 0;
    }
    return completion;
}

}  // namespace

int main() {
    // A connected TCP pair over loopback.
    const int listener = ::socket(AF_INET, SOCK_STREAM | SOCK_CLOEXEC, 0);
    require(listener >= 0, "socket");
    sockaddr_in address{};
    address.sin_family = AF_INET;
    address.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    require(::bind(listener, reinterpret_cast<const sockaddr*>(&address), sizeof address) == 0, "bind");
    require(::listen(listener, 1) == 0, "listen");
    socklen_t size = sizeof address;
    require(::getsockname(listener, reinterpret_cast<sockaddr*>(&address), &size) == 0, "getsockname");
    const int sender = ::socket(AF_INET, SOCK_STREAM | SOCK_CLOEXEC, 0);
    require(sender >= 0, "socket");
    require(::connect(sender, reinterpret_cast<const sockaddr*>(&address), sizeof address) == 0, "connect");
    const int receiver = ::accept4(listener, nullptr, nullptr, SOCK_CLOEXEC);
    require(receiver >= 0, "accept4");

    // Step 1: opt in. Without SO_ZEROCOPY the flag on send is refused.
    const int on = 1;
    require(::setsockopt(sender, SOL_SOCKET, SO_ZEROCOPY, &on, sizeof on) == 0, "SO_ZEROCOPY");

    // Step 2: send. From here until the notification, the pages belong to the kernel as well:
    // the buffer must stay alive and unmodified.
    std::vector<char> payload(32 * 1024, 'x');
    const ssize_t sent = ::send(sender, payload.data(), payload.size(), MSG_ZEROCOPY | MSG_NOSIGNAL);
    require(sent == static_cast<ssize_t>(payload.size()), "send MSG_ZEROCOPY");

    // The peer reads the data; only then can the kernel release the pages.
    std::vector<char> sink(payload.size());
    std::size_t received = 0;
    while (received < sink.size()) {
        const ssize_t n = ::recv(receiver, sink.data() + received, sink.size() - received, 0);
        require(n > 0, "recv");
        received += static_cast<std::size_t>(n);
    }

    // Step 3: the notification. POLLERR is reported even when no event is requested.
    pollfd waiter{};
    waiter.fd = sender;
    waiter.events = 0;
    require(::poll(&waiter, 1, 5000) == 1 && (waiter.revents & POLLERR) != 0, "poll for the notification");
    const Completion completion = read_completion(sender);
    require(completion.found, "no zerocopy notification");
    std::printf("send calls %u..%u complete, %s\n", completion.first, completion.last,
                completion.copied ? "data was copied (stop using MSG_ZEROCOPY on this socket)" : "zero copy");
    // Only now may payload be reused or freed.

    close_fd(receiver);
    close_fd(sender);
    close_fd(listener);
    return completion.first == 0 && completion.last == 0 ? 0 : 1;
}
```

The receive-side counterparts are `TCP_ZEROCOPY_RECEIVE` (which maps pages and has alignment
requirements) and io_uring's zero-copy receive (`references/event-loops-epoll-io-uring.md`).

## 5. Timestamps

Where a timestamp is taken decides what it measures (`references/measuring-and-review.md`). The
kernel offers three interfaces:

- **`SO_TIMESTAMP`**: microseconds, `timeval`.
- **`SO_TIMESTAMPNS`**: nanoseconds, `timespec`, `CLOCK_REALTIME`. One control message per
  received datagram; the simplest way to get a kernel receive time.
- **`SO_TIMESTAMPING`**: a mask of flags in three groups.
  - Generation: `SOF_TIMESTAMPING_RX_SOFTWARE` (when the driver hands the packet to the stack),
    `SOF_TIMESTAMPING_RX_HARDWARE` (by the NIC), `SOF_TIMESTAMPING_TX_SOFTWARE`,
    `SOF_TIMESTAMPING_TX_HARDWARE`, and others for scheduling and acknowledgement times.
  - Reporting: `SOF_TIMESTAMPING_SOFTWARE`, `SOF_TIMESTAMPING_RAW_HARDWARE`. A stamp is delivered
    only if both its generation flag and its reporting flag are set.
  - Options: `SOF_TIMESTAMPING_OPT_ID` (an identifier per packet, to match transmit stamps to
    sends), `SOF_TIMESTAMPING_OPT_TSONLY`, `SOF_TIMESTAMPING_OPT_PKTINFO`, and more.

  The control message is `SCM_TIMESTAMPING` with three `timespec`s: `ts[0]` is the software stamp,
  `ts[2]` the hardware stamp, `ts[1]` is deprecated. Receive stamps arrive with the data; transmit
  stamps arrive later on the error queue (`MSG_ERRQUEUE`), with a copy of the packet unless
  `OPT_TSONLY` is set.

Hardware timestamps need more than the socket option:

- the NIC and driver must support them: `ethtool -T <interface>` lists the capabilities;
- the driver must be told to stamp, with the `SIOCSHWTSTAMP` ioctl (`struct hwtstamp_config`:
  `tx_type`, `rx_filter`, for example `HWTSTAMP_FILTER_ALL`) or the newer ethtool netlink
  interface. This needs administrator rights and is per device, not per socket;
- the stamp is in the NIC's clock (a PTP hardware clock), not in system time. Comparing it with
  `CLOCK_REALTIME` needs the two synchronised by a PTP stack such as linuxptp (the kernel document's
  suggestion), and comparing two machines needs PTP between them.

```cpp
// C++20
// Receive timestamps with SO_TIMESTAMPING: the time the kernel (or the NIC) saw each datagram,
// delivered as ancillary data with the datagram. Linux only.
#include <arpa/inet.h>
#include <linux/errqueue.h>
#include <linux/net_tstamp.h>
#include <netinet/in.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>

#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>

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

std::int64_t to_nanoseconds(const timespec& time) {
    return static_cast<std::int64_t>(time.tv_sec) * 1'000'000'000 + time.tv_nsec;
}

struct Stamps {
    std::int64_t software = 0;  // CLOCK_REALTIME, taken when the driver handed the packet to the stack
    std::int64_t hardware = 0;  // the NIC's own clock, raw; 0 when the NIC did not stamp the packet
};

Stamps read_stamps(msghdr& message) {
    Stamps stamps;
    for (cmsghdr* header = CMSG_FIRSTHDR(&message); header != nullptr; header = CMSG_NXTHDR(&message, header)) {
        if (header->cmsg_level != SOL_SOCKET || header->cmsg_type != SCM_TIMESTAMPING) continue;
        scm_timestamping times{};
        std::memcpy(&times, CMSG_DATA(header), sizeof times);
        stamps.software = to_nanoseconds(times.ts[0]);
        stamps.hardware = to_nanoseconds(times.ts[2]);  // ts[1] is deprecated and unused
    }
    return stamps;
}

}  // namespace

int main() {
    const int receiver = ::socket(AF_INET, SOCK_DGRAM | SOCK_CLOEXEC, 0);
    const int sender = ::socket(AF_INET, SOCK_DGRAM | SOCK_CLOEXEC, 0);
    require(receiver >= 0 && sender >= 0, "socket");

    // Generation flags ask for stamps to be taken; reporting flags ask for them to be delivered.
    // Both halves are needed. Hardware stamps also need the NIC configured (ethtool -T shows support).
    const int flags = SOF_TIMESTAMPING_RX_SOFTWARE | SOF_TIMESTAMPING_SOFTWARE |
                      SOF_TIMESTAMPING_RX_HARDWARE | SOF_TIMESTAMPING_RAW_HARDWARE;
    require(::setsockopt(receiver, SOL_SOCKET, SO_TIMESTAMPING, &flags, sizeof flags) == 0, "SO_TIMESTAMPING");

    sockaddr_in address{};
    address.sin_family = AF_INET;
    address.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    require(::bind(receiver, reinterpret_cast<const sockaddr*>(&address), sizeof address) == 0, "bind");
    socklen_t size = sizeof address;
    require(::getsockname(receiver, reinterpret_cast<sockaddr*>(&address), &size) == 0, "getsockname");

    int stamped = 0;
    for (int i = 0; i < 5; ++i) {
        const std::array<char, 32> out{};
        require(::sendto(sender, out.data(), out.size(), 0, reinterpret_cast<const sockaddr*>(&address),
                         sizeof address) == static_cast<ssize_t>(out.size()), "sendto");

        std::array<char, 64> payload{};
        alignas(cmsghdr) std::array<char, CMSG_SPACE(sizeof(scm_timestamping))> control{};
        iovec vector{payload.data(), payload.size()};
        msghdr message{};
        message.msg_iov = &vector;
        message.msg_iovlen = 1;
        message.msg_control = control.data();
        message.msg_controllen = control.size();
        require(::recvmsg(receiver, &message, 0) == static_cast<ssize_t>(out.size()), "recvmsg");
        require((message.msg_flags & MSG_CTRUNC) == 0, "control buffer too small");

        timespec now{};
        ::clock_gettime(CLOCK_REALTIME, &now);  // normally the vDSO, no kernel entry (TSC clock source)
        const Stamps stamps = read_stamps(message);
        if (stamps.software != 0) {
            ++stamped;
            std::printf("kernel receive to user space: %lld ns%s\n",
                        static_cast<long long>(to_nanoseconds(now) - stamps.software),
                        stamps.hardware != 0 ? " (hardware stamp present)" : "");
        }
    }
    close_fd(sender);
    close_fd(receiver);
    return stamped == 5 ? 0 : 1;
}
```

The numbers printed are from a shared virtual machine over loopback and say nothing about a real
NIC; the program shows the mechanism.

`net.core.netdev_tstamp_prequeue` (default 1) decides whether software receive stamps are taken
before or after RPS hands the packet to another CPU.

## 6. Buffers and drops

- **Size the UDP receive buffer from the burst to absorb**: peak rate multiplied by the longest
  time the reader can be away, in bytes of kernel accounting (which is why the kernel doubles the
  request: each datagram is charged with its bookkeeping, not only its payload). Then check that
  `rmem_max` allows it by reading the value back.
- **A full receive buffer drops silently.** Watch `SO_RXQ_OVFL` on the socket, the kernel's UDP
  error counters, and the NIC's own drop counters (`ethtool -S`).
- **A bigger buffer hides a slow reader; it does not fix one.** Data that sat in the buffer is old.
  For market data, time in the buffer is latency: measure it (kernel receive stamp against the
  time of the read).
- **TCP buffers are autotuned** between the `tcp_rmem` and `tcp_wmem` bounds. Setting `SO_RCVBUF`
  on a TCP socket switches autotuning off for it, so leave it alone unless a measurement says
  otherwise.

## 7. Mistakes

| Mistake | What goes wrong | Correct form |
|---|---|---|
| `setsockopt(fd, SOL_SOCKET, TCP_NODELAY, ...)` | wrong level: sets an unrelated option or fails | `IPPROTO_TCP` |
| not checking `setsockopt`, not reading back | a capped buffer or a refused option goes unnoticed | check the result, `getsockopt`, log both |
| setting `TCP_QUICKACK` once | the stack leaves quickack mode | set again after each receive |
| header and body in two `send` calls with `TCP_NODELAY` | two packets, and two receive events at the peer | one buffer, or `writev`, or `MSG_MORE` |
| `SO_REUSEPORT` set after `bind`, or not on the first socket | the second `bind` fails with `EADDRINUSE` | set on every socket before `bind` |
| `SO_RCVBUF` larger than `rmem_max` | silently capped | read back; ask for the sysctl to be raised, or use `SO_RCVBUFFORCE` with the capability |
| `MSG_ZEROCOPY` without `SO_ZEROCOPY`, or without reading the error queue | no zero copy; or notifications pile up until sends fail with `ENOBUFS` | the three steps of section 4 |
| reusing the buffer after `send(..., MSG_ZEROCOPY)` returns | corrupted data on the wire | wait for the notification |
| `MSG_ZEROCOPY` for small messages | slower than copying | plain `send` below roughly 10 KB; measure |
| hardware timestamp flags without configuring the NIC | `ts[2]` stays zero | `ethtool -T`, then `SIOCSHWTSTAMP` by the administrator |
| comparing a hardware stamp with `clock_gettime` | two unrelated clocks | synchronise the PHC and the system clock, or compare stamps from the same clock |
| a control buffer too small for the ancillary data | `MSG_CTRUNC`, stamp missing | size with `CMSG_SPACE`, check `msg_flags` |
| busy polling on a shared, non-isolated core | preemption produces long tails | dedicated core, or block |

## Sources

- man7.org: `tcp(7)`, `socket(7)`, `udp(7)`, `ip(7)`, `cmsg(3)`, `send(2)`, `recv(2)`, `ethtool(8)`.
- man7.org: `ioctl_eventpoll(2)` (`EPIOCSPARAMS`, `struct epoll_params`; HISTORY: Linux 6.9, glibc
  2.40). Kernel tree: `include/uapi/asm-generic/socket.h` at v5.10 and v5.11 (`SO_PREFER_BUSY_POLL`,
  `SO_BUSY_POLL_BUDGET`); `Documentation/networking/napi.rst` at v6.12 and v6.13 (IRQ suspension).
- docs.kernel.org: `networking/napi` (busy polling, epoll parameters, IRQ mitigation, IRQ suspension),
  `networking/msg_zerocopy`, `networking/timestamping`, `admin-guide/sysctl/net` (`busy_read`,
  `busy_poll`, `rmem_max`, `netdev_tstamp_prequeue`, `optmem_max`), `networking/ip-sysctl`
  (`tcp_rmem`: calling `setsockopt` with `SO_RCVBUF` disables receive autotuning for that socket).
- liburing 2.15: `io_uring_register_napi(3)`.
