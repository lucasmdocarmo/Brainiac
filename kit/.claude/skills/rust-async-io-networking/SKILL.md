---
name: rust-async-io-networking
description: Async internals, I/O event loops and low-latency networking in Rust - Future, Poll, Waker, Pin and structural pinning, the state machines the compiler builds and how large they are, cancellation safety, Send across await points, async closures and async functions in traits, with a complete hand-written executor and futures; Tokio in depth (multi-thread and current-thread schedulers, the LIFO slot, the cooperative budget, spawn_blocking, select! pitfalls, bounded channels and back-pressure, graceful shutdown, builder knobs, runtime metrics, tokio-console); epoll with mio, thread-per-core designs, io_uring and the state of monoio, glommio, compio, tokio-uring and the io-uring crate, and when a synchronous busy-poll loop is the better tool; socket options with socket2, rustix, nix and libc (TCP_NODELAY, TCP_QUICKACK, SO_BUSY_POLL, SO_REUSEPORT, buffers, MSG_ZEROCOPY, timestamps), recvmmsg, UDP multicast with A/B feed arbitration and gap detection; kernel bypass from Rust with honest maturity statements (AF_XDP with xsk-rs and aya, DPDK, RDMA, smoltcp, pnet); zero-copy decoding with zerocopy, bytemuck, nom and winnow, a non-allocating FIX parser, SBE, Aeron and ITCH; what in hyper, axum and tonic affects latency; counting system calls, HDR histograms and coordinated omission, and a review checklist. Use when designing, writing, tuning or reviewing async or network code in Rust, when choosing a runtime, an event loop or a socket option, when decoding a wire protocol, or when a networked path shows latency, jitter, drops or stalls.
---

# Rust async I/O and networking

How a Rust service should wait for the network, hand work between tasks and threads, and turn
bytes into messages when latency matters: what the language and the runtime do underneath,
what each choice costs on a hot path, and how to measure it. Depth is in the files under
`references/`; this page is the map and the rules.

Facts were checked on 2026-11-27 against primary documentation for Rust 1.100.0 (edition
2024), Tokio 1.54.1 and the crate versions named in each file, and revised on 2026-12-07.
Every Rust example except one is a complete program that was built and run on the Rust
Playground (stable 1.100.0, and again with 1.100.1) and is clean under Clippy 0.1.100; the
exception (io_uring, whose crate the Playground lacks) was compiled against a stub of the
crate's documented signatures, and the shell commands say that they were not run.
Kernel-bypass crates could not be compiled at all; that file reports what their
documentation and registry entries say.

Before acting: the repo's own runtime, crates and `rust-version` win
(`.claude/brainiac/BRAINIAC.md`). Changing a runtime, an event loop or a socket option for
speed is a performance change and needs the measurement `.claude/rules/rust/performance.md` asks
for. `unsafe` around system calls needs a `// SAFETY:` comment and a test that runs the real
call (foundation 1 of `.claude/brainiac/rust.md`). Sysctls, CPU isolation, NIC settings and
tracing a process are the machine owner's actions: describe the requirement, the user
applies it.

## Which file to read

| Question | File |
|---|---|
| What does `poll` promise? How do I write a future, a waker, an executor? What is structural pinning? How big is my future? What makes a future `Send` or cancel-safe? Async closures, async functions in traits, `dyn` | `references/async-internals.md` |
| How does Tokio schedule? What is the budget? What may block? `select!` in a loop, bounded channels, shutdown, builder settings, metrics, tokio-console | `references/tokio-runtime.md` |
| A hand-written epoll loop with mio; thread-per-core; io_uring and which Rust runtime for it is alive; busy polling against async | `references/thread-per-core-and-io-uring.md` |
| Which socket option, at which level, through which crate? `recvmmsg`, `MSG_ZEROCOPY`, kernel busy polling, receive timestamps | `references/sockets.md` |
| Joining a multicast group correctly; merging A and B feeds; when a hole is a gap | `references/multicast-market-data.md` |
| AF_XDP, DPDK, RDMA, a user-space TCP stack, vendor acceleration libraries: what exists in Rust and how mature it is | `references/kernel-bypass.md` |
| Decoding a fixed-layout message, framing a stream, parsing FIX without allocating; FIX engines, SBE, Aeron, ITCH | `references/protocols-and-codecs.md` |
| hyper, axum, tonic: the settings that change latency | `references/http-and-grpc.md` |
| Counting system calls, recording latency, coordinated omission, the review checklists | `references/measuring-and-review.md` |

