# NIC and host settings that matter for network latency

Checked on 2026-11-26 against the kernel documentation (`networking/scaling`, `networking/napi`,
`networking/segmentation-offloads`, `core-api/irq/irq-affinity`, `admin-guide/sysctl/net`) and
`ethtool(8)`. Every command here changes machine or NIC state and needs root: it is for the
administrator to run, through whatever configuration management the site uses. The role of this
file is to let a developer say precisely which setting a service depends on, check it at start-up,
and understand the trade-off. General kernel tuning (CPU isolation, tick, real-time scheduling,
memory locking) is in `.claude/skills/cpp-os-kernel-tuning/SKILL.md`; IRQ affinity and irqbalance for
isolated CPUs in its `references/linux-cpu-isolation.md`.

No value is recommended as a number. The right ring size or coalescing interval depends on the
NIC, the driver and the traffic; each section says what to measure.

## 1. The receive path and where latency enters

NIC receive ring, then interrupt (unless polled), then NAPI poll in softirq, then GRO, then
protocol processing, then the socket buffer, then the application's wake-up and read. Settings
below act at these points:

| Point | Setting | Tool |
|---|---|---|
| how soon the NIC raises an interrupt | interrupt coalescing | `ethtool -c` / `-C` |
| which queue and CPU get the packet | RSS, flow rules, IRQ affinity; RPS, RFS in software | `ethtool -x` / `-X`, `-n` / `-N`, `/proc/irq/*/smp_affinity_list`, sysfs |
| how packets are merged or split | GRO, LRO, TSO, GSO | `ethtool -k` / `-K` |
| how much the NIC can buffer | ring sizes | `ethtool -g` / `-G` |
| how many queues exist | channels | `ethtool -l` / `-L` |
| who polls | NAPI busy polling, deferred interrupts | `references/socket-tuning.md` |

## 2. Interrupt coalescing

The NIC delays the receive interrupt until some time has passed or some frames have arrived, so
that one interrupt serves several packets. That delay is added to every packet that arrives on an
idle queue.

- `ethtool -c <interface>` shows the settings; `ethtool -C <interface> ...` changes them. The
  parameters include `rx-usecs`, `rx-frames`, `tx-usecs`, `tx-frames`, and `adaptive-rx` /
  `adaptive-tx`, with which the driver varies the delay with load.
- For latency: adaptive moderation off and a small `rx-usecs` (drivers differ in what the minimum
  means and whether 0 is accepted). The cost is more interrupts per second and more CPU in the
  interrupt path; under a burst, throughput falls.
- Adaptive moderation makes latency depend on recent traffic, which is exactly what a tail-latency
  measurement shows as bimodal results. If results vary between quiet and busy periods, look here
  first.
- With busy polling or a bypass stack the interrupt is not on the path and this setting stops
  mattering for the polled queues.

Measure: latency percentiles at the real message rate and at a burst, with interrupts per second
from `/proc/interrupts`.

## 3. Steering: RSS, flow rules, RPS, RFS, XPS

From `networking/scaling`:

- **RSS (receive-side scaling)** is done by the NIC: a hash over packet headers (typically the
  4-tuple) indexes an indirection table that names a receive queue; each queue has its own
  interrupt. `ethtool -x` shows the table and key, `ethtool -X` changes them (for example to
  exclude queues from RSS so that they only receive explicitly steered flows). The document's
  suggested configuration: "for low latency networking, the optimal setting is to allocate as
  many queues as there are CPUs in the system (or the NIC maximum, if lower)", because spreading
  load shortens queues; the most efficient configuration at high rate is the smallest number of
  queues that does not overflow, because interrupts grow with the number of queues.
- **n-tuple flow rules** (`ethtool -N <interface> flow-type udp4 dst-port <port> action <queue>`,
  with `ntuple` enabled under `ethtool -K`) send a chosen flow to a chosen queue. This is how a
  market-data group or an order session is put on the queue whose interrupt, or whose polling
  thread, runs on the intended core. It is also what AF_XDP and io_uring zero-copy receive depend
  on.
- **IRQ affinity**: each queue's interrupt can be bound to CPUs through
  `/proc/irq/<n>/smp_affinity_list` (a CPU list; `smp_affinity` is the bit mask). The mapping of
  queues to interrupts is in `/proc/interrupts`. The `irqbalance` daemon "may override any manual
  settings": exclude the NIC's interrupts from it or do not run it on such hosts.
- **RPS (receive packet steering)** is RSS in software: the CPU that took the interrupt hashes the
  packet and queues it to another CPU's backlog, which costs an inter-processor interrupt.
  Configured per receive queue in `/sys/class/net/<dev>/queues/rx-<n>/rps_cpus`; off when zero.
  The document's own guidance: with a multi-queue NIC and one queue per CPU, RPS "is probably
  redundant". For latency it adds a hop; leave it off unless the NIC has too few queues.
- **RFS (receive flow steering)** steers a flow's kernel processing to the CPU where the
  application thread that consumes it runs, to improve cache locality
  (`net.core.rps_sock_flow_entries`, per-queue `rps_flow_cnt`). **Accelerated RFS** asks the NIC
  to do the same in hardware and needs n-tuple filtering. With pinned threads and explicit flow
  rules these mechanisms are unnecessary; with unpinned threads they move work around, which is
  the opposite of what a latency-critical thread wants.
- **XPS (transmit packet steering)** maps CPUs (or receive queues) to transmit queues through
  `/sys/class/net/<dev>/queues/tx-<n>/xps_cpus` and `xps_rxqs`, so that a thread's sends use a
  queue whose completions are handled on its own CPU, without lock contention on the queue.

