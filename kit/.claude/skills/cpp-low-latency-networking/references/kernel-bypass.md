# Kernel bypass: DPDK, AF_XDP, Onload and ef_vi, TCPDirect, VMA and XLIO, RDMA, SR-IOV and vhost-user

Checked on 2026-11-26 against each project's own documentation and repository: doc.dpdk.org and
core.dpdk.org, the kernel's `networking/af_xdp`, the xdp-tools repository (libxdp),
github.com/Xilinx-CNS/onload and /tcpdirect, github.com/Mellanox/libvma and /libxlio,
github.com/linux-rdma/rdma-core, github.com/openucx/ucx. This file contains no compiled code:
none of these libraries is available on Compiler Explorer, and each needs specific hardware or
privileges to run. API names were checked against the headers and manual pages named in the text.

No latency or throughput figure is quoted. Vendors publish numbers for their own hardware and
test set-ups; the only number that matters is the one measured on the target machine, NIC, switch
and traffic (`references/measuring-and-review.md`).

## 1. What "bypass" removes, and what it takes away

The kernel path for a received packet is: interrupt, softirq and protocol processing, a copy into
the socket buffer, a wake-up, a system call and a copy to user memory. Bypass techniques move some
or all of that into the application's own thread, which polls the NIC.

What every bypass costs:

- **A core per polling thread, at 100%**, and usually huge pages and pinned memory.
- **The kernel's tools stop seeing the traffic.** `tcpdump`, `iptables`/`nftables`, `ss`, socket
  statistics and most monitoring do not apply to packets the kernel never handles. Each stack has
  its own diagnostics, and they must be part of the operations plan.
- **A second network stack to qualify.** A user-space TCP has its own behaviour for loss,
  retransmission, congestion and corner cases. For exchange connectivity that means certifying
  with the bypass stack, not with the kernel's.
- **Hardware and driver coupling.** Each technique works with particular NICs, driver and kernel
  versions; an upgrade of any of them is a change to qualify.
- **Privileges and system configuration** (device binding, huge page reservation, capabilities,
  kernel modules) that belong to the administrator.

Order of consideration: tune the kernel path first (`references/socket-tuning.md`,
`references/nic-and-host-tuning.md`) and measure; then a transparent acceleration library if the
NIC has one; then an explicit bypass API for the few sockets that carry the critical traffic.

| Technique | Keeps the sockets API | Stack | NIC |
|---|---|---|---|
| Onload | yes (preloaded library) | Onload's user-space TCP/UDP | AMD Solarflare natively; others through AF_XDP (community quality) |
| VMA, XLIO | yes (preloaded library) | the library's user-space stack | NVIDIA ConnectX |
| ef_vi | no | none: raw Ethernet frames | AMD Solarflare |
| TCPDirect | no (its own `zf_` API) | a reduced TCP/UDP | AMD Solarflare, with Onload |
| AF_XDP | no (rings and UMEM) | none: raw frames | any driver with XDP; zero copy needs driver support |
| DPDK | no | none: raw frames (bring or write a stack) | many, through poll-mode drivers |
| RDMA | no (verbs) | transport in the NIC | InfiniBand, RoCE or iWARP adapters |

## 2. DPDK

The Data Plane Development Kit is a set of libraries and poll-mode drivers for packet processing
in user space (BSD-3-Clause for most of the code; a Linux Foundation project).

- **Versions.** Releases are named year.month. Each November release is a long-term-support (LTS)
  release, maintained for three years with at least three updates a year. On 2026-11-26 the
  download page lists 26.11.0, released that day, as the latest release and latest LTS; the
  maintained LTS branches before it are 25.11 (25.11.4, to December 2028) and 24.11 (24.11.8, to
  December 2027); 23.11 ends in December 2026. Kernel 5.4 or later is required for 26.11.
- **EAL (Environment Abstraction Layer).** `rte_eal_init(argc, argv)` consumes the EAL arguments,
  maps huge-page memory, starts one thread per configured core ("lcore") with its affinity set,
  and probes the devices. It supports multi-process as well as multi-threaded deployment.
- **Huge pages** are required for the packet-buffer pools. Reserving them
  (`/sys/kernel/mm/hugepages/hugepages-2048kB/nr_hugepages`, per NUMA node under
  `/sys/devices/system/node/`, or `hugepages=` on the kernel command line; 1 GiB pages
  usually have to be reserved at boot) is an administrator's action.
- **Device binding.** Most NICs are taken away from their kernel driver and bound to `vfio-pci`
  (recommended in all cases; it relies on the IOMMU; a no-IOMMU mode exists and is unsafe) with
  `dpdk-devbind.py`. The interface then disappears from the kernel. **Bifurcated drivers** (the
  NVIDIA mlx5 poll-mode driver is the documented example) are different: the kernel driver stays
  in control, the NIC splits the traffic in hardware, and kernel tools keep working on the port.
