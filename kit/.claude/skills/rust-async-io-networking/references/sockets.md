# Sockets for latency: options, crates, batching, zero copy, timestamps

Which socket options change latency, what each really does according to the Linux manual,
and how to reach them from Rust. Checked on 2026-11-27 against `tcp(7)`, `socket(7)`,
`ip(7)`, `recvmmsg(2)` (man7.org), the kernel documents `networking/napi`,
`networking/msg_zerocopy` and `networking/timestamping`, docs.rs for socket2 0.6.5 and
rustix 1.1.6, and the source of nix 0.32.0 (docs.rs has no built documentation for nix
0.32.0 or 0.31.4). Two programs were built and run on the Rust Playground (stable 1.100.0,
Linux 7.0) and are clean under Clippy. They call libc directly; Miri cannot run them (it
stops at the first `setsockopt` it does not model), so their `unsafe` blocks were reviewed by
hand and exercised by the run. On 2026-12-07 both were run again on stable 1.100.1, and the
control-message walk of the second ran clean under Miri (Stacked and Tree Borrows) in a
harness that writes the `SCM_TIMESTAMPNS` message itself in place of the kernel.

Everything here is Linux. Options are per socket and set by the program. The sysctls named
(`net.core.rmem_max`, `net.core.busy_read`, ...) are machine settings: state the requirement
and let the administrator apply it.

## 1. The crates

| Crate | Version | Level | Use it for |
|---|---|---|---|
| `std::net` | Rust 1.100 | Safe, portable, few options | `set_nodelay`, `set_nonblocking`, time-outs, `join_multicast_v4`, TTL |
| `socket2` | 0.6.5 (MSRV 1.70) | Safe wrappers meant "to mirror the raw semantics of sockets on platforms as closely as possible"; one feature, `all`, enables the platform-specific functions | Creating a socket with options that must be set before `bind` or `connect`; `SockRef::from(&stream)` sets options on a `std` or Tokio socket without taking it over |
| `rustix` | 1.1.6 | Safe, typed system calls over libc or raw Linux system calls | `rustix::net::sockopt::*`, `sendmmsg`, epoll, the io_uring structures |
| `nix` | 0.32.0 (also 0.31.4, released three days later on the 0.31 line) | Safe wrappers over libc | `sys::socket::{recvmmsg, sendmmsg}` with preallocated headers, control messages as an enum, `sockopt::*` |
| `libc` | 0.2.191 | Raw declarations, all `unsafe` | Whatever the others lack |

Coverage of the options in this file, read from each crate's own function or type list:

| Option | socket2 0.6.5 | rustix 1.1.6 | nix 0.32.0 |
|---|---|---|---|
| `TCP_NODELAY` | `set_tcp_nodelay` | `set_tcp_nodelay` | `TcpNoDelay` |
| `TCP_QUICKACK` | `set_tcp_quickack` | `set_tcp_quickack` | not found |
| `TCP_CORK` | `set_tcp_cork` | `set_tcp_cork` | `TcpCork` |
| `TCP_USER_TIMEOUT` | `set_tcp_user_timeout` | `set_tcp_user_timeout` | `TcpUserTimeout` |
| `SO_REUSEPORT` | `set_reuse_port` | `set_socket_reuseport` | `ReusePort` |
| `SO_RCVBUF`, `SO_SNDBUF` | `set_recv_buffer_size`, `set_send_buffer_size` | `set_socket_recv_buffer_size`, `..._send_...` | `RcvBuf`, `SndBuf` |
| `SO_RCVBUFFORCE` | not found | `set_socket_recv_buffer_size_force` | `RcvBufForce` |
| `SO_BUSY_POLL` | `set_busy_poll` | not found | not found |
| `SO_INCOMING_CPU` | `set_cpu_affinity` | `set_socket_incoming_cpu` | not found |
| `SO_TIMESTAMPNS`, `SO_TIMESTAMPING` | not found | not found | `ReceiveTimestampns`, `Timestamping` |
| `SO_RXQ_OVFL` | not found | not found | `RxqOvfl` |
| `SO_ZEROCOPY` | not found | not found | not found |
| `recvmmsg` | no | no (`sendmmsg` only) | yes |

