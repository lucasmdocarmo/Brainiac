# Log: cpp-low-latency-networking (new skill)

Written 2026-11-26. Files: `kit/.claude/skills/cpp-low-latency-networking/SKILL.md`, `NOTICE.md` and
eight files under `references/`. This log records how the content was checked, the sources fetched per
file, what was compiled and run and where, what was not, the errors found in the inputs, and what was
left out because it could not be confirmed.

## 1. How it was checked

- Pages were fetched with `curl` and read as text: man7.org (man-pages), docs.kernel.org, the liburing
  repository at tag `liburing-2.15` (manual pages and headers), boost.org (Boost.Asio 1.92),
  think-async.com, en.cppreference.com, doc.dpdk.org and core.dpdk.org, seastar.io, docs.libuv.org,
  fixtrading.org, nasdaqtrader.com (PDF specifications converted with `pdftotext`), onixs.biz,
  raw files and release data of the GitHub repositories named below, security.googleblog.com and
  docs.docker.com.
- Two things were read through a fetch tool that returns a summary rather than the raw page, because the
  site needs a browser: CME's client documentation pages for MDP 3.0. What is stated from them is limited
  to what the summaries quoted (packet header fields and types, "CME SBE version 1.0 little-endian",
  the order packet header, message size, message header, message; recovery through
  `LastMsgSeqNumProcessed`). Field offsets and template IDs are deliberately not given.
- Examples were compiled and run through the Compiler Explorer API: GCC 16.2 (`g162`) and Clang 23.1
  (`clang2310`, libstdc++), flags `-std=c++20` or `-std=c++23` as tagged, `-Wall -Wextra -Wpedantic
  -Werror -pthread -O2`. The execution environment reported Linux 7.0.0 (kernel) with 6.8 user-space
  headers. A probe showed that it allows sockets, binding to loopback, epoll, `io_uring_setup`,
  multicast joins on `lo`, `SO_ZEROCOPY` and `SO_BUSY_POLL`, so the networking examples really ran.
- The published code blocks were extracted from the finished markdown files and compiled and run again,
  so what is in the kit is what was tested.
- Compiler Explorer's library list (217 entries on 2026-11-26) has Boost up to 1.92.0, libuv, Seastar,
  libbpf, stdexec and cppcoro, and no liburing, standalone Asio, DPDK, libxdp, rdma-core, Folly,
  QuickFIX, SBE or Aeron. `__has_include` confirmed: no `<liburing.h>`, `<asio.hpp>`,
  `<infiniband/verbs.h>`, `<xdp/xsk.h>`, `<rte_eal.h>`, `<uv.h>` in the default environment.

## 2. Examples: 12 programs

| File | Program | Standard | GCC 16.2 | Clang 23.1 | ASan + UBSan (both compilers, `-fno-sanitize-recover=all`) |
|---|---|---|---|---|---|
| event-loops-epoll-io-uring.md | edge-triggered epoll echo server with client | C++20 | compiled, ran, 200 of 200 echoes | same | passed |
| event-loops-epoll-io-uring.md | io_uring through raw system calls | C++20 | compiled, ran (two completions, send before receive) | same | passed |
| event-loops-epoll-io-uring.md | liburing server: multishot accept and receive, provided buffer ring | C++20 | compiled against the liburing 2.15 headers; built with the liburing 2.15 sources and ran, 200 of 200 echoes | same | not run under sanitizers |
| asio-coroutines-frameworks.md | Boost.Asio coroutine echo server and client | C++20 | compiled with `-Wno-mismatched-new-delete` (see section 5), ran | compiled, ran | Clang passed; the GCC build with sanitizers exceeded Compiler Explorer's time limit twice |
| asio-coroutines-frameworks.md | coroutine frame allocations, heap and pool | C++20 | compiled, ran: 8 and 0 allocations | same | passed |
| socket-tuning.md | socket options with read-back | C++20 | compiled, ran: `SO_RCVBUF` 262144 read back 524288, `rmem_max` 4194304 | same | passed |
| socket-tuning.md | `MSG_ZEROCOPY` with error-queue notification | C++20 | compiled, ran: notification 0..0, "copied" (loopback) | same | passed |
| socket-tuning.md | `SO_TIMESTAMPING` receive stamps | C++20 | compiled, ran: five software stamps | same | passed |
| udp-multicast-market-data.md | MoldUDP64 receiver, two feeds, arbitration, gap detection | C++23 | compiled, ran: 16 datagrams, 18 messages in order, 7 duplicates, 1 gap of 2 | same | passed |
| wire-protocols-and-codecs.md | ITCH Add Order decoder, wire structs | C++23 | compiled, ran; `static_assert`s on layout and byte order | same | passed |
| wire-protocols-and-codecs.md | FIX tag=value parser | C++20 | compiled, ran: 0 allocations, need-more and bad-checksum paths | same | passed |
| measuring-and-review.md | UDP echo latency recorder with histogram | C++20 | compiled, ran: 5000 samples | same | passed |

