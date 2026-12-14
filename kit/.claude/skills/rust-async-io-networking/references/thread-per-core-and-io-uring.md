# Event loops below and beside Tokio: epoll with mio, thread-per-core, io_uring, busy polling

When the cost that matters is the system call, the wake-up or the move to another core, the
choices are a hand-written readiness loop, a runtime per core, a completion-based runtime, or
no runtime at all. Checked on 2026-11-27 against docs.rs and the repositories of each crate,
the crates.io API for versions and dates, `epoll(7)`, `epoll_ctl(2)`, `io_uring(7)`,
`socket(7)` and the kernel's sysctl documentation. Three programs were built and run on the
Rust Playground (stable 1.100.0, Linux 7.0, x86-64), and again on 2026-12-07 with stable
1.100.1; the io_uring example could not be compiled there with its crate and says so.

## 1. Readiness and completion

| | Readiness (epoll, kqueue) | Completion (io_uring, Windows IOCP) |
|---|---|---|
| The kernel tells you | "this descriptor can be read now" | "the read you asked for is done; here is the result" |
| System calls for one receive | `epoll_wait`, then `read` (the second can be skipped only by trying `read` first) | The request and the result travel through two rings shared with the kernel; one `io_uring_enter` can submit many requests and wait for many results, and with submission-queue polling none is needed to submit |
| Who owns the buffer during the operation | You: the buffer is only touched inside your `read` call | The kernel, from submission until the completion arrives |
| Cancelling | Do not call `read` | The operation is already in the kernel: it must be cancelled there, and the buffer must stay valid until the completion |

The buffer row decides the shape of Rust APIs. With readiness, `read(&mut self, buf: &mut
[u8])` is sound: dropping the future means nothing touches the buffer again. With completion
it is not: a dropped future does not stop the kernel from writing. Completion-based runtimes
therefore take the buffer **by value** and give it back with the result
(`let (result, buffer) = stream.read(buffer).await`), and their I/O traits are not Tokio's
`AsyncRead` and `AsyncWrite`. Code written for one model does not move to the other without
changes at every read and write.

## 2. A readiness loop by hand: mio

mio (1.2.5, the version the Playground built on 2026-12-07) is the thin layer Tokio itself
uses: epoll on Linux and Android, kqueue on the BSDs and macOS, I/O completion ports on Windows. Its
documentation states the rules that matter:

- **Events are edge-triggered.** "Once a readiness event is received, the corresponding
  operation must be performed repeatedly until it returns `WouldBlock`. Unless this is done,
  there is no guarantee that another readiness event will be delivered."
- **Events can be spurious.** A `WouldBlock` after an event is not an error.
- **`Poll::poll` does not retry on `EINTR`**; the caller handles `Interrupted`.
- Only readable and writable readiness are portable; the others are hints.