"Not found" means the name was not in the list read on the date above; check the crate before
writing a raw call. For the rest there is `libc::setsockopt`, wrapped once, as below.

Most socket2 functions used here need `features = ["all"]`.

## 2. The options

| Option | Level | Since | Semantics (manual page) |
|---|---|---|---|
| `TCP_NODELAY` | `IPPROTO_TCP` | | Disables the Nagle algorithm: "segments are always sent as soon as possible, even if there is only a small amount of data" |
| `TCP_QUICKACK` | `IPPROTO_TCP` | 2.4.4 | Acknowledgements are sent at once instead of delayed. "This flag is not permanent": the stack enters and leaves quickack mode by itself afterwards |
| `TCP_CORK` | `IPPROTO_TCP` | 2.2 | Partial frames are held until the option is cleared, with a 200 millisecond ceiling. Not portable |
| `TCP_USER_TIMEOUT` | `IPPROTO_TCP` | 2.6.37 | Milliseconds that sent data may stay unacknowledged before the connection is closed with `ETIMEDOUT` |
| `SO_REUSEPORT` | `SOL_SOCKET` | 3.9 | Several sockets bind the same address. Set on every socket, the first included, before `bind`; same effective UID |
| `SO_RCVBUF` | `SOL_SOCKET` | | Receive buffer in bytes. "The kernel doubles this value (to allow space for bookkeeping overhead)" and `getsockopt` returns the doubled value; the request is limited by `net.core.rmem_max` |
| `SO_SNDBUF` | `SOL_SOCKET` | | The same for sending, limited by `net.core.wmem_max` |
| `SO_RCVBUFFORCE` | `SOL_SOCKET` | 2.6.14 | As `SO_RCVBUF` without the limit, for a process with `CAP_NET_ADMIN` |
| `SO_BUSY_POLL` | `SOL_SOCKET` | 3.11 | "the approximate time in microseconds to busy poll on a blocking receive when there is no data. Increasing this value requires `CAP_NET_ADMIN`." Default from `net.core.busy_read` |
| `SO_INCOMING_CPU` | `SOL_SOCKET` | get 3.19, set 4.4 | The CPU affinity of a socket: one listener per receive queue |
| `SO_RXQ_OVFL` | `SOL_SOCKET` | 2.6.33 | Each received message carries a 32-bit count of packets the socket has dropped since it was created |
| `SO_TIMESTAMPNS` | `SOL_SOCKET` | 2.6.22 | A control message (`SOL_SOCKET`, `SCM_TIMESTAMPNS`) with a `timespec`: the reception time, clock `CLOCK_REALTIME` |
| `SO_TIMESTAMPING` | `SOL_SOCKET` | | A mask of `SOF_TIMESTAMPING_*` flags: software and hardware stamps for receive and transmit (section 6) |
| `SO_ZEROCOPY` | `SOL_SOCKET` | | The opt-in without which `MSG_ZEROCOPY` on `send` is ignored (section 5) |

The program sets the main ones and reads each back.