How the liburing program was built: Compiler Explorer's CMake mode accepts several files. The request
contained the example, the liburing 2.15 headers and sources (`setup.c`, `queue.c`, `register.c`,
`syscall.c`, `version.c` and their internal headers) fetched from the tagged repository, and the two
files that liburing's `configure` normally generates, written by hand for a current system
(`io_uring_version.h` with 2 and 15; `compat.h` including `<linux/time_types.h>`, `<linux/openat2.h>`,
`<linux/futex.h>`). The library was compiled with `-D_GNU_SOURCE -DLIBURING_INTERNAL` and linked to
the example, which then ran on both compilers. The example itself was compiled with the full warning
set. liburing's sources are not part of the kit.

Additional runs that are not published:

- environment probes (headers present, system calls allowed, `__cpp_lib_senders` undefined on GCC 16.2
  with libstdc++ and on Clang 23.1 with libc++ under `-std=c++26`, `__cpp_lib_byteswap` 202110);
- a three-line program confirming that GCC 16.2 and Clang 23.1 report `-Waddress-of-packed-member` when
  the address of a packed member is taken;
- the first version of the multicast test, in which the source-specific join received nothing until
  the sender was bound to the source address: this confirmed that `IP_ADD_SOURCE_MEMBERSHIP` filters.

Not compiled:

- anything using DPDK, libxdp, ef_vi, TCPDirect, VMA, XLIO, libibverbs, UCX, Seastar, libuv, Folly,
  QuickFIX, the SBE tool or Aeron. `kernel-bypass.md` and the framework sections contain no code; the
  API names in them were checked against the headers and manual pages listed in section 3;
- kqueue (FreeBSD and macOS): described from the FreeBSD manual page only;
- shell commands (`ethtool`, `strace`, `perf`, sysctls, sysfs writes) were not executed; options were
  checked against the manual pages. They change machine state or need privileges and are presented as
  the administrator's commands.

## 3. Sources fetched, per file

Each reference file ends with its own list. Summary:

- **event-loops-epoll-io-uring.md**: `epoll(7)`, `epoll_ctl(2)`, `epoll_wait(2)`, `accept(2)`,
  `send(2)`, `recv(2)`; FreeBSD `kqueue(2)`; liburing 2.15 `io_uring(7)`, `io_uring_setup(2)`,
  `io_uring_enter(2)`, `io_uring_register(2)`, eleven `(3)` pages, `liburing.h`,
  `liburing/io_uring.h`, release list; kernel `admin-guide/sysctl/kernel`, `networking/iou-zcrx`,
  `networking/napi`; Docker's seccomp documentation and default profile; Google Security Blog (June 2023).
- **asio-coroutines-frameworks.md**: Boost.Asio 1.92 overview and reference pages; think-async.com;
  Asio tags on GitHub; cppreference (coroutines, execution, C++26 compiler support, experimental
  features); seastar.io and the Seastar README and tutorial; libuv design document and releases; Folly
  README and `folly/io/async/README.md`; the kit's own `cpp-standards/references/cpp26.md`.
