# Linux CPU isolation: taking the kernel off a core

How to give one thread a CPU that nothing else uses, what each setting removes, what it costs, and how
to undo it. The scheduling policy of the thread is in `linux-scheduling-and-realtime.md`; power states,
memory settings and firmware are in `power-memory-firmware.md`; proving that it worked is in
`verifying-isolation.md`.

**Who runs these commands.** Everything here changes the whole machine: kernel boot parameters, writes
under `/proc` and `/sys`, cgroup directories, a system service. Most of it needs root and part of it
needs a reboot. The commands are shown so they can be explained and reviewed; the user or the machine's
administrator decides and runs them. None of the shell commands in this file was executed for this
skill ("not executed here"): each name, value and path was checked on 2026-11-27 against the kernel
documentation of Linux 7.3 (`Documentation/` in the kernel tree at tag v7.3, the same text as
docs.kernel.org) and the manual page of the tool. Read the current value before changing anything, and
write it down.

Kernel versions used as reference points: 7.3 is the current stable series; 6.12 and 6.18 are the two
newest long-term series (kernel.org, 2026-11-27).

## 1. What "noise" is

The kernel's CPU isolation document (`Documentation/admin-guide/cpu-isolation.rst`, new in Linux 7.1)
defines the goal as leaving a CPU to one workload without undesired kernel code running on it, and
sorts the interference into two kinds:

- **asynchronous**: interrupts, timers, and preemption by workqueue workers and kernel threads;
- **synchronous**: system calls and page faults, which the thread itself asks for.

Isolation settings only deal with the first kind. The second kind is the program's job: a thread that
makes a system call or takes a page fault on an isolated CPU brings the kernel back, and with
`nohz_full` it pays more for the entry than on an ordinary CPU (section 4). That is why isolation is
always paired with the in-process work of `thread-setup-cpp.md` (no faults, no system calls in the
steady state).

**Housekeeping** is the kernel's word for the work that must still be done somewhere: unbound
workqueues, unbound timers, RCU callbacks, the remote scheduler tick, statistics. A housekeeping CPU is
one that is not isolated. There must always be at least one online; the document recommends more on
large machines, for example one per NUMA node. Isolation therefore moves load onto the housekeeping
CPUs, and those need capacity for it.

## 2. The four mechanisms and what each one removes

| Mechanism | Removes from the isolated CPUs | Interface | Reversible at run time |
|---|---|---|---|
| Scheduler-domain isolation | load balancing (no task migrates to or from the CPU unless its affinity says so); as a side effect unbound workqueues and unbound kernel threads | cpuset isolated partition (cgroup v2), or `isolcpus=domain,<list>` at boot | cpuset: yes; `isolcpus`: no |
| IRQ isolation | device interrupts | `/proc/irq/<n>/smp_affinity_list`, `irqaffinity=` at boot, `isolcpus=managed_irq,<list>` | yes, except managed interrupts |
| Full dynticks | the periodic scheduler tick while exactly one task runs; global timer callbacks | `nohz_full=<list>` at boot (kernel built with `CONFIG_NO_HZ_FULL=y`) | no |
| RCU callback offloading | RCU callbacks run in softirq context on the CPU | `rcu_nocbs=<list>` at boot (`CONFIG_RCU_NOCB_CPU=y`); implied by `nohz_full` | no for a list given at boot |

The kernel's housekeeping code names the same split (`Documentation/core-api/housekeeping.rst`):
`HK_TYPE_DOMAIN` (load balancing, unbound workqueues and timers), `HK_TYPE_KERNEL_NOISE` (remote
scheduler tick, vmstat, lockup watchdog; set by `nohz_full=` or `isolcpus=nohz`),
`HK_TYPE_MANAGED_IRQ`.

### `isolcpus=` and its relation to cpusets

Format: `isolcpus=[flag-list,]<cpu-list>` with the flags `domain` (the default), `nohz` and
`managed_irq`.