```rust
//! A single-threaded readiness loop on mio (epoll on Linux): an echo server with a fixed
//! connection table, edge-triggered draining and write back-pressure. The loop allocates
//! only when it accepts a connection.
#![forbid(unsafe_code)]

use mio::net::{TcpListener, TcpStream};
use mio::{Events, Interest, Poll, Token};
use std::io::{self, ErrorKind, Read, Write};
use std::net::SocketAddr;
use std::thread;

const LISTENER: Token = Token(0);
const MAX_CONNECTIONS: usize = 64;
const BUFFER: usize = 4096;
const CLIENTS: usize = 4;

struct Connection {
    stream: TcpStream,
    /// Bytes read and not yet written back: `buffer[written..filled]`.
    buffer: [u8; BUFFER],
    filled: usize,
    written: usize,
}

enum Progress {
    Open,
    Closed,
}

impl Connection {
    /// Called for every event on the connection. Returns when the kernel has said
    /// `WouldBlock`, which is what re-arms an edge-triggered registration.
    fn drive(&mut self) -> io::Result<Progress> {
        loop {
            // 1. Write what is pending. While bytes are pending, nothing is read:
            //    a slow reader on the other side slows this side down instead of growing a queue.
            while self.written < self.filled {
                match self.stream.write(&self.buffer[self.written..self.filled]) {
                    Ok(0) => return Ok(Progress::Closed),
                    Ok(count) => self.written += count,
                    // The writable event that follows calls `drive` again.
                    Err(error) if error.kind() == ErrorKind::WouldBlock => {
                        return Ok(Progress::Open);
                    }
                    Err(error) if error.kind() == ErrorKind::Interrupted => {}
                    Err(error) => return Err(error),
                }
            }
            self.filled = 0;
            self.written = 0;

            // 2. Read the next piece.
            match self.stream.read(&mut self.buffer) {
                Ok(0) => return Ok(Progress::Closed),
                Ok(count) => self.filled = count,
                Err(error) if error.kind() == ErrorKind::WouldBlock => return Ok(Progress::Open),
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) => return Err(error),
            }
        }
    }
}

fn serve(mut listener: TcpListener, expected_clients: usize) -> io::Result<u64> {
    let mut poll = Poll::new()?;
    let mut events = Events::with_capacity(128);
    poll.registry()
        .register(&mut listener, LISTENER, Interest::READABLE)?;

    // Slot `index` is `Token(index + 1)`.
    let mut connections: Vec<Option<Box<Connection>>> = Vec::new();
    connections.resize_with(MAX_CONNECTIONS, || None);
    let mut closed = 0;
    let mut wake_ups = 0_u64;

    while closed < expected_clients {
        // `None` blocks in `epoll_wait`. `Some(Duration::ZERO)` turns this into a busy-poll loop.
        match poll.poll(&mut events, None) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
        wake_ups += 1;

        for event in &events {
            if event.token() == LISTENER {
                // Edge-triggered: accept until the backlog is empty.
                loop {
                    let (mut stream, _peer) = match listener.accept() {
                        Ok(accepted) => accepted,
                        Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                        Err(error) => return Err(error),
                    };
                    let Some(index) = connections.iter().position(Option::is_none) else {
                        // Table full: refuse by closing. A bounded table is the admission limit.
                        continue;
                    };
                    stream.set_nodelay(true)?;
                    // Both interests, once: an edge-triggered registration reports each
                    // change of readiness, so there is nothing to re-register later.
                    poll.registry().register(
                        &mut stream,
                        Token(index + 1),
                        Interest::READABLE | Interest::WRITABLE,
                    )?;
                    connections[index] = Some(Box::new(Connection {
                        stream,
                        buffer: [0; BUFFER],
                        filled: 0,
                        written: 0,
                    }));
                }
                continue;
            }

            let index = event.token().0 - 1;
            // An event can arrive for a slot closed earlier in this batch.
            let Some(connection) = connections[index].as_mut() else {
                continue;
            };
            let progress = connection.drive().unwrap_or(Progress::Closed);
            if matches!(progress, Progress::Closed) {
                if let Some(mut connection) = connections[index].take() {
                    poll.registry().deregister(&mut connection.stream)?;
                }
                closed += 1;
            }
        }
    }
    Ok(wake_ups)
}

fn client(address: SocketAddr, id: u8) -> io::Result<()> {
    let mut stream = std::net::TcpStream::connect(address)?;
    stream.set_nodelay(true)?;
    for round in 0..3_u8 {
        let request = [id.wrapping_mul(16).wrapping_add(round); 512];
        stream.write_all(&request)?;
        let mut reply = [0_u8; 512];
        stream.read_exact(&mut reply)?;
        assert_eq!(request, reply);
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0".parse().expect("a valid address"))?;
    let address = listener.local_addr()?;
    let server = thread::spawn(move || serve(listener, CLIENTS));

    let clients: Vec<_> = (0..CLIENTS)
        .map(|id| thread::spawn(move || client(address, id as u8)))
        .collect();
    for handle in clients {
        handle.join().expect("a client does not panic")?;
    }
    let wake_ups = server.join().expect("the server does not panic")?;
    println!("{CLIENTS} clients served in {wake_ups} wake-ups");
    Ok(())
}
```
What the example shows beyond the API:

