# UDP multicast market data: joins, batching, A/B arbitration, gaps and recovery

Checked on 2026-11-26 against the Linux man pages (`ip(7)` and the per-option pages
`IP_ADD_MEMBERSHIP(2const)`, `IP_ADD_SOURCE_MEMBERSHIP(2const)`, `IP_MULTICAST_ALL(2const)`,
`IP_MULTICAST_IF(2const)`, `IP_MULTICAST_LOOP(2const)`, `IP_MULTICAST_TTL(2const)`, `recvmmsg(2)`,
`sendmmsg(2)`, `udp(7)`), the kernel's `networking/ip-sysctl`, and Nasdaq's MoldUDP64 specification
(version 1.00). The receiver was compiled without warnings on GCC 16.2 and Clang 23.1 (`-std=c++23`)
and run on Compiler Explorer, where multicast over the loopback interface works.

## 1. Why multicast, and what it guarantees

An exchange publishes each market-data channel once, to a multicast group; every subscriber's NIC
receives the same datagram. There is no per-subscriber connection and no retransmission in the
transport: UDP guarantees neither delivery nor order nor uniqueness, so a datagram may arrive once,
more than once, out of order, or not at all (RFC 8085, section 3.3). Everything else is the
receiver's job:

- **sequence numbers** in the application protocol, to see loss and reordering;
- **two redundant feeds** (A and B) carrying the same sequence numbers over separate network
  paths, so that a packet lost on one usually arrives on the other;
- **a recovery channel** (retransmission requests, snapshots, or a TCP replay) for what both lost.

## 2. Joining a group

A join does two things: it tells the kernel to accept the group's datagrams on an interface, and it
makes the host send an IGMP membership report so that switches and routers forward the group to
that port.

| Option (level `IPPROTO_IP`) | Argument | Effect |
|---|---|---|
| `IP_ADD_MEMBERSHIP` | `ip_mreqn` (`imr_multiaddr`, `imr_address`, `imr_ifindex`) or the older `ip_mreq` | join a group on an interface: any-source multicast |
| `IP_ADD_SOURCE_MEMBERSHIP` | `ip_mreq_source` (`imr_multiaddr`, `imr_interface`, `imr_sourceaddr`) | join a group and accept only the given source; may be repeated for several sources. This is source-specific multicast and needs IGMPv3 on the network |
| `IP_DROP_MEMBERSHIP`, `IP_DROP_SOURCE_MEMBERSHIP` | the same structures | leave |
| `IP_MULTICAST_ALL` | `int` | 1 (the default): the socket receives "messages from all the groups that have been joined globally on the whole system". 0: only groups joined on this socket |
| `IP_MULTICAST_IF` | `ip_mreqn`, `ip_mreq` (Linux 3.5) or `in_addr` | the interface used for sending multicast |
| `IP_MULTICAST_LOOP` | `int` | whether sent multicast is looped back to local sockets |
| `IP_MULTICAST_TTL` | `int` | time to live of sent multicast; "the default is 1", so packets do not leave the local network |

Rules:

- **Name the interface** (`imr_ifindex` or the interface address). With neither, the kernel picks
  one from the routing table, and on a host with a management network and a market-data network it
  will sooner or later pick the wrong one.
- **Bind to the group address and port, and clear `IP_MULTICAST_ALL`.** A socket bound to
  `INADDR_ANY` and the port receives every datagram for that port, including groups that another
  socket or another process joined. Two channels that share a port number then leak into each
  other. This is the classic multicast bug on Linux.
- **One socket per feed** keeps A and B separately countable and lets each be pinned to its NIC.
- **Source-specific joins** protect against another sender on the same group and are required by
  some venues. The source list travels to the network only in IGMPv3 reports; with the default
  `net.ipv4.conf.*.force_igmp_version` of 0 the host falls back to IGMPv1 or IGMPv2 when it hears
  such a querier, so check the IGMP version in use with the network team.