```rust
//! Setting the latency-relevant socket options and reading each one back, because
//! what the kernel applied is not always what was asked for. Linux only.
use socket2::{Domain, Protocol, SockRef, Socket, Type};
use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream};
use std::os::fd::{AsFd, AsRawFd, BorrowedFd};

/// `setsockopt` for an `int` option that no wrapper covers.
fn set_int(socket: BorrowedFd<'_>, level: i32, name: i32, value: i32) -> io::Result<()> {
    // SAFETY: the descriptor is open for the lifetime of the borrow, and the pointer
    // and length describe one initialised `c_int`, which is what these options take.
    let result = unsafe {
        libc::setsockopt(
            socket.as_raw_fd(),
            level,
            name,
            (&raw const value).cast(),
            size_of::<libc::c_int>() as libc::socklen_t,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// `getsockopt` for an `int` option.
fn get_int(socket: BorrowedFd<'_>, level: i32, name: i32) -> io::Result<i32> {
    let mut value: libc::c_int = 0;
    let mut length = size_of::<libc::c_int>() as libc::socklen_t;
    // SAFETY: the descriptor is open; `value` and `length` are valid for writes and
    // `length` holds the size of `value`.
    let result = unsafe {
        libc::getsockopt(
            socket.as_raw_fd(),
            level,
            name,
            (&raw mut value).cast(),
            &raw mut length,
        )
    };
    if result == 0 {
        Ok(value)
    } else {
        Err(io::Error::last_os_error())
    }
}

fn describe<T: std::fmt::Debug>(name: &str, asked: &str, outcome: io::Result<T>) {
    match outcome {
        Ok(applied) => println!("{name:<22} asked {asked:<8} applied {applied:?}"),
        Err(error) => println!("{name:<22} asked {asked:<8} refused: {error}"),
    }
}

/// Options for a connected TCP stream on an order or request path.
fn tune_stream(stream: &TcpStream) -> io::Result<()> {
    let socket = SockRef::from(stream);
    // Nagle off: a small write goes out at once. Level IPPROTO_TCP, set by socket2.
    socket.set_tcp_nodelay(true)?;
    describe("TCP_NODELAY", "true", socket.tcp_nodelay());

    // Not permanent: the stack leaves quickack mode by itself, so a program that
    // depends on it sets it again after each receive.
    socket.set_tcp_quickack(true)?;
    describe("TCP_QUICKACK", "true", socket.tcp_quickack());

    // Fail a dead peer after 5 s of unacknowledged data instead of minutes.
    socket.set_tcp_user_timeout(Some(std::time::Duration::from_secs(5)))?;
    describe("TCP_USER_TIMEOUT", "5s", socket.tcp_user_timeout());

    // Opt-in for MSG_ZEROCOPY sends. Worth it only for large writes.
    let fd = stream.as_fd();
    describe(
        "SO_ZEROCOPY",
        "1",
        set_int(fd, libc::SOL_SOCKET, libc::SO_ZEROCOPY, 1)
            .and_then(|()| get_int(fd, libc::SOL_SOCKET, libc::SO_ZEROCOPY)),
    );
    Ok(())
}

/// Options for a UDP socket that receives a feed.
fn tune_datagram(socket: &Socket) -> io::Result<()> {
    // The kernel doubles the request and caps it at net.core.rmem_max.
    socket.set_recv_buffer_size(4 * 1024 * 1024)?;
    describe("SO_RCVBUF", "4194304", socket.recv_buffer_size());
    socket.set_send_buffer_size(256 * 1024)?;
    describe("SO_SNDBUF", "262144", socket.send_buffer_size());

    // Microseconds of busy polling in a blocking receive. Raising the value needs
    // CAP_NET_ADMIN, so a refusal is reported, not fatal.
    describe(
        "SO_BUSY_POLL",
        "50",
        socket.set_busy_poll(50).and_then(|()| socket.busy_poll()),
    );

    let fd = socket.as_fd();
    // A receive time in nanoseconds for every datagram, as a control message.
    describe(
        "SO_TIMESTAMPNS",
        "1",
        set_int(fd, libc::SOL_SOCKET, libc::SO_TIMESTAMPNS, 1)
            .and_then(|()| get_int(fd, libc::SOL_SOCKET, libc::SO_TIMESTAMPNS)),
    );
    // A count of datagrams dropped at this socket, as a control message.
    describe(
        "SO_RXQ_OVFL",
        "1",
        set_int(fd, libc::SOL_SOCKET, libc::SO_RXQ_OVFL, 1)
            .and_then(|()| get_int(fd, libc::SOL_SOCKET, libc::SO_RXQ_OVFL)),
    );
    Ok(())
}

fn main() -> io::Result<()> {
    let any_port: SocketAddr = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0).into();

    // Two listeners on one port: SO_REUSEPORT on both, before bind.
    let first = Socket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP))?;
    first.set_reuse_port(true)?;
    first.bind(&any_port.into())?;
    first.listen(128)?;
    let address = first.local_addr()?;
    let second = Socket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP))?;
    second.set_reuse_port(true)?;
    second.bind(&address)?;
    second.listen(128)?;
    describe("SO_REUSEPORT", "true", second.reuse_port());
    drop(second);

    let listener: TcpListener = first.into();
    let client = TcpStream::connect(listener.local_addr()?)?;
    let (_server_side, _peer) = listener.accept()?;
    tune_stream(&client)?;

    let feed = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    feed.bind(&any_port.into())?;
    tune_datagram(&feed)?;

    // The requested receive buffer is doubled when the limit allows it.
    let applied = feed.recv_buffer_size()?;
    assert!(applied >= 2304);
    assert!(SockRef::from(&client).tcp_nodelay()?);
    Ok(())
}
```
```text
SO_REUSEPORT           asked true     applied true
TCP_NODELAY            asked true     applied true
TCP_QUICKACK           asked true     applied true
TCP_USER_TIMEOUT       asked 5s       applied Some(5s)
SO_ZEROCOPY            asked 1        applied 1
SO_RCVBUF              asked 4194304  applied 8388608
SO_SNDBUF              asked 262144   applied 524288
SO_BUSY_POLL           asked 50       applied 50
SO_TIMESTAMPNS         asked 1        applied 1
SO_RXQ_OVFL            asked 1        applied 1
```