- **socket-tuning.md**: `tcp(7)`, `socket(7)`, `udp(7)`, `ip(7)`, `cmsg(3)`; kernel `networking/napi`,
  `networking/msg_zerocopy`, `networking/timestamping`, `admin-guide/sysctl/net`, `networking/ip-sysctl`.
- **udp-multicast-market-data.md**: `ip(7)` and the per-option `(2const)` pages, `recvmmsg(2)`,
  `sendmmsg(2)`; kernel `networking/ip-sysctl`; Nasdaq MoldUDP64 1.00.
- **kernel-bypass.md**: DPDK download page, roadmap, programmer's guide, Linux guide, stable-release
  policy, AF_XDP PMD; kernel `networking/af_xdp`, `PCI/pci-iov-howto`; xdp-tools and libxdp README;
  Onload README, licence file and `ef_vi.h`; TCPDirect README, licence and `zf_reactor.h`; libvma and
  libxlio READMEs and licences; rdma-core README, `COPYING.md`, `ibv_post_send(3)`, `ibv_reg_mr(3)`,
  `rdma_cm(7)`; UCX README; GitHub repository and release data for each.
- **nic-and-host-tuning.md**: kernel `networking/scaling`, `networking/napi`,
  `networking/segmentation-offloads`, `core-api/irq/irq-affinity`, `admin-guide/sysctl/net`,
  `Documentation/ABI/testing/sysfs-bus-pci`; `ethtool(8)`.
- **wire-protocols-and-codecs.md**: fixtrading.org (FIX Protocol, Technical Standards, FAST, legacy
  specifications); the FIX SBE specification repository (1.0 RC4, 1.0 standard, 2.0 RC1 and RC3); the
  SBE implementation's README and XML primer; FIX 4.4 and FIXT 1.1 field and message definitions in the
  OnixS FIX dictionary (tags 8, 9, 10, 34, 35, 43, 52, 95, 96, 108, 141, 1128, 1137; messages 2 and 4);
  QuickFIX README, licence, `Message.h`, `Message.cpp`, `FieldMap.h`; QuickFAST sources; Nasdaq
  TotalView-ITCH 5.0, OUCH 5.0 (October 2025), MoldUDP64, SoupBinTCP; CME pages as described in
  section 1; Aeron README and documentation; onixs.biz.
- **measuring-and-review.md**: `strace(1)`, `perf-trace(1)`, `perf-stat(1)`, `proc_pid_status(5)`;
  kernel `networking/timestamping`.

Versions and licences recorded on 2026-11-26 (GitHub repository and release data unless noted):
liburing 2.15 (2026-06-29); Asio 1.38.2 stable and 1.39.0 development (think-async.com), Boost 1.92.0;
libuv 1.53.0 (MIT); Folly v2026.11.23.00 (Apache-2.0); Seastar (Apache-2.0, no releases); DPDK 26.11.0
LTS released 2026-11-26, 25.11.4, 24.11.8, 23.11.8 (download page and roadmap); xdp-tools 1.6.3;
Onload tags to v9.0.2 (GPL-2.0 with BSD-2-Clause parts); TCPDirect (MIT); libvma 9.8.84 and libxlio
3.71.2 (GPL-2.0-only or BSD-2-Clause); rdma-core v66.0 (GPL-2.0 or BSD/MIT); UCX v1.23.0; QuickFIX
1.16.0 (QuickFIX Software License); SBE implementation 1.42.1 and Aeron 1.54.3 (Apache-2.0).

## 4. Errors found in the inputs

Skill pack (`low-level-dev-skills`):