The layout to aim for with the kernel stack: the critical flow on a known queue; that queue's
interrupt on a core in the same NUMA node as the NIC and close to (or the same as, when busy
polling) the application thread's core; nothing else on that core.

**NUMA**: the NIC is attached to one node (`/sys/class/net/<dev>/device/numa_node`). Buffers,
the interrupt core and the application thread belong on that node; a packet handled across nodes
pays remote memory access on every touch.

## 4. Offloads: GRO, LRO, TSO, GSO

- **TSO / GSO** (transmit): the stack hands down one large segment and the NIC (TSO) or the stack
  at the last moment (GSO) splits it into MTU-sized packets. Fewer trips through the stack for
  bulk data. For small messages sent one at a time it changes little.
- **GRO** (receive, software) merges consecutive segments of a flow before the stack processes
  them; **LRO** (large receive offload) is the NIC's variant.
  Merging reduces per-packet cost for streams. For latency the question is whether packets are
  held to wait for more: `gro_flush_timeout` is the delay of the timer that NAPI arms instead of
  unmasking the interrupt when `napi_defer_hard_irqs` is set, so with those two configured,
  delivery can wait for that timeout.
- `ethtool -k <interface>` shows the state; `ethtool -K <interface> gro off lro off` (and `tso`,
  `gso`) changes it.

For a feed of small UDP datagrams, GRO has little to merge unless `UDP_GRO` is requested on the
socket. For TCP order sessions, test with GRO on and off: the effect depends on the driver and
on how the peer packs its segments. Record the setting with every benchmark result.

## 5. Ring sizes and drops

- `ethtool -g <interface>` shows the receive and transmit ring sizes and their maxima;
  `ethtool -G <interface> rx <n> tx <n>` sets them.
- A larger receive ring absorbs longer bursts before the NIC drops. It also means more buffers
  cycling through the cache, and data that sat deep in a ring is late. Size it to the burst the
  application can drain, not to the maximum.
- `ethtool -S <interface>` gives the driver's statistics, including its drop or "missed"
  counters (names differ per driver). Watch them together with the socket-level counters
  (`references/udp-multicast-market-data.md`).
- `ethtool -l` / `-L` show and set the number of channels (queues). Whatever the number, decide
  which queues carry the critical flows (flow rules, section 3) and which carry everything else,
  so that unrelated traffic does not share a queue, an interrupt and a core with them.

## 6. Polling instead of interrupts

`napi_defer_hard_irqs` and `gro_flush_timeout`, per device in sysfs or per NAPI instance through
netlink, let the kernel keep polling for a while instead of re-enabling the interrupt; together
with `SO_PREFER_BUSY_POLL` they make an application-driven polling mode in which the device
interrupt stays masked. The kernel's NAPI document describes the trade: a large timeout batches
well and adds latency at low load, a small one lets interrupts interfere with the busy-polling
application. Per-socket and per-epoll settings are in `references/socket-tuning.md`.

## 7. What a service should check at start-up

A program cannot fix the machine, but it can refuse to run blind. Cheap checks:

- read back socket buffer sizes after setting them, and log requested and applied values;
- log the NUMA node of the NIC and of the thread's CPU, and warn when they differ;
- log the interface's coalescing, offload and ring settings (from `ethtool` output collected by
  the deployment, or through the ethtool netlink interface) next to the build identifier, so that
  a latency result can be tied to a configuration;
- count and export drops at every layer the program can see;
- fail fast when a required capability is missing (hardware timestamps, a flow rule's queue, a
  bypass library), instead of running in a slower mode that looks healthy.

## 8. Mistakes

| Mistake | What goes wrong | Correct form |
|---|---|---|
| benchmarking with adaptive coalescing on | latency depends on the load history; results do not reproduce | fix the coalescing settings and record them |
| leaving `irqbalance` to manage the NIC's interrupts | affinity changes under the service | exclude those interrupts, set affinity explicitly |
| interrupt core on another NUMA node than the NIC or the application | every packet crosses nodes | same node for NIC, interrupt, thread and buffers |
| enabling RPS and RFS on a host with pinned threads and enough queues | extra inter-processor interrupts and migrations | hardware queues and flow rules |
| the largest possible rings | bursts are absorbed but delivered late; cache footprint grows | size to the drainable burst; watch drop counters |
| turning offloads off everywhere by habit | lost throughput for no latency gain | measure each on the critical flow |
| assuming the critical flow lands on the intended queue | it goes to whichever queue the RSS hash selects | an explicit n-tuple rule; verify with per-queue statistics |
| changing settings by hand on one machine | the next rebuild or failover host differs | settings in configuration management, verified at service start |

## Sources

- docs.kernel.org: `networking/scaling` (RSS, RPS, RFS, accelerated RFS, XPS and their suggested
  configurations), `networking/napi` (interrupt deferral, `gro_flush_timeout`,
  `napi_defer_hard_irqs`, busy polling), `networking/segmentation-offloads`,
  `core-api/irq/irq-affinity`, `admin-guide/sysctl/net`; kernel ABI documentation
  `Documentation/ABI/testing/sysfs-bus-pci` (`numa_node`).
- man7.org: `ethtool(8)` (`-c`/`-C`, `-g`/`-G`, `-k`/`-K`, `-l`/`-L`, `-n`/`-N`, `-x`/`-X`, `-S`, `-T`).