Read back, always: `SO_RCVBUF` came back doubled, and on a host with a smaller `rmem_max` it
comes back smaller than asked with no error. An option that was refused or capped and not
noticed is the usual reason a tuned service behaves like an untuned one.

## 3. TCP: Nagle, delayed acknowledgements, write batching

- **`TCP_NODELAY` on every request, order or market-data TCP connection.** With Nagle on, a
  small segment waits while earlier data is unacknowledged; with the peer's delayed
  acknowledgement that wait is visible as a stall. `tokio::net::TcpStream::set_nodelay`,
  `std::net::TcpStream::set_nodelay` and mio's do the same thing. Set it explicitly on
  every connection, after `connect` and after `accept`; neither `std` nor Tokio sets it for
  you.
- **With `TCP_NODELAY`, every `write` call is a packet.** A message written as header then
  body is two packets and two wake-ups at the peer. Build the message in one buffer and write
  once; or `write_vectored` (one `writev`); or a `BufWriter` flushed once per message.
- **`TCP_QUICKACK` must be set again after each receive** if the program depends on it. It
  speeds up the peer's sender; it does nothing for this side's own sends.
- **Leave TCP buffer sizes alone unless a measurement says otherwise.** The kernel autotunes
  them between the `tcp_rmem` and `tcp_wmem` bounds, and setting `SO_RCVBUF` switches receive
  autotuning off for that socket (kernel `ip-sysctl` documentation).
- **`TCP_USER_TIMEOUT` bounds how long a dead peer goes unnoticed** while data is in flight.
  Without it, retransmission continues for minutes. Pair it with application heartbeats for
  the idle case.
- **`tcp_low_latency` is obsolete** (`tcp(7)`: "obsolete since Linux 4.14"); advice to set
  it is stale. `tcp_autocorking` (default on) and
  `tcp_slow_start_after_idle` (default on) are sysctls that do affect bursts after idle
  periods; they belong to the machine's owner.

## 4. UDP: buffers, drops, batching

- **Size `SO_RCVBUF` for the burst to absorb**: peak rate times the longest time the reader
  can be away, in the kernel's accounting (which is why the request is doubled). Then read it
  back.
- **A full buffer drops without telling anyone.** Enable `SO_RXQ_OVFL` and read the counter
  from the control message, and watch the UDP error counters and the NIC's own counters.
- **A bigger buffer hides a slow reader.** Data that waited in the buffer is old; measure the
  wait with a kernel receive timestamp (next example).