- **Limits**: `net.ipv4.igmp_max_memberships` (default 20 groups) and
  `net.ipv4.igmp_max_msf` (default 10 sources per group filter). A feed handler that joins many
  groups needs the first raised by the administrator.
- **Reverse-path filtering** (`net.ipv4.conf.*.rp_filter` in strict mode) drops datagrams whose
  source is not reachable through the receiving interface. Check it early when multicast "arrives
  on the wire but not in the socket". It is a machine setting.
- **Joins take time to propagate** through the network. Start the join before the session, and do
  not treat the first packets after a join as a complete history.

## 3. Batching: `recvmmsg` and `sendmmsg`

- `recvmmsg(fd, msgvec, n, flags, timeout)` (Linux 2.6.33) receives up to `n` datagrams in one
  system call; each `mmsghdr` gets its own `msg_len`. With `MSG_DONTWAIT` it returns what is queued.
  `MSG_WAITFORONE` (2.6.34) blocks for the first datagram and then does not wait for more.
- **Do not use the `timeout` argument.** The man page's BUGS section: the time-out is checked only
  after each datagram is received, so if fewer than `n` arrive and then traffic stops, "the call
  will block forever". Use a non-blocking socket and your own clock.
- `sendmmsg` (Linux 3.0) sends several datagrams in one call; `n` is capped at `UIO_MAXIOV` (1024).
- Check `MSG_TRUNC` in each `msg_hdr.msg_flags`: a datagram larger than the buffer is cut, not
  rejected.

Batching trades system calls for a small delay only when the loop is behind; when one datagram is
queued, `recvmmsg` costs about what `recvmsg` costs. In a busy-spin loop it bounds the number of
kernel entries per burst. `UDP_GRO` (Linux 5.0) is the other batching tool: the kernel hands over
several datagrams of one flow as a single buffer with the segment size in a control message.

## 4. Arbitration, gap detection, recovery

The framing used below is Nasdaq's MoldUDP64, because its specification is public and short. Each
downstream packet starts with a 20-byte header: session (10 bytes), the sequence number of the
first message (8 bytes, big-endian), and a message count (2 bytes, big-endian). Message blocks
follow, each a 2-byte big-endian length and that many bytes. A count of 0 is a heartbeat carrying
the next expected sequence number; a count of 0xFFFF means end of session. Later messages in a
packet are numbered implicitly. Other venues differ in detail (CME's MDP 3.0 numbers packets, not
messages: `references/wire-protocols-and-codecs.md`); the logic is the same.

**Arbitration.** Process whichever copy of a sequence number arrives first; drop the other. The
state is one number, the next expected sequence:

| Packet covers | Meaning | Action |
|---|---|---|
| only numbers below the expected one | duplicate from the slower feed | drop, count |
| the expected number (possibly starting below it) | in order | deliver the new messages, advance |
| numbers above the expected one | a hole in front of it | hold the packet briefly; the other feed usually fills the hole |

**Gap detection.** A hole becomes a gap when the wait for the other feed runs out: a time budget
(the measured arrival difference between the two feeds plus a margin) or a bound on held packets. Heartbeats matter here: they reveal a
loss at the end of a burst, when no later data packet would expose it.

**Recovery.** What to do with a gap depends on the venue and on the state the application keeps:

- request the missing range from a retransmission server (MoldUDP64: a request packet with
  session, first sequence number and count, answered by unicast), within the venue's rate limits;
- or rebuild from a snapshot channel and resume the incremental stream at the sequence number the
  snapshot names, dropping buffered increments below it;
- meanwhile mark the affected books as stale. Trading on a book with a known hole is a risk
  decision, not a technical one, and the handler must make the state visible.

**What to count**, per feed and in total: packets, duplicates, holes filled by the other feed
(and by which), gaps, messages recovered, time spent in recovery, and which feed wins the race.
A feed that always loses the race, or a hole rate that rises, is a network problem that the
latency numbers will not show.

