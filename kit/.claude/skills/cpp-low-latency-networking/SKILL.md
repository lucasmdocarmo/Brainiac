---
name: cpp-low-latency-networking
description: Low-latency networking in C++ on Linux - event loops and non-blocking I/O (epoll level and edge triggered with correct accept and read loops, kqueue in outline, io_uring in depth through liburing with the kernel version of each feature and where io_uring is disabled), Boost.Asio and standalone Asio with executors, strands and C++20 coroutines, what coroutines allocate, Seastar, libuv and Folly in outline, and the state of std::execution and standard networking; socket options with exact names, levels and semantics (TCP_NODELAY, TCP_QUICKACK, TCP_CORK, SO_BUSY_POLL, SO_REUSEPORT, SO_RCVBUF, MSG_ZEROCOPY, SO_TIMESTAMPING, SO_INCOMING_CPU) and busy polling; UDP multicast market data (IGMP joins, recvmmsg, A/B feed arbitration, gap detection and recovery); kernel bypass described from each project's own documentation (DPDK, AF_XDP, Onload, ef_vi, TCPDirect, VMA, XLIO, RDMA, SR-IOV, vhost-user); NIC settings (coalescing, RSS, RPS, RFS, XPS, IRQ affinity, offloads, rings); wire protocols and codecs (FIX, FAST, SBE, ITCH, OUCH, CME MDP 3.0, Aeron, QuickFIX) with decoding that stays within the language rules; and how to measure wire-to-wire latency and count system calls. Use when designing, writing or reviewing a network hot path, a feed handler, an order gateway or a binary or FIX codec, when choosing between epoll, io_uring, a framework and kernel bypass, or when investigating network latency, drops or sequence gaps.
---

# Low-latency networking in C++

This skill is for the network side of a latency-critical program: how bytes get from the NIC to
the decoder and back, what each layer costs, and how to prove what a change did. Linux is the
platform; where another system is mentioned, it says so.

