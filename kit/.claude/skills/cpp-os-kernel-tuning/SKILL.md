---
name: cpp-os-kernel-tuning
description: Operating-system and kernel tuning for latency-critical C++ on Linux, and the C++ code that goes with it - what the kernel, the hardware and the orchestrator take from a hot thread and how to stop it (isolcpus and cpuset isolated partitions, nohz_full, rcu_nocbs, irqaffinity and irqbalance, housekeeping CPUs, watchdogs, timer migration, SMT), scheduling classes and real-time policies (SCHED_FIFO, SCHED_RR, SCHED_DEADLINE, EEVDF, RT throttling and the fair server, priority inheritance, PREEMPT_RT), idle and frequency states, transparent huge pages, swappiness, KSM, NUMA balancing, SMIs and firmware, measuring noise and wake-up latency (rtla osnoise and timerlat, hwlat, cyclictest, perf sched, /proc/interrupts), complete C++ programs for affinity, scheduling policy, memory locking and pre-faulting, timerfd, eventfd and signalfd, clock_nanosleep loops, capabilities and cgroup v2 limits, POSIX and Win32 counterparts with Abseil and Boost.System, eBPF with libbpf and CO-RE, sched_ext, kernel modules and drivers in outline, virtual machines and containers (KVM, QEMU, vCPU pinning, virtio, SR-IOV, Docker options, minimal images), and Kubernetes, Slurm, KEDA and Terraform for latency-sensitive placement. Use when a C++ service needs bounded latency on a machine you can tune, when reviewing or proposing host, container or cluster settings for one, when a process must check at start-up what CPUs, memory and privileges it was given, or when deciding whether to put code into the kernel.
---

# Operating-system and kernel tuning for low-latency C++

This skill is about the part of latency that the program does not control directly: the kernel, the
hardware, the hypervisor and the cluster manager. Its position: a hot thread that runs on a CPU nobody
else uses, with its memory locked and pre-faulted, makes no system call and takes no fault in its
steady state; everything else on the machine is arranged so that it stays that way, and a measurement
proves it. Each setting has a cost, and each reference file states it next to the setting.

Every fact was checked against primary sources between 2026-11-27 and 2026-11-30: the Linux 7.3
documentation and sources (kernel.org; 7.3 is the current stable series, 6.12 and 6.18 the newest
long-term ones), the man-pages project, the rtla, rt-tests, cpupower and turbostat manuals, Microsoft
Learn, the Boost, Abseil, libbpf and scx repositories, the QEMU, libvirt and Docker documentation, the
Kubernetes 1.37, Slurm 26.11 and KEDA 2.21 documentation, and the Terraform and AWS provider pages.
Each reference file lists its sources. Thirteen C++ programs and one BPF program are complete and were
compiled without warnings on GCC 16.2 and Clang 23.1 (MSVC 19.51 for the Windows and portable ones);
the Linux programs other than the BPF loader were run on Compiler Explorer, whose sandbox has no
privileges, so each program's refusal path (`EPERM`, a missing file) is the path that was exercised. No shell command, tuning
setting, BPF program, manifest or job was executed or applied: each says "not executed here".

**Who changes the machine.** Boot parameters, sysctls, writes under `/proc` and `/sys`, cgroup
directories, IRQ affinity, firmware settings, kubelet configuration and infrastructure changes are
machine-wide or cluster-wide. They belong to the machine's owner: propose them with the measurement
that justifies them, never apply them from code, a build or a test (`.claude/rules/cpp/hot-path.md`).
Loading a BPF program, a BPF scheduler or a kernel module is the user's decision on the user's
machine.

## Reference files