### A complete receiver

The program joins two groups on the loopback interface (the second with a source-specific join),
sends ten packets to each with one packet lost on A, one on B and one on both, and checks the
result: 18 messages delivered in order, 7 duplicates dropped, one gap of two messages reported.
All buffers are fixed; nothing allocates after start-up.

```cpp
// C++23
// Multicast market-data receiver: two redundant feeds (A and B) with MoldUDP64 framing,
// recvmmsg batching, arbitration, gap detection. Self-test over the loopback interface. Linux only.
#include <arpa/inet.h>
#include <net/if.h>
#include <netinet/in.h>
#include <sys/socket.h>
#include <unistd.h>

#include <array>
#include <bit>
#include <cerrno>
#include <concepts>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <span>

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

// ---- wire format -------------------------------------------------------------------------

// Bytes from the network are not objects: copy them out, then fix the byte order.
template <std::unsigned_integral T>
T load_big_endian(const std::byte* from) {
    T value{};
    std::memcpy(&value, from, sizeof value);
    return std::endian::native == std::endian::big ? value : std::byteswap(value);
}

template <std::unsigned_integral T>
void store_big_endian(std::byte* to, T value) {
    if (std::endian::native != std::endian::big) value = std::byteswap(value);
    std::memcpy(to, &value, sizeof value);
}

// MoldUDP64 downstream packet header: session (10 bytes), sequence number of the first message
// (8 bytes), message count (2 bytes); all numbers big-endian. Then count message blocks, each a
// 2-byte length followed by that many bytes.
constexpr std::size_t header_size = 20;
constexpr std::uint16_t end_of_session = 0xFFFF;
constexpr std::size_t max_datagram = 1500;

// ---- arbitration -------------------------------------------------------------------------

struct Statistics {
    std::uint64_t delivered = 0;       // messages handed to the application, in sequence
    std::uint64_t duplicates = 0;      // packets already seen on the other feed
    std::uint64_t gaps = 0;            // ranges that neither feed delivered in time
    std::uint64_t missing = 0;         // messages in those ranges
    std::uint64_t malformed = 0;
    std::uint64_t last_gap_first = 0;  // what a retransmission request would ask for
    std::uint64_t last_gap_count = 0;
};

// Merges both feeds into one in-order stream. Packets that arrive ahead of a hole wait in a
// small fixed buffer, because the other feed usually fills the hole a moment later.
template <typename Handler>
class Arbiter {
public:
    explicit Arbiter(Handler handler) : handler_(handler) {}

    void on_datagram(std::span<const std::byte> datagram) {
        if (datagram.size() < header_size) {
            ++stats_.malformed;
            return;
        }
        const auto sequence = load_big_endian<std::uint64_t>(datagram.data() + 10);
        auto count = load_big_endian<std::uint16_t>(datagram.data() + 18);
        if (count == end_of_session) count = 0;  // carries the next sequence number, like a heartbeat
        if (sequence + count > highest_seen_) highest_seen_ = sequence + count;

        if (sequence + count <= expected_) {  // nothing new: duplicate, or a heartbeat with no news
            if (count != 0) ++stats_.duplicates;
            return;
        }
        if (sequence > expected_) {  // ahead of a hole
            if (count != 0) hold(sequence, datagram);
            return;
        }
        deliver(sequence, count, datagram);
        drain();
    }

    // Called when the wait for the other feed has run out: give up on what is missing.
    void on_timeout() { give_up_before(highest_seen_); }

    [[nodiscard]] const Statistics& statistics() const { return stats_; }

private:
    struct Held {
        bool used = false;
        std::uint64_t sequence = 0;
        std::size_t size = 0;
        std::array<std::byte, max_datagram> bytes{};
    };

    // Declares lost every message below `limit` that no packet delivered, and delivers the held
    // packets in between. Every held packet starts above expected_, because drain() removes the
    // others, so each pass of the loop moves expected_ forward.
    void give_up_before(std::uint64_t limit) {
        while (expected_ < limit) {
            std::uint64_t resume = limit;
            for (const Held& held : held_) {
                if (held.used && held.sequence < resume) resume = held.sequence;
            }
            if (resume > expected_) {
                ++stats_.gaps;
                stats_.missing += resume - expected_;
                stats_.last_gap_first = expected_;
                stats_.last_gap_count = resume - expected_;
                expected_ = resume;  // a real handler requests [first, first + count) from the recovery service
            }
            drain();
        }
    }

    void hold(std::uint64_t sequence, std::span<const std::byte> datagram) {
        Held* free_slot = nullptr;
        for (Held& held : held_) {
            if (held.used && held.sequence == sequence) {
                ++stats_.duplicates;
                return;
            }
            if (!held.used && free_slot == nullptr) free_slot = &held;
        }
        if (free_slot == nullptr || datagram.size() > max_datagram) {
            // The window is full: give up only on the holes in front of this packet (its own
            // messages are here and must not be declared lost), then handle it, now in order.
            give_up_before(sequence);
            on_datagram(datagram);
            return;
        }
        free_slot->used = true;
        free_slot->sequence = sequence;
        free_slot->size = datagram.size();
        std::memcpy(free_slot->bytes.data(), datagram.data(), datagram.size());
    }

    void drain() {
        for (bool progressed = true; progressed;) {
            progressed = false;
            for (Held& held : held_) {
                if (!held.used) continue;
                const std::span<const std::byte> datagram(held.bytes.data(), held.size);
                const auto count = load_big_endian<std::uint16_t>(datagram.data() + 18);
                if (held.sequence + count <= expected_) {
                    held.used = false;  // overtaken
                } else if (held.sequence <= expected_) {
                    held.used = false;
                    deliver(held.sequence, count, datagram);
                    progressed = true;
                }
            }
        }
    }

    // Walks the message blocks, checking every length against the datagram, and hands the
    // messages numbered expected_ or later to the application.
    void deliver(std::uint64_t sequence, std::uint16_t count, std::span<const std::byte> datagram) {
        std::size_t offset = header_size;
        for (std::uint16_t i = 0; i < count; ++i) {
            if (datagram.size() - offset < 2) {
                ++stats_.malformed;
                return;
            }
            const auto length = load_big_endian<std::uint16_t>(datagram.data() + offset);
            offset += 2;
            if (datagram.size() - offset < length) {
                ++stats_.malformed;
                return;
            }
            if (sequence + i == expected_) {
                handler_(expected_, datagram.subspan(offset, length));
                ++expected_;
                ++stats_.delivered;
            }
            offset += length;
        }
    }

    Handler handler_;
    Statistics stats_;
    std::uint64_t expected_ = 1;      // next sequence number wanted; a restarted client sets this from its state
    std::uint64_t highest_seen_ = 1;  // one past the last message any packet has announced
    std::array<Held, 16> held_{};
};

// ---- sockets -----------------------------------------------------------------------------

// Joins one group on one interface. A non-zero source makes it a source-specific join
// (IGMPv3 INCLUDE mode): only datagrams from that sender are accepted.
int open_feed(in_addr group, std::uint16_t port, int interface_index, in_addr interface_address, in_addr source) {
    const int fd = ::socket(AF_INET, SOCK_DGRAM | SOCK_NONBLOCK | SOCK_CLOEXEC, 0);
    require(fd >= 0, "socket");
    const int on = 1;
    require(::setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &on, sizeof on) == 0, "SO_REUSEADDR");
    const int receive_buffer = 4 * 1024 * 1024;  // capped at net.core.rmem_max: read it back in real code
    require(::setsockopt(fd, SOL_SOCKET, SO_RCVBUF, &receive_buffer, sizeof receive_buffer) == 0, "SO_RCVBUF");
    // Without this, a socket bound to the port also receives groups joined by other sockets.
    const int off = 0;
    require(::setsockopt(fd, IPPROTO_IP, IP_MULTICAST_ALL, &off, sizeof off) == 0, "IP_MULTICAST_ALL");

    sockaddr_in address{};
    address.sin_family = AF_INET;
    address.sin_addr = group;  // binding to the group address filters out other destinations
    address.sin_port = htons(port);
    require(::bind(fd, reinterpret_cast<const sockaddr*>(&address), sizeof address) == 0, "bind");

    if (source.s_addr != 0) {
        ip_mreq_source request{};
        request.imr_multiaddr = group;
        request.imr_interface = interface_address;
        request.imr_sourceaddr = source;
        require(::setsockopt(fd, IPPROTO_IP, IP_ADD_SOURCE_MEMBERSHIP, &request, sizeof request) == 0,
                "IP_ADD_SOURCE_MEMBERSHIP");
    } else {
        ip_mreqn request{};
        request.imr_multiaddr = group;
        request.imr_ifindex = interface_index;  // name the interface: never leave the choice to the routing table
        require(::setsockopt(fd, IPPROTO_IP, IP_ADD_MEMBERSHIP, &request, sizeof request) == 0, "IP_ADD_MEMBERSHIP");
    }
    return fd;
}

// Reads every datagram that is queued, up to 16 per system call. Returns how many were read.
template <typename Handler>
int receive_batch(int fd, Arbiter<Handler>& arbiter) {
    constexpr unsigned batch = 16;
    static std::array<std::array<std::byte, max_datagram>, batch> buffers;  // reused: no allocation per call
    std::array<iovec, batch> vectors{};
    std::array<mmsghdr, batch> messages{};
    for (unsigned i = 0; i < batch; ++i) {
        vectors[i] = iovec{buffers[i].data(), buffers[i].size()};
        messages[i].msg_hdr.msg_iov = &vectors[i];
        messages[i].msg_hdr.msg_iovlen = 1;
    }
    int total = 0;
    for (;;) {
        const int received = ::recvmmsg(fd, messages.data(), batch, MSG_DONTWAIT, nullptr);
        if (received < 0) {
            if (errno == EINTR) continue;
            require(errno == EAGAIN, "recvmmsg");
            return total;
        }
        for (int i = 0; i < received; ++i) {
            const auto index = static_cast<std::size_t>(i);
            if ((messages[index].msg_hdr.msg_flags & MSG_TRUNC) != 0) continue;  // larger than the buffer: count it in real code
            arbiter.on_datagram(std::span<const std::byte>(buffers[index].data(), messages[index].msg_len));
        }
        total += received;
        if (received < static_cast<int>(batch)) return total;
    }
}

// ---- self-test ---------------------------------------------------------------------------

// Builds one packet with two 8-byte messages; each message holds its own sequence number.
std::size_t build_packet(std::span<std::byte> out, std::uint64_t first_sequence) {
    std::memcpy(out.data(), "SESSION001", 10);
    store_big_endian<std::uint64_t>(out.data() + 10, first_sequence);
    store_big_endian<std::uint16_t>(out.data() + 18, 2);
    std::size_t offset = header_size;
    for (std::uint64_t i = 0; i < 2; ++i) {
        store_big_endian<std::uint16_t>(out.data() + offset, 8);
        store_big_endian<std::uint64_t>(out.data() + offset + 2, first_sequence + i);
        offset += 10;
    }
    return offset;
}

}  // namespace

int main() {
    const int loopback = static_cast<int>(::if_nametoindex("lo"));
    require(loopback != 0, "if_nametoindex");
    in_addr group_a{};
    in_addr group_b{};
    in_addr local{};
    require(::inet_pton(AF_INET, "239.255.10.1", &group_a) == 1, "inet_pton");
    require(::inet_pton(AF_INET, "239.255.10.2", &group_b) == 1, "inet_pton");
    require(::inet_pton(AF_INET, "127.0.0.1", &local) == 1, "inet_pton");
    constexpr std::uint16_t port = 31001;

    const int feed_a = open_feed(group_a, port, loopback, local, in_addr{});
    const int feed_b = open_feed(group_b, port, loopback, local, local);  // source-specific join

    const int sender = ::socket(AF_INET, SOCK_DGRAM | SOCK_CLOEXEC, 0);
    require(sender >= 0, "socket");
    sockaddr_in from{};
    from.sin_family = AF_INET;
    from.sin_addr = local;  // fixes the source address that the source-specific join filters on
    require(::bind(sender, reinterpret_cast<const sockaddr*>(&from), sizeof from) == 0, "bind sender");
    ip_mreqn out_interface{};
    out_interface.imr_ifindex = loopback;
    require(::setsockopt(sender, IPPROTO_IP, IP_MULTICAST_IF, &out_interface, sizeof out_interface) == 0,
            "IP_MULTICAST_IF");

    // Ten packets of two messages (sequence numbers 1 to 20). Feed A loses packet 3, feed B loses
    // packet 6, both lose packet 9: only the last is a real gap, messages 17 and 18.
    for (int packet = 1; packet <= 10; ++packet) {
        std::array<std::byte, 64> bytes{};
        const std::size_t size = build_packet(bytes, static_cast<std::uint64_t>(2 * packet - 1));
        for (const in_addr group : {group_a, group_b}) {
            const bool is_a = group.s_addr == group_a.s_addr;
            if ((is_a && packet == 3) || (!is_a && packet == 6) || packet == 9) continue;
            sockaddr_in to{};
            to.sin_family = AF_INET;
            to.sin_addr = group;
            to.sin_port = htons(port);
            require(::sendto(sender, bytes.data(), size, 0, reinterpret_cast<const sockaddr*>(&to), sizeof to) ==
                        static_cast<ssize_t>(size), "sendto");
        }
    }

    std::uint64_t in_order = 0;
    auto handler = [&in_order](std::uint64_t sequence, std::span<const std::byte> message) {
        if (message.size() == 8 && load_big_endian<std::uint64_t>(message.data()) == sequence) ++in_order;
    };
    Arbiter arbiter(handler);

    // A real loop spins or waits on both sockets; here everything is already queued.
    int datagrams = 0;
    for (int spins = 0; spins < 1000 && datagrams < 16; ++spins) {
        datagrams += receive_batch(feed_a, arbiter);
        datagrams += receive_batch(feed_b, arbiter);
    }
    arbiter.on_timeout();

    const Statistics& stats = arbiter.statistics();
    std::printf("datagrams %d, delivered %llu, in order and intact %llu, duplicates %llu\n", datagrams,
                static_cast<unsigned long long>(stats.delivered), static_cast<unsigned long long>(in_order),
                static_cast<unsigned long long>(stats.duplicates));
    std::printf("gaps %llu: request %llu message(s) from sequence %llu\n",
                static_cast<unsigned long long>(stats.gaps), static_cast<unsigned long long>(stats.last_gap_count),
                static_cast<unsigned long long>(stats.last_gap_first));

    close_fd(sender);
    close_fd(feed_a);
    close_fd(feed_b);
    const bool ok = datagrams == 16 && stats.delivered == 18 && in_order == 18 && stats.duplicates == 7 &&
                    stats.gaps == 1 && stats.last_gap_first == 17 && stats.last_gap_count == 2 &&
                    stats.malformed == 0;
    return ok ? 0 : 1;
}
```

