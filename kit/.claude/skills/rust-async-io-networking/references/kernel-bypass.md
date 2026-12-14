# Kernel bypass from Rust: AF_XDP, DPDK, RDMA, user-space stacks, and how mature each is

What exists in Rust for taking the kernel's network stack off the path, stated with the
maturity each crate actually has. Checked on 2026-11-27 against the crates.io API (versions,
dates, licences), each repository's README and commit feed, docs.rs, the kernel's
`networking/af_xdp` document and the DPDK release notes; versions and last commits
re-checked on 2026-12-07. **Nothing in this file was compiled
or run**: none of these crates is on the Rust Playground, and all need specific hardware,
kernel features or privileges. Every statement about a crate is what its own documentation
says, or a date from its registry entry.

No latency or throughput figure is quoted. The number that matters is the one measured on
the target NIC, kernel and traffic (`references/measuring-and-review.md`).

## 1. What bypass removes, and what it takes away

The kernel path for a received packet is: interrupt, softirq and protocol processing, a copy
into the socket buffer, a wake-up, a system call and a copy to user memory. Bypass moves some
or all of that into the application's own polling thread.

Every form of it costs:

- **A core per polling thread at 100 %**, and usually pinned memory or huge pages.
- **The kernel's tools stop seeing the traffic**: packet capture, firewall rules, socket
  statistics. The bypass stack's own diagnostics become part of operations.
- **A second network stack to qualify**, with its own behaviour under loss and its own bugs.
  For exchange connectivity that means certifying with it.
- **Coupling to NIC, driver and kernel versions.**
- **Privileges and machine configuration** (device binding, huge pages, capabilities, BPF
  programs) that belong to the administrator.
- **In Rust, a layer of `unsafe` FFI or shared-memory rings** between your code and the
  device, written by a small number of maintainers. Read it before relying on it.

Order of consideration: tune the kernel path and measure (`references/sockets.md`); then a
transparent acceleration library if the NIC vendor has one (section 6); then an explicit
bypass API for the few sockets that carry the critical traffic.

## 2. AF_XDP

XDP runs an eBPF program in the driver's receive path. AF_XDP is a socket family that
receives the frames such a program redirects, in user space, while the NIC stays under its
kernel driver. From the kernel documentation:

- **UMEM**: a memory area the application registers, divided into equal frames.
- **Four rings.** Per UMEM, FILL (the application gives the kernel frames to receive into)
  and COMPLETION (the kernel returns frames it has finished sending). Per socket, RX and TX.
  All are single-producer, single-consumer.
- **A socket is bound to one device and one queue id.** An XDP program must redirect that
  queue's frames to the socket through an `XSKMAP`; without the program and the map entry no
  traffic arrives. Steering the wanted flow to that queue is NIC configuration.
- **Copy and zero copy.** "When you bind to a socket, the kernel will first try to use
  zero-copy"; if the driver does not support it, the socket falls back to copy mode.
  `XDP_ZEROCOPY` forces zero copy or fails; `XDP_COPY` forces copying. (The skill pack
  consulted here calls copy mode the default; the kernel document says otherwise.)
- **`XDP_USE_NEED_WAKEUP`**: the kernel sets a flag on the ring when it needs a system call
  to continue; when the flag is clear no call is needed.
- AF_XDP gives raw Ethernet frames. Parsing Ethernet, IP and UDP, answering ARP and joining
  multicast groups are the application's work, unless a normal kernel socket does the join.

The helper functions for these rings moved from libbpf (`<bpf/xsk.h>`, removed in libbpf
1.0) to **libxdp**; material that names the old header is out of date.

| Crate | Latest release | Last commit | What it is | Maturity |
|---|---|---|---|---|
| `xsk-rs` | 0.11.0, 2026-08-28 (MIT) | 2026-09-08 | "A Rust interface for Linux AF_XDP sockets using libxdp" (it depends on `libxdp-sys`; the docs.rs front page still says libbpf). `Umem`, `Socket`, the four queues, frame descriptors | Maintained by one author, pre-1.0, about 38 000 downloads in 90 days. Its documentation is frank: "There is a fair amount of unsafe involved when using this library", with two rules the type system does not enforce: do not reuse a frame submitted to the fill or TX queue until it comes back, and never mix frame descriptors of different UMEMs. Its examples run over a veth pair, which its README says is not indicative of performance |
| `xdpilone` | 1.3.0, 2026-04-30 (EUPL-1.2) | 2026-04-30 | "Rust idiomatic bindings for the AF_XDP socket interface" with no libbpf or libxdp dependency: UMEM, sockets, ring mappings | About 22 000 downloads in 90 days. It does not load the XDP program or fill the map: "Please use another library for bpf and netlink interaction". Check the licence against your distribution model |
| `aya` | 0.16.0, 2026-10-28 (MIT or Apache-2.0), MSRV 1.98; `aya-ebpf` 0.3.0 | 2026-12-07 | An eBPF library "built from the ground up purely in Rust", without libbpf or bcc. The XDP program is written in Rust with `aya-ebpf` (`maps::XskMap`, redirecting to an AF_XDP socket with the `XDP_REDIRECT` action) and loaded from user space with `aya` (`programs::Xdp`, `maps::XskMap::set`) | Actively developed, pre-1.0. Building the eBPF side needs a nightly toolchain with `rust-src` and `bpf-linker`, per the Aya book; that is a build-system decision for the repository |
| `libbpf-rs` | 0.27.2, 2026-09-25 (LGPL-2.1-only or BSD-2-Clause) | 2026-12-07 | Rust bindings to libbpf, for loading a program written in C | Maintained under the libbpf organisation |
| `afxdp` | 0.4.0, 2021-03-14 | 2022-04-13 | An earlier AF_XDP wrapper | No release since 2021: treat as abandoned |