- **One thread owns everything**: no lock, no atomic, no task queue. The cost of an event is
  `epoll_wait` plus the reads and writes.
- **Back-pressure is "stop reading".** While bytes are waiting to be written, the connection
  is not read, so the peer's send window fills and the peer slows down. No queue grows.
- **The table is the admission limit.** A fixed number of slots decides how many connections
  exist; a `HashMap` that grows decides nothing.
- **A slot can be reused within one batch of events**, which is why the lookup tolerates an
  empty slot. Tokens that carry a generation counter avoid acting on a stale event for a new
  connection in the same slot; this example closes and counts instead.
- **`poll(&mut events, None)` sleeps in `epoll_wait`.** `Some(Duration::ZERO)` makes the same
  loop a busy-poll loop (section 5).

`epoll` details that mio hides and that matter when you use `libc` or `rustix` directly
(`epoll(7)`, `epoll_ctl(2)`):

- Level-triggered is the default of the raw interface; `EPOLLET` selects edge-triggered and
  is to be used with non-blocking descriptors, reading or writing until `EAGAIN`.
- `EPOLLONESHOT` disarms a descriptor after one event; it is re-armed with `EPOLL_CTL_MOD`.
- `EPOLLEXCLUSIVE` (Linux 4.5) is for **several epoll instances attached to one descriptor**
  (one listener watched by an epoll instance per thread): it wakes one or more of them
  instead of all. It may only be given to `EPOLL_CTL_ADD`. One of the books presents it as
  the answer to several threads calling `epoll_wait` on **one** epoll instance, which is not
  what the manual page describes.
- For one listener per thread, `SO_REUSEPORT` (next section) avoids the shared descriptor
  altogether.

## 3. Thread-per-core

One thread per core, pinned; each owns its connections, its state and its run queue; nothing
is shared and no task migrates. What it buys: no cross-core wake-ups, no contended cache
lines, no need for `Send` or `Sync` on the state. What it costs: the load must be spread by
you, a busy shard gets no help from an idle one, and anything truly shared needs an explicit
message between shards.

It needs no special runtime. Tokio's current-thread runtime does it:

```rust
//! Thread-per-core with Tokio: one pinned thread, one current-thread runtime and one
//! `SO_REUSEPORT` listener per shard. Nothing is shared and no task changes thread.
// Linux only: `sched_setaffinity` and `SO_REUSEPORT` as Linux defines them.

use socket2::{Domain, Protocol, Socket, Type};
use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::thread;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::LocalSet;
use tokio_util::sync::CancellationToken;

const SHARDS: usize = 2;
const CONNECTIONS: usize = 16;

/// Restricts the calling thread to one CPU.
fn pin_current_thread(cpu: usize) -> io::Result<()> {
    // SAFETY: `cpu_set_t` is a plain bit set, for which all-zero bytes are a valid value.
    let mut set: libc::cpu_set_t = unsafe { std::mem::zeroed() };
    // SAFETY: `set` is a valid `cpu_set_t`, and `cpu` is checked to be inside it.
    unsafe {
        assert!(cpu < libc::CPU_SETSIZE as usize);
        libc::CPU_SET(cpu, &mut set);
    }
    // SAFETY: pid 0 means the calling thread, and the pointer and size describe `set`.
    let result = unsafe { libc::sched_setaffinity(0, size_of::<libc::cpu_set_t>(), &set) };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// A listener that shares its port with the listeners of the other shards.
fn reuseport_listener(address: SocketAddr) -> io::Result<std::net::TcpListener> {
    let socket = Socket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP))?;
    // Before `bind`, and on every socket of the group, the first included.
    socket.set_reuse_port(true)?;
    socket.set_nonblocking(true)?;
    socket.bind(&address.into())?;
    socket.listen(1024)?;
    Ok(socket.into())
}

async fn echo_once(mut stream: TcpStream, shard: u8) -> io::Result<()> {
    stream.set_nodelay(true)?;
    let mut request = [0_u8; 8];
    stream.read_exact(&mut request).await?;
    // The reply names the shard, so the client can see where it landed.
    stream.write_all(&[shard; 8]).await
}

/// The body of one shard. Tasks are spawned with `spawn_local`: they need not be `Send`.
async fn shard_main(listener: std::net::TcpListener, shard: u8) -> io::Result<()> {
    let listener = TcpListener::from_std(listener)?;
    loop {
        let (stream, _peer) = listener.accept().await?;
        tokio::task::spawn_local(async move {
            // A failed connection ends only itself; a service would count the error here.
            let _ = echo_once(stream, shard).await;
        });
    }
}

fn main() -> io::Result<()> {
    let cpus = thread::available_parallelism()?.get();

    // The first listener picks a free port; the others bind the same one.
    let first = reuseport_listener(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0).into())?;
    let address = first.local_addr()?;
    let mut listeners = vec![first];
    for _ in 1..SHARDS {
        listeners.push(reuseport_listener(address)?);
    }

    let shutdown = CancellationToken::new();
    let mut shards = Vec::new();
    for (index, listener) in listeners.into_iter().enumerate() {
        let shutdown = shutdown.clone();
        shards.push(
            thread::Builder::new()
                .name(format!("shard-{index}"))
                .spawn(move || -> io::Result<()> {
                    // Pin first: the runtime, its queues and every buffer the shard
                    // allocates are then first touched on this CPU.
                    pin_current_thread(index % cpus)?;
                    let runtime = tokio::runtime::Builder::new_current_thread()
                        .enable_io()
                        .build()?;
                    LocalSet::new().block_on(&runtime, async {
                        tokio::select! {
                            result = shard_main(listener, index as u8) => result,
                            () = shutdown.cancelled() => Ok(()),
                        }
                    })
                })?,
        );
    }

    // Blocking clients on the main thread. The kernel spreads the connections over
    // the listeners of the group; the split is not even for a handful of them.
    let mut per_shard = [0_usize; SHARDS];
    for _ in 0..CONNECTIONS {
        use std::io::{Read, Write};
        let mut client = std::net::TcpStream::connect(address)?;
        client.write_all(&[0; 8])?;
        let mut reply = [0_u8; 8];
        client.read_exact(&mut reply)?;
        per_shard[usize::from(reply[0])] += 1;
    }
    println!("connections per shard: {per_shard:?}");
    assert_eq!(per_shard.iter().sum::<usize>(), CONNECTIONS);

    shutdown.cancel();
    for shard in shards {
        shard.join().expect("a shard does not panic")?;
    }
    Ok(())
}
```
- **`SO_REUSEPORT`** (Linux 3.9) lets several sockets bind the same address; it "must be set
  on each socket (including the first socket) prior to calling `bind`", and all must have the
  same effective UID. For TCP the manual describes it as a distinct listener per thread with
  better load distribution than one shared listener. How connections are spread is the
  kernel's choice unless a program is attached with `SO_ATTACH_REUSEPORT_CBPF` or
  `SO_ATTACH_REUSEPORT_EBPF`, which selects the socket (by CPU, for example).
- **`SO_INCOMING_CPU`** (set since Linux 4.4; `Socket::set_cpu_affinity` in socket2) is the
  manual's pattern for "one listening process per RX queue", so that a flow is served on the
  CPU that receives its packets. It only helps when the NIC's queues and interrupts are
  mapped to those CPUs, which is machine configuration.
- **Pin before building the runtime**, so memory is first touched on the right core and node
  (`.claude/skills/rust-memory-allocators/references/os-memory.md`). The example uses
  `libc::sched_setaffinity`; the crate `core_affinity` (0.8.3) wraps the same call portably.
- **A connection stays where it was accepted.** A hand-over to another shard is a message
  through a bounded SPSC queue per pair of shards
  (`.claude/skills/rust-lock-free-concurrency/references/queues.md`).
- **Blocking work still needs a place.** Each current-thread runtime has its own blocking
  pool; decide its size (`max_blocking_threads`) or forbid blocking calls on the shards.