- **`recvmmsg`** (Linux 2.6.33) receives up to `n` datagrams in one system call.
  `MSG_DONTWAIT` returns what is queued; `MSG_WAITFORONE` (2.6.34) blocks for the first and
  does not wait for more.
- **Do not use the `timeout` argument of `recvmmsg`.** The BUGS section of the manual: the
  time-out is checked only after each datagram, so if fewer than `n` arrive and traffic then
  stops, "the call will block forever". Use a non-blocking socket and your own clock.
- **`sendmmsg`** is the sending counterpart. `UDP_SEGMENT` and `UDP_GRO` (`udp(7)`) batch
  inside one buffer instead.

A batch receiver with kernel timestamps. Buffers are allocated once; the per-call structures
are rebuilt on the stack, which keeps the type free of self-references.

```rust
//! `recvmmsg` with kernel receive timestamps: up to eight datagrams and their
//! `SO_TIMESTAMPNS` stamps per system call, into buffers allocated once. Linux only.
use std::io::{self, ErrorKind};
use std::net::UdpSocket;
use std::os::fd::AsRawFd;
use std::ptr;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const BATCH: usize = 8;
const DATAGRAM: usize = 1500;
/// Control space per datagram, in `u64` words so that it is aligned for `cmsghdr`.
/// 64 bytes hold the 32 bytes that one `timespec` control message takes on x86-64.
const CONTROL_WORDS: usize = 8;

#[derive(Clone, Copy, Default)]
struct Meta {
    length: usize,
    /// The datagram was longer than the buffer and has been cut.
    truncated: bool,
    /// Control data did not fit: the timestamp may be missing.
    control_truncated: bool,
    /// Kernel receive time, `CLOCK_REALTIME`, as a duration since the Unix epoch.
    received_at: Option<Duration>,
}

struct Batch {
    payloads: Box<[[u8; DATAGRAM]; BATCH]>,
    control: Box<[[u64; CONTROL_WORDS]; BATCH]>,
    meta: [Meta; BATCH],
    filled: usize,
}

impl Batch {
    fn new() -> Self {
        Self {
            payloads: Box::new([[0; DATAGRAM]; BATCH]),
            control: Box::new([[0; CONTROL_WORDS]; BATCH]),
            meta: [Meta::default(); BATCH],
            filled: 0,
        }
    }

    /// Receives what is queued, without waiting. Returns the number of datagrams.
    fn receive(&mut self, socket: &UdpSocket) -> io::Result<usize> {
        self.filled = 0;
        // The descriptors are rebuilt for every call: sixteen small structs on the stack.
        // That avoids a struct that points into itself.
        let mut iovecs = [libc::iovec {
            iov_base: ptr::null_mut(),
            iov_len: 0,
        }; BATCH];
        // SAFETY: `mmsghdr` is plain C data for which all-zero bytes are a valid value
        // (null pointers, zero lengths).
        let mut headers: [libc::mmsghdr; BATCH] = unsafe { std::mem::zeroed() };
        for index in 0..BATCH {
            iovecs[index] = libc::iovec {
                iov_base: self.payloads[index].as_mut_ptr().cast(),
                iov_len: DATAGRAM,
            };
            let header = &mut headers[index].msg_hdr;
            header.msg_iov = &raw mut iovecs[index];
            header.msg_iovlen = 1;
            header.msg_control = self.control[index].as_mut_ptr().cast();
            header.msg_controllen = size_of::<[u64; CONTROL_WORDS]>();
        }

        // SAFETY: `headers` holds BATCH initialised entries. Each points at one `iovec`
        // and one control buffer that are valid for writes of the stated lengths and
        // live until the end of this function. The time-out pointer may be null.
        let received = unsafe {
            libc::recvmmsg(
                socket.as_raw_fd(),
                headers.as_mut_ptr(),
                BATCH as libc::c_uint,
                libc::MSG_DONTWAIT,
                ptr::null_mut(),
            )
        };
        if received < 0 {
            return Err(io::Error::last_os_error());
        }
        let received = received as usize;

        for (header, meta) in headers.iter().zip(self.meta.iter_mut()).take(received) {
            *meta = Meta {
                length: (header.msg_len as usize).min(DATAGRAM),
                truncated: header.msg_hdr.msg_flags & libc::MSG_TRUNC != 0,
                control_truncated: header.msg_hdr.msg_flags & libc::MSG_CTRUNC != 0,
                received_at: None,
            };
            // SAFETY: the kernel filled `msg_control` and set `msg_controllen` to the
            // bytes it wrote. The CMSG macros only read inside that range, and the
            // buffer is aligned for `cmsghdr`.
            unsafe {
                let mut cursor = libc::CMSG_FIRSTHDR(&raw const header.msg_hdr);
                while !cursor.is_null() {
                    if (*cursor).cmsg_level == libc::SOL_SOCKET
                        && (*cursor).cmsg_type == libc::SCM_TIMESTAMPNS
                    {
                        // The payload of a control message need not be aligned for its type.
                        let stamp: libc::timespec =
                            ptr::read_unaligned(libc::CMSG_DATA(cursor).cast());
                        meta.received_at =
                            Some(Duration::new(stamp.tv_sec as u64, stamp.tv_nsec as u32));
                    }
                    cursor = libc::CMSG_NXTHDR(&raw const header.msg_hdr, cursor);
                }
            }
        }
        self.filled = received;
        Ok(received)
    }

    fn datagrams(&self) -> impl Iterator<Item = (&[u8], Meta)> {
        self.payloads
            .iter()
            .zip(self.meta.iter())
            .take(self.filled)
            .map(|(payload, meta)| (&payload[..meta.length], *meta))
    }
}

fn enable_receive_timestamps(socket: &UdpSocket) -> io::Result<()> {
    let enable: libc::c_int = 1;
    // SAFETY: the descriptor is open and the pointer and length describe one `c_int`.
    let result = unsafe {
        libc::setsockopt(
            socket.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_TIMESTAMPNS,
            (&raw const enable).cast(),
            size_of::<libc::c_int>() as libc::socklen_t,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

fn main() -> io::Result<()> {
    let receiver = UdpSocket::bind("127.0.0.1:0")?;
    enable_receive_timestamps(&receiver)?;
    let sender = UdpSocket::bind("127.0.0.1:0")?;
    sender.connect(receiver.local_addr()?)?;

    const SENT: u32 = 20;
    for sequence in 0..SENT {
        // Sizes differ so that a wrong length would show.
        let mut datagram = [0_u8; 64];
        datagram[..4].copy_from_slice(&sequence.to_be_bytes());
        sender.send(&datagram[..4 + sequence as usize])?;
    }

    let mut batch = Batch::new();
    let mut expected = 0_u32;
    let mut calls = 0;
    let mut previous = Duration::ZERO;
    while expected < SENT {
        match batch.receive(&receiver) {
            Ok(_) => calls += 1,
            // Nothing queued: a hot loop spins here, a cold one waits in `epoll_wait`.
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                std::hint::spin_loop();
                continue;
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
        for (payload, meta) in batch.datagrams() {
            assert!(!meta.truncated && !meta.control_truncated);
            let sequence = u32::from_be_bytes(payload[..4].try_into().expect("four bytes"));
            assert_eq!(sequence, expected);
            assert_eq!(payload.len(), 4 + sequence as usize);
            let stamp = meta.received_at.expect("SO_TIMESTAMPNS is enabled");
            assert!(stamp >= previous);
            previous = stamp;
            expected += 1;
        }
    }

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("the clock is past 1970");
    // Time between the kernel taking the last datagram and this line.
    let waited = now.saturating_sub(previous);
    assert!(waited < Duration::from_secs(5));
    println!("{SENT} datagrams in {calls} recvmmsg calls; the last waited {waited:?}");
    Ok(())
}
```
```text
20 datagrams in 3 recvmmsg calls; the last waited 49.391µs
```