A realistic AF_XDP receiver in Rust today is: an XDP program (in C with libbpf-rs, or in
Rust with Aya) that redirects one UDP flow's queue to the socket; `xsk-rs` or `xdpilone` for
the rings; your own Ethernet, IP and UDP parsing, for which the zero-copy techniques of
`references/protocols-and-codecs.md` apply; and a kernel socket that performs the multicast
join. It suits receive-heavy UDP work on NICs without a vendor library. The fill ring must
never run empty, or the NIC has nowhere to put frames.

## 3. DPDK

DPDK is a C framework of poll-mode drivers and libraries; an application takes over a whole
port and brings or writes its own protocol stack.

There is no maintained Rust binding to recommend:

| Crate or repository | State on 2026-12-07 |
|---|---|
| `capsule` | 0.1.5, released 2021-03-11; last commit 2022-07 |
| `dpdk-sys` | 0.1.5, released 2018-08-12 |
| `dpdk` | 0.0.1, released 2017-06-01 |
| `dpdk-rs` | A placeholder: the only version is 0.0.0 (2024-09-17), registered from the Demikernel project's repository |
| `codilime/rust-dpdk` (not on crates.io under that name) | Last commit 2023-11 |
| `ANLAB-KAIST/rust-dpdk` (not on crates.io under that name) | Last commit 2025-02 |

The DPDK release notes for 25.03 to 26.11 were searched for "Rust" and do not mention a Rust
API. The master guideline's line "caps/dpdk-rs" joins two unrelated things: `caps` (0.5.6) is
a crate for Linux capabilities, and `dpdk-rs` is the placeholder above.

What remains is generating bindings to the installed DPDK with `bindgen` and writing the safe
layer yourself. That is a real project. bindgen does not generate bindings for inline
functions (its FAQ), and DPDK's burst receive and transmit calls are `static` functions
defined in its headers (`rte_ethdev.h`), so they need a C shim: hand-written, or generated by
bindgen's `Builder::wrap_static_fns` (0.73) as a C file of non-static wrappers to compile into
the program. Either way each burst call becomes an out-of-line call where a C program would
have it inlined; the bindgen FAQ itself warns that such functions "tend to be hot". Measure
that call on the hot path, or write the polling loop itself in C. The bindings are tied to
one DPDK version, and every mbuf is a manually managed object.
Choose it when the system is already DPDK-based. For a new Rust service that needs raw
frames, AF_XDP has the better-supported path.

## 4. RDMA

RDMA moves data between the memory of two hosts with the transport implemented in the
adapter (InfiniBand, RoCE or iWARP), through the verbs API of `rdma-core`. Queue pairs have a
transport type: RC (reliable connected), UC (unreliable connected) and UD (unreliable
datagram). One-sided operations (RDMA read and write) name remote memory by address and key
and involve no code on the remote host, which is their strength and their hazard: the remote
side cannot validate the access, so who may touch which bytes has to be designed.

| Crate | Latest release | Last commit | What its documentation says | Maturity |
|---|---|---|---|---|
| `ibverbs` (repository `jonhoo/rust-ibverbs`) | 0.9.2, 2025-03-08 | 2026-12-02 | "A safe Rust API for RDMA over InfiniBand and RoCE, wrapping libibverbs"; posting work requests is `unsafe` with a documented contract; raw handles are available for what the safe API does not cover; can be tried without RDMA hardware over SoftRoCE | The longest-lived of the bindings; the repository is ahead of the last release |
| `sideway` | 0.4.3, 2026-06-04 (MPL-2.0) | 2026-11-29 | A wrapper over the newer verbs API (`ibv_wr_*`, `ibv_start_poll`) built on `rdma-mummy-sys`; the traditional `ibv_post_send` and `ibv_poll_cq` are wrapped "but no performance guarantee will be provided" | Active, pre-1.0 |
| `rdma-sys` | 0.3.0, 2023-02-01 | 2023-02-01 | Raw bindings to rdma-core | No release since 2023 |
| `async-rdma` | 0.5.0, 2023-02-01 | 2023-11-21 | An async layer over RDMA | No release since 2023; 15 downloads in 90 days |
| `ibverbs-rs` | 0.4.1, 2026-03-26 | 2026-06-13 | "Safe, ergonomic Rust bindings for the InfiniBand libibverbs API" | A different, new project from the one the name suggests: 83 downloads in total. The master guideline's "ibverbs-rs" most likely means the `ibverbs` crate above |