| File | Read it for |
|---|---|
| `references/linux-cpu-isolation.md` | the four isolation mechanisms (domain isolation with `isolcpus` or a cpuset isolated partition, IRQ affinity, `nohz_full`, RCU offloading) with what each removes and costs; the `isolcpus` deprecation note and its removal in 7.2; irqbalance; what is left (workqueues, per-CPU kthreads, vmstat, watchdogs, timer migration, `skew_tick`, clocksource watchdog, SMT); a layout and the order to build it; TuneD's `cpu-partitioning` profile |
| `references/linux-scheduling-and-realtime.md` | scheduling classes and their order, EEVDF, permissions (`CAP_SYS_NICE`, `RLIMIT_RTPRIO`, `RLIMIT_RTTIME`); setting `SCHED_FIFO` and `SCHED_DEADLINE` from C++; RT throttling and the fair server (6.12 and later); priority inversion and a priority-inheritance mutex for `std::scoped_lock`; preemption models and PREEMPT_RT (mainline since 6.12) and when it helps |
| `references/power-memory-firmware.md` | idle states and the four ways to limit them (`/dev/cpu_dma_latency`, per-CPU QoS, per-state disable, `intel_idle.max_cstate`), `idle=poll`; frequency drivers, governors and turbo; THP, khugepaged, swappiness, compaction, `numa_balancing`, `zone_reclaim_mode`, KSM; SMIs, firmware settings, PCIe ASPM, resctrl, clocksource |
| `references/thread-setup-cpp.md` | the start-up sequence; complete programs for affinity, `mlockall` with pre-faulting and a fault count, a `timerfd` + `eventfd` + `signalfd` epoll loop, capabilities and limits with a CPU latency QoS holder, and reading cgroup v2 limits and throttling counters |
| `references/verifying-isolation.md` | `rtla osnoise`, `rtla hwnoise`, the `hwlat` tracer and `hwlatdetect`, `rtla timerlat`, `cyclictest`, `/proc/interrupts`, `perf sched`, the tracefs recipe; an in-process noise monitor and a `clock_nanosleep` lateness histogram; what "verified" means |
| `references/platforms-and-portability.md` | what is POSIX, what is Linux only, the Win32 counterparts (affinity and processor groups, CPU Sets, priority classes, `VirtualLock`, large pages, high-resolution waitable timers) with a compiled Windows program; one interface over both with `std::error_code`; what Boost.System and Abseil do and do not cover |
| `references/kernel-side-programming.md` | choosing between BPF, sched_ext, VFIO and a module; libbpf program types, maps, verifier limits, CO-RE, a BPF program with a C++ loader; what a probe costs the traced code; `sched_ext`; modules, the absence of a stable in-kernel API, taint; the driver model, VFIO and SR-IOV; Rust in the kernel |
| `references/virtualization-and-containers.md` | KVM, QEMU and libvirt settings for dedicated guests (vCPU pinning, emulator threads, huge pages, locked memory, halt polling); emulated, virtio, vhost and passthrough devices; measuring the virtualisation tax (steal time, exits); namespaces and cgroups; Docker run options and the default seccomp profile; minimal images for C++ binaries; QEMU for cross-architecture tests |
| `references/orchestration.md` | what an orchestrator decides and what only the host can; Kubernetes Guaranteed QoS, static CPU manager and its options, topology manager, memory manager, huge pages, device plugins, SR-IOV and Multus, privileges, with kubelet and pod fragments; a compiled start-up check of cores and NUMA placement; Slurm binding options; KEDA and Terraform in outline |

## 1. What the operating system takes from a hot thread

The kernel's isolation document sorts interference into two kinds. **Asynchronous** noise comes to the
thread: interrupts, the scheduler tick, timers, kernel threads and workqueues, other tasks, firmware.
**Synchronous** noise is asked for by the thread: system calls and page faults. Tuning the machine
removes the first kind; only the program removes the second.