What the example leaves out, and a production handler needs:

- **the session field**: MoldUDP64 receivers compare it with the expected session and stop on a
  mismatch;
- **a timer** that calls `on_timeout` when a hole has waited too long, driven by the loop's own
  clock, not by a blocking call;
- **the retransmission request and its replies**, which arrive as ordinary downstream packets and
  go through the same arbiter;
- **receive timestamps** (`SO_TIMESTAMPNS` or `SO_TIMESTAMPING`, `references/socket-tuning.md`),
  to measure how long datagrams waited in the socket buffer;
- **a spin or wait strategy** for the two sockets: non-blocking `recvmmsg` on each in turn on a
  dedicated core, or one `epoll_wait`, or a kernel-bypass API (`references/kernel-bypass.md`).

## 5. Where datagrams are lost, and how to see it

| Place | Symptom | Check |
|---|---|---|
| the network | both feeds miss the same numbers, or one feed misses many | the venue's and the switches' counters; compare A and B |
| the NIC ring | drops under bursts | `ethtool -S <interface>` (driver-specific names for missed or dropped packets); ring size with `ethtool -g` |
| the kernel backlog | drops when the softirq cannot keep up | the kernel's softnet statistics; `net.core.netdev_max_backlog` |
| the socket buffer | drops when the reader is slow | `SO_RXQ_OVFL` on the socket; UDP error counters |
| reverse-path filter, wrong interface | nothing arrives at all | join on the right interface; `rp_filter` |
| the application | holes that no counter explains | a parser that rejects valid packets; check the malformed count |