- **Poll-mode drivers (PMDs)** work "without asynchronous, interrupt-based signaling":
  `rte_eth_rx_burst` and `rte_eth_tx_burst` move arrays of packets per call. The burst API exists
  to spread per-call cost over several packets; a latency-sensitive design uses small bursts and
  sends at once. By default the PMD functions are lock-free and not safe for concurrent use of
  one queue: one queue, one thread.
- **mbufs and mempools.** An `rte_mbuf` is the packet buffer plus metadata, taken from a
  preallocated `rte_mempool` created at start-up (`rte_pktmbuf_pool_create`). Packet data starts
  `RTE_PKTMBUF_HEADROOM` bytes into the buffer. Every mbuf received must be freed or
  transmitted; an exhausted pool shows up as receive drops.
- **Models.** Run-to-completion (one core receives, processes and transmits) or pipeline (stages
  on different cores connected by `rte_ring`). Run-to-completion has fewer hand-offs and is the
  starting point for latency.
- **There is no TCP/IP stack in DPDK.** An application that needs TCP brings one (Seastar's native
  stack is one open-source example) or speaks a UDP protocol it implements itself. ARP, IGMP for
  multicast joins and ICMP also become the application's job, or are left to the kernel through a
  bifurcated driver.
- DPDK also has an **AF_XDP PMD**, which runs DPDK applications over AF_XDP sockets (kernel 4.18
  or later; zero copy and need-wakeup from 5.4).

Use DPDK when the application owns the whole port and processes frames itself: market-data capture,
a feed handler with its own UDP decode, packet forwarding. It is a heavy dependency for a program
that mainly needs a few fast TCP sessions.

## 3. XDP and AF_XDP

XDP runs an eBPF program in the driver's receive path, before the kernel allocates its packet
structure. The program can drop, pass, transmit, or redirect each frame. **AF_XDP** is a socket
family that receives redirected frames in user space. The NIC stays under its kernel driver.

From the kernel documentation:

- **UMEM**: a memory area the application allocates and registers (`XDP_UMEM_REG`), divided into
  equal chunks (frames). Descriptors refer to frames by offset.
- **Four rings.** Per UMEM: the **FILL** ring (application gives the kernel frames to receive
  into) and the **COMPLETION** ring (kernel returns frames whose transmission it has finished
  with). Per socket: the **RX** ring (kernel passes received frames) and the **TX** ring
  (application passes frames to send). All are single-producer, single-consumer.
- **Binding**: the socket is bound to one interface and one queue ID. An XDP program must redirect
  that queue's frames to the socket through an `XSKMAP` (`bpf_redirect_map`); without a program
  and a map entry no traffic arrives.
- **Steering**: only frames that the NIC puts on the bound queue can reach the socket. Use the
  NIC's flow rules (`ethtool -N ... flow-type udp4 dst-port ... action <queue>`) to send the wanted
  flow to that queue, or reduce the device to one queue.
- **Copy and zero-copy.** At bind time the kernel tries zero copy and falls back to copying if the
  driver does not support it. `XDP_ZEROCOPY` forces zero copy or fails; `XDP_COPY` forces copying.
  Generic (SKB) mode works with any driver and always copies.
- **`XDP_USE_NEED_WAKEUP`**: the kernel sets a flag on the FILL or TX ring when it needs a system
  call (`poll`, `sendto`) to continue; when the flag is clear, no system call is needed.
- **A completion is not proof of transmission**: it returns ownership of the frame.
- **Busy polling** applies: `SO_PREFER_BUSY_POLL` and `SO_BUSY_POLL_BUDGET` were designed with
  AF_XDP in mind (`references/socket-tuning.md`).

**libxdp** (in xdp-tools, v1.6.3 released 2026-03-25) is the helper library:
`xsk_umem__create`, `xsk_socket__create` and the ring accessors, in `<xdp/xsk.h>`. These helpers
used to live in libbpf as `<bpf/xsk.h>` and were removed from it with libbpf 1.0; code and
tutorials that include the old header are out of date.

AF_XDP gives raw frames, like DPDK: the application parses Ethernet, IP and UDP headers itself and
there is no TCP. Compared with DPDK it keeps the kernel driver, the interface and normal tooling
for all other traffic, and needs no device rebinding. It suits receive-heavy UDP work such as a
multicast feed handler on NICs without a vendor bypass library. The fill ring must never run
empty, or the NIC has nowhere to put frames.

## 4. AMD Solarflare: Onload, ef_vi, TCPDirect

Solarflare was acquired by Xilinx, and Xilinx by AMD; the products are now AMD's and the public
repositories are under github.com/Xilinx-CNS.