| Where | What it says | What the primary source says |
|---|---|---|
| `async-io/io-uring`, security section | `kernel.io_uring_disabled`: "0=enabled, 1=disabled, 2=allow registered" | kernel sysctl documentation: 0 all processes may create rings; 1 only `CAP_SYS_ADMIN` or members of `io_uring_group`; 2 disabled for all |
| `async-io/io-uring`, multishot accept loop | on a CQE without `IORING_CQE_F_MORE` it breaks out before `io_uring_cqe_seen`, and the comment "re-arm" has no code | the CQE must be consumed and the request submitted again (`io_uring_prep_accept(3)`) |
| `async-io/io-uring`, zero-copy send | "wait for `IORING_CQE_F_MORE` clear"; "falls back to copy mode if unavailable" | the second CQE is identified by `IORING_CQE_F_NOTIF`; an unsupported protocol fails with `-EOPNOTSUPP` (`io_uring_prep_send_zc(3)`, `io_uring_enter(2)`) |
| `async-io/af-xdp` | includes `<bpf/xsk.h>` and says "modern libbpf includes xsk API" | the helpers were removed from libbpf at 1.0 and live in libxdp, `<xdp/xsk.h>` (libxdp README) |
| `async-io/af-xdp`, mode table | copy mode is "(default)" | the kernel tries zero copy first and falls back to copying (`networking/af_xdp`) |
| `async-io/af-xdp`, set-up function | takes `ifindex` and then passes the literal `"eth0"`; the fill function always writes frame addresses `0..n` regardless of which frames are free | code defects; the kit's text describes ownership of frames through the four rings instead |
| `async-io/dpdk`, port set-up | uses `dev_info` without obtaining it; the fragment does not compile as written | not carried over; the kit has no DPDK code |
| `hpc/rdma-verbs`, transport table | UC described as "Multicast-like" | UC is unreliable connected; `ibv_post_send(3)` lists send and RDMA write for it, RDMA read and atomics only for RC |
| `qemu/protocol-analysis` | named as an input for wire protocols | it covers I2C, SPI and UART capture; nothing applicable |

Books:

| Book | What it says | Finding |
|---|---|---|
| Learning Boost C++ Libraries (2015), chapter 11 | uses `io_service`, `io_service::work`, `strand.wrap` and stackful `spawn` with `yield_context` throughout | superseded names: the current interface is `io_context`, work guards, `bind_executor` and `make_strand`, and C++20 `co_spawn` with `awaitable` (Boost.Asio 1.92 documentation). Dated, not wrong for its time |
| the same, on strands | "The dispatch member of strand blocks until the handler is dispatched" | Asio reference, `strand::dispatch`: the function is executed inside the call if the strand is not otherwise busy; otherwise it is queued. Nothing blocks |
| C++ Low Latency (Spuler, 2025), core pinning | pinning a thread to a core is described as giving it "higher priority" and "guaranteed CPU availability" | affinity restricts where a thread may run; it neither raises priority nor keeps other threads off the core. That needs isolation and scheduling policy (`event-driven-realtime.md` in the kit) |
| the same, networking | lists kernel bypass, TCPDirect, Onload and RDMA as headings | no technical content to verify; nothing carried over |
| Introduction to C++ for Financial Engineers (2006); C++ High Performance (2018) | named as inputs | neither has networking, protocol or coroutine content relevant to this skill |

## 5. Findings made while testing

- **GCC 16.2 at `-O2` reports `-Wmismatched-new-delete` for a Boost.Asio 1.92 `awaitable` coroutine**
  (frame from `std::aligned_alloc` in `boost/asio/detail/memory.hpp`, released through the promise's
  `operator delete`). Not reported at `-O0` or by Clang 23.1. The skill states this and the flag used.
- **The SBE specification repository is inconsistent about the message header.** On 2026-11-26 the
  `v1-0-STANDARD/doc/03MessageStructure.md` file on the master branch shows a 12-octet header with
  `numGroups` and `numVarDataFields`, like the 2.0 release candidates, while `v1-0-RC4` shows the
  8-octet header that the reference implementation's documentation also uses. The skill says so and
  tells the reader to take the header from the venue's schema.
- **fixtrading.org was reorganised.** The addresses `standards/tagvalue-online/` and
  `standards/fix-session-layer-online/` that search engines still return give "page not found"; the
  current entry points are `standards/fix-protocol/` and `standards/technical-standards/`. The
  tagvalue (ISO 3531-1) and session-layer (ISO 3531-2) texts are downloads that could not be fetched.