Related skills: allocation on these paths is
`.claude/skills/rust-memory-allocators/SKILL.md`; queues, atomics and locks between threads
are `.claude/skills/rust-lock-free-concurrency/SKILL.md`. Everyday async with Tokio is
`.claude/skills/rust-idioms/references/async.md`; the two-page version of the mechanism is
`.claude/skills/advanced-rust-engineering/references/async-and-runtimes.md`, and tail-latency
method is `.claude/skills/advanced-rust-engineering/references/low-latency-and-tail.md`.

## What costs time on an async or network path

- **A system call**: the mode switch and the kernel work behind it. A readiness loop makes at
  least two per receive when it has to wait (`epoll_wait`, then `read`).
- **A wake-up**: when the thread sleeps, a packet costs an interrupt, a softirq, a scheduler
  decision and a return to cold caches. It is the largest single item on a quiet path, and it
  shows only in the tail.
- **A hand-off between tasks or threads**: a queue operation, an atomic, often a wake-up of
  another worker, and a move of the data to another core's cache.
- **Scheduling delay inside the runtime**: the remaining polls of the tasks in front, one slow
  poll included. Tokio checks for I/O events every 61 task polls when it is busy.
- **Allocation**: one per spawned task, one per boxed future, plus whatever the message
  handling does.
- **Copies and parsing**: socket buffer to user buffer, then every `to_vec`, `String` and
  owned struct after it.

The design goal that follows for the critical path: one thread that owns its sockets and
state, a bounded number of system calls per message, no sleep while the market is open, no
allocation, and bounded queues at the edges.

## Choosing the mechanism

Work down this list and stop at the first that fits.

1. **Tokio multi-thread runtime** for services with many connections, uneven load and a
   latency budget in milliseconds. The ecosystem is here.
2. **Tokio current-thread runtime per core, pinned, with `SO_REUSEPORT`**, when load is even
   and cross-core movement shows in the measurements. Same crates, no work stealing.
3. **A hand-written readiness loop on mio** when the set of sockets is small and fixed and
   you want every system call accounted for.
4. **A synchronous busy-poll loop on a dedicated core** for the few sockets whose latency is
   the product: market data in, orders out. Everything slow goes to another thread through a
   preallocated ring.
5. **io_uring** when system calls per operation are the measured bottleneck and the
   production kernel and security policy allow it. Prefer the `io-uring` crate or `compio`;
   `tokio-uring` and `glommio` have had no release since 2024.
6. **Kernel bypass** when the tuned kernel path is measured and still too slow, the NIC
   supports it, and the team can operate it. The Rust crates in between are young; read them.

## Rules

**Futures and tasks**

- **A future that returns `Pending` has stored the current waker**, replaced on every poll,
  with the readiness check and the store under one lock or one atomic protocol.
- **`poll` returns quickly.** No blocking call, no long loop without a yield.
- **Keep large values out of futures**: a local alive across an `.await` is stored in the
  future; a future passed by value through a generic `async fn` is stored twice (rustc 1.100).
  Measure with `size_of_val`.
- **Cancellation is a drop at an `.await`.** Take from shared state and deliver in the same
  poll, or keep progress outside the future. Only destructors run on cancellation.
- **No lock guard across an `.await`**; scope it in a block.
- **Static dispatch on hot paths.** `impl Trait` and generics; `dyn` futures and
  `async-trait` allocate per call. Say `+ Send` in a trait whose futures will be spawned.
- **Prefer `pin-project-lite` to a hand-written projection.**

**Tokio**

- **Decide the runtime's sizes in the program**: worker threads, blocking-pool limit, channel
  capacities.
- **Nothing blocks a worker**: blocking calls go to `spawn_blocking` (bounded by you) or a
  dedicated thread; long computation yields or leaves the runtime.
- **The budget only counts Tokio resources.** Add `consume_budget` or `yield_now` to compute
  loops.