- **OpenOnload** is "a high performance user-level network stack, which accelerates TCP and UDP
  network I/O for applications using the BSD sockets on Linux". It is a preloaded library plus
  kernel modules: run the program under the `onload` launcher, and socket calls are intercepted.
  It is binary compatible with existing applications and handles `fork`, `exec` and descriptor
  passing. Licence: GPL-2.0 for the project, with ef_vi, the extensions stub library and the
  control plane under BSD-2-Clause. The repository lists as natively supported adapters the
  SFN8522, SFN8542, SFN8042, X2522, X2522-25G, X2541 and X3522, and kernels 6.1 to 7.0 for the
  current tree (tags up to v9.0.2). Supported, released versions come from AMD's download site;
  the public repository is community supported. Onload can also run on other vendors' NICs over
  AF_XDP, which the README calls "not currently at release quality".
- **ef_vi** is the layer below: direct access to a virtual interface of the NIC, with Ethernet
  frames in and out and no protocol stack. The application registers packet memory, posts receive
  buffers (`ef_vi_receive_init`, `ef_vi_receive_push`), sends (`ef_vi_transmit`), and polls an
  event queue (`ef_eventq_poll`) for receive and transmit-complete events. Two transmit paths
  exist for lower latency: **PIO** (`ef_vi_transmit_pio`: the frame is copied into a
  programmed-I/O region of the adapter) and **CTPIO** (cut-through PIO, the `EF_VI_TX_CTPIO` flag:
  the adapter can start sending while the frame is still being written; a fallback transmit covers
  the case where it could not). On this hardware ef_vi fits multicast market-data receivers and
  hand-built order paths, where the application parses frames itself.
- **TCPDirect** "uses similar techniques to Onload, but delivers lower latency. In order to
  achieve this, TCPDirect supports a reduced feature set and uses a proprietary API" (the `zf_`
  API: a stack, zockets, and `zf_reactor_perform` to drive it). The source is MIT licensed and
  must be used with the matching Onload version. Its restrictions (threading model, features) are
  in its user guide; read them before choosing it over Onload.

Choosing among them: Onload first, because the application does not change; ef_vi or TCPDirect for
the one or two paths where measurement shows Onload's sockets layer is the remaining cost.

## 5. NVIDIA: VMA and XLIO

- **VMA** (NVIDIA Messaging Accelerator, `libvma`; GPL-2.0-only or BSD-2-Clause; 9.8.84 released
  2026-01-08) is a "dynamically linked user space Linux library for transparently enhancing the
  performance of networking-heavy applications", aimed at message-based and streaming applications
  such as market data, over Ethernet or InfiniBand. It is preloaded (`LD_PRELOAD=libvma.so`) and
  configured through `VMA_*` environment variables; `vma_stat` shows its counters; an extra API is
  in `<mellanox/vma_extra.h>`.
- **XLIO** (NVIDIA Accelerated IO, `libxlio`; same licence choice; 3.71.2 released 2026-08-21)
  "exposes standard POSIX and XLIO Ultra socket APIs with kernel-bypass architecture" for TCP and
  UDP over IPv4 and IPv6, uses hardware features such as LRO, TSO and striding receive queues, and
  is distributed as part of NVIDIA's DOCA software stack. It requires `libdpcp`.

The two share ancestry and target different workloads in NVIDIA's own descriptions: VMA for
low-latency messaging, XLIO for high-rate TCP services. The pattern of use is Onload's: preload,
configure by environment, verify with the library's own statistics that the sockets you care about
are actually offloaded: a socket that is not offloaded is served by the kernel and the program
still works, only slower.

## 6. RDMA

Remote Direct Memory Access moves data between the memory of two hosts with the transport
implemented in the adapter.

- **Fabrics.** InfiniBand (its own link layer and subnet manager); **RoCEv2** (the InfiniBand
  transport over UDP/IP on Ethernet, which in practice needs a network engineered against loss:
  see `.claude/skills/advanced-cpp-engineering/references/networking-kernel-bypass.md`); iWARP
  (over TCP).
- **rdma-core** (dual licensed: GPL-2.0 or a BSD/MIT variant; v66.0 released 2026-11-09) is the
  user-space side: **libibverbs** (the verbs API), **librdmacm** (connection management with a
  sockets-like model for reliable connected and unreliable datagram communication), and the
  provider libraries for each kernel driver.
- **Objects**: a protection domain (`ibv_alloc_pd`); memory regions registered with access rights
  (`ibv_reg_mr` with `IBV_ACCESS_LOCAL_WRITE`, `IBV_ACCESS_REMOTE_READ`,
  `IBV_ACCESS_REMOTE_WRITE`, ...), which pins the pages and yields local and remote keys; queue
  pairs (`ibv_create_qp`) of a transport type; completion queues polled with `ibv_poll_cq`.