Notes on the `unsafe`:

- `mmsghdr`, `iovec` and `cpu_set_t` are plain C structures for which all-zero bytes are
  valid, so `mem::zeroed` is sound for them. It is not sound for types with references or
  niches.
- The control buffer is an array of `u64` so that it is aligned for `cmsghdr`; the payload of
  a control message is read with `read_unaligned`.
- Check `MSG_TRUNC` and `MSG_CTRUNC` in each header's `msg_flags`: a datagram longer than the
  buffer is cut, not rejected, and a control buffer that is too small loses the timestamp.
- `nix::sys::socket::recvmmsg` (0.32.0) wraps the same call with `MultiHeaders::preallocate`
  and returns control messages as `ControlMessageOwned::ScmTimestampns`. Its source carries
  a note that on AArch64 Linux `recvmmsg` with timestamps "might not always produce the
  desired results"; test on the target.

## 5. `MSG_ZEROCOPY`

`send` with `MSG_ZEROCOPY` transmits from the caller's pages instead of copying them. The
kernel document gives the procedure and the limits:

1. Opt in: `SO_ZEROCOPY` on the socket (set in the first example).
2. Pass `MSG_ZEROCOPY` to `send`, `sendmsg` or `sendmmsg`. Failure is `ENOBUFS` when the
   socket exceeds its option-memory limit or the user's locked-page limit.