- **Kernel documentation, `networking/msg_zerocopy`**: the parsing snippet tests
  `cm->cmsg_level != SOL_IP && cm->cmsg_type != IP_RECVERR`, which rejects only when both differ. The
  example in the skill uses the correct test (either differs).
- **Compiler Explorer measurements are not performance data.** Two runs of the latency recorder on its
  shared machines gave p99 values of 24.6 and 393 microseconds; the file says the program shows a
  method only.

## 6. Left out because it could not be confirmed from a fetched primary source

Nothing in the skill is marked "unconfirmed". The following were removed or not written instead:

- the kernel version that introduced `MSG_ZEROCOPY` and the one that introduced
  `kernel.io_uring_disabled` (the fetched pages give none);
- kernel versions for `SO_PREFER_BUSY_POLL`, `SO_BUSY_POLL_BUDGET` and the `EPIOCSPARAMS` ioctl (the
  NAPI document says "recent kernels");
- Asio's concurrency-hint optimisations beyond the reference's one-sentence description of the argument;
- FAST's encoding details beyond the terms that appear in the QuickFAST sources (the specification is a
  gated download);
- the FIX tagvalue rules for repeating groups beyond the NumInGroup data-type definition; BodyLength and
  CheckSum are from the FIX 4.4 field definitions (as reproduced in the OnixS dictionary) and QuickFIX's
  source;
- CME MDP 3.0 details beyond the packet header and the recovery rule (see section 1);
- names of specific kernel counters for UDP receive-buffer drops, and any latency or throughput figure
  for any stack, NIC or library;
- libuv's use of io_uring, and Folly's io_uring back end, which the fetched documents do not describe.

## 7. Consistency with existing kit content

`advanced-cpp-engineering/references/networking-kernel-bypass.md` and `event-driven-realtime.md` were
read and not edited. No contradiction was found. Two points where this skill is more specific:

- the existing text describes `net.core.busy_poll` as the time-out for `poll` and `select`; the kernel's
  NAPI document adds that the same sysctl makes epoll-based applications busy poll, and that a
  per-epoll ioctl exists. Both statements are true;
- the kernel's scaling document recommends, for low latency, as many receive queues as CPUs; the
  existing text gives no number.

## 8. For the coordinator

- `THIRD-PARTY-NOTICES.md` needs no entry: nothing was imported. The skill's `NOTICE.md` names the
  books and the skill pack and states that liburing 2.15 and Boost 1.92 were used for testing only.
- Root files to update: the skill list in `README.md` and `docs/roadmap.md`, `CHANGELOG.md`, and the
  version in `braniac-cpp.json` and `plugin.json`.
- `bash eng/check-kit.sh` passed after the last change (13 skills). No exception to the check is needed.
- The examples replace the global `operator new` in two programs (allocation counters) and use
  `reinterpret_cast` only for `sockaddr` pointers and for the integer address fields of io_uring's ABI,
  each with a comment giving the reason.

## Final revision (2026-11-30)

Second, independent read of every file of the skill, start to end, with the riskiest claims fetched
again today (kernel tree at tag v7.3 from raw.githubusercontent.com, man7.org, the liburing 2.15 tag,
RFC 8085, GitHub release data). No merge-conflict markers, separator lines or repeated paragraphs
were found; the only repeated text is the small helpers (`require`, `close_fd`, the blocking test
client) that each self-contained program carries.

### Changes

