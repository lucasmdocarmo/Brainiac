# Power states, memory management and firmware: the other sources of pauses

An isolated CPU with a real-time thread can still stall: it wakes slowly from a deep idle state, its
clock frequency changes, the memory manager moves or reclaims its pages, or firmware takes the CPU
without telling the kernel. This file covers those settings, each with what it costs and how to read it
before changing it.

Everything here is machine-wide and belongs to the machine's owner; the commands are for review and
explanation and none was executed for this skill ("not executed here"). Names, values and defaults were
checked on 2026-11-27 against the Linux 7.3 documentation (`Documentation/admin-guide/pm/`,
`admin-guide/mm/`, `admin-guide/sysctl/`, `power/`, `trace/`) and the tools' manual pages in the kernel
tree (`cpupower`, `turbostat`). No duration is quoted: exit latencies, fault costs and firmware pauses
depend on the processor and the board, and each section names the tool that measures them on the
target.

## 1. Idle states (C-states)

An idle CPU is put into an idle state. Each state has two numbers that the kernel exports (`cpuidle`
document): the **exit latency**, the longest time the CPU needs to start executing again, and the
**target residency**, the idle time below which entering the state does not pay. Deeper states save
more power and have larger values of both. A thread that sleeps and is woken by an interrupt pays the
exit latency of whatever state its CPU was in; a thread that never sleeps does not.

Read first (no privilege needed for the sysfs files):

```bash
cpupower idle-info                                   # driver, governor, each state with latency and usage
ls /sys/devices/system/cpu/cpu8/cpuidle/             # state0, state1, ...: one directory per state
cat /sys/devices/system/cpu/cpu8/cpuidle/state*/name
cat /sys/devices/system/cpu/cpu8/cpuidle/state*/latency     # exit latency in microseconds
cat /sys/devices/system/cpu/cpu8/cpuidle/state*/residency   # target residency in microseconds
turbostat --interval 5                               # root: per-CPU residency in each state, frequency, SMI count
```

Ways to limit them, from the narrowest to the widest:

| Scope | Interface | Notes from the kernel document |
|---|---|---|
| One process, while it runs | open `/dev/cpu_dma_latency` and write a 32-bit integer (microseconds) | A CPU latency QoS request. The effective limit is the minimum of all open requests; the governor does not select states whose exit latency exceeds it. The request ends when the file is closed, so it cannot outlive the process. `thread-setup-cpp.md` has the RAII holder |
| One CPU | `/sys/devices/system/cpu/cpu<N>/power/pm_qos_resume_latency_us` | Per-CPU resume latency limit, a decimal string |
| One state on one CPU | write 1 to `/sys/devices/system/cpu/cpu<N>/cpuidle/state<M>/disable` | The only writable attribute of a state. It applies to that CPU only; other CPUs still use the state |
| All CPUs, by latency | `cpupower idle-set -D <latency>` | Disables every state with that exit latency or more; `-E` enables all again, `-d`/`-e <n>` one state |
| Boot | `intel_idle.max_cstate=<n>`, `processor.max_cstate=<n>` | Discards states deeper than index n for the `intel_idle` and `acpi_idle` drivers. `intel_idle.max_cstate=0` disables `intel_idle` and falls back to `acpi_idle`; `processor.max_cstate=0` means 1. `cpuidle.off=1` disables the subsystem |
| Boot, x86 | `idle=poll` | Idle CPUs spin instead of halting. The cpuidle document calls it "somewhat drastic": on Intel hardware it prevents the P-states that need other cores of the package to be idle, so it "may hurt single-thread computations performance as well as energy-efficiency". kernel-parameters.txt adds that it may interact badly with hyperthreading |

Costs to state when recommending any of these:

- Power and heat rise for every CPU kept out of deep states, all the time.
- Turbo frequencies depend on how many cores of the package are idle in deep states. Keeping all
  cores shallow can lower the peak frequency of the critical core. Limit states on the critical CPUs
  only (per-CPU interfaces), and measure the achieved frequency with `turbostat` (`Bzy_MHz`).
- A busy-polling thread never idles, so none of this affects its own CPU; it matters for the CPUs of
  threads that block (timers, interrupt-driven I/O) and for the sibling hardware thread.