Every statement was checked on 2026-11-26 against primary sources: the Linux man pages, the kernel
documentation, the liburing 2.15 manual pages and headers, the Boost.Asio 1.92 documentation,
cppreference, each bypass project's own repository and documentation, and the published
specifications of the FIX Trading Community, Nasdaq and CME. Each reference file lists its sources.
Twelve example programs are complete, were compiled without warnings on GCC 16.2 and Clang 23.1
(`-Wall -Wextra -Wpedantic -Werror -O2`) and were run on Linux 7.0 through Compiler Explorer,
including sockets, multicast over loopback, epoll and io_uring. Eleven were run again under ASan
and UBSan (the liburing program was not; the Asio program on Clang only, because its GCC build with
sanitizers exceeds Compiler Explorer's time limit). No latency or speed-up figure is given without a source: network latency depends on the NIC,
the switch, the kernel and the traffic, so the skill gives the method to measure it.

Machine and NIC settings (sysctls, `ethtool`, interrupt affinity, huge pages, device binding,
seccomp profiles) are the administrator's to change. The skill describes them so that a service can
state what it depends on and check it at start-up.

Find the standard the target builds with first (`.claude/skills/cpp-standards/SKILL.md`). A tag
such as (C++23) means the feature does not exist below that standard.

## Reference files

| File | Read it for |
|---|---|
| `references/event-loops-epoll-io-uring.md` | epoll: level and edge triggered, `EPOLLEXCLUSIVE`, `EPOLLONESHOT`, the accept and read loops, a complete edge-triggered server; kqueue in outline; io_uring: the rings shown without the library, the feature table with kernel versions, a complete liburing server with multishot accept and receive and a provided buffer ring, zero-copy send, where io_uring is switched off |
| `references/asio-coroutines-frameworks.md` | Asio's model, threading layouts, strands, `co_spawn` and `awaitable` with a complete program, what allocates; C++20 coroutines as an I/O abstraction, frames, HALO and its limits, frames from a pool; Seastar; libuv and Folly; the status of `std::execution` and of standard networking |
| `references/socket-tuning.md` | every latency-related socket option with level, version and man-page semantics; Nagle and delayed acknowledgements; busy polling and busy-spin loops with their cost; `MSG_ZEROCOPY` with its notifications and when it loses; `SO_TIMESTAMPING` and hardware timestamps; buffers and drops |
| `references/udp-multicast-market-data.md` | joins (`IP_ADD_MEMBERSHIP`, source-specific), the `IP_MULTICAST_ALL` trap, `recvmmsg` and `sendmmsg`, A/B arbitration, gap detection and recovery, a complete receiver with gap detection, where datagrams are lost |
| `references/kernel-bypass.md` | what bypass removes and what it takes away; DPDK, XDP and AF_XDP with libxdp, Onload, ef_vi and TCPDirect, VMA and XLIO, RDMA and UCX, SR-IOV and vhost-user: versions, licences and honest limits on 2026-11-26 |
| `references/nic-and-host-tuning.md` | interrupt coalescing, RSS, flow rules, RPS, RFS, XPS, IRQ affinity, NUMA placement, GRO, LRO, TSO, ring sizes, interrupt deferral; what a service should check at start-up |
| `references/wire-protocols-and-codecs.md` | decoding bytes within the language rules with a complete fixed-layout decoder; FIX versions, tag=value, the session layer and a parser that does not allocate; FAST, SBE, Nasdaq ITCH and OUCH, CME MDP 3.0, Aeron, QuickFIX and commercial engines |
| `references/measuring-and-review.md` | naming the two points of a latency number, wire-to-wire measurement, percentiles under load, a latency recorder, counting system calls with `strace -c` and `perf trace`, the review checklist, common wrong conclusions |

Related kit content: allocation on the hot path in `.claude/skills/cpp-memory-allocators/SKILL.md`;
CPU isolation, interrupt placement, real-time scheduling and memory locking for the network thread
in `.claude/skills/cpp-os-kernel-tuning/SKILL.md`; `perf`, eBPF tools and latency histograms in
`.claude/skills/cpp-profiling-observability/SKILL.md`; cache, NUMA, kernel tuning and benchmarking
method in `.claude/skills/low-latency-hpc-engineering/SKILL.md`; the short architecture-level notes on
networking and event loops in
`.claude/skills/advanced-cpp-engineering/references/networking-kernel-bypass.md` and
`.claude/skills/advanced-cpp-engineering/references/event-driven-realtime.md`.

## 1. What costs time on a network path

| Cost | Where | How to see it |
|---|---|---|
| system calls (mode switches) | `epoll_wait`, `recv`, `send`, `epoll_ctl` per message | `perf trace -s -p <pid>`, `strace -c -f -p <pid>` on a test system |
| wake-up after blocking | interrupt, softirq, scheduler, cold caches | voluntary context switches; latency at low message rates |
| interrupt coalescing | the NIC waits before raising the interrupt | `ethtool -c`; bimodal latency |
| copies | NIC to kernel buffer to user buffer, and back | count the copies of each payload byte in the design |
| time queued in the socket buffer | reader slower than the burst | kernel receive stamp against read time |
| allocation, locks, logging on the I/O thread | per-message `new`, mutex, synchronous `write` | counting `operator new`; `futex` and `write` in `perf trace` |
| cross-core and cross-NUMA handling | interrupt on one core, thread on another | `/proc/interrupts`, the NIC's `numa_node`, thread affinity |
| parsing | text protocols, per-field strings | profile; allocation count |
| dispatch | virtual or type-erased handlers per message | profile; prefer a `switch` on the message type |

## 2. Decide in this order

1. **State the requirement between two named points** (wire-to-wire, or application receive to
   send), as percentiles at a stated load. Without that, no design can be judged.
2. **Measure the plain kernel path first**: non-blocking sockets, `TCP_NODELAY`, one thread per
   core, sensible buffers. Many requirements are met here.
3. **Remove what the application adds**: allocations, locks, logging, extra copies, extra system
   calls per message (drain loops, `recvmmsg`, one `send` per message).
4. **Then the wait**: blocking, or busy polling on a dedicated core. This is a cost decision
   (a core per spinning thread) as much as a technical one.
5. **Then the host**: flow steering, interrupt placement, coalescing, NUMA
   (`references/nic-and-host-tuning.md`). These are administrator changes; specify and verify them.
6. **Then the interface**: io_uring where batching pays and it is allowed; a transparent bypass
   library where the NIC has one; an explicit bypass API (ef_vi, AF_XDP, DPDK) for the few paths
   that still miss the requirement. Each step costs portability, tooling and operational skill.
7. **Prove each step** with the same measurement, and keep the measurement in the test suite.

| Situation | Starting point |
|---|---|
| general service, many connections, portability matters | Asio, one `io_context` per core |
| Linux service where system calls dominate the profile | io_uring with batching and multishot, one ring per core, probed at start-up |
| market-data receiver on the kernel stack | one non-blocking socket per feed, `recvmmsg`, busy-spin on an isolated core, receive timestamps |
| order gateway with a few critical TCP sessions | hand-written non-blocking loop, `TCP_NODELAY`, preallocated encode buffers; then the NIC vendor's bypass library |
| the kernel stack cannot meet the number | ef_vi or TCPDirect on Solarflare NICs, AF_XDP or DPDK elsewhere, with the costs in `references/kernel-bypass.md` |
| communication between your own processes | shared memory or Aeron; RDMA between machines on a fabric you control |

## 3. Rules

### Event loops

- **Non-blocking descriptors, always**, and `accept4` with `SOCK_NONBLOCK | SOCK_CLOEXEC`.
- **Edge-triggered means draining**: read and write until `EAGAIN`, accept until `EAGAIN`. Bound
  the work per connection per turn with a ready list so that one busy peer cannot starve the rest.
- **Register once.** No `epoll_ctl` per message; edge-triggered `EPOLLIN | EPOLLOUT` from the start.
- **Identify connections by slot or generation, not by descriptor number**: numbers are reused.
- **One loop per thread, one thread per core**, no shared state between loops; `SO_REUSEPORT`
  listeners or explicit hand-off at accept.
- **Nothing on the loop thread blocks**: no file I/O, no DNS, no mutex that another thread holds
  across work, no synchronous logging.

### io_uring

- **Probe before use.** It is disabled by `kernel.io_uring_disabled`, by Docker's default seccomp
  profile and on hardened platforms. Keep a fallback or fail with a clear message.
- **Batch**: queue SQEs during a loop turn and enter the kernel once with
  `io_uring_submit_and_wait`. One operation per `io_uring_enter` gains nothing over epoll.
- **One ring per thread** with `IORING_SETUP_SINGLE_ISSUER | IORING_SETUP_DEFER_TASKRUN`
  (Linux 6.1), multishot accept (5.19) and multishot receive (6.0) from a provided buffer ring (5.19).
- **Check `IORING_CQE_F_MORE` on every CQE** and re-arm a multishot request that ended.
- **A provided buffer is yours until you return it**; return it only after the last operation that
  uses it has completed.
- **Errors are `-cqe->res`**, never `errno`.
- **`SQPOLL` and zero-copy send are not defaults.** Each has a cost (a core; page pinning and a
  second completion) and needs a measurement.

### Asio and coroutines

- **Completion handlers run only in threads that call `run()`**; a single such thread needs no
  strand, a pool needs one strand per connection.
- **Use `as_tuple` (or an `error_code` overload) on the hot path** so that a closed connection is
  a value, not an exception.
- **A coroutine call allocates its frame** unless the promise supplies the memory or the compiler
  elides it, which it cannot do for a coroutine that outlives its caller. One long-lived coroutine
  per connection, not one per message.
- **Coroutine parameters by value** for anything that must live across a suspension.
- **`std::execution` is in the C++26 draft and in no released standard library** (2026-11-26);
  there is no standard networking. Do not design against either as if it existed.

### Sockets

- **`TCP_NODELAY` on request/response and order sessions; one `send` per message.**
- **`TCP_QUICKACK` is not sticky**: set it again after each receive if it is needed.
- **Check and read back every option.** `SO_RCVBUF` is doubled by the kernel and capped by
  `net.core.rmem_max`; `SO_BUSY_POLL` needs `CAP_NET_ADMIN` to raise.
- **`SO_REUSEPORT` on every socket before `bind`**, the first included.
- **`MSG_ZEROCOPY` needs `SO_ZEROCOPY`, a notification read from the error queue, and payloads of
  roughly 10 KB or more** (kernel documentation) to pay off. Stop using it on a socket whose
  notifications say the data was copied.
- **Busy polling takes a dedicated core** and is justified by a measured tail, not a median.
- **Hardware timestamps need NIC configuration and a synchronised clock** to mean anything.

### Multicast market data

- **Bind to the group and port, set `IP_MULTICAST_ALL` to 0, name the interface in the join.**
- **One socket per feed; arbitrate by sequence number**; hold packets that arrive ahead of a hole
  for a bounded time before declaring a gap.
- **Never use `recvmmsg`'s time-out argument** (it can block forever); use non-blocking sockets.
- **Count everything**: duplicates, holes filled by the other feed, gaps, recoveries, drops per
  layer. A gap marks state stale until recovery completes.
- **Check sequence numbers before applying a message**, and every length before reading.

### Codecs

- **Bytes from the wire are not objects.** `std::memcpy` or `std::bit_cast` (C++20) into a value,
  then `std::byteswap` (C++23) according to `std::endian`. No `reinterpret_cast` to a message type.
- **Describe a fixed layout as a struct of byte arrays with `static_assert`s** on size, alignment
  and offsets; convert per field.
- **Prices and quantities stay scaled integers.**
- **Parse text with `std::from_chars` on `std::string_view`s**; format with `std::to_chars` into a
  preallocated buffer.
- **Generate SBE codecs from the venue's schema in the build**; never hard-code a header or a
  template layout.
- **Fuzz every decoder** with ASan and UBSan.

### Kernel bypass

- **It removes the kernel's tools along with the kernel's cost.** Plan the diagnostics first.
- **Transparent libraries first (Onload, VMA, XLIO), explicit APIs second (ef_vi, TCPDirect,
  AF_XDP, DPDK).**
- **Verify at start-up that the critical sockets are actually accelerated**, and refuse to run
  degraded rather than fall back silently.
- **Check the project's state and licence today**: these products change owners, names and terms
  (`references/kernel-bypass.md` has the state on 2026-11-26).

## 4. Common mistakes

| Mistake | What goes wrong | Correct form |
|---|---|---|
| `EPOLLET` with a single `read` per event | the connection stalls with data in the socket | read until `EAGAIN` |
| one `accept` per event | queued connections wait | accept until `EAGAIN`; handle `EMFILE` |
| `epoll_ctl(EPOLL_CTL_MOD)` per message | a second system call per message | register `EPOLLIN | EPOLLOUT | EPOLLET` once |
| assuming io_uring works in the container | `EPERM` at start-up in production | probe; fallback or clear failure |
| recycling a provided buffer before its send completes | the kernel overwrites data in flight | recycle on the send's completion |
| a coroutine per message on the hot path | an allocation per message | a long-lived coroutine with a loop, or pooled frames |
| exceptions for end of stream | throws on a normal event | `as_tuple` / `error_code` |
| `setsockopt(fd, SOL_SOCKET, TCP_NODELAY, ...)` | wrong level | `IPPROTO_TCP` |
| header and body in two `send` calls | two packets with `TCP_NODELAY` | one buffer or `writev` |
| setting `SO_RCVBUF` and not reading it back | silently capped at `rmem_max` | `getsockopt`, log both values |
| `MSG_ZEROCOPY` for small messages, or without reading notifications | slower than copying; `ENOBUFS` later | plain `send`; or the full protocol of `references/socket-tuning.md` |
| multicast socket bound to `INADDR_ANY` with default `IP_MULTICAST_ALL` | other groups' datagrams arrive | bind to the group; `IP_MULTICAST_ALL` 0 |
| a gap declared the moment one feed is ahead | recovery storms | hold, wait for the other feed, bound the wait |
| `reinterpret_cast<const Msg*>(buffer)` | undefined behaviour, misalignment, wrong byte order | `memcpy` into a wire struct, convert per field |
| trusting a length or count from the wire | out-of-bounds read | check against the bytes received |
| `<bpf/xsk.h>` in new AF_XDP code | removed with libbpf 1.0 | libxdp, `<xdp/xsk.h>` |
| "latency" measured from `recv` to `send` only | the receive and transmit paths are missing | wire-to-wire or kernel timestamps |
| a load generator that waits for each reply | stalls are under-counted | send on a schedule, measure from the intended time |
| benchmarking over loopback | no NIC, driver or interrupts | the target NIC and switch |

## 5. Proof to keep

| Claim | Evidence |
|---|---|
| system calls per message are N | `perf trace -s` (or `strace -c` on a test system) over a counted number of messages |
| the path does not allocate | a counting `operator new` test over decode and encode |
| the decoder is safe on bad input | a fuzz target under ASan and UBSan; length checks in review |
| no data is lost unnoticed | per-feed duplicate, hole and gap counters; drop counters per layer; an injected-loss test |
| options took effect | requested and applied values logged at start-up |
| the latency requirement is met | percentiles to p99.99 and the maximum between named points, at the real rate and in bursts, environment recorded, compared with the previous build |
| the thread is where it should be | affinity, NIC NUMA node and interrupt placement logged; zero involuntary context switches over the window |

## 6. Trade-offs to state

- **Busy polling and bypass buy latency with cores, power and operability.** A design that spins
  on four cores to save microseconds must say that the microseconds are worth it.
- **io_uring buys fewer system calls with a larger attack surface** and with deployment limits.
- **Edge-triggered loops, multishot requests and provided buffers are easy to get subtly wrong**;
  each needs tests for the partial-read, buffer-exhaustion and re-arm paths.
- **Hand-written codecs are fast and are attack surface.** Generated codecs (SBE) cost a build
  step and remove a class of errors.
- **Frameworks (Asio, Seastar) trade control for maintained code.** On the few paths with a
  microsecond budget, the framework is usually not on the path; everywhere else it should be.
- **Everything here is Linux-specific** except Asio, libuv, the coroutine material and the codecs.

## Related skills

- `.claude/skills/cpp-memory-allocators/SKILL.md`: pools, arenas, huge pages and NUMA placement for
  buffers.
- `.claude/skills/cpp-os-kernel-tuning/SKILL.md`: isolating the network thread's CPU, moving
  interrupts, real-time policy, memory locking, containers and orchestrators.
- `.claude/skills/cpp-profiling-observability/SKILL.md`: `perf`, eBPF tools, flame graphs, latency
  histograms and telemetry that a hot path can afford.
- `.claude/skills/low-latency-hpc-engineering/SKILL.md`: cache and CPU mechanics, kernel tuning,
  benchmarking method.
- `.claude/skills/advanced-cpp-engineering/SKILL.md`: system-level architecture notes on networking
  and event loops.
- `.claude/skills/cpp-standards/SKILL.md`: which standard and compiler has a feature.
- `.claude/skills/cpp-testing/SKILL.md`: sanitizer builds, fuzzing and test structure.