Miri cannot run this example or the socket examples of this skill: it stops at the first
`setsockopt` it does not model (here `SO_REUSEPORT`). The `unsafe` blocks are three libc
calls on a local `cpu_set_t`.

## 4. io_uring from Rust

io_uring is a pair of rings shared between the program and the kernel: the program writes
submission entries, the kernel writes completion entries (`io_uring(7)`). What it offers a
network service beyond fewer system calls: multishot accept and receive (one submission, many
completions, each flagged `IORING_CQE_F_MORE` while the request stays armed), buffers and
descriptors registered once, buffer rings from which the kernel picks receive buffers,
zero-copy send, and NAPI busy polling registered on the ring (`register_napi` in the
`io-uring` crate).

Before designing on it:

- **It can be switched off.** `kernel.io_uring_disabled`: 0 allows every process (the
  default); 1 allows only processes with `CAP_SYS_ADMIN` or in the group named by
  `kernel.io_uring_group`; 2 allows none. Containers can block it too: Docker's default
  seccomp profile (`moby/profiles`, `seccomp/default.json`) does not list the io_uring system
  calls, so they fail with `EPERM` there. Find out what production allows, and have a
  readiness fallback or refuse to start. (The skill pack consulted here gives different meanings for 1 and 2; the kernel
  documentation is as stated.)
- **Features arrive kernel by kernel.** Probe at start-up (`Submitter::register_probe`) for
  every operation you depend on.
- **Locked-memory limits apply.** monoio and glommio both document the `memlock` resource
  limit they need (glommio: at least 512 KiB per executor).
- **Measure.** The gain is fewer kernel entries and fewer wake-ups per operation. Whether
  that is your bottleneck is a `perf trace -s` away (`references/measuring-and-review.md`).

### The crates, and how alive each is

Versions and dates from crates.io, last commit from each repository's commit feed, on
2026-11-27, re-checked on 2026-12-07. None of the repositories is archived.

| Crate | Latest release | Last commit | What its documentation says | Assessment |
|---|---|---|---|---|
| `io-uring` | 0.7.17, 2026-11-30 | 2026-11-30 | "The io_uring library for Rust": the rings, the opcodes, registration. Pushing an entry is `unsafe` | Maintained (under tokio-rs). The base to build on when you write your own loop |
| `tokio` (`io-uring` feature) | 1.54.1 | active | io_uring for file operations on Linux, only with `tokio_unstable` | Not a network path today |
| `tokio-uring` | 0.5.0, 2024-05-27 | 2025-07-07 | A current-thread Tokio runtime plus an io_uring driver, started with `tokio_uring::start`; resource types take buffers by value and need an explicit `close`; kernel 5.10 or later. "The tokio-uring project is still very young" | No release for two and a half years. Not a foundation for new work |
| `monoio` | 0.2.4, 2024-08-20 | 2026-10-15 (repository now `monoio-rs/monoio`) | "A thread-per-core Rust runtime with io_uring/epoll/kqueue"; tasks need not be `Send`; io_uring needs Linux 5.6 or later, with an epoll driver below that and kqueue on macOS; its own I/O traits (`AsyncReadRent`, `AsyncWriteRent`); README asks for Rust 1.75 | Commits continue, releases do not: the published crate is over two years old. Evaluate from the repository, and pin a revision if you depend on unreleased fixes |
| `glommio` | 0.9.0, 2024-03-25 | 2025-04-21 | Thread-per-core on io_uring, Linux only, kernel 5.8 or later; three rings per executor including a latency ring; task queues with shares and a latency requirement; direct I/O as a first-class file API | In maintenance at best: no release since March 2024, no commit since April 2025 |
| `compio` | 0.19.2, 2026-08-18 (0.20.0-beta.2, 2026-12-01) | 2026-12-07 | "A thread-per-core Rust runtime with IOCP/io_uring/polling", inspired by monoio; buffers by value; a `console` feature for tokio-console | The most active of the completion-based runtimes, and cross-platform. Pre-1.0, with no minimum Rust version policy: expect breaking releases |
| `rustix` (`io_uring` module) | 1.1.6 | active | The raw system calls and structures, no ring management | For those writing the ring handling themselves |

