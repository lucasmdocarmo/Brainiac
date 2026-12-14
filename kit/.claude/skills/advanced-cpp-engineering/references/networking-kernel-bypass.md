# Domain 7 — Networking and Kernel Bypass

Linux. The sysctl, `ethtool`, huge-page and driver-binding commands change machine or NIC state and
need root: they are for the user or an administrator to run. No latency figure is quoted here:
network latency depends on the NIC, the fabric and the kernel configuration, so measure on the
deployment. Networking in depth is outside this skill.

## TCP/UDP kernel tuning

- Receive buffer: `net.core.rmem_max`, `net.core.rmem_default`, `SO_RCVBUF`; size
  it from the burst you must absorb (rate × stall time); the kernel doubles the
  `SO_RCVBUF` value on set (bookkeeping overhead) and caps an unprivileged
  request at `rmem_max`.
- Send buffer: `net.core.wmem_max`, `SO_SNDBUF`.
- `TCP_NODELAY`: disables the Nagle algorithm — the usual choice for
  latency-sensitive TCP. With Nagle on, a small segment is held while earlier
  data is unacknowledged, so the delay is however long the peer takes to ACK.
- Delayed ACK: Linux may delay an ACK between 40 ms and 200 ms
  (`TCP_DELACK_MIN` = HZ/25, `TCP_DELACK_MAX` = HZ/5); combined with Nagle on the
  sender this produces stalls of that size. `TCP_QUICKACK` turns delayed ACKs
  off, but the flag is not permanent: the stack can leave quickack mode again,
  so applications re-set it (typically after each receive).
- `SO_BUSY_POLL` (Linux 3.11): a blocking receive with no data busy-polls the
  device queue for about the given number of microseconds instead of sleeping
  until the interrupt; it removes the wake-up from the latency and "will
  increase both CPU utilization and power usage". `net.core.busy_read` sets
  the default for sockets, `net.core.busy_poll` the timeout for `poll` and
  `select`.
- `SO_REUSEPORT` (Linux 3.9): multiple sockets bind the same address and port;
  the kernel distributes connections or datagrams across them; gives each
  thread its own listening socket instead of a shared accept queue.
- Receive Side Scaling (RSS): the NIC distributes packets to multiple queues via
  hash; tune with `ethtool -X eth0 equal N`; each queue maps to one IRQ / one
  CPU.
- GRO (Generic Receive Offload): the kernel, in software, merges received
  segments of a flow
  before the stack sees them — fewer packets to process per byte. It can hold
  packets back when `gro_flush_timeout` is set; turn it off for latency with
  `ethtool -K eth0 gro off` and measure. Interrupt coalescing
  (`ethtool -C eth0 rx-usecs ...`) is the setting that trades interrupts for
  delay.

## DPDK (Data Plane Development Kit)

- Poll-mode drivers (PMD): a userspace driver polls NIC rings; no interrupt
  overhead; requires dedicated cores and huge pages.
- `rte_ring`: fixed-size lockless FIFO with single- or multi-producer and
  single- or multi-consumer modes; multi-producer enqueue claims slots with a
  CAS on the head; bulk and burst APIs for batching. The DPDK guide notes that
  the default multi-producer/multi-consumer mode performs badly when threads
  are overcommitted (preempted mid-operation) and provides the RTS and HTS
  modes for that case.
- Zero-copy Tx: `rte_mbuf` packet buffers (from an `rte_pktmbuf_pool`) live in
  pinned huge-page memory the NIC reads by DMA; no kernel copy.
- Huge-page setup:
  `echo 1024 > /sys/kernel/mm/hugepages/hugepages-2048kB/nr_hugepages`.
- `rte_eal_init()`: initializes the EAL (huge pages, cores) and probes the
  devices already bound to a DPDK-compatible driver; the binding itself is done
  beforehand (`dpdk-devbind.py --bind vfio-pci <pci_addr>`).
- When to use DPDK vs io_uring: DPDK when per-packet kernel cost is the limit
  (line-rate packet processing on dedicated cores); io_uring when the kernel
  stack's features are wanted and its per-packet cost fits the budget.

## AF_XDP

- Bypass the kernel network stack while keeping the NIC driver in the kernel.
- UMEM: a userspace memory region registered with the kernel; the socket uses
  fill/completion rings and rx/tx rings mapping into UMEM.
- XDP program: an eBPF program in the NIC driver path decides which packets go to
  the AF_XDP socket via `XDP_REDIRECT` (into an `XSKMAP`).
- Simpler to set up than DPDK, and the NIC stays kernel-managed (easier for
  operations). Zero-copy mode needs driver support; otherwise packets are
  copied into the UMEM.

## RDMA / InfiniBand

- Verbs API: `ibv_post_send` / `ibv_poll_cq`; completion queues (CQ), queue
  pairs (QP), protection domains (PD), memory regions (MR).
- One-sided operations: RDMA Read / RDMA Write — the remote CPU is not involved;
  latency depends on the fabric and the message size, so measure it on the
  deployment.
- Message passing: Send/Receive require remote-CPU participation (a posted
  receive buffer); completions are either busy-polled with `ibv_poll_cq` on a
  dedicated core (lowest latency) or waited for through a completion channel.
- RoCE (RDMA over Converged Ethernet): RoCEv2 carries the InfiniBand transport
  over UDP/IP (destination port 4791) and "relies on Priority-based Flow
  Control (PFC) to enable a drop-free network"; PFC brings head-of-line
  blocking and unfairness, which ECN-based congestion control such as DCQCN
  addresses (Zhu et al., "Congestion Control for Large-Scale RDMA Deployments",
  SIGCOMM 2015).

## Serialization for low-latency protocols

- FlatBuffers: schema-based; the data layout is directly usable without parsing;
  zero-copy access through generated accessors that read at offsets in the
  buffer; `flatc` generates them; no heap allocation to read. Verify untrusted
  buffers with the generated verifier before reading.
- Cap'n Proto: similar to FlatBuffers; supports RPC; schema evolution via
  numbered field ordinals (`@0`, `@1`, ...).
- Custom binary (the last resort: only when a measurement shows that the
  schema-based formats above miss the budget, because every guarantee they
  give - versioning, byte order, bounds checks - becomes your code to write
  and to fuzz): fixed-size header (version, type, length); fixed-offset fields;
  `static_assert(sizeof(Header) == 16)` and `static_assert(offsetof(...) == 4)`;
  network byte order via `htonl` / `__builtin_bswap32`, or `std::endian`
  (C++20) with `std::byteswap` (C++23). Read fields with `std::memcpy` or
  `std::bit_cast`, not by casting the buffer pointer to the struct type.