| Source | How to see it | Where |
|---|---|---|
| Another task or kernel thread on the CPU | `nonvoluntary_ctxt_switches` in `/proc/<pid>/task/<tid>/status`, `perf sched latency`, `rtla osnoise` "Thread" count | `linux-cpu-isolation.md`, `verifying-isolation.md` |
| Device interrupts, the tick, IPIs, TLB shootdowns | `/proc/interrupts` read twice per CPU; `rtla osnoise` "IRQ" count | `linux-cpu-isolation.md` sections 3 to 5 |
| Page faults (first touch, copy-on-write, NUMA balancing, compaction) | `getrusage(RUSAGE_THREAD)`, `perf stat -e minor-faults,major-faults` | `thread-setup-cpp.md` section 3, `power-memory-firmware.md` section 3 |
| System calls on the hot path | `perf stat -e raw_syscalls:sys_enter -t <tid>`, `strace -c` | `thread-setup-cpp.md` section 4 |
| Wake-up delay of a sleeping thread (idle-state exit, scheduler, interrupt latency) | `rtla timerlat`, `cyclictest`, the in-process lateness histogram | `verifying-isolation.md` section 4 |
| Priority inversion behind a lock | the waiting thread's latency equals the holder's critical section | `linux-scheduling-and-realtime.md` section 6 |
| Frequency changes and turbo budget | `turbostat` `Bzy_MHz` per CPU | `power-memory-firmware.md` section 2 |
| Firmware (SMIs) | `rtla hwnoise`, `hwlat`, `turbostat` `SMI` column | `power-memory-firmware.md` section 4 |
| CPU quota of a container | `nr_throttled` and `throttled_usec` in `cpu.stat` | `thread-setup-cpp.md` section 6, `orchestration.md` |
| The hypervisor | steal time in `/proc/stat`, `perf kvm stat` | `virtualization-and-containers.md` section 3 |

Report every one of these as a distribution up to the maximum over a run of hours, not as an average:
an isolation defect that fires once a minute is invisible in a ten-second test.

## 2. Decide in this order

1. **Measure first**, with the production workload and the settings production has: noise on the
   candidate CPUs (`rtla osnoise`), wake-up latency for threads that sleep (`rtla timerlat`), faults
   and context switches of the hot thread. Name the largest source before changing anything.
2. **Fix the program before the machine.** No allocation, no system call, no lock that sleeps and no
   first-touch fault in the steady state (`thread-setup-cpp.md`;
   `.claude/skills/cpp-memory-allocators/SKILL.md`). Isolation cannot remove noise the thread asks for.
3. **Choose the thread design**: one that never sleeps (busy polling on an isolated CPU, where
   isolation matters and PREEMPT_RT adds little) or one that sleeps and is woken (where idle states,
   interrupt latency and a real-time policy matter, and PREEMPT_RT may help). Measure the one you chose.
4. **Prepare the host**, one mechanism at a time, measuring after each: housekeeping CPUs, isolation
   (`nohz_full`, cpuset partition or `isolcpus`), interrupt affinity, idle-state limits on the
   critical CPUs, THP and NUMA balancing. Remove a setting that changed nothing measurable.
5. **Start the process correctly**: check privileges and limits, create non-critical threads first,
   lock and pre-fault memory, pin each critical thread inside the allowed mask, set its policy last,
   warm up (`thread-setup-cpp.md` section 1).
6. **Place it correctly** in a container or cluster: exclusive whole cores on one NUMA node, no CPU
   quota, the needed capabilities only (`virtualization-and-containers.md`, `orchestration.md`), and
   check at start-up that the placement is what was asked for.
7. **Prove it and keep the proof**: the measurements of `verifying-isolation.md` section 7, repeated
   after every kernel, firmware, hardware or orchestrator change.

## 3. Rules

### Measurement

- Measure with the tool that matches the thread: `osnoise` for a thread that spins, `timerlat` or
  `cyclictest` for one that sleeps. Run `cyclictest` with `--default-system`, or it writes 0 to
  `/dev/cpu_dma_latency` for the run and hides the idle-state wake-up cost production will pay.
- Percentiles to p99.99 and the maximum, the run's duration, the kernel version and the settings go
  with every number. A result from a shared virtual machine says nothing about the target.

### Host