A capture taken on the host (`tcpdump`, a packet socket) sees packets after the NIC ring and
before IP processing and the socket buffer: a datagram present in the capture and absent from the
application was dropped after that point: by the IP or UDP layer (reverse-path filter, firewall
rules, no socket bound to that group and port), in the socket buffer, or by the application.

## 6. Mistakes

| Mistake | What goes wrong | Correct form |
|---|---|---|
| bind to `INADDR_ANY`, default `IP_MULTICAST_ALL` | datagrams of other groups on the same port arrive on the socket | bind to the group address and set `IP_MULTICAST_ALL` to 0 |
| join without naming the interface | the join goes out on the wrong network | `ip_mreqn.imr_ifindex` |
| trusting `recvmmsg`'s time-out | can block forever | non-blocking socket |
| treating any sequence number above the expected one as a gap at once | false gaps and needless recovery whenever one feed is ahead | hold and wait for the other feed, with a bound |
| unbounded buffering behind a hole | memory growth and stale data when the hole is never filled | fixed window and a time budget, then declare the gap |
| ignoring heartbeats | a loss at the end of a burst goes unseen until the next burst | compare the heartbeat's sequence number with the expected one |
| reading packet fields through a struct pointer cast | undefined behaviour, misaligned reads, wrong byte order | `memcpy` and `std::byteswap` (`references/wire-protocols-and-codecs.md`) |
| trusting a length field | out-of-bounds read on a corrupt or hostile packet | check every length against the datagram size |
| a larger socket buffer as the cure for drops | old data delivered late | make the reader faster; size the buffer for bursts only |
| processing on the receiving thread until it falls behind | drops in the socket buffer | keep the receive path minimal; hand work to another core through a single-producer queue |

## Sources

- man7.org: `ip(7)`, `IP_ADD_MEMBERSHIP(2const)`, `IP_ADD_SOURCE_MEMBERSHIP(2const)`,
  `IP_MULTICAST_ALL(2const)`, `IP_MULTICAST_IF(2const)`, `IP_MULTICAST_LOOP(2const)`,
  `IP_MULTICAST_TTL(2const)`, `recvmmsg(2)`, `sendmmsg(2)`, `udp(7)`, `socket(7)`.
- docs.kernel.org `networking/ip-sysctl`: `igmp_max_memberships`, `igmp_max_msf`,
  `force_igmp_version`, `rp_filter`; `admin-guide/sysctl/net`: `netdev_max_backlog`.
- Nasdaq, "MoldUDP64 Protocol Specification V 1.00" (nasdaqtrader.com).
- RFC 8085, "UDP Usage Guidelines", section 3.3 (UDP does not protect against duplication).