3. Read the completion from the error queue (`recvmsg` with `MSG_ERRQUEUE`) before touching
   the buffer again. The notification is a `sock_extended_err` with `ee_errno` 0 and
   `ee_origin` `SO_EE_ORIGIN_ZEROCOPY`; `ee_info` and `ee_data` are the range of send calls
   it covers.

- **It pays only for large writes**: "MSG_ZEROCOPY is generally only effective at writes over
  around 10 KB". An order or a quote is far below that; plain `send` is faster.
- **The kernel may copy anyway** and says so with `SO_EE_CODE_ZEROCOPY_COPIED` in `ee_code`.
  Loopback always copies.
- **In Rust the buffer is lent to the kernel past the end of the call**, which the borrow
  checker cannot see. A safe wrapper must own the buffer (for example in a slab indexed by
  the send counter) and release it only when its notification has been read. Do not expose
  `send_zerocopy(&[u8])` as a safe function.

io_uring has its own zero-copy send with the same ownership rule
(`references/thread-per-core-and-io-uring.md`).

## 6. Busy polling in the kernel

An application spin loop removes the wake-up of the thread; the packet still passes through
the interrupt and softirq, often on another core. **NAPI busy polling** lets the receiving
system call poll the device queue itself, so the stack runs on the application's thread.

- `SO_BUSY_POLL` per socket (or `net.core.busy_read` as the default for all sockets) for
  blocking receives. `net.core.busy_poll` for `poll` and `select`, and for `epoll_wait`,
  where it is system-wide: every epoll-based program on the host then busy polls. For one
  epoll instance, the parameters are set through the `EPIOCSPARAMS` ioctl. Epoll-based busy
  polling needs every descriptor in the epoll instance to have the same NAPI ID
  (`SO_INCOMING_NAPI_ID`), so connections are sorted to threads by receive queue.
- `SO_PREFER_BUSY_POLL` and `SO_BUSY_POLL_BUDGET`: the application promises to poll and the
  driver keeps its interrupts masked; the promise lapses when `gro_flush_timeout` passes
  without a poll.
- The kernel document's own caveat is that production uses of NAPI busy polling "are not
  well known". Measure the distribution with and without it on the target NIC.
- Tokio's sockets are non-blocking, so `SO_BUSY_POLL` has no blocking receive to act in. The
  per-instance epoll parameters would have to be set on the runtime's epoll descriptor, which
  the runtime API of tokio 1.54 gives no access to; only the system-wide
  `net.core.busy_poll` reaches it, together with every other program on the host. Busy
  polling belongs with a synchronous loop or an io_uring ring (`Submitter::register_napi`
  in the `io-uring` crate).