- **Transport types and what each allows** (`ibv_post_send(3)`): RC (reliable connected) supports
  send, RDMA write, RDMA read and atomics; UC (unreliable connected) supports send and RDMA write;
  UD (unreliable datagram) supports send only.
- **Two-sided operations** (send and receive): the receiver must have posted a receive buffer; its
  CPU sees a completion.
- **One-sided operations** (`IBV_WR_RDMA_READ`, `IBV_WR_RDMA_WRITE`): the initiator names remote
  memory by address and remote key; the remote adapter performs the access and the remote
  application is not notified. That is their strength and their danger: the remote side cannot
  validate or serialise the access, so the protocol for who may touch which bytes, and when, has
  to be designed (version counters, leases), and a leaked remote key is a hole into the process's
  memory.
- **`IBV_SEND_INLINE`** copies small payloads into the work request so the buffer can be reused
  at once; **`IBV_SEND_SIGNALED`** selects which sends generate completions.
- **Latency practice**: register memory once at start-up (registration pins pages and is slow),
  poll the completion queue on a dedicated core rather than waiting on a completion channel, keep
  receive queues stocked.
- **UCX** (Unified Communication X; v1.23.0 released 2026-11-22) is a framework above the
  transports: it "exposes a set of abstract communication primitives" over RDMA (InfiniBand and
  RoCE), TCP, shared memory and GPUs, and is used as a transport layer by MPI implementations.
  Use it when the code must run over several fabrics; use verbs when it must control one.

RDMA fits traffic between machines you own on a fabric you control: replication, clustered state,
storage. It needs both ends and the network between them to be RDMA-capable.

## 7. SR-IOV and vhost-user in outline

- **SR-IOV** (Single Root I/O Virtualization) is a PCI Express capability "which makes one
  physical device appear as multiple virtual devices": a physical function (PF) and virtual
  functions (VFs), each with its own configuration space and registers. A VF passed through to a
  virtual machine or container gives it direct access to NIC queues without a software switch on
  the path. VFs are created through the PF's sysfs interface by the administrator. What a VF can
  do (hardware timestamps, flow steering, bypass libraries) depends on the NIC and driver and is
  often less than the PF: check before designing a low-latency service on a VF.
- **vhost-user** moves the back end of a virtio network device out of the hypervisor into a
  user-space process, which shares the guest's memory and exchanges packets through the virtio
  rings. DPDK's vhost library implements it and is what DPDK-based virtual switches use. It is a
  software path: flexible (live migration, switching) and slower than passthrough.

For latency-critical services the order of preference is bare metal, then SR-IOV passthrough, then
paravirtual devices; and the virtual CPUs must be pinned and isolated like physical ones.

## 8. Before adopting any of these

- Is the kernel path measured, with the socket and NIC tuning applied? What is the gap to the
  requirement, and where is it (`references/measuring-and-review.md`)?
- Does the NIC in production support the technique, with the driver and kernel in production?
- Who operates it: can the team capture packets, read the stack's statistics, and diagnose a
  session drop without the kernel's tools?
- What is the failure mode when the bypass library is missing or misconfigured: does the program
  fall back to the kernel silently (and slowly), or refuse to start? Prefer refusing.
- Has the venue's certification been run with the bypass stack?
- Are the licence terms acceptable for how the software is distributed (GPL components in Onload,
  VMA and XLIO; BSD and MIT parts where stated above)?

## Sources

- core.dpdk.org "Download" and "Roadmap"; doc.dpdk.org 26.11: Programmer's Guide (Overview,
  Environment Abstraction Layer, Mbuf Library, Poll Mode Driver, Vhost Library), Linux Getting
  Started Guide (System Requirements, Linux Drivers), Contributor's Guidelines (Stable Releases
  and Long Term Support), AF_XDP poll mode driver.
- docs.kernel.org: `networking/af_xdp`, `networking/napi`, `PCI/pci-iov-howto`.
- github.com/xdp-project/xdp-tools: `lib/libxdp/README.org`, releases.
- github.com/Xilinx-CNS/onload: `README.md`, `src/onload/distfiles/LICENSE`,
  `src/include/etherfabric/ef_vi.h`, tags. github.com/Xilinx-CNS/tcpdirect: `README.md`,
  `doc/LICENSE`, `src/include/zf/zf_reactor.h`.
- github.com/Mellanox/libvma: `README`, `LICENSE`, releases. github.com/Mellanox/libxlio:
  `README.md`, `LICENSE`, releases.
- github.com/linux-rdma/rdma-core: `README.md`, `COPYING.md`, `libibverbs/man/ibv_post_send.3`,
  `ibv_reg_mr.3`, `librdmacm/man/rdma_cm.7`, releases. github.com/openucx/ucx: `README.md`, releases.
