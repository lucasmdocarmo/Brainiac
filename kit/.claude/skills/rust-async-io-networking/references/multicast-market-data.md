# UDP multicast market data: joins, A/B arbitration, gap detection

How to receive a redundant multicast feed correctly and without allocating: the join, the
arbiter that merges the two feeds, what a gap is and when to declare one. Checked on
2026-11-27 against `ip(7)` and the per-option manual pages (`IP_ADD_MEMBERSHIP(2const)`,
`IP_ADD_SOURCE_MEMBERSHIP(2const)`, `IP_MULTICAST_ALL(2const)`, `IP_MULTICAST_TTL(2const)`),
the kernel's `networking/ip-sysctl`, docs.rs for socket2 0.6.5, and Nasdaq's MoldUDP64
specification (version 1.00). The receiver is a complete program, built and run on the Rust
Playground (stable 1.100.0, Linux 7.0), where multicast over the loopback interface works;
it contains no `unsafe` and is clean under Clippy. Revised on 2026-12-07 (stable 1.100.1):
the full-store and malformed-packet paths were corrected and are now covered by tests.

## 1. What multicast gives and what it leaves to you

A venue publishes each channel once, to a group address; every subscriber's NIC receives the
same datagrams. UDP may lose, reorder and also duplicate datagrams (RFC 8085, section 3.3:
"an application may receive multiple copies of the same UDP datagram"). The rest is the
receiver's job:

- **sequence numbers** in the application protocol, to see loss and reordering;
- **two redundant feeds**, A and B, carrying the same sequence numbers over separate paths,
  so that what one loses the other usually delivers;
- **a recovery channel** (retransmission requests, snapshots, or a replay over TCP) for what
  both lost.

## 2. Joining a group

A join makes the kernel accept the group's datagrams on an interface and makes the host send
an IGMP membership report, so that switches forward the group to that port.

| Option (level `IPPROTO_IP`) | socket2 0.6.5 | Effect |
|---|---|---|
| `IP_ADD_MEMBERSHIP` | `join_multicast_v4(&group, &interface_address)`, `join_multicast_v4_n(&group, &InterfaceIndexOrAddress)` | Join a group on an interface: any-source multicast |
| `IP_ADD_SOURCE_MEMBERSHIP` | `join_ssm_v4(&source, &group, &interface_address)` | Join a group and accept only one source; may be repeated for more sources |
| `IP_MULTICAST_ALL` | `set_multicast_all_v4(false)` (Linux, feature `all`) | 1, the default: the socket receives "messages from all the groups that have been joined globally on the whole system". 0: only groups joined on this socket |
| `IP_MULTICAST_IF` | `set_multicast_if_v4(&interface_address)` | The interface used for sending multicast |
| `IP_MULTICAST_LOOP` | `set_multicast_loop_v4(bool)` | Whether sent multicast is looped back to local sockets |
| `IP_MULTICAST_TTL` | `set_multicast_ttl_v4(n)` | Time to live of sent multicast; the default is 1, so packets do not leave the local network |

`std::net::UdpSocket::join_multicast_v4(&group, &interface)` performs the plain join; the
other options need socket2 (or `libc`).

Rules:

- **Name the interface.** With `Ipv4Addr::UNSPECIFIED` the kernel chooses by the routing
  table, and on a host with a management network and a market-data network it will sooner or
  later choose the wrong one. (On the Playground's machine the unspecified form fails with `ENODEV`.)
- **Bind to the group address and port, and clear `IP_MULTICAST_ALL`.** A socket bound to
  `0.0.0.0` and the port receives every datagram for that port, including groups that another
  socket or another process joined. Two channels that share a port then leak into each
  other. This is the classic multicast bug on Linux.
- **One socket per feed.** A and B stay separately countable and each can be read on the
  core next to its NIC.
- **Source-specific joins** protect against another sender on the group, and some venues
  require them. The source list reaches the network only in IGMPv3 reports; with the default
  `force_igmp_version` of 0 the host falls back to IGMPv1 or IGMPv2 when it hears such a
  querier. Agree the IGMP version with the network team.
- **Limits**: `net.ipv4.igmp_max_memberships` (default 20) and
  `net.ipv4.igmp_max_msf` (sources per group filter). A handler that joins many groups needs
  the first raised by the administrator.
- **Reverse-path filtering** (`net.ipv4.conf.*.rp_filter`): in strict mode (1) a datagram
  fails when the receiving interface is not the best route back to its source, and in loose
  mode (2) when its source is reachable through no interface; failed packets are dropped.
  The kernel default is 0, but some distributions enable it at start-up (`ip-sysctl`).
  Check it first when multicast is on the wire but not in the socket. It is a machine
  setting.
- **A join takes time to reach the network.** Join before the session starts, and do not
  treat the first packets after a join as a complete history.

Tokio: `tokio::net::UdpSocket::from_std` adopts a socket prepared this way (set it
non-blocking first). For the receive path of a feed handler, a synchronous loop on a pinned
thread is the usual choice (`references/thread-per-core-and-io-uring.md`, section 5).

## 3. Arbitration, gaps, recovery

The framing below is MoldUDP64, because its specification is public and short. A downstream
packet starts with a 20-byte header: session (10 bytes), the sequence number of the first
message (8 bytes), and a message count (2 bytes). Message blocks follow, each a 2-byte length
and that many bytes. All numbers are big-endian. A count of 0 is a heartbeat; 0xFFFF marks
the end of the session. Messages after the first are numbered implicitly. Other venues
number packets instead of messages; the logic is the same.

**Arbitration.** Deliver whichever copy of a sequence number arrives first; drop the other.
The state is one number, the next expected sequence:

| The packet covers | Meaning | Action |
|---|---|---|
| Only numbers below the expected one | A duplicate from the slower feed | Drop, count |
| The expected number (it may start below it) | In order | Deliver the new messages, advance, then look at held packets |
| Only numbers above the expected one | There is a hole in front of it | Hold the packet for a short time: the other feed usually fills the hole |

**Gap detection.** A hole becomes a gap when the wait for the other feed runs out: a time
budget (the measured arrival difference between the feeds plus a margin) or a full hold
store. A full store gives up only the messages in front of the lowest packet in hand, the
one just received included: a packet already received is never reported lost. Heartbeats
matter here: they announce the next sequence number, which reveals a loss at the end of a
burst that no later data packet would expose.

**Recovery.** What to do with a gap depends on the venue and on the state the application
keeps: request the missing range from a retransmission server (MoldUDP64 has a request
packet for it, answered by unicast) within the venue's rate limits; or rebuild from a
snapshot and resume at the sequence number the snapshot names. Meanwhile the affected books
are stale, and the handler must make that visible: trading on a book with a known hole is a
risk decision, not a technical one.

**What to count**, per feed and in total: packets, duplicates, packets held, holes filled by
the other feed, gaps, malformed packets, and which feed wins the race. A feed that always
loses, or a rising hole rate, is a network problem the latency numbers will not show.

## 4. A complete receiver

The program joins two groups on the loopback interface, publishes ten packets of two messages
to each with packet 3 lost on A, packet 6 lost on B and packet 8 lost on both, then a
heartbeat. It checks the result: 18 messages delivered in order, 7 duplicates dropped, one
gap of two messages reported. The tests at the end (`cargo test`) cover what the run does not
reach: a packet that arrives inside the hole while the hold store is full, a packet beyond
it, and a malformed packet whose intact copy comes on the other feed. The receive path uses
fixed buffers and static dispatch; nothing allocates after start-up except the test's own
recorder.

```rust
//! A multicast receiver for two redundant feeds (A and B) with arbitration and gap
//! detection. Framing: MoldUDP64. Runs over the loopback interface. Linux only.
#![forbid(unsafe_code)]

use socket2::{Domain, Protocol, SockAddr, Socket, Type};
use std::io::{self, ErrorKind};
use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};
use std::time::{Duration, Instant};

const HEADER: usize = 20;
const MAX_DATAGRAM: usize = 1500;
const HELD_PACKETS: usize = 16;
const END_OF_SESSION: u16 = 0xFFFF;

/// The fixed part of a MoldUDP64 downstream packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PacketHeader {
    session: [u8; 10],
    /// Sequence number of the first message in the packet, or the next expected
    /// number when `count` is 0 (a heartbeat).
    sequence: u64,
    count: u16,
}

fn parse_header(datagram: &[u8]) -> Option<PacketHeader> {
    let header: &[u8; HEADER] = datagram.first_chunk()?;
    Some(PacketHeader {
        session: *header.first_chunk()?,
        sequence: u64::from_be_bytes(header[10..18].try_into().ok()?),
        count: u16::from_be_bytes(header[18..20].try_into().ok()?),
    })
}

/// Calls `each` for every message block from index `skip` on. Returns `None` when a
/// length field points outside the datagram: no length from the wire is trusted.
fn for_each_message(
    datagram: &[u8],
    count: u16,
    skip: u64,
    mut each: impl FnMut(u64, &[u8]),
) -> Option<()> {
    let mut rest = datagram.get(HEADER..)?;
    for index in 0..u64::from(count) {
        let (length, after) = rest.split_first_chunk::<2>()?;
        let (message, after) = after.split_at_checked(usize::from(u16::from_be_bytes(*length)))?;
        if index >= skip {
            each(index, message);
        }
        rest = after;
    }
    Some(())
}

/// What the application receives. Static dispatch: no allocation, no `dyn`.
trait Handler {
    fn on_message(&mut self, sequence: u64, message: &[u8]);
    fn on_gap(&mut self, first_missing: u64, count: u64);
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Counters {
    packets: u64,
    duplicates: u64,
    held: u64,
    malformed: u64,
    wrong_session: u64,
    gaps: u64,
}

#[derive(Clone, Copy)]
struct Held {
    used: bool,
    sequence: u64,
    count: u16,
    length: usize,
    bytes: [u8; MAX_DATAGRAM],
}

/// Merges two feeds that carry the same sequence numbers. The state is one number,
/// `next`, plus a small fixed store for packets that arrived ahead of a hole.
struct Arbiter {
    session: [u8; 10],
    next: u64,
    /// One past the highest sequence number any packet or heartbeat has announced.
    announced: u64,
    hole_since: Option<Instant>,
    hole_budget: Duration,
    held: Box<[Held; HELD_PACKETS]>,
    counters: Counters,
    ended: bool,
}

impl Arbiter {
    fn new(session: [u8; 10], first_sequence: u64, hole_budget: Duration) -> Self {
        let empty = Held {
            used: false,
            sequence: 0,
            count: 0,
            length: 0,
            bytes: [0; MAX_DATAGRAM],
        };
        Self {
            session,
            next: first_sequence,
            announced: first_sequence,
            hole_since: None,
            hole_budget,
            held: Box::new([empty; HELD_PACKETS]),
            counters: Counters::default(),
            ended: false,
        }
    }

    /// Handles one datagram from either feed.
    fn on_datagram(&mut self, datagram: &[u8], now: Instant, handler: &mut impl Handler) {
        self.counters.packets += 1;
        let Some(header) = parse_header(datagram) else {
            self.counters.malformed += 1;
            return;
        };
        if header.session != self.session {
            self.counters.wrong_session += 1;
            return;
        }
        if header.count == END_OF_SESSION {
            self.ended = true;
            self.announce(header.sequence, now);
            return;
        }
        // A sequence number that cannot be advanced is not a valid packet.
        let Some(end) = header.sequence.checked_add(u64::from(header.count)) else {
            self.counters.malformed += 1;
            return;
        };
        // Check every length before acting on the packet: a bad packet is dropped whole,
        // announces nothing, and leaves its place for the other feed's copy.
        if for_each_message(datagram, header.count, 0, |_, _| {}).is_none() {
            self.counters.malformed += 1;
            return;
        }
        self.announce(end, now);
        if header.count == 0 {
            return; // heartbeat: it only announces
        }

        if end <= self.next {
            self.counters.duplicates += 1;
        } else if header.sequence <= self.next {
            self.deliver(datagram, header, handler);
            self.drain_held(handler);
        } else if self
            .held
            .iter()
            .any(|slot| slot.used && slot.sequence == header.sequence)
        {
            self.counters.duplicates += 1;
        } else if let Some(slot) = self.held.iter_mut().find(|slot| !slot.used) {
            // Ahead of a hole: keep it, the other feed usually fills the hole.
            slot.used = true;
            slot.sequence = header.sequence;
            slot.count = header.count;
            slot.length = datagram.len();
            slot.bytes[..datagram.len()].copy_from_slice(datagram);
            self.counters.held += 1;
        } else {
            // The store is full: waiting longer cannot help. Give up on the hole in front
            // of the lowest packet in hand, this one included, so that no packet in hand
            // is reported lost. The packet is then handled again, and counted once.
            self.declare_gap(header.sequence, now, handler);
            self.counters.packets -= 1;
            self.on_datagram(datagram, now, handler);
        }
        if self.next >= self.announced {
            self.hole_since = None;
        }
    }

    /// Call regularly from the receive loop: turns a hole that has waited longer
    /// than the budget into a reported gap.
    fn on_tick(&mut self, now: Instant, handler: &mut impl Handler) {
        if let Some(since) = self.hole_since
            && now.duration_since(since) >= self.hole_budget
        {
            self.declare_gap(self.announced, now, handler);
        }
    }

    fn announce(&mut self, end: u64, now: Instant) {
        self.announced = self.announced.max(end);
        if self.announced > self.next && self.hole_since.is_none() {
            self.hole_since = Some(now);
        }
    }

    fn deliver(&mut self, datagram: &[u8], header: PacketHeader, handler: &mut impl Handler) {
        let skip = self.next - header.sequence;
        let delivered = for_each_message(datagram, header.count, skip, |index, message| {
            handler.on_message(header.sequence + index, message);
        });
        if delivered.is_none() {
            self.counters.malformed += 1;
        }
        self.next = header.sequence + u64::from(header.count);
    }

    fn drain_held(&mut self, handler: &mut impl Handler) {
        loop {
            let next = self.next;
            let Some(index) = self
                .held
                .iter()
                .position(|slot| slot.used && slot.sequence <= next)
            else {
                return;
            };
            let slot = self.held[index];
            self.held[index].used = false;
            if slot.sequence + u64::from(slot.count) > next {
                let header = PacketHeader {
                    session: self.session,
                    sequence: slot.sequence,
                    count: slot.count,
                };
                self.deliver(&slot.bytes[..slot.length], header, handler);
            }
        }
    }

    /// Reports the messages from `next` up to the lowest sequence number in hand (a held
    /// packet, or `limit`) as lost, and continues from there.
    fn declare_gap(&mut self, limit: u64, now: Instant, handler: &mut impl Handler) {
        let resume = self
            .held
            .iter()
            .filter(|slot| slot.used)
            .map(|slot| slot.sequence)
            .fold(limit, u64::min);
        if resume > self.next {
            handler.on_gap(self.next, resume - self.next);
            self.counters.gaps += 1;
            self.next = resume;
        }
        self.drain_held(handler);
        self.hole_since = (self.next < self.announced).then_some(now);
    }
}

/// One feed: bound to the group address, joined on a named interface.
fn open_feed(group: Ipv4Addr, port: u16, interface: Ipv4Addr) -> io::Result<UdpSocket> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_reuse_address(true)?;
    // Bind to the group, not to 0.0.0.0: datagrams for other groups on the same
    // port are then not delivered here.
    socket.bind(&SockAddr::from(SocketAddrV4::new(group, port)))?;
    // Only groups joined on this socket, not every group joined on the host.
    socket.set_multicast_all_v4(false)?;
    // Name the interface. `UNSPECIFIED` would let the routing table choose.
    socket.join_multicast_v4(&group, &interface)?;
    socket.set_recv_buffer_size(4 * 1024 * 1024)?;
    socket.set_nonblocking(true)?;
    Ok(socket.into())
}

fn build_packet(session: [u8; 10], sequence: u64, messages: &[&[u8]], out: &mut Vec<u8>) {
    out.clear();
    out.extend_from_slice(&session);
    out.extend_from_slice(&sequence.to_be_bytes());
    out.extend_from_slice(&(messages.len() as u16).to_be_bytes());
    for message in messages {
        out.extend_from_slice(&(message.len() as u16).to_be_bytes());
        out.extend_from_slice(message);
    }
}

#[derive(Default)]
struct Recorder {
    sequences: Vec<u64>,
    gaps: Vec<(u64, u64)>,
}

impl Handler for Recorder {
    fn on_message(&mut self, sequence: u64, message: &[u8]) {
        assert_eq!(message, sequence.to_be_bytes());
        self.sequences.push(sequence);
    }

    fn on_gap(&mut self, first_missing: u64, count: u64) {
        self.gaps.push((first_missing, count));
    }
}

fn main() -> io::Result<()> {
    const SESSION: [u8; 10] = *b"SESSION001";
    let interface = Ipv4Addr::LOCALHOST;
    let groups = [Ipv4Addr::new(239, 10, 10, 1), Ipv4Addr::new(239, 10, 10, 2)];
    let port = 31_001;
    let feeds = [
        open_feed(groups[0], port, interface)?,
        open_feed(groups[1], port, interface)?,
    ];

    // The publisher: ten packets of two messages on both feeds. Packet 3 is lost
    // on A, packet 6 on B, packet 8 on both. A heartbeat follows.
    let publisher = UdpSocket::bind(SocketAddrV4::new(interface, 0))?;
    let publisher = Socket::from(publisher);
    publisher.set_multicast_if_v4(&interface)?;
    publisher.set_multicast_loop_v4(true)?;
    let mut packet = Vec::with_capacity(MAX_DATAGRAM);
    for number in 1..=10_u64 {
        let first = 2 * number - 1;
        let bodies = [first.to_be_bytes(), (first + 1).to_be_bytes()];
        build_packet(SESSION, first, &[&bodies[0], &bodies[1]], &mut packet);
        for (feed, group) in groups.iter().enumerate() {
            let lost = matches!((feed, number), (0, 3) | (1, 6) | (_, 8));
            if !lost {
                publisher.send_to(&packet, &SocketAddrV4::new(*group, port).into())?;
            }
        }
    }
    build_packet(SESSION, 21, &[], &mut packet);
    for group in groups {
        publisher.send_to(&packet, &SocketAddrV4::new(group, port).into())?;
    }

    // The receive loop: non-blocking reads from A and B in turn, one clock read per
    // round, no allocation. A production loop spins on a dedicated core or waits
    // in `epoll_wait`; this one stops when nothing has arrived for 50 ms.
    let mut arbiter = Arbiter::new(SESSION, 1, Duration::from_millis(5));
    let mut recorder = Recorder::default();
    let mut datagram = [0_u8; MAX_DATAGRAM];
    let mut last_arrival = Instant::now();
    loop {
        let now = Instant::now();
        for feed in &feeds {
            match feed.recv(&mut datagram) {
                Ok(length) => {
                    arbiter.on_datagram(&datagram[..length], now, &mut recorder);
                    last_arrival = now;
                }
                Err(error) if error.kind() == ErrorKind::WouldBlock => {}
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) => return Err(error),
            }
        }
        arbiter.on_tick(now, &mut recorder);
        if now.duration_since(last_arrival) > Duration::from_millis(50) {
            break;
        }
        std::hint::spin_loop();
    }

    println!("{:?}", arbiter.counters);
    println!("gaps {:?}, next expected {}", recorder.gaps, arbiter.next);
    let expected: Vec<u64> = (1..=14).chain(17..=20).collect();
    assert_eq!(recorder.sequences, expected);
    assert_eq!(recorder.gaps, [(15, 2)]);
    // 16 data packets and 2 heartbeats arrived; 9 data packets were new.
    assert_eq!(arbiter.counters.packets, 18);
    assert_eq!(arbiter.counters.duplicates, 7);
    assert_eq!(
        arbiter.counters.malformed + arbiter.counters.wrong_session,
        0
    );
    assert_eq!(arbiter.next, 21);
    assert!(!arbiter.ended);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SESSION: [u8; 10] = *b"SESSION001";

    #[derive(Default)]
    struct Log {
        sequences: Vec<u64>,
        gaps: Vec<(u64, u64)>,
    }

    impl Handler for Log {
        fn on_message(&mut self, sequence: u64, _message: &[u8]) {
            self.sequences.push(sequence);
        }

        fn on_gap(&mut self, first_missing: u64, count: u64) {
            self.gaps.push((first_missing, count));
        }
    }

    /// A packet that carries the one message `sequence`.
    fn single(sequence: u64) -> Vec<u8> {
        let mut packet = Vec::new();
        build_packet(SESSION, sequence, &[&sequence.to_be_bytes()], &mut packet);
        packet
    }

    /// An arbiter that expects 1 and holds packets 3 to 18: its store is full.
    fn full_store(now: Instant, log: &mut Log) -> Arbiter {
        let mut arbiter = Arbiter::new(SESSION, 1, Duration::from_millis(5));
        for sequence in 3..=18 {
            arbiter.on_datagram(&single(sequence), now, log);
        }
        assert_eq!(
            arbiter.held.iter().filter(|slot| slot.used).count(),
            HELD_PACKETS
        );
        assert!(log.sequences.is_empty());
        arbiter
    }

    #[test]
    fn full_store_never_reports_the_packet_in_hand_as_lost() {
        let now = Instant::now();
        let mut log = Log::default();
        let mut arbiter = full_store(now, &mut log);
        // Packet 2 falls inside the hole: only message 1 is lost.
        arbiter.on_datagram(&single(2), now, &mut log);
        assert_eq!(log.gaps, [(1, 1)]);
        assert_eq!(log.sequences, (2..=18).collect::<Vec<_>>());
        assert_eq!(arbiter.counters.duplicates, 0);
    }

    #[test]
    fn full_store_reports_the_hole_and_holds_the_new_packet() {
        let start = Instant::now();
        let mut log = Log::default();
        let mut arbiter = full_store(start, &mut log);
        arbiter.on_datagram(&single(20), start, &mut log);
        assert_eq!(log.gaps, [(1, 2)]);
        assert_eq!(log.sequences, (3..=18).collect::<Vec<_>>());
        // 19 is still missing; it becomes a gap when the budget has run out.
        arbiter.on_tick(start + Duration::from_millis(5), &mut log);
        assert_eq!(log.gaps, [(1, 2), (19, 1)]);
        assert_eq!(log.sequences.last(), Some(&20));
    }

    #[test]
    fn malformed_packet_is_dropped_whole_and_its_copy_fills_the_place() {
        let now = Instant::now();
        let mut log = Log::default();
        let mut arbiter = Arbiter::new(SESSION, 1, Duration::from_millis(5));
        let mut packet = Vec::new();
        build_packet(
            SESSION,
            1,
            &[&1_u64.to_be_bytes(), &2_u64.to_be_bytes()],
            &mut packet,
        );
        // Feed A: the second message block is cut short.
        arbiter.on_datagram(&packet[..packet.len() - 3], now, &mut log);
        assert!(log.sequences.is_empty());
        assert_eq!(arbiter.counters.malformed, 1);
        // Feed B: the intact copy.
        arbiter.on_datagram(&packet, now, &mut log);
        assert_eq!(log.sequences, [1, 2]);
        assert!(log.gaps.is_empty());
    }
}
```
```text
Counters { packets: 18, duplicates: 7, held: 3, malformed: 0, wrong_session: 0, gaps: 1 }
gaps [(15, 2)], next expected 21
```

Design points:

- **No length from the wire is trusted.** `first_chunk`, `split_first_chunk` and
  `split_at_checked` return `None` instead of panicking. Every block of a packet is checked
  before any message is delivered or any sequence number announced, so a malformed packet is
  counted and dropped whole and the other feed's copy takes its place. A sequence number
  that would overflow is treated the same way. (Delivering the valid blocks and then
  advancing past the rest would lose messages without reporting a gap.)
- **The arbiter does not know about sockets or time sources.** It is handed bytes and an
  `Instant`, and never reads the clock itself. That makes it a unit that can be tested with any interleaving, replayed from a
  capture, and fuzzed.
- **`impl Handler`, not `dyn Handler`.** The callbacks are direct calls that can be inlined.
- **The hold store is small and fixed.** When it is full the hole is declared a gap at once:
  an unbounded store is unbounded memory and unbounded staleness. The gap ends at the lowest
  sequence number in hand, held or just received. Ending it at the lowest held packet alone
  would report a packet that falls inside the hole as lost and then drop it as a duplicate;
  the first test checks this.
- **One clock read per loop round**, shared by both sockets and the time-out check.
- **`if let ... && ...`** (a let chain) needs edition 2024 and Rust 1.88 or later.

What the example leaves out, and a production handler needs:

- **Batching.** One `recvmmsg` per socket per round instead of one `recv`
  (`references/sockets.md`).
- **Receive timestamps** (`SO_TIMESTAMPNS` or hardware stamps), to measure the wait in the
  socket buffer and the A-B arrival difference that sets the hole budget.
- **The retransmission request and its replies**, which arrive as ordinary downstream packets
  and go through the same arbiter.
- **Decoding outside the arbiter.** The handler should hand message bytes to the decoder
  (`references/protocols-and-codecs.md`) on the same thread when the work per message is
  small, or through a preallocated single-producer ring to another core when it is not
  (`.claude/skills/rust-lock-free-concurrency/references/queues.md`).
- **A wait strategy**: spin on a dedicated core, or `epoll_wait` when latency allows.

## 5. Where datagrams are lost, and how to see it

| Place | Symptom | Check (the user runs these) |
|---|---|---|
| The network | Both feeds miss the same numbers, or one misses many | The venue's and the switches' counters; compare A and B |
| The NIC ring | Drops under bursts | `ethtool -S <interface>` (driver-specific counter names) |
| The kernel backlog | Drops when the softirq cannot keep up | The softnet statistics; `net.core.netdev_max_backlog` |
| The socket buffer | Drops when the reader is slow | `SO_RXQ_OVFL` on the socket; the UDP receive-buffer error counter |
| Reverse-path filter, wrong interface | Nothing arrives at all | The interface of the join; `rp_filter` |
| The application | Holes that no counter explains | The malformed and wrong-session counters of the handler |

A capture taken on the host sees packets after the NIC ring and before the socket buffer: a
datagram that is in the capture and not in the application was dropped at the socket or by
the application.

## 6. Mistakes

| Mistake | What goes wrong | Correct form |
|---|---|---|
| Bind to `0.0.0.0`, default `IP_MULTICAST_ALL` | Datagrams of other groups on the same port arrive | Bind to the group address; `set_multicast_all_v4(false)` |
| Join without naming the interface | The join goes out on the wrong network | The interface address or index in the join |
| Treating any number above the expected one as a gap at once | False gaps whenever one feed is ahead | Hold, wait for the other feed, with a bound |
| Unbounded buffering behind a hole | Memory growth and stale data | A fixed store and a time budget, then declare the gap |
| Ignoring heartbeats | A loss at the end of a burst is seen only at the next burst | Compare the heartbeat's sequence number with the expected one |
| Indexing with a length from the packet | A panic on a corrupt or hostile datagram | Checked splitting, as in the example |
| Casting packet bytes to a `#[repr(C)]` struct with a pointer cast | Undefined behaviour on misaligned data, wrong byte order | `from_be_bytes`, or a `zerocopy` view (`references/protocols-and-codecs.md`) |
| A larger socket buffer as the cure for drops | Old data delivered late | Make the reader faster; size the buffer for bursts only |
| The receive loop inside a general-purpose async runtime next to other tasks | Scheduling delay and jitter added to every packet | A dedicated, pinned thread for the feed |

## Sources

- man7.org: `ip(7)`, `IP_ADD_MEMBERSHIP(2const)`, `IP_ADD_SOURCE_MEMBERSHIP(2const)`,
  `IP_MULTICAST_ALL(2const)`, `IP_MULTICAST_IF(2const)`, `IP_MULTICAST_LOOP(2const)`,
  `IP_MULTICAST_TTL(2const)`, `socket(7)`.
- docs.kernel.org `networking/ip-sysctl`: `igmp_max_memberships`, `igmp_max_msf`,
  `force_igmp_version`, `rp_filter`.
- docs.rs: socket2 0.6.5 (`Socket`); doc.rust-lang.org/1.100.0/std: `net::UdpSocket`,
  slice methods `first_chunk`, `split_first_chunk`, `split_at_checked`.
- Nasdaq, "MoldUDP64 Protocol Specification V 1.00" (nasdaqtrader.com).
- RFC 8085, "UDP Usage Guidelines", section 3.3 (duplication).