| File | Was | Is now | Source |
|---|---|---|---|
| `udp-multicast-market-data.md`, receiver | when the hold window was full, `hold()` called `on_timeout()`, which gave up on everything up to the highest sequence seen, including the messages of the packet being held; that packet was then dropped as a duplicate and a false gap reported | `give_up_before(limit)`: the full-window path gives up only on the holes in front of the packet, then delivers it in order; `on_timeout()` is `give_up_before(highest_seen_)` | defect found by reading; an unpublished harness (window of 2, packets 2, 3, 4 with packet 1 lost, plus a late duplicate) gave delivered 4, duplicates 2, gaps 2 (a false gap at 7..8) with the old code and delivered 6, duplicates 1, one gap of 2 at 1 with the new code, on GCC 16.2 (ASan+UBSan) and Clang 23.1 |
| same, section 1 | "UDP delivers each datagram at most once" | UDP guarantees neither delivery, order nor uniqueness; a datagram may arrive more than once | RFC 8085, section 3.3 ("UDP also does not protect against datagram duplication") |
| same, section 2 | rp_filter: multicast that arrives on the wire but not in the socket "is very often this" | "Check it early when ..." | frequency claim without a source |
| same, section 5 | a datagram in the capture and absent from the application "was dropped at the socket or by the application" | dropped after the packet-socket tap: by the IP or UDP layer (reverse-path filter, firewall, no bound socket), in the socket buffer, or by the application | the file's own table lists the reverse-path filter, which acts after the tap |
| `event-loops-epoll-io-uring.md`, liburing program | "liburing 2.3 or later" | "liburing 2.4 or later (`io_uring_setup_buf_ring`)" | liburing `CHANGELOG` at 2.15 ("liburing-2.4 release ... Add io_uring_free_buf_ring() and io_uring_setup_buf_ring()"); `liburing.h` at tag 2.3 has no `io_uring_setup_buf_ring`, at 2.4 it has |
| same | `EPIOCSPARAMS` without a version | Linux 6.9 | `ioctl_eventpoll(2)` HISTORY (Linux 6.9, glibc 2.40); `include/uapi/linux/eventpoll.h` at v6.8 (absent) and v6.9 (present) |
| `socket-tuning.md`, section 3 | `EPIOCSPARAMS` "on recent kernels"; `SO_PREFER_BUSY_POLL`, `SO_BUSY_POLL_BUDGET` without version | Linux 6.9 and glibc 2.40; Linux 5.11 | as above; `include/uapi/asm-generic/socket.h` at v5.10 (absent) and v5.11 (present) |
| same, section 3 | (missing) | one bullet on IRQ suspension (`irq-suspend-timeout`, Linux 6.13): interrupts stay suspended while `epoll_wait` keeps returning events, the timeout restarts them if the application stalls | `networking/napi.rst` at v7.3; absent at v6.12, present at v6.13 |
| same, section 3; `nic-and-host-tuning.md` introduction | isolation and kernel tuning pointed to `advanced-cpp-engineering/references/event-driven-realtime.md` | `.claude/skills/cpp-os-kernel-tuning/` (`linux-cpu-isolation.md`, `SKILL.md`), which now exists | kit layout |
| same, `SO_TIMESTAMPING` program | comment "vDSO call, no kernel entry" | "normally the vDSO, no kernel entry (TSC clock source)" | vdso(7); the clock-source caveat stated in `measuring-and-review.md` and in `cpp-profiling-observability` |
| `measuring-and-review.md` | `steady_clock` comment "clock_gettime through the vDSO, no kernel entry"; HdrHistogram "the usual tool" | "normally ... in the vDSO"; "the reference implementation", with the path of the compiled HdrHistogram example in `cpp-profiling-observability`; isolation and clock rows point to the two skills that now exist | as above |
| `nic-and-host-tuning.md` | "Cheap checks that have caught real incidents"; RSS sends a flow "to a random queue" | "Cheap checks"; "to whichever queue the RSS hash selects" | anecdote without a source; `networking/scaling.rst` (the hash indexes the indirection table) |
| `kernel-bypass.md` | "ef_vi is the usual choice for ..." | "ef_vi fits ..." | frequency claim without a source |
| `wire-protocols-and-codecs.md` | "the compiler builds a jump table" | "the compiler can turn a dense `switch` into a jump table (check the assembly)" | not guaranteed by any compiler documentation |
| `asio-coroutines-frameworks.md`, Sources | github.com/facebook/folly | github.com/meta/folly (the old address redirects; latest snapshot v2026.11.30.00) | GitHub API, 2026-11-30 |
| every program with a `close` | `::close(fd)` results ignored (26 calls in 8 programs), `std::fclose` result ignored, `io_uring_free_buf_ring` result ignored | `close_fd(fd)`, a helper that reports a failed `close` with `perror` (close(2): the descriptor is released anyway and must not be retried); the `fclose` of a read-only stream discarded explicitly with the reason; `io_uring_free_buf_ring` checked | `.claude/rules/error-handling.md`; coordinator's note on ignored return values |
| `SKILL.md` | related content without `cpp-os-kernel-tuning` and `cpp-profiling-observability`; "Related skills" by bare name | both added; every skill named by its path | REVISE.md item 6 |