The skill pack's tokio-uring example uses a `#[tokio_uring::main]` attribute. The crate
(0.5.0) documents no such macro; the entry point is `tokio_uring::start(async { ... })`.

A multishot accept loop on the `io-uring` crate. It is the smallest program that shows the
ring discipline: push, submit, drain completions, re-arm when `more` is false.

```rust
// not compiled with the crate: io-uring is not on the Playground. Calls checked against
// io-uring 0.7.17 on docs.rs; compiled against a stub module with those signatures.
use io_uring::{IoUring, cqueue, opcode, types};
use std::io;
use std::net::TcpListener;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

const ACCEPT: u64 = 1;

fn arm_accept(ring: &mut IoUring, listener: &TcpListener) -> io::Result<()> {
    let entry = opcode::AcceptMulti::new(types::Fd(listener.as_raw_fd()))
        .build()
        .user_data(ACCEPT);
    // SAFETY: the entry refers to the listener's descriptor only, and the listener
    // outlives the ring in `main`. No buffer is handed to the kernel.
    unsafe { ring.submission().push(&entry) }.map_err(io::Error::other)
}

fn main() -> io::Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let mut ring = IoUring::new(256)?;
    arm_accept(&mut ring, &listener)?;

    loop {
        // One system call: submit what was pushed and wait for at least one completion.
        ring.submit_and_wait(1)?;

        let mut rearm = false;
        // Iterating takes the entries; dropping the queue hands the slots back to the kernel.
        for completion in ring.completion() {
            if completion.user_data() != ACCEPT {
                continue;
            }
            match completion.result() {
                descriptor if descriptor >= 0 => {
                    // SAFETY: a successful accept completion carries a new descriptor that
                    // nothing else owns. Owning it at once closes it on every path.
                    let connection = unsafe { OwnedFd::from_raw_fd(descriptor) };
                    // A server keeps `connection` in its table and submits a receive for it.
                    drop(connection);
                }
                // An error (a negative errno): count it. Whether the request is still
                // armed is told by the `more` flag below, as for a success.
                _negative_errno => {}
            }
            // A multishot request stays armed only while the kernel says so.
            if !cqueue::more(completion.flags()) {
                rearm = true;
            }
        }
        if rearm {
            arm_accept(&mut ring, &listener)?;
        }
    }
}
```

(The multishot accept loop in the skill pack leaves its loop without marking the last
completion as seen and never re-arms the request. With this crate, dropping the completion
queue marks what was iterated.)

The hard part of io_uring in Rust is not this loop; it is buffer ownership. A receive
submission holds a pointer that the kernel writes through later. The buffer must not move, be
freed or be reused until its completion has been read, including when the connection object
is dropped early. Own the buffers in a pool that outlives the ring, index them by
`user_data`, and release a buffer only when its completion (success, error or cancellation)
has arrived. That bookkeeping is what the runtimes above are for.

### smol and async-io, in outline

`smol` (2.0.2) re-exports a set of small crates: `async-executor` (1.14.1, the executor),
`async-io` (2.6.0, the reactor: `Async<T>` adapts a standard socket, `Timer` gives timers),
`polling` (3.12.0, the portable epoll, kqueue and IOCP wrapper). `async-io` starts a thread
named "async-io" that waits for events and wakes futures. The pieces can be used separately,
which makes them a reasonable base for a custom executor; the ecosystem of libraries is
Tokio's, reached through `async-compat`. `async-std` is discontinued: its README tells users
to move to smol.

## 5. When a synchronous busy-poll loop beats async

An async runtime exists to multiplex many mostly-idle connections onto few threads. A
market-data handler or an order gateway often has the opposite shape: a handful of sockets
that are always hot, and a budget measured in microseconds. For that shape every service of
the runtime is overhead:

| Step on the path of one packet | Blocking or async receive | Busy-poll loop |
|---|---|---|
| Thread is asleep when the packet arrives | Yes: interrupt, softirq, wake-up, scheduler, cold caches | No: the thread is already running the receive loop |
| System calls | `epoll_wait` and `recv` (async), or a `recv` that sleeps | `recv` calls that return at once, most of them empty |
| Scheduling between "data ready" and "your code runs" | Runtime queue, budget, other tasks' polls | None: the next line of the loop |
| Cost when idle | None | One core at 100 %, always |

The measurement below sends 2000 datagrams over loopback on a fixed schedule and records, for
each, the time from its scheduled send to its receipt, once with a blocking `recv` and once
with a non-blocking `recv` in a spin loop.

```rust
//! Blocking receive against a busy-poll receive, measured as a latency distribution
//! from the scheduled send time of each datagram (so a late sender is not hidden).
#![forbid(unsafe_code)]

use hdrhistogram::Histogram;
use std::io::{self, ErrorKind};
use std::net::UdpSocket;
use std::thread;
use std::time::{Duration, Instant};

const MESSAGES: u64 = 2_000;
const INTERVAL: Duration = Duration::from_micros(250);

#[derive(Clone, Copy, Debug)]
enum Wait {
    /// `recv` sleeps in the kernel until a datagram arrives.
    Block,
    /// A non-blocking `recv` in a loop: the thread never sleeps and uses a whole core.
    Spin,
}

/// When datagram `sequence` is due: `start + sequence * INTERVAL`, checked, because the
/// receiver computes it from a number that came off the network.
fn due_at(start: Instant, sequence: u64) -> io::Result<Instant> {
    u32::try_from(sequence)
        .ok()
        .and_then(|step| INTERVAL.checked_mul(step))
        .and_then(|offset| start.checked_add(offset))
        .ok_or_else(|| io::Error::other("sequence number out of range"))
}

/// Sends datagram `n` at `start + n * INTERVAL`, on schedule whatever the receiver does.
fn send_on_schedule(socket: &UdpSocket, start: Instant) -> io::Result<()> {
    for sequence in 0..MESSAGES {
        let due = due_at(start, sequence)?;
        // Spin to the deadline: `thread::sleep` is too coarse for a 250 microsecond schedule.
        while Instant::now() < due {
            std::hint::spin_loop();
        }
        socket.send(&sequence.to_be_bytes())?;
    }
    Ok(())
}

fn receive(socket: &UdpSocket, start: Instant, wait: Wait) -> io::Result<Histogram<u64>> {
    // 1 ns to 10 s at three significant digits. The size is fixed here: recording
    // never allocates, and a value above the range is clamped instead of rejected.
    let mut latency =
        Histogram::<u64>::new_with_bounds(1, 10_000_000_000, 3).expect("valid histogram bounds");
    socket.set_nonblocking(matches!(wait, Wait::Spin))?;
    let mut datagram = [0_u8; 8];
    let mut received = 0;
    while received < MESSAGES {
        match socket.recv(&mut datagram) {
            Ok(8) => {
                let arrived = Instant::now();
                let due = due_at(start, u64::from_be_bytes(datagram))?;
                let nanos = arrived.saturating_duration_since(due).as_nanos();
                latency.saturating_record(u64::try_from(nanos).unwrap_or(u64::MAX));
                received += 1;
            }
            Ok(_) => return Err(io::Error::other("unexpected datagram size")),
            Err(error) if error.kind() == ErrorKind::WouldBlock => std::hint::spin_loop(),
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(latency)
}

fn run(wait: Wait) -> io::Result<Histogram<u64>> {
    let receiver = UdpSocket::bind("127.0.0.1:0")?;
    let sender = UdpSocket::bind("127.0.0.1:0")?;
    sender.connect(receiver.local_addr()?)?;
    let start = Instant::now() + Duration::from_millis(20);
    let feed = thread::spawn(move || send_on_schedule(&sender, start));
    let latency = receive(&receiver, start, wait)?;
    feed.join().expect("the sender does not panic")?;
    Ok(latency)
}

fn main() -> io::Result<()> {
    println!("mode    p50      p99      p99.9    max   (nanoseconds)");
    for wait in [Wait::Block, Wait::Spin] {
        let latency = run(wait)?;
        assert_eq!(latency.len(), MESSAGES);
        println!(
            "{:<6} {:>8} {:>8} {:>8} {:>8}",
            format!("{wait:?}"),
            latency.value_at_quantile(0.50),
            latency.value_at_quantile(0.99),
            latency.value_at_quantile(0.999),
            latency.max(),
        );
    }
    Ok(())
}
```
```text
mode    p50      p99      p99.9    max   (nanoseconds)
Block      6783   235903   999423  1001983
Spin       3767     5627     6975    11735
```