- Up to and including Linux 7.1 the parameter's documentation carried the line "Deprecated - use
  cpusets instead" (present in the `kernel-parameters.txt` of 6.6, 6.12, 6.18, 7.0 and 7.1). In 7.2 and
  7.3 the line is gone; the text now says that domain isolation done this way is irreversible (a CPU
  cannot be brought back into the scheduler domains until the next boot) and tells the reader to use
  cpusets for a configuration that can change at run time. The CPU isolation document says the same:
  cpuset isolated partitions are recommended because they are tunable at run time, `isolcpus=domain`
  is the less flexible alternative.
- So: on a machine whose set of latency-critical cores never changes between boots, `isolcpus` still
  works and is simple. On a machine managed by an orchestrator, or one that must change the split
  without a reboot, use a cpuset partition. Do not do both for the same CPUs unless you mean it: CPUs
  isolated with `isolcpus` can only be placed in an *isolated* partition afterwards (cgroup v2
  document).
- `isolcpus=managed_irq,<list>` is the only way to steer **managed** interrupts (the per-queue
  interrupts of NVMe and many multi-queue NICs, whose affinity the kernel sets and `/proc/irq` cannot
  change). It is best effort: it only helps when a queue's mask contains both isolated and housekeeping
  CPUs. A queue whose mask is entirely isolated CPUs still interrupts them, but only for I/O submitted
  from those CPUs.
- `isolcpus=nohz,<list>` is documented as equivalent to `nohz_full=<list>`.

Read back after boot (all read-only files):

```bash
cat /sys/devices/system/cpu/isolated       # CPUs isolated by isolcpus= (not the cpuset ones)
cat /sys/devices/system/cpu/nohz_full      # CPUs in full-dynticks mode
cat /sys/devices/system/cpu/housekeeping   # housekeeping CPUs when nohz_full= or isolcpus=nohz is set
                                           # (file dated October 2025 in the ABI document; absent on older kernels)
cat /proc/cmdline                          # what the kernel was actually booted with
```

### cpuset isolated partitions (cgroup v2)

The run-time interface. `cpuset.cpus.partition` of a non-root cgroup takes `member` (the default),
`root` (a separate scheduling domain) or `isolated` (a partition without load balancing whose CPUs are
also excluded from unbound workqueues). The kernel's own example isolates CPU 7:

```bash
# Not executed here. From Documentation/admin-guide/cpu-isolation.rst; root, cgroup v2 at /sys/fs/cgroup.
cd /sys/fs/cgroup
echo +cpuset > cgroup.subtree_control      # enable the cpuset controller for children
mkdir rt && cd rt
echo 7 > cpuset.cpus
echo isolated > cpuset.cpus.partition
cat cpuset.cpus.partition                  # must read "isolated"; "isolated invalid (<reason>)" means it did not take
cat /sys/fs/cgroup/cpuset.cpus.isolated    # root cgroup: every CPU in an isolated partition
# A process joins by writing its PID to rt/cgroup.procs. Undo: echo member > cpuset.cpus.partition
```

Facts from the cgroup v2 document that decide whether it works:

- The file is owned by the parent cgroup and cannot be delegated; a partition is *valid* only if its
  parent is a valid partition root (a "local" partition) or the exclusive CPUs were set down the
  hierarchy with `cpuset.cpus.exclusive` (a "remote" partition). Always read the file back.
- Hotplug or a later change to `cpuset.cpus` can turn a valid partition invalid; the file is pollable,
  so a supervisor can watch it instead of assuming.
- No load balancing means what it says: with several CPUs in an isolated partition, every thread must
  be bound to its CPU explicitly. Two threads left on the same CPU stay there.