Costs, to be written into any design that uses it: a core at 100 % with or without traffic,
more power, and a thread that must not be preempted.

## 7. Timestamps

Where a timestamp is taken decides what a latency number means.

| Interface | Gives | Notes |
|---|---|---|
| `SO_TIMESTAMPNS` | One `timespec` per received datagram, `CLOCK_REALTIME`, taken by the kernel | The simplest way to measure how long data waited in the socket buffer |
| `SO_TIMESTAMPING` | Software and hardware stamps, receive and transmit, selected by flags | A stamp is delivered only if both its generation flag (`SOF_TIMESTAMPING_RX_HARDWARE`, `_RX_SOFTWARE`, `_TX_HARDWARE`, `_TX_SOFTWARE`) and its reporting flag (`SOF_TIMESTAMPING_RAW_HARDWARE`, `SOF_TIMESTAMPING_SOFTWARE`) are set |

- The `SCM_TIMESTAMPING` control message holds three `timespec`s: software stamps in
  `ts[0]`, hardware stamps in `ts[2]`; `ts[1]` is no longer used.
- Transmit stamps come back later on the socket's error queue (`MSG_ERRQUEUE`).
- Hardware stamps need the NIC and driver to support them and to be told to stamp
  (`SIOCSHWTSTAMP` or the ethtool interface), which is the administrator's action, and they
  are in the NIC's clock. Comparing them with `CLOCK_REALTIME`, or between machines, needs
  PTP synchronisation.
- `std::time::Instant` currently reads `CLOCK_MONOTONIC` on Linux (standard library
  documentation) and cannot be compared with a kernel
  receive stamp. For "time in the socket buffer", read `CLOCK_REALTIME`
  (`SystemTime::now()`), as the example does, and accept that it can step.

## 8. Mistakes

| Mistake | What goes wrong | Correct form |
|---|---|---|
| Not checking the result, not reading back | A capped buffer or refused option goes unnoticed | Check, read back, log both values at start-up |
| `TCP_NODELAY` forgotten on accepted sockets | Stalls of tens of milliseconds under request-reply | Set it after every `accept` and `connect` |
| Header and body in two writes with `TCP_NODELAY` | Two packets, two receive events | One buffer, `write_vectored`, or a flushed `BufWriter` |
| `TCP_QUICKACK` set once | The stack leaves quickack mode | Set again after each receive |
| `SO_REUSEPORT` after `bind`, or not on the first socket | The second `bind` fails with `EADDRINUSE` | `socket2::Socket::new`, set, then `bind` |
| `SO_RCVBUF` on a TCP socket "for speed" | Receive autotuning is switched off | Leave it; measure first |
| Trusting the `recvmmsg` time-out | Can block for ever | Non-blocking socket |
| `MSG_ZEROCOPY` for small messages, or without reading the error queue | Slower than copying; or sends fail with `ENOBUFS` | Plain `send` below about 10 KB; the three steps of section 5 |
| A control buffer that is too small or misaligned | `MSG_CTRUNC`; or undefined behaviour in the CMSG macros | Size for every message enabled; align for `cmsghdr`; check `msg_flags` |
| Busy polling on a shared core | Preemption produces long tails | A dedicated core, or block |
| A blocking `std` socket call inside an async task | The worker stalls (`references/tokio-runtime.md`) | The runtime's socket types, or a dedicated thread |

## Sources

- man7.org: `tcp(7)`, `socket(7)`, `ip(7)`, `udp(7)`, `recvmmsg(2)`, `sendmmsg(2)`,
  `cmsg(3)`.
- docs.kernel.org: `networking/napi`, `networking/msg_zerocopy`, `networking/timestamping`,
  `networking/ip-sysctl` (`tcp_rmem`), `admin-guide/sysctl/net`.
- docs.rs: socket2 0.6.5 (`Socket`, `SockRef`), rustix 1.1.6 (`net`, `net::sockopt`),
  libc 0.2.191. nix 0.32.0: `src/sys/socket/mod.rs` and `sockopt.rs` at tag `v0.32.0`.