- Measurement tools change the state themselves: `cyclictest` writes 0 to `/dev/cpu_dma_latency`
  unless `--default-system` is given (its manual page says this "obscures the fact that the system may
  require additional tuning"), and `rtla timerlat` has `--dma-latency`. Run the measurement with the
  setting production will have.

## 2. Frequency (P-states)

Read first: `cpupower frequency-info`, and
`cat /sys/devices/system/cpu/cpufreq/policy8/scaling_driver scaling_governor` in that directory.

- The generic `performance` governor requests the highest frequency within the policy limits;
  `powersave` the lowest (`cpufreq` document). The user sets it with
  `cpupower frequency-set -g performance` or by writing `scaling_governor`.
- With `intel_pstate` in active mode the names `performance` and `powersave` select the driver's own
  algorithms, which are not the generic governors; with hardware-managed P-states (HWP) the processor
  chooses, guided by `energy_performance_preference` (the strings in
  `energy_performance_available_preferences`). `intel_pstate=passive` makes it a plain driver for the
  generic governors and cannot be combined with HWP; `intel_pstate=disable` hands over to
  `acpi-cpufreq`. `amd_pstate=` has `passive`, `active` and `guided` modes with the same idea
  (kernel-parameters.txt).
- Turbo: `/sys/devices/system/cpu/intel_pstate/no_turbo` (1 = no turbo P-states; `intel_pstate` does
  not support the generic file) or `/sys/devices/system/cpu/cpufreq/boost` (0 = off) for drivers that
  support it; the file is absent otherwise.
- A frequency change is a short stall of the core, and a core's frequency also depends on what its
  neighbours do (turbo budgets, wide vector instructions on some processors). The isolation
  document's checklist says only that cpufreq "should be used and tuned with caution". The method:
  record `Bzy_MHz` per CPU with `turbostat` under production-like load for long enough to see dips, and
  correlate dips with latency outliers before changing anything.
- Disabling turbo makes runs repeatable and the machine slower. It is a benchmarking setting more
  often than a production one.

## 3. Memory management

The in-process half (locking, pre-faulting, huge pages, NUMA binding) is in `thread-setup-cpp.md`
and in `.claude/skills/cpp-memory-allocators/references/os-memory.md`. These are the system-wide
settings around it.

| Setting | Default and meaning (kernel document) | For latency-critical machines |
|---|---|---|
| Transparent huge pages: `/sys/kernel/mm/transparent_hugepage/enabled` | `always`, `madvise` or `never` (boot: `transparent_hugepage=`); per-size controls under `hugepages-<size>kB/enabled` | `madvise` lets a program opt in for the regions it chooses and keeps the rest of the machine out of it; `never` removes the feature. A process can opt out with `prctl(PR_SET_THP_DISABLE)` |
| THP `defrag` | `always`, `defer`, `defer+madvise`, `madvise`, `never`: whether a page fault may stall to compact memory for a huge page | Anything that lets a fault compact synchronously puts an unbounded stall in the fault path. Pre-faulted memory does not fault |
| `khugepaged` | Background thread that collapses small pages into huge ones; started when any THP size is enabled. Tunables under `transparent_hugepage/khugepaged/` (`scan_sleep_millisecs`, `pages_to_scan`, `defrag`) | Collapsing remaps pages of a running process. Explicit huge pages (hugetlbfs) are never touched by it |
| `vm.swappiness` | 0 to 200, default 60: the relative cost of swapping versus dropping file pages. At 0 the kernel still swaps once free and file-backed pages fall below the high watermark | It is a bias, not a switch. Locked pages (`mlockall`) are not swapped whatever the value; a machine with no swap device cannot swap. cgroup v2 `memory.swap.max` = 0 forbids swap for one group |
| `vm.stat_interval` | Seconds between per-CPU statistics updates, default 1 | See `linux-cpu-isolation.md` section 5 |
| `vm.compaction_proactiveness` | 0 to 100, default 20: background compaction; the document warns it can cause "latency spikes in unsuspecting applications". 0 disables it | Lower or 0 when explicit huge pages are reserved at boot and nothing needs run-time compaction |
| `vm.compact_unevictable_allowed` | 1 (0 on PREEMPT_RT): whether compaction may move locked pages, causing minor faults on them | 0 for processes that rely on `mlockall` |
| `kernel.numa_balancing` | Automatic NUMA balancing: the kernel periodically unmaps pages and uses the resulting faults to decide whether to migrate them. Values 0 (off), 1 (normal), 2 (memory tiering). Boot: `numa_balancing=enable|disable` | The document: "If the target workload is already bound to NUMA nodes then this feature should be disabled". Its faults land on the hot thread |
| `vm.zone_reclaim_mode` | 0: allocate from other nodes instead of reclaiming locally | Keep 0 unless strict locality is worth reclaim stalls |
| KSM: `/sys/kernel/mm/ksm/run` | 0 (default): `ksmd` stopped; 1: it scans and merges identical pages that were registered with `madvise(MADV_MERGEABLE)`; 2: stop and unmerge | A merged page is copy-on-write: the next write faults. Hypervisors enable it for guests; on a latency-critical host or guest keep `run` at 0, and in libvirt set `nosharepages` for the domain |

Read the current state without privilege:

```bash
cat /sys/kernel/mm/transparent_hugepage/enabled /sys/kernel/mm/transparent_hugepage/defrag
cat /sys/kernel/mm/ksm/run
sysctl vm.swappiness vm.stat_interval vm.compaction_proactiveness kernel.numa_balancing
grep -E 'thp_|compact_|numa_' /proc/vmstat      # read twice and subtract: activity during the interval
```

## 4. Firmware and hardware that the kernel cannot see

- **System management interrupts (SMIs)** on x86 are handled by firmware. The kernel's hardware
  latency document: the kernel "does not even know that they are occurring", and handlers can take
  "an inordinate amount of time". No kernel parameter removes them. They are reduced in the firmware
  set-up (power management, thermal and error-reporting features that poll through SMIs) and by the
  vendor's low-latency guidance, and they are measured with the `hwlat` tracer, `hwlatdetect` or
  `rtla hwnoise` (`verifying-isolation.md`). `turbostat` prints an `SMI` column, the count during
  each interval, which is the quickest check.
- **Firmware settings** commonly reviewed for latency, to be taken from the server vendor's own
  tuning guide for the model (names differ per vendor, and this skill has not verified any vendor's
  list): the power profile, processor idle states and their autonomous variants, turbo, hardware
  prefetchers, SMT, memory patrol scrubbing, and whether the operating system or the firmware controls
  P-states. Change one at a time and re-measure.
- **Device and bus power management**: the kernel's real-time hardware document names PCIe Active
  State Power Management as a source of device access latency (the link is suspended and must wake).
  `pcie_aspm=off` at boot leaves the firmware's configuration untouched; the policy file is
  `/sys/module/pcie_aspm/parameters/policy`.
- **Shared caches and memory bandwidth**: another core's workload can evict the hot thread's data from
  a shared last-level cache or saturate the memory controller. Where the hardware supports it, the
  kernel's resource control file system (`Documentation/filesystems/resctrl.rst`) partitions cache
  and limits memory bandwidth per group (Intel CAT and MBA, AMD's platform QoS, Arm MPAM). Detecting
  the problem: `perf stat` cache-miss counts with and without the neighbour running.
- **Clock source**: `cat /sys/devices/system/clocksource/clocksource0/current_clocksource`. With
  `tsc`, `clock_gettime` stays in user space (vDSO). If the kernel has marked the TSC unstable it
  falls back to a slower source and every time read becomes more expensive; the kernel log says why.

## 5. Order of work

1. Measure wake-up latency and noise with the settings production will have
   (`verifying-isolation.md`). Classify the outliers by size: a pause in the range of exit latencies
   points at idle states, pauses with page-fault or compaction counters moving point at memory, pauses
   that `hwlat` also sees point at firmware.
2. Change the narrowest setting that addresses the class (a per-process QoS request before a boot
   parameter; `madvise` before `never`).
3. Re-measure for long enough to see the rare events, and record what was changed, the value before,
   and the result. A machine whose tuning is not written down cannot be reproduced after it is
   replaced.

## Sources

Linux 7.3: `Documentation/admin-guide/pm/cpuidle.rst`, `intel_idle.rst`, `intel_pstate.rst`,
`amd-pstate.rst`, `cpufreq.rst`, `Documentation/power/pm_qos_interface.rst`,
`Documentation/admin-guide/mm/transhuge.rst`, `ksm.rst`, `Documentation/admin-guide/sysctl/vm.rst`,
`sysctl/kernel.rst`, `Documentation/admin-guide/kernel-parameters.txt` (`intel_idle.max_cstate`,
`processor.max_cstate`, `idle`, `cpuidle.off`, `intel_pstate`, `amd_pstate`, `transparent_hugepage`,
`numa_balancing`, `pcie_aspm`), `Documentation/admin-guide/cpu-isolation.rst` (checklist),
`Documentation/trace/hwlat_detector.rst`, `Documentation/core-api/real-time/hardware.rst`,
`Documentation/admin-guide/cgroup-v2.rst`, `Documentation/filesystems/resctrl.rst`, `drivers/pci/pcie/aspm.c` (the `policy` parameter); manual pages in the kernel tree:
`tools/power/cpupower/man/cpupower-idle-set.1`, `cpupower-idle-info.1`, `cpupower-frequency-set.1`,
`tools/power/x86/turbostat/turbostat.8`. rt-tests 2.11 `cyclictest.8`. libvirt domain XML format
(`nosharepages`).