- A partition does not stop the tick and does not offload RCU. Those two remain boot parameters, so
  the usual combination is `nohz_full=` (which implies RCU offloading) at boot plus a cpuset partition
  at run time. The kernel's full example uses exactly that: `nohz_full=7 irqaffinity=0-6
  isolcpus=managed_irq,7 nosmt` on the command line and a cpuset partition for CPU 7.
- `rcu_nocbs` with no list (`rcu_nocbs` alone on the command line) offloads no CPU at boot but lets
  the mode be toggled later through cpusets (kernel-parameters.txt).

## 3. Interrupts

```bash
# Read-only: which interrupts fire on which CPU, and where each one is allowed to go.
cat /proc/interrupts
cat /proc/irq/default_smp_affinity         # mask given to interrupts registered from now on
cat /proc/irq/44/smp_affinity_list         # allowed CPUs of IRQ 44, as a list (smp_affinity: the same as a mask)
cat /proc/irq/44/effective_affinity_list   # where it is actually delivered

# Not executed here; root. Move one interrupt to the housekeeping CPUs 0-3:
echo 0-3 > /proc/irq/44/smp_affinity_list  # refused (EPERM) for a managed interrupt
```

- `irqaffinity=<cpu-list>` on the command line sets the default mask from the first interrupt on.
  Without it, an interrupt registered at boot can land on a CPU you later isolate.
- **irqbalance** rewrites affinities periodically. Its manual page documents three ways to live with
  it: `--banirq=<n>` (it leaves that interrupt to manual settings), `--banmod=<module>`, and the
  environment variable `IRQBALANCE_BANNED_CPULIST` (CPUs it never assigns interrupts to). When that
  variable is not set, irqbalance uses the isolated and adaptive-ticks CPUs as the banned set, so on a
  machine booted with `isolcpus`/`nohz_full` a current irqbalance already keeps away from them.
  Stopping the service is the other option; then every affinity is yours to maintain. The older
  variable `IRQBALANCE_BANNED_CPUS` (a mask) is marked for removal in the manual page.
- The interrupts that serve the hot path are the exception: a NIC queue's interrupt belongs on the
  core that consumes that queue, or is not used at all when the thread busy-polls. That decision is in
  `.claude/skills/cpp-low-latency-networking/references/nic-and-host-tuning.md`.
- Some interrupts never move: the local timer (`LOC`), inter-processor interrupts (`RES`
  rescheduling, `CAL` function calls, `TLB` shootdowns), NMIs. They are removed by removing their
  cause: the tick by `nohz_full`, shootdowns by not unmapping memory in the process
  (`.claude/skills/cpp-memory-allocators/references/os-memory.md`), function-call IPIs by not running
  the kernel work that sends them.

## 4. Full dynticks: `nohz_full`

`nohz_full=<list>` stops the tick on a listed CPU "whenever possible". The conditions, from
`Documentation/timers/no_hz.rst` and the CPU isolation document:

- **One runnable task on the CPU.** With two, the tick comes back, because preemption needs it.
- No POSIX CPU timers armed by that task, no more perf events pending than the hardware can hold.
- A stable clocksource: the architecture must not need the clocksource watchdog for the TSC.
- The boot CPU is forced out of the list to keep time. `nohz_full` CPUs get their RCU callbacks
  offloaded automatically, as if listed in `rcu_nocbs=`.

What it costs, as the kernel document states it ("the most invasive isolation feature"):

- every kernel entry and exit on such a CPU (system call, exception, interrupt) is more expensive,
  because the kernel must tell RCU that the CPU left or entered user space and account CPU time at the
  boundary instead of from the tick;
- RCU callback processing becomes threaded and locked, which is slower overall;
- a housekeeping CPU runs a residual 1 Hz scheduler tick on behalf of each isolated CPU.

The consequence for design: `nohz_full` pays off only for a thread that stays in user space (busy
polling, kernel-bypass I/O, pure computation). A thread that makes system calls in its steady state can
get slower with it. Measure both ways; `perf bench syscall basic` gives the entry and exit cost on the
target.

To find out why the tick did not stop, the document points at the `tick_stop` tracepoint
(`/sys/kernel/tracing/events/timer/tick_stop`), whose record names the reason.

## 5. What is left after the four mechanisms

| Source | What to know | Setting (kernel document) |
|---|---|---|
| Unbound workqueues | Excluded from CPUs isolated with `isolcpus=domain` or an isolated cpuset partition. With `nohz_full` alone they are **not**: the global mask must be set by hand | `/sys/devices/virtual/workqueue/cpumask` (kernel-parameters.txt, under `isolcpus=nohz`); `workqueue.unbound_cpus=` at boot |
| Per-CPU kernel threads | Bound to their CPU, cannot be moved. `Documentation/admin-guide/kernel-per-CPU-kthreads.rst` lists each family with the way to avoid waking it: `irq/<n>-<name>` threads follow the interrupt's affinity; `kworker/<cpu>:<id>` bound workers run only when something on that CPU queues work | remove the cause, per thread family |
| RCU kernel threads | `rcu_nocb_poll` makes the offload threads poll instead of being woken by the offloaded CPU: one wake-up fewer on the isolated CPU, more work on housekeeping CPUs. `rcutree.kthread_prio=` sets the real-time priority of RCU threads | boot parameters |
| vmstat updates | Per-CPU statistics are folded every `vm.stat_interval` seconds (default 1). On `nohz_full` CPUs this work is part of what `HK_TYPE_KERNEL_NOISE` moves away | `vm.stat_interval` (sysctl); TuneD's network-latency profile sets 10 |
| Lockup watchdogs | The soft-lockup detector is a per-CPU high-resolution timer and thread; the hard-lockup detector (x86) is a periodic NMI from a performance counter. `kernel.watchdog_cpumask` excludes `nohz_full` CPUs by default. Costs of turning them off: a hung CPU is no longer reported | `kernel.watchdog`, `kernel.soft_watchdog`, `kernel.nmi_watchdog` (0 or 1), `kernel.watchdog_thresh` (default 10 s; soft threshold is twice that); `nowatchdog`, `nosoftlockup`, `nmi_watchdog=0` at boot |
| Timer migration | `kernel.timer_migration` (default 1) tries to move timers away from idle CPUs so they stay idle longer. It is about power, not isolation; TuneD's latency profile sets 0 | sysctl |
| Tick alignment | `skew_tick=1` offsets the tick of each CPU so they do not all fire together and contend on the same locks; documented as increasing power use and meant for jitter-sensitive workloads | boot parameter |
| Clocksource watchdog | On x86 a periodic check of the TSC against another clock. `tsc=nowatchdog` disables it "in situations with strict latency requirements"; `tsc=reliable` also skips the boot-time checks. Only on hardware whose TSC is known to be good | boot parameter |
| The other hardware thread | SMT siblings share the core's execution resources; the isolation document's checklist says to avoid SMT "to prevent your hardware thread from being preempted by another one" | `nosmt` at boot; `/sys/devices/system/cpu/smt/control` (`on`, `off`, `forceoff`) at run time; or leave the sibling idle and isolated. Siblings are listed in `/sys/devices/system/cpu/cpu<N>/topology/core_cpus_list` (`thread_siblings_list` is the deprecated name) |

Speculative-execution mitigations (`mitigations=`) change the cost of every kernel entry. Turning them
off is a security decision for the machine's owner, not a tuning knob for this skill; the cheaper and
safer route is not to enter the kernel on the hot path.

## 6. A layout that works, and the order to build it

For a machine with CPUs 0-15 on one NUMA node, critical threads on 8-15:

```bash
# Kernel command line (bootloader configuration; reboot). Not executed here.
nohz_full=8-15 irqaffinity=0-7 isolcpus=managed_irq,8-15
#   nohz_full also offloads RCU callbacks of 8-15. Add rcu_nocb_poll only if measurement asks for it.
# Then at run time, as root: an isolated cpuset partition holding 8-15 (section 2),
# /sys/devices/virtual/workqueue/cpumask left to the kernel (the partition excludes its CPUs),
# and one pinned thread per CPU.
```

1. Measure first (`verifying-isolation.md`): which CPUs, which noise, how large.
2. Keep the housekeeping set generous: every interrupt and kernel thread you move lands there, and so
   do all the non-critical threads of your own process (logging, timers, management).
3. Choose CPUs by topology: same NUMA node as the memory and the NIC, whole physical cores, not
   CPU 0 (the boot CPU cannot be `nohz_full`).
4. Apply one mechanism at a time and measure after each. A setting that changes nothing measurable is
   removed again: each one has a cost in the table above.
5. Pin, then verify with `rtla osnoise` and `/proc/interrupts` that the CPUs are quiet with the real
   workload running.

**TuneD.** On distributions that ship it, the `cpu-partitioning` profile does this layout from one
variable (`isolated_cores`): its definition file sets `nohz_full=` and `rcu_nocbs=` for the isolated
cores, writes the workqueue masks, bans the cores in irqbalance and sets the affinity of systemd to the
rest; it includes `network-latency`, which includes `latency-performance` (performance governor, a
latency request that keeps CPUs in shallow idle states, `vm.swappiness=10`; `network-latency` adds
transparent huge pages off, NUMA balancing off, `kernel.nmi_watchdog=0`, `vm.stat_interval=10`,
`kernel.timer_migration=0`). Values read from the profile files in the TuneD repository on
2026-11-27. It is still a machine-wide change made by the user; read the profile before applying it,
because it also adds `intel_pstate=disable` and other settings you may not want.

## 7. Cost summary

| Setting | Cost |
|---|---|
| Any isolation | Fewer CPUs for everything else; the system's load is less evenly spread (stated in the kernel document) |
| `isolcpus=domain` | Fixed until reboot; a thread started there by mistake is never balanced away |
| cpuset isolated partition | Can become invalid silently unless the file is read back or watched |
| `nohz_full` | Dearer kernel entry and exit on those CPUs; slower RCU; one housekeeping CPU carries the 1 Hz remote tick; needs a kernel built for it |
| `rcu_nocbs`, `rcu_nocb_poll` | Callback processing moves to threads that need CPU time elsewhere; polling costs energy |
| IRQ affinity by hand | Must be maintained across device resets and driver reloads; wrong for the queue that feeds the hot thread |
| Watchdogs off | Lockups on those CPUs go unreported |
| `nosmt` | Half the logical CPUs |

## Sources

Linux 7.3 documentation: `admin-guide/cpu-isolation.rst`, `core-api/housekeeping.rst`,
`admin-guide/kernel-parameters.txt` (`isolcpus`, `nohz_full`, `rcu_nocbs`, `rcu_nocb_poll`,
`irqaffinity`, `skew_tick`, `tsc`, `nosmt`, `nowatchdog`, `nmi_watchdog`, `workqueue.unbound_cpus`,
`rcutree.kthread_prio`), the same file at tags v6.6, v6.12, v6.18, v6.19, v7.0, v7.1 and v7.2 for the
deprecation line, `admin-guide/cgroup-v2.rst` (cpuset), `timers/no_hz.rst`,
`core-api/irq/irq-affinity.rst`, `admin-guide/kernel-per-CPU-kthreads.rst`,
`admin-guide/sysctl/kernel.rst`, `admin-guide/sysctl/vm.rst`, `admin-guide/lockup-watchdogs.rst`,
`ABI/testing/sysfs-devices-system-cpu`, `ABI/stable/sysfs-devices-system-cpu`, `kernel/irq/proc.c` (the files under `/proc/irq/<n>/`). irqbalance manual page
(`irqbalance.1` in the project's repository). TuneD profile files `cpu-partitioning`,
`network-latency`, `latency-performance` (`tuned.conf`, project repository). kernel.org release list.