For latency: register memory once at start-up, poll the completion queue on a dedicated core
and keep receive queues stocked. RDMA fits traffic between machines you own on a fabric you
control. (The skill pack describes UC as suited to "multicast-like" use; multicast in the
verbs API belongs to UD queue pairs: `ibv_attach_mcast(3)`.) The operations each transport
type supports are listed in `ibv_post_send(3)`; read it before a design depends on one.

## 5. User-space protocol code: smoltcp and pnet

**`smoltcp`** (0.14.0, 2026-08-17, licence 0BSD, MSRV 1.91; last commit 2026-11-24) is a
TCP/IP stack as a library, written for bare-metal systems: it "does not need heap allocation
at all". It provides raw, ICMP, UDP and TCP sockets over a device trait you implement, plus
ready-made raw-socket and TUN/TAP devices on Linux. Its README lists what is implemented and
what is not, which is the page to read before choosing it: IGMPv1 and IGMPv2 are supported
(a default of four multicast groups per interface, configurable at build time); TCP window
scaling, Nagle, delayed acknowledgements and optional CUBIC or Reno congestion control are
there; selective acknowledgements and TCP timestamps are not; IPv4 options are ignored. It is the natural stack to put on top of AF_XDP or DPDK frames when you
need TCP and control of every allocation. It is not a drop-in for the kernel's TCP at an
exchange: qualify its behaviour under loss against the venue.

**`pnet`** (0.35.0, 2024-05-30; last commit 2026-05-01) provides packet types for
constructing and parsing headers, a transport-layer API and a data-link API that sends and
receives frames through the operating system's raw-socket facilities. It is a tool for
packet crafting, capture and tests. It goes through the kernel: it is not a bypass, and its
release cadence is slow.

## 6. Vendor acceleration libraries with a Rust program

OpenOnload (AMD Solarflare) and libvma and XLIO (NVIDIA) are preloaded libraries that
intercept the C library's socket calls. A Rust program that uses `std::net`, socket2, mio or
Tokio makes those calls through the C library, so the same preloading applies when the binary is
linked dynamically against glibc (the usual `*-linux-gnu` build). Two
things to check rather than assume:

- **A statically linked binary has no dynamic symbols to intercept.** The musl targets are
  typically linked statically by default (the Reference, "Linkage").
- **Whether a given socket is actually accelerated** is shown only by the library's own
  statistics tool. An unaccelerated socket still works, through the kernel, and is slower.

The lower-level APIs (ef_vi, TCPDirect, the XLIO extra API) are C headers. On crates.io
(2026-12-07): `onload` (0.3.0, 2025-03-26, repository `HFQR/onload`, last commit the same
day) has one module, `binding`, of generated declarations for ef_vi (`ef_driver_open`,
`ef_eventq_wait`, `ef_vi_transmit` and the rest) with no safe layer; `vma_extra` (0.1.0, 2023-12-21) binds
libvma's extra header; nothing was found for TCPDirect or XLIO. Either way the calls are
`unsafe`, and a safe layer of your own has to encode the vendor's threading rules in the
types (a handle that is not `Send`, for example).

## 7. Before adopting any of these

- Is the kernel path measured with socket and NIC tuning applied? What is the gap to the
  requirement, and where is it?
- Does the production NIC, driver and kernel support the technique?
- Who maintains the Rust crate in between, how recent is its last release, and has someone
  on the team read its `unsafe`?
- Can the team capture packets and diagnose a dropped session without the kernel's tools?
- What happens when the bypass is missing or misconfigured: a silent fall back to the slow
  path, or a refusal to start? Prefer the refusal.
- Are the licences acceptable for how the software is distributed (EUPL, MPL and LGPL appear
  above; the vendor libraries have GPL parts)?

## Sources

- crates.io API (versions, release dates, licences, download counts) for every crate named.
- Repositories, README and commit feed: DouglasGray/xsk-rs, aya-rs/aya, capsule-rs/capsule,
  codilime/rust-dpdk, ANLAB-KAIST/rust-dpdk, jonhoo/rust-ibverbs, RDMA-Rust/sideway,
  datenlord/async-rdma, smoltcp-rs/smoltcp, libpnet/libpnet.
- docs.rs: xsk-rs 0.11.0, xdpilone 1.3.0, aya 0.16.0 (`programs::xdp::Xdp`,
  `maps::xdp::XskMap`), aya-ebpf 0.3.0 (`maps::xdp::XskMap`), libbpf-rs 0.27.2,
  ibverbs 0.9.2, sideway 0.4.3, smoltcp 0.14.0, pnet 0.35.0.
- docs.kernel.org: `networking/af_xdp`. doc.dpdk.org: release notes 25.03 to 26.11.
- aya-rs.dev/book ("Development Environment"); rust-lang.github.io/rust-bindgen (FAQ);
  docs.rs bindgen 0.73.2 (`Builder::wrap_static_fns`);
  the Rust Reference, "Linkage" (static and dynamic C runtimes); xdp-tools,
  `lib/libxdp/README.org`.
- rdma-core: `ibv_post_send(3)`, `ibv_attach_mcast(3)`, `rdma_cm(7)`.