- Leave housekeeping CPUs with capacity: every interrupt, kernel thread and non-critical thread you
  move lands there. Keep the boot CPU (normally CPU 0) for housekeeping: the kernel forces it out of
  the `nohz_full` list to keep time.
- Prefer a cpuset isolated partition where the split must change without a reboot or an orchestrator
  manages the machine; `isolcpus=domain` is fixed until reboot, and its documentation pointed to
  cpusets up to Linux 7.1. Read `cpuset.cpus.partition` back: an invalid partition fails silently.
- `nohz_full` only pays for a thread that stays in user space; it makes each kernel entry dearer.
- Limit idle states on the critical CPUs only, and measure the achieved frequency afterwards.
- Do not turn off speculative-execution mitigations or the real-time throttling safety net as a
  tuning step; remove the cause of the kernel entry or the fair-class task instead.

### Process

- Read the allowed CPU mask and pin inside it; never hard-code host CPU numbers.
- Verify, do not assume, that the hot thread, its memory and its NIC share one NUMA node: the NIC's
  node in `/sys/class/net/<if>/device/numa_node`, the CPU's node (the placement check in
  `orchestration.md` section 3), the pages' node in `/proc/<pid>/numa_maps` after warm-up
  (`.claude/skills/cpp-memory-allocators/references/os-memory.md`).
- Lock memory (`mlockall(MCL_CURRENT | MCL_FUTURE)`) after configuring the allocator, pre-fault
  stacks and heaps, and prove zero faults in the steady state with the thread's own counters.
- Real-time priority only for a thread with bounded work per cycle or a dedicated isolated CPU; check
  every call and decide what failure means (stop, or run degraded and say so loudly).
- Use a priority-inheritance mutex where a real-time thread must share a lock, and better, share
  nothing that needs one.
- Timers, shutdown and control messages go through descriptors (`timerfd`, `eventfd`, `signalfd`)
  on a non-critical thread; the hot thread polls a flag.

### Containers and clusters

- A container's CPU quota stops every thread of the group when it runs out: confine with a cpuset,
  not with a quota. Read `cpu.max` and `cpu.stat` inside the container and log them.
- Add the one capability needed (`SYS_NICE`, `IPC_LOCK`) after dropping all; check the seccomp
  profile before blaming the code when a call returns `EPERM` only in a container.
- In Kubernetes: Guaranteed QoS with integer CPUs, the static CPU manager with `full-pcpus-only`,
  `single-numa-node` topology, the memory manager, and host isolation of everything else. In Slurm:
  `--hint=nomultithread`, `--cpu-bind=verbose,...`, `--mem-bind=local`, and pin threads inside the
  task's mask.

### Kernel-side code

- Prefer, in order: a BPF program (verified, removable), `sched_ext` for a policy for the
  non-real-time part of the machine, VFIO for a device, and a kernel module last. There is no C++ in
  the kernel and no stable in-kernel API for an out-of-tree module.
- A probe runs on the CPU and in the context of the code that hits it: attach to the rarest event
  that answers the question, and measure with and without it.

## 4. Common mistakes

- Pinning a thread and calling it isolated. Pinning says where a thread may run, not what else runs
  there, and it changes no priority.
- Isolating CPUs and then logging, allocating or calling `epoll_wait` from the hot thread on them.
- Setting `SCHED_FIFO` 99 on a thread that never blocks on a CPU that still has kernel work queued.
- Turning on every setting from a tuning guide at once, so that nobody knows which one mattered and
  each one's cost stays in place.
- Measuring for ten seconds on an idle machine, with the tool's own QoS request keeping CPUs in
  shallow idle states, and reporting the mean.
- Expecting `cpu.max` to bound a `SCHED_FIFO` thread, or a Kubernetes CPU limit to give exclusive
  cores without the static CPU manager.
- Assuming a container image or a pod spec carries the host tuning. Boot parameters, interrupts and
  firmware settings are the host's, whatever the manifest says.
- Benchmarking under QEMU's TCG emulation, or in a guest whose vCPUs are not pinned.