### Re-verified and found correct

Against today's fetches: every `io_uring` feature version in the table (5.1 to 6.15) and the
`kernel.io_uring_disabled` values (`admin-guide/sysctl/kernel.rst` at v7.3); the `SO_*` options,
levels, versions, doubling and minimums (`socket(7)`: `SO_BUSY_POLL` 3.11 and `CAP_NET_ADMIN` to
increase, "only ... a network device that supports this option", `SO_INCOMING_CPU` get 3.19 set 4.4,
`SO_RXQ_OVFL` 2.6.33, `SO_TIMESTAMPNS` 2.6.22 and mutually exclusive with `SO_TIMESTAMP`, minimum
doubled 256 and 2048, `*FORCE` 2.6.14); the NAPI document's quotes ("before the device interrupt
fires", "production uses of NAPI busy polling are not well known", same NAPI ID for epoll, the
pledge lapsing after `gro_flush_timeout`); `busy_read`/`busy_poll` recommendations and
`netdev_tstamp_prequeue` (`sysctl/net.rst`); `MSG_ZEROCOPY` protocols (TCP, UDP, VSOCK), "around
10 KB", `ENOBUFS` causes, deferred copy for looped packets, packet sockets and tun
(`msg_zerocopy.rst`); the scaling document's quotes (queues per CPU, RPS "probably redundant",
irqbalance overriding manual settings, accelerated RFS needing ntuple); release versions and dates
of xdp-tools 1.6.3, rdma-core 66.0, UCX 1.23.0, Aeron 1.54.3, SBE 1.42.1, QuickFIX 1.16.0, libvma
9.8.84, libxlio 3.71.2, libuv 1.53.0, liburing 2.15 (GitHub release data). Everything else was read
against the sources the first log lists and found consistent with `FACTS.md`
(`kernel.io_uring_disabled`, `<bpf/xsk.h>` removed in libbpf 1.0, zero copy tried first, RDMA UC,
DPDK 26.11.0 LTS).

### Compiled on 2026-11-30

| Program | GCC 16.2 | Clang 23.1 | MSVC 19.51 | Sanitizers |
|---|---|---|---|---|
| epoll echo server (changed) | run, 200/200 | run, 200/200 | | ASan+UBSan (GCC) clean |
| io_uring without liburing (changed) | run | run | | ASan+UBSan (GCC) clean |
| liburing server (changed) | built with the liburing 2.15 sources (Compiler Explorer CMake mode, the first pass's script), run, 200/200 | same | | |
| Asio coroutine echo (sample) | run, 200/200 (`-Wno-mismatched-new-delete`), Boost 1.92 | run, 200/200 | | |
| coroutine frame pool (sample) | run, 8 and 0 | run | | |
| socket options, `MSG_ZEROCOPY`, `SO_TIMESTAMPING` (changed) | run | run | | ASan+UBSan (GCC) clean |
| multicast receiver (changed) | run, the published self-test unchanged (18 in order, 7 duplicates, gap of 2 at 17) | run | | ASan+UBSan on both clean |
| window-full harness (not published) | run under ASan+UBSan | run | | |
| ITCH decoder, FIX parser (sample) | run | run (libc++ for the ITCH one) | compiled and run | |
| latency recorder (changed) | run | run | | ASan+UBSan (GCC) clean |

All with `-Wall -Wextra -Wpedantic -Werror -pthread -O2` (MSVC `/W4 /WX /permissive- /EHsc`).

### Not settled, for the coordinator

- `cpp-lock-free-concurrency/references/libraries.md` still cites github.com/facebook/folly, which now
  redirects to github.com/meta/folly (not an error; outside this skill's files).