That is one run of a release build on the Playground (2026-12-07, stable 1.100.1): a shared virtual machine with four
virtual CPUs, loopback, no isolation. It shows the method and the direction, not a number to
quote. The honest version of this experiment is on the target host with the threads pinned to
isolated cores, at the production message rate, for long enough to see p99.99 and the
maximum, and against the real NIC (`references/measuring-and-review.md`).

Rules for a busy-poll thread:

- **It owns a core.** A spinning thread that gets preempted has worse tails than a blocking
  one. Core isolation and interrupt placement are machine settings the administrator makes.
- **Call `std::hint::spin_loop()` in the empty branch.** It tells the processor that the
  thread is in a busy-wait loop, so that it can save power or favour the sibling
  hyper-thread (standard library documentation).
- **Bound the work per iteration** (one batch from each socket, then the timers), so that no
  input starves another.
- **No blocking call, no allocation, no lock that can sleep, no logging to a file** on the
  thread. Hand everything slow to another thread through a preallocated ring.
- **Monitor the loop itself**: iterations, empty polls, the longest iteration. CPU usage says
  nothing any more.
- **Kernel busy polling is a separate switch.** `SO_BUSY_POLL` makes a blocking receive poll
  the device queue for a number of microseconds before sleeping; `SO_PREFER_BUSY_POLL` and
  the NAPI settings go further (`references/sockets.md`).

Mixing the two worlds is normal: the hot sockets on pinned synchronous threads, and Tokio for
everything else (configuration, administration, slow clients, timers that may be late). The
border is a bounded queue in each direction. Sending from the hot thread into Tokio is
`try_send` on a bounded channel (never `blocking_send`); reading from Tokio on the hot thread
is `try_recv` once per loop iteration. Tokio's bounded `mpsc` allocates its blocks as it
fills (`references/tokio-runtime.md`, section 8), so a hot thread that must not allocate
hands off through a preallocated ring instead
(`.claude/skills/rust-lock-free-concurrency/references/queues.md`).

## Sources

- docs.rs: mio 1.2.5 (`Poll`, `Registry`, `event::Event`, `Interest`), io-uring 0.7.17
  (`IoUring`, `SubmissionQueue::push`, `squeue::PushError`, `Submitter`,
  `cqueue::CompletionQueue`, `cqueue::more`, `opcode::AcceptMulti`, `squeue::Entry`), monoio
  0.2.4, glommio 0.9.0, compio 0.19.2, tokio-uring 0.5.0, smol 2.0.2, async-io 2.6.0, rustix
  1.1.6, socket2 0.6.5.
- `moby/profiles` on GitHub: `seccomp/default.json` (default action `SCMP_ACT_ERRNO`, no
  io_uring entries), read 2026-12-07.
- Repositories (README and commit feed): monoio-rs/monoio, DataDog/glommio,
  compio-rs/compio, tokio-rs/tokio-uring, tokio-rs/io-uring, smol-rs/smol,
  async-rs/async-std.
- man7.org: `epoll(7)`, `epoll_ctl(2)`, `io_uring(7)`, `socket(7)`.
- docs.kernel.org: `admin-guide/sysctl/kernel` (`io_uring_disabled`, `io_uring_group`).