## 5. Proof to keep with a release

- The host's settings with their values before and after (`/proc/cmdline`, the sysctls and sysfs
  files read in the reference files), the kernel version, the firmware version.
- `rtla osnoise` and, for sleeping threads, `rtla timerlat` or `cyclictest` histograms with the
  maximum, from a run of hours under production load.
- `/proc/interrupts` deltas for each isolated CPU.
- The application's own start-up log: allowed CPUs and their topology, memory nodes, capabilities,
  limits, cgroup limits, whether `mlockall` and the real-time policy succeeded.
- The steady-state counters: page faults, involuntary context switches, system calls, `nr_throttled`.

## 6. Trade-offs to state

| Technique | What it costs |
|---|---|
| CPU isolation | CPUs lost to everything else; the remaining load is less evenly spread |
| `nohz_full` | dearer kernel entry and exit, slower RCU callbacks, a 1 Hz remote tick on a housekeeping CPU |
| Real-time policy | a spinning thread can starve kernel work on its CPU; failure must be handled |
| PREEMPT_RT | throughput; a thread that never sleeps gains little |
| Idle states limited, `idle=poll` | power and heat; can lower the turbo frequency of the critical core |
| Turbo off | slower, more repeatable runs |
| `mlockall` | memory that cannot be reclaimed; mappings that fail beyond the limit |
| THP off, NUMA balancing off | no automatic huge pages or page migration for the rest of the machine |
| SMT off | half the logical CPUs |
| Exclusive cores in a cluster | capacity that other pods or jobs cannot use; slower and rarer scaling |
| Device passthrough, SR-IOV | the device belongs to one guest or pod; ties it to the host's hardware |

Each technique is justified by a measurement on the target that shows the cost it removes is larger
than the cost it adds.

## 7. Other platforms

- Windows has counterparts for affinity, priority, memory locking, large pages and high-resolution
  timers, and none for `isolcpus`, `nohz_full` or cpuset partitions in the documentation consulted
  (`platforms-and-portability.md`). macOS was not verified for this skill.
- The master guideline of this kit names Fuchsia (its Zircon kernel), Haiku and SerenityOS as
  operating systems written in C++. They were checked to exist and to be active in November 2026
  (Zircon kernel sources in C++ in the Fuchsia repository; Haiku R1/beta6 released 2026-08-26;
  SerenityOS, C++, commits on 2026-11-30). They are not targets of this skill: none of the Linux
  settings here applies to them.

## Related skills

- `.claude/skills/low-latency-hpc-engineering/SKILL.md`, with
  `references/os-and-kernel-tuning.md` (the overview this skill deepens) and
  `references/schedulers-and-clusters.md` (Slurm, Kubernetes for batch, Kueue, KEDA).
- `.claude/skills/cpp-memory-allocators/SKILL.md`: huge pages, NUMA binding and the start-up sequence
  for critical memory (`references/os-memory.md`).
- `.claude/skills/cpp-lock-free-concurrency/SKILL.md`: what replaces the lock a real-time thread must
  not wait on.
- `.claude/skills/cpp-low-latency-networking/SKILL.md`: NIC queues, interrupt coalescing, busy
  polling and kernel bypass (`references/nic-and-host-tuning.md`, `references/kernel-bypass.md`).
- `.claude/skills/cpp-computer-architecture/SKILL.md`: which CPUs to choose (`references/thread-placement.md`).
- `.claude/skills/cpp-profiling-observability/SKILL.md`: `perf`, bpftrace and latency histograms.
- `.claude/skills/cpp-debugging/SKILL.md`: RealtimeSanitizer for allocations and blocking calls in
  real-time code (`references/sanitizers-ub-threads-realtime.md`).
- `.claude/skills/cpp-compilers-codegen/SKILL.md`: eager binding and `-fno-plt` for the warm-up step.
- `.claude/skills/advanced-cpp-engineering/SKILL.md`: the wider design context.