- **Every queue is bounded, and "full" has a decided answer**: wait, or drop and count.
- **In a `select!` loop, only cancel-safe futures as branches**; `biased` with the shutdown
  branch first; work that must finish goes in a handler or its own task.
- **Shutdown has stages and a deadline**: stop accepting, drain, abort, report.
- **Timers are millisecond tools.**
- **Export runtime metrics**; a diagnostic build with tokio-console is not a production
  build.

**Event loops and threads**

- **Edge-triggered readiness means draining until `WouldBlock`.**
- **A busy-poll thread owns its core**, calls `spin_loop` when idle, bounds its work per
  iteration, and never blocks, allocates or logs to a file.
- **Completion-based I/O takes buffers by value.** A buffer given to the kernel stays valid
  and untouched until its completion is read.
- **Pin the thread before building what it will use.**
- **Probe for io_uring and for each operation at start-up**, and know what
  `kernel.io_uring_disabled` is in production.

**Sockets**

- **Set `TCP_NODELAY` on every latency-relevant TCP connection, and write each message with
  one call.**
- **Check every `setsockopt` and read the value back.**
- **Options that must precede `bind` are set with `socket2`** before binding: `SO_REUSEPORT`,
  buffer sizes, the multicast bind.
- **Size UDP receive buffers for bursts and count drops** (`SO_RXQ_OVFL`).
- **`recvmmsg` with a non-blocking socket; never its time-out argument.**
- **`MSG_ZEROCOPY` only for large writes**, with the completion read before the buffer is
  reused.
- **Multicast: name the interface, bind to the group, clear `IP_MULTICAST_ALL`.**

**Protocols**

- **Check the length once; never index with a value from the wire.**
- **Byte order is in the field type; no pointer casts from bytes to structs.**
- **Frame from a buffer the connection owns; "incomplete" is not an error.**
- **Borrow from the receive buffer; integers for prices; a `match` on the message type.**
- **Sequence check before decode; a gap is state the rest of the system can see.**
- **Never report a packet in hand as lost**: a full hold store ends the gap at the lowest
  sequence number held or just received, and a malformed packet is dropped whole before it
  advances anything.

**Evidence**

- **System calls and context switches per message**, measured and recorded.
- **Latency as p50, p99, p99.9, p99.99 and maximum**, at the production rate, from a
  generator that sends on schedule, with the machine and build described.
- **A crate's maturity is a dated fact**: version, release date, last commit. Re-check it
  when the dependency is proposed.

## How to see it

The user runs these; each is explained in the file named.

| Question | Tool | File |
|---|---|---|
| How large is this future? | `size_of_val`; Clippy `large_futures` | `references/async-internals.md` |
| Which poll is slow? Who starves whom? | A poll timer; a watchdog task; Tokio's poll-time histogram; tokio-console | `references/tokio-runtime.md` |
| How busy are the workers, how deep the queues? | `Handle::metrics()`, tokio-metrics | `references/tokio-runtime.md` |
| How many system calls per message, and which? | `strace -c -f`, `perf trace -s` | `references/measuring-and-review.md` |
| Does the thread sleep or migrate? | `perf stat -e context-switches,cpu-migrations` | `references/measuring-and-review.md` |
| Did the kernel apply the option? | `getsockopt` after every `setsockopt` | `references/sockets.md` |
| How long did data wait in the socket buffer? Were datagrams dropped? | `SO_TIMESTAMPNS`, `SO_RXQ_OVFL` | `references/sockets.md` |
| What is the tail, really? | An HDR histogram fed by an open-loop generator | `references/measuring-and-review.md` |

## What this costs

- **A dedicated, spinning core per hot thread**: power, capacity, and a machine that must be
  configured for it.
- **Two worlds in one program**: synchronous hot threads and an async runtime, with bounded
  queues between them, are more to understand than either alone.
- **Hand-written loops and codecs are yours to maintain and to test** against split reads,
  corrupt input and slow peers.
- **`unsafe` at the system-call boundary** that Miri cannot execute; it is reviewed by hand
  and tested against the real kernel.
- **Young dependencies** for io_uring and kernel bypass, whose maturity can change within a
  year in either direction.
- **Portability**: most of the networking material is Linux only.
