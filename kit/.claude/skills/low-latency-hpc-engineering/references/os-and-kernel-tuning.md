# OS and Kernel Tuning for Low Latency

At the tail, the operating system is usually the adversary. This file is about removing the
kernel from the hot path, and finding it when it refuses to leave.

**Who runs these commands.** Almost everything here changes the whole machine: kernel boot
parameters, `sysctl` values, writes under `/proc` and `/sys`, CPU frequency and idle settings, IRQ
affinity, NIC settings, stopping services, real-time priorities. Most of it needs root, some of it
needs a reboot, and a mistake can make a machine unresponsive. The commands are shown so they can
be explained and reviewed; **the user decides and runs them**. Nothing in this skill runs them
automatically or adds `sudo` to them. For each change, say what it does, how
to read the current value first, and how to undo it. The read-only commands (`cat`, `grep`,
`cpupower frequency-info`, `turbostat`, `perf stat` on your own process) are the ones to run
freely. Every interface name, option and file path below was checked against the Linux kernel
documentation (docs.kernel.org, the kernel's `kernel-parameters.txt` and ABI files) and the man
pages on 2026-11-26; they change between kernel versions, so confirm on the target kernel.

This file gives no durations. How long a fault, a wake-up or a throttle takes depends on the
machine and the kernel configuration: each section names the tool that measures it on the target.
This skill covers kernel tuning and kernel bypass at overview level only.

## Contents

1. The jitter ladder
2. Core isolation
3. Scheduling classes and priorities
4. IRQ and device affinity
5. Frequency, power states, and thermal behaviour
6. Memory: hugepages, locking, and fault avoidance
7. cgroup v2 and container-induced latency
8. Timekeeping
9. I/O: io_uring and the syscall budget
10. Kernel bypass: DPDK, Onload, RDMA, XDP
11. Hunting a jitter source

---

## 1. The jitter ladder

When p50 is fine and p99.9 is not, walk this list. Each line is a known source of pauses and the
observation that confirms or excludes it. The list runs roughly from the longest pauses to the
shortest; measure the size of the outlier first, because a pause of milliseconds is never a cache
miss.

| Source of the pause | How to see it |
|---|---|
| cgroup CPU quota throttling (containers) | `nr_throttled` and `throttled_usec` in `cpu.stat` (§7) |
| Page reclaim, swap, memory compaction, THP collapse by khugepaged | `/proc/vmstat` deltas for the `compact` and `thp` counters; `memory.events` |
| Another runnable thread on the core; a lock holder that was preempted | `perf sched latency`, `runqlat` (bcc), `nonvoluntary_ctxt_switches` |
| Major page fault, blocking disk I/O | `perf stat -e major-faults`, off-CPU profile |
| Automatic NUMA balancing moving pages | `kernel.numa_balancing`, `numastat -p` |
| Timer tick, RCU callbacks, kernel worker threads | `/proc/interrupts` deltas, `perf record -e sched:sched_switch` on the core |
| Interrupt handled on the application core | `/proc/interrupts` deltas for that CPU |
| Wake-up from a deep idle state | exit latencies from `cpupower idle-info`; residency from `turbostat` |
| System call, minor page fault, TLB shootdown | `perf stat -e page-faults,raw_syscalls:sys_enter`, `perf trace` |
| Frequency change | `turbostat` |
| Cache miss, atomic contention, branch misprediction: the code itself | `perf stat`, `perf c2c` (see `profiling-methodology.md`) |

To put a number on a class of pause on the target machine, `perf bench` has ready suites:
`perf bench sched pipe` (context switch through a pipe) and `perf bench syscall basic` (a minimal
system call) report microseconds per operation; `perf bench futex wake` reports the time to wake all
of its waiting threads, in milliseconds.

## 2. Core isolation

The goal is a set of cores on which nothing runs except your thread.

```bash
# Kernel boot parameters (set by the user in the bootloader configuration; need a reboot)
isolcpus=domain,managed_irq,8-15    # isolate from SMP balancing and from managed interrupts
nohz_full=8-15                      # stop the periodic tick on those cores when 1 task is running
                                    # (needs a kernel built with CONFIG_NO_HZ_FULL=y)
rcu_nocbs=8-15                      # move RCU callback processing off those cores
                                    # (CPUs listed in nohz_full are offloaded automatically)
irqaffinity=0-7                     # default IRQ affinity mask: the housekeeping cores
                                    # also seen: intel_pstate=disable, processor.max_cstate=1 or
                                    # intel_idle.max_cstate=<n>, idle=poll (x86: no power saving
                                    # in the idle loop; highest power draw)

# Verify after boot
cat /sys/devices/system/cpu/isolated
cat /sys/devices/system/cpu/nohz_full
```

`isolcpus=domain` cannot be undone without a reboot. The kernel documentation recommends cpuset
isolated partitions (cgroup v2 `cpuset.cpus.partition`) when the set of isolated CPUs must change at run
time; up to Linux 7.1 it also marked `isolcpus` "Deprecated - use cpusets instead", a line removed in
7.2. The details, the cpuset alternative and how to verify isolation are in
`.claude/skills/cpp-os-kernel-tuning/references/linux-cpu-isolation.md`.

`nohz_full` only removes the tick when **exactly one** runnable task is on the core - two threads on
an isolated core get the tick back. Even then a residual tick of about one per second remains, and
at least one CPU must stay outside the list for timekeeping. Pin one thread per isolated core, and keep the sibling
hyperthread either idle or dedicated to the same workload (`lscpu -e` shows the sibling map).

Userspace pinning:

```bash
taskset -c 8 ./app
numactl --physcpubind=8 --membind=0 ./app
hwloc-bind core:8 ./app
```

```cpp
// Linux with glibc (g++ and clang++ define _GNU_SOURCE for C++)
#include <pthread.h>
#include <sched.h>

// Pins the calling thread to one CPU. pthread_setaffinity_np returns 0 or an error number.
[[nodiscard]] bool pin_current_thread(int cpu) {
    cpu_set_t cpus;
    CPU_ZERO(&cpus);
    CPU_SET(cpu, &cpus);
    return pthread_setaffinity_np(pthread_self(), sizeof(cpus), &cpus) == 0;
}
```

```rust
// core_affinity crate 0.8.3: pub fn set_for_current(core_id: CoreId) -> bool
// (false if the thread could not be pinned). Not compiled: the crate is not on the Rust
// Playground; the signature is from its docs.rs page.
let pinned: bool = core_affinity::set_for_current(core_affinity::CoreId { id: 8 });
```

Tooling shortcut: on distributions that ship TuneD, `tuned-adm profile latency-performance` (or the
`realtime` profile; both are in TuneD's profile directory) applies a coherent set of these settings, and is easier
to defend in an audit than many hand-edited sysctls. It is still a machine-wide change made by the
user: read what the profile does before applying it.

## 3. Scheduling classes and priorities

| Class | Use |
|---|---|
| `SCHED_OTHER` (the fair class: CFS, replaced by EEVDF in Linux 6.6) | default; fair, throughput-oriented, preemptible |
| `SCHED_BATCH` | like `SCHED_OTHER`, but the scheduler assumes the thread is CPU-intensive and mildly disfavours it at wake-up; for non-interactive work |
| `SCHED_FIFO` / `SCHED_RR` | real-time priority. A runnable FIFO thread preempts everything below it |
| `SCHED_DEADLINE` | EDF with an explicit runtime/period/deadline contract - the principled choice for periodic work |
| `sched_ext` (BPF schedulers) | Linux 6.12 and later allow a scheduling policy written in BPF; for specialized placement policies |

```bash
chrt -f 80 ./app          # SCHED_FIFO priority 80 (needs CAP_SYS_NICE or an RLIMIT_RTPRIO allowance)
# SCHED_DEADLINE: 200 µs of runtime every 1 ms; the three values are in nanoseconds, priority is 0
chrt -d --sched-runtime 200000 --sched-deadline 1000000 --sched-period 1000000 -p 0 $PID
```

The safety rule: a `SCHED_FIFO` thread that spins without yielding on a non-isolated core will
starve kernel threads and can hang the machine. Use RT priorities **only** with isolated cores, and
keep `kernel.sched_rt_runtime_us` at its default (950000 of every 1000000 µs; -1 removes the limit)
unless you have a watchdog. What keeps non-real-time tasks running depends on the kernel. Before
Linux 6.12 that value did, by throttling real-time tasks after 0.95 s of each second. From 6.12 the
**fair server** does: a per-CPU deadline reservation that runs fair-class tasks, by default 50 ms in
every 1000 ms (`kernel/sched/deadline.c`). On a kernel built without `CONFIG_RT_GROUP_SCHED` the
value "only serves for admission control of deadline tasks" (`Documentation/scheduler/sched-rt-group.rst`,
wording since 6.14). Details and the debugfs files of the fair server:
`.claude/skills/cpp-os-kernel-tuning/references/linux-scheduling-and-realtime.md`.

## 4. IRQ and device affinity

Interrupts land on a core and steal it. On a latency-critical path, they must land somewhere else.

```bash
# All of this block is root-only and machine-wide: the user runs it, and should record the
# previous values (cat the same files, `ethtool -c`, `ethtool -x`) to be able to restore them.
# irqbalance, where it runs, already keeps interrupts off isolated and nohz_full CPUs when
# IRQBALANCE_BANNED_CPULIST is unset (irqbalance(1)), but it rewrites the affinity of every IRQ it
# balances, including the ones set by hand below. Either exclude those IRQs (--banirq=<n>) or stop it:
systemctl stop irqbalance
# Route each IRQ to the housekeeping cores (some IRQs cannot be moved; the write then fails)
for irq in /proc/irq/*/smp_affinity_list; do echo 0-7 > "$irq" 2>/dev/null; done
# Except the NIC queues serving the hot path, which go to the core that processes them
cat /proc/interrupts | grep eth0

# Receive-side steering / flow steering: put the packet's interrupt on the consuming core
ethtool -X eth0 equal 4                       # spread the RSS table over the first 4 RX queues
ethtool -K eth0 ntuple on
ethtool -N eth0 flow-type tcp4 dst-port 9000 action 8      # steer the flow to RX queue 8
                                              # (then bind that queue's IRQ to the consuming core)

# Coalescing: the throughput-vs-latency dial
ethtool -c eth0
ethtool -C eth0 rx-usecs 0 rx-frames 1        # minimum latency, maximum interrupt rate
```

Check device NUMA locality before anything else: `cat /sys/class/net/eth0/device/numa_node`. A NIC
on node 1 feeding a thread on node 0 pays a cross-socket hop on every packet.

## 5. Frequency, power states, thermal

```bash
# Read-only
cpupower frequency-info
cpupower idle-info                                   # idle states and their exit latencies, in µs
turbostat --interval 1                               # achieved frequency, C-state residency, power

# Machine-wide, root only, run by the user
cpupower frequency-set -g performance
cpupower idle-set -D 10                              # disable every idle state whose exit latency is
                                                     # 10 µs or more (-D 0 disables all of them);
                                                     # undo with: cpupower idle-set -E
echo 0 > /sys/devices/system/cpu/cpufreq/boost       # frequency boost off for the whole system;
                                                     # the file exists only if the driver supports it
echo 1 > /sys/devices/system/cpu/intel_pstate/no_turbo   # intel_pstate: no turbo P-states (default 0)
```

Trade-offs to state: disabling C-states removes wake-up latency (read the real values from
`cpupower idle-info`) at a large power cost and may *lower* the achievable turbo frequency for other cores. Disabling turbo
makes benchmarks reproducible and production slower. A latency-critical service usually wants
C-states limited and a busy-polling thread that never idles; a throughput cluster usually wants the
opposite.

Sustained heavy AVX-512 work can reduce clocks on some parts - measure achieved frequency under
production-like sustained load, not in a 3-second benchmark.

## 6. Memory: hugepages, locking, fault avoidance

```bash
# Reserve hugepages at boot (before fragmentation makes it hard)
# GRUB: default_hugepagesz=2M hugepagesz=2M hugepages=4096
grep -i huge /proc/meminfo

# Everything below is machine-wide and root-only: the user runs it.
# THP: for latency-critical services prefer madvise or never; khugepaged is a jitter source
echo madvise > /sys/kernel/mm/transparent_hugepage/enabled    # always | madvise | never
echo never   > /sys/kernel/mm/transparent_hugepage/defrag     # always | defer | defer+madvise | madvise | never

# Swap and reclaim
swapoff -a                       # removes swap for the whole machine. vm.swappiness=0 is not the
                                 # same thing: the kernel still swaps when memory runs low
sysctl -w vm.zone_reclaim_mode=0      # 0: no zone reclaim, allocations fall back to other nodes
sysctl -w kernel.numa_balancing=0     # 0 disables automatic NUMA balancing, which moves pages to
                                      # the node that accesses them (page faults and page copies)
```

In-process:

```cpp
// Linux with glibc
#include <cstddef>
#include <sys/mman.h>

// Locks current and future pages into RAM, then maps and pre-faults `length` bytes.
// Returns nullptr on failure; errno says why (mlockall needs CAP_IPC_LOCK or a sufficient
// RLIMIT_MEMLOCK).
[[nodiscard]] void* locked_prefaulted(std::size_t length) {
    if (mlockall(MCL_CURRENT | MCL_FUTURE) != 0) {
        return nullptr;
    }
    void* const region = mmap(nullptr, length, PROT_READ | PROT_WRITE,
                              MAP_PRIVATE | MAP_ANONYMOUS | MAP_POPULATE, -1, 0);   // pre-fault now
    if (region == MAP_FAILED) {
        return nullptr;
    }
    // A hint, so its result is deliberately not treated as an error; it acts only when THP is
    // set to "madvise" or "always".
    static_cast<void>(madvise(region, length, MADV_HUGEPAGE));
    return region;
}
```

The steady-state target for a latency-critical thread is: zero page faults, zero syscalls, zero
allocations, zero context switches during the measurement window. Verify with
`perf stat -e page-faults,context-switches,raw_syscalls:sys_enter -t <tid>` (`-t` takes a thread
id, `-p` a process id; the tracepoint needs tracing permission) - a non-zero count is a bug to
explain, not a number to tune.

**TLB shootdowns** deserve a specific mention: unmapping memory in a multithreaded process sends an
IPI to every core running that process. A background thread calling
`munmap`/`madvise(MADV_DONTNEED)` (which allocators do when returning memory to the OS) injects
latency into isolated cores that are doing nothing wrong. Configure the allocator to keep memory,
or preallocate and never release. For glibc, the environment variable `MALLOC_TRIM_THRESHOLD_`
sets the same parameter as `mallopt(M_TRIM_THRESHOLD)` (default 128 KiB; -1 disables trimming of
the heap top). For jemalloc, `opt.retain` keeps unused virtual memory instead of unmapping it, and
`opt.dirty_decay_ms` / `opt.muzzy_decay_ms` set how long unused pages wait before they are purged
(-1 disables purging).

## 7. cgroup v2 and container-induced latency

In containers, the most common cause of tail latency has nothing to do with the code:

```bash
# The smoking gun: CPU quota throttling
cat /sys/fs/cgroup/cpu.stat
#   nr_periods, nr_throttled, throttled_usec    ← nr_throttled > 0 means periodic hard stalls

cat /sys/fs/cgroup/cpu.max          # "200000 100000" = 2 CPUs per 100 ms period
cat /sys/fs/cgroup/memory.max
cat /sys/fs/cgroup/memory.events    # `high` and `max` counts: reclaim pressure
```

A pod with `limits.cpu: 2` that uses its 200 ms of quota in the first 40 ms of a 100 ms period is
**frozen for 60 ms**. This produces exactly the "p999 is 100x p50" pattern, and no amount of code
optimization fixes it. Remedies: raise or remove the CPU limit (requests still provide the
scheduling share), reduce the number of threads so the burst is smaller, or shorten the period
(the second field of `cpu.max` in cgroup v2; `cpu.cfs_period_us` is the cgroup v1 name). For latency-critical pods, use the **static CPU manager policy** with
Guaranteed QoS (integer CPU requests = limits) so the pod gets exclusive cores - see
`schedulers-and-clusters.md`.

## 8. Timekeeping

```bash
cat /sys/devices/system/clocksource/clocksource0/current_clocksource    # want: tsc
dmesg | grep -i tsc                                                      # look for "clocksource: tsc"
```

- `clock_gettime(CLOCK_MONOTONIC)` goes through the vDSO (`__vdso_clock_gettime` on x86-64), so
  with a TSC clocksource it involves no system call. It is the correct default.
- `rdtsc`/`rdtscp` read the counter directly. They need an invariant TSC and a calibrated
  frequency to convert to time. Neither is a serializing instruction: `rdtsc` does not wait for
  earlier instructions, so Intel's manual gives `lfence; rdtsc` for that; `rdtscp` does wait until
  all previous instructions have executed.
- `CLOCK_MONOTONIC_COARSE` (Linux-specific) is documented as faster and less precise: right for
  timeouts and logging, wrong for measurement. Read its resolution with `clock_getres`.
- Timestamping in the hot path is itself a cost. If an operation takes 100 ns and a clock read
  takes 20 ns, two reads add 40%. Measure the clock read, then sample (every Nth operation) or use
  hardware receive timestamps for network paths.

## 9. I/O and the syscall budget

A system call costs its entry and exit (more with speculative-execution mitigations enabled) plus
whatever work it does; `perf bench syscall basic` measures the entry and exit cost on the target.
On a hot path, the goal is **zero**.

**io_uring** is the modern answer for storage and network I/O that must stay fast without abandoning
the kernel:

```
  submission queue (SQ) ──► kernel
  completion queue (CQ) ◄── kernel        shared memory rings, no syscall per operation
  IORING_SETUP_SQPOLL: a kernel thread polls the SQ ⇒ no submission syscall while it stays busy;
                       after sq_thread_idle ms idle it sets IORING_SQ_NEED_WAKEUP and one
                       io_uring_enter() call is needed to wake it
  IORING_SETUP_IOPOLL: busy-wait for completions instead of interrupts (storage devices that
                       support polling); the application polls with io_uring_enter()
  registered buffers and files ⇒ removes per-operation setup cost
```

Libraries: `liburing` (C/C++), `tokio-uring`/`io-uring`/`glommio`/`monoio` (Rust; glommio and
monoio describe themselves as thread-per-core runtimes). A thread-per-core design with no work
stealing (glommio, monoio, Seastar) is a different architecture from a work-stealing runtime
(tokio, rayon): the first keeps data on one core and has no cross-thread hand-off, the second
balances uneven load. Pick deliberately and say which; measure the tail of both if in doubt.

Socket options to know before reaching for io_uring or bypass (man pages socket(7), tcp(7),
ip(7); `.claude/skills/cpp-low-latency-networking/SKILL.md` owns the depth):

| Option or call | What it does |
|---|---|
| `writev`, `sendmmsg`, `recvmmsg` | several buffers or several datagrams per system call |
| `TCP_NODELAY` | disables Nagle's algorithm: small writes are sent at once instead of being collected |
| `TCP_QUICKACK` | acknowledgements are sent immediately; not permanent, so it is set again after reads |
| `SO_BUSY_POLL` (Linux 3.11) | busy-poll for the given microseconds on a blocking receive; raising it needs `CAP_NET_ADMIN` |
| `SO_REUSEPORT` (Linux 3.9) | several sockets bound to one address, for one socket per thread |
| `SO_TIMESTAMPNS` | a receive timestamp per packet as a control message |
| `MSG_ZEROCOPY` | copy avoidance on send for TCP, UDP and VSOCK; pays off for large buffers only |
| `IP_ADD_MEMBERSHIP` | joins a multicast group (market-data feeds) |

## 10. Kernel bypass

When the kernel's network stack itself is the measured bottleneck, these are the ways around it
(overview only; `.claude/skills/cpp-low-latency-networking/SKILL.md` owns the depth):

| Technology | Model | Trade-off |
|---|---|---|
| **DPDK** | Poll-mode drivers in user space on top of an environment abstraction layer; run-to-completion or pipeline core models | No kernel TCP/IP: the application brings its own protocol stack; a polling core is busy all the time |
| **OpenOnload** (AMD Solarflare adapters) | User-space network stack that accelerates the sockets API; `ef_vi` is the lower-level interface to the adapter | Sockets API preserved; tied to the vendor's hardware |
| **RDMA (verbs, libfabric, UCX)** | One-sided reads and writes into remote memory, done by the NIC | Needs RDMA-capable NICs and fabric; see `parallel-and-distributed-hpc.md` |
| **XDP / AF_XDP** | A BPF program at the driver redirects frames to an AF_XDP socket; zero-copy when the driver supports it, copy mode otherwise | In the mainline kernel; more work than sockets, less than DPDK |
| **VFIO + user-space driver** | The kernel's framework for exposing a device directly to user space, protected by the IOMMU | Maximum control, maximum responsibility |

Whenever recommending bypass, state the cost honestly: you lose the kernel's TCP stack, its
observability (`ss`, `tcpdump`, netfilter), its security model, and the ability to share the NIC.
Most systems that "need kernel bypass" actually need core isolation, IRQ affinity, busy-polling
sockets, and a fixed cgroup limit - which cost far less engineering time.

## 11. Hunting a jitter source

A repeatable procedure that resolves most tail-latency mysteries:

```bash
# 1. Prove the pause exists and size it (in-process: histogram of loop iteration times)
#    A dedicated "canary" thread that sleeps 1 ms and records overshoot is the cheapest detector.

# 2. Is the thread being taken off CPU?
perf sched record -- sleep 30 && perf sched latency --sort max
runqlat-bpfcc 10 1                     # bcc's runqlat: run-queue latency histogram. Debian and
                                       # Ubuntu install the bcc tools with the -bpfcc suffix;
                                       # elsewhere the tool is "runqlat"
cat /proc/<pid>/schedstat              # time on CPU, time waiting on a run queue, timeslices run
grep ctxt_switches /proc/<pid>/status  # voluntary_ctxt_switches / nonvoluntary_ctxt_switches

# 3. Is it the kernel doing housekeeping?
perf record -a -g -e sched:sched_switch,irq:irq_handler_entry -- sleep 10
cat /proc/interrupts    (twice, diff)  # which IRQs fired on the hot core
cat /sys/fs/cgroup/cpu.stat            # throttling

# 4. Is it memory?
perf stat -e page-faults,minor-faults,major-faults -p <pid>
grep -E 'compact|thp' /proc/vmstat     (twice, diff)
numastat -p <pid>

# 5. Is it frequency or thermal?
turbostat --interval 1                 # look for frequency dips aligned with the pauses

# 6. Correlate: timestamp the application pauses and the system events on the same clock.
#    A bpftrace script that prints the kernel stack (kstack) each time the hot thread is switched
#    out is usually the decisive evidence; add ustack for the user-space call path.
bpftrace -e 'tracepoint:sched:sched_switch /args.prev_pid == 1234/ { print(kstack); }'
#    (1234 stands for the thread id; `args.field` and print(kstack) as in the bpftrace 0.27.1 manual)
```

The rule that saves the most time: **do not tune anything until the pause is attributed.** The list
in §1 has more than a dozen entries; a guess is rarely right, and each guess costs a deployment.
