# Kernel tuning for determinism, and how to prove it worked

What the Linux kernel takes from a latency-critical thread and the settings that stop it:
CPU isolation, interrupt placement, full dynticks, RCU offloading, real-time policies and
their safety nets, PREEMPT_RT, idle states and transparent huge pages, then the tools that
show whether it worked and an in-process noise monitor in Rust. Checked on 2026-11-30
against the Linux 7.3 tree on git.kernel.org (`Documentation/admin-guide/cpu-isolation.rst`,
`kernel-parameters.txt` at tags v7.1, v7.2 and v7.3, `cgroup-v2.rst`,
`scheduler/sched-rt-group.rst`, `core-api/real-time/theory.rst`, `power/pm_qos_interface.rst`,
`admin-guide/pm/cpuidle.rst`, `admin-guide/mm/transhuge.rst`,
`Documentation/tools/rtla/*`, `tools/perf/Documentation/perf-sched.txt`,
`kernel/sched/deadline.c`, `kernel/Kconfig.preempt`, and `arch/{x86,arm64,riscv}/Kconfig` at
v6.11 and v6.12), kernel.org's release list, the rt-tests 2.11 sources (`cyclictest.c`)
and the irqbalance manual page. Kernel reference points: 7.3 is the current stable series;
6.18 and 6.12 are the newest long-term series (kernel.org, 2026-11-30). The C++ kit's
`cpp-os-kernel-tuning` skill states the same kernel facts; they were checked again here
against the sources above.

**Every setting in sections 1 to 5 changes the whole machine** (boot parameters, sysctls,
`/proc` and `/sys` writes, cgroup directories, services). They are the administrator's to
apply, after a measurement, one at a time. None was executed here. The Rust program in
section 7 was built and run on the Rust Playground (stable 1.100.0) and is clean under
Clippy; its interrupt parser was also run on a fixed sample of `/proc/interrupts`, because
the sandbox hides that file. Re-run on 2026-12-07 (stable 1.100.1, same shape of output);
kernel.org's list that day still had 7.3 as the stable series and 6.18 and 6.12 as the
newest long-term ones.

## 1. What "noise" is

The kernel's CPU isolation document (new in Linux 7.1) sorts interference into
**asynchronous** events (interrupts, timers, preemption by workqueues and kernel threads)
and **synchronous** ones (system calls and page faults). Isolation settings remove the
first kind. The second kind is the program's doing, and isolation makes it dearer
(section 2, `nohz_full`). That is why this file goes with `linux-threads-and-timers.md`:
a thread that faults or makes system calls on an isolated CPU brings the noise back itself.

**Housekeeping CPUs** are the non-isolated ones, where the moved work runs. There must be at
least one; the document recommends more on large machines, "for example one per node on
NUMA systems". Isolation is a trade: quieter isolated CPUs, more load on the others.

## 2. The isolation mechanisms

| Mechanism | Removes from the isolated CPUs | Interface | Notes |
|---|---|---|---|
| Scheduler-domain isolation | load balancing (tasks only arrive by explicit affinity); also unbound workqueues and kthreads | **cpuset isolated partition** (cgroup v2; "recommended because they are tunable at runtime") or `isolcpus=domain,<cpus>` at boot | `isolcpus` domain isolation "is irreversible" until reboot |
| IRQ isolation | device interrupts | `/proc/irq/<n>/smp_affinity(_list)`, `irqaffinity=<cpus>` (default mask at boot), `isolcpus=managed_irq,<cpus>` | `managed_irq` is "a best effort affinity override for managed IRQs" (per-queue NVMe and NIC interrupts the kernel places itself) |
| Full dynticks | the scheduler tick while one task runs in user space; global timer callbacks | `nohz_full=<cpus>`, kernel with `CONFIG_NO_HZ_FULL=y` | the boot CPU is forced out of the list; the listed CPUs get RCU callbacks offloaded as if in `rcu_nocbs=` |
| RCU callback offloading | RCU callback processing in softirq on the CPU | `rcu_nocbs=<cpus>` (`CONFIG_RCU_NOCB_CPU`) | implied by `nohz_full` |

**`isolcpus` and cpusets, by kernel version.** Up to Linux 7.1, `kernel-parameters.txt`
labels `isolcpus` "[Deprecated - use cpusets instead]". In 7.2 and 7.3 the label is gone;
the `domain` flag's text says domain isolation through the boot parameter is irreversible
and tells the reader to "use cpusets for a dynamic configuration". `isolcpus=nohz,<cpus>`
is "equivalent to the nohz_full parameter".

**What `nohz_full` costs**, from the isolation document: it is "the most invasive isolation
feature"; the CPU must run a single task ("multitask requires the tick to maintain
preemption"), make no kernel calls, use no POSIX CPU timers, and the clocksource must be
reliable; RCU work becomes "locked, offloaded and threaded"; "kernel entry/exit through
syscalls, exceptions and IRQs are more costly"; and housekeeping CPUs "run a 1Hz residual
remote scheduler tick on behalf of the isolated CPUs". It pays only for a thread that
stays in user space (busy polling, kernel-bypass I/O, computation).

**The rest of the document's checklist**: lock memory with `mlock()`; "avoid SMT to prevent
your hardware thread from being 'preempted' by another one"; tune CPU frequency with
caution; limit deep C-states (section 5); and check firmware for System Management
Interrupts.

**irqbalance** (its manual page): `IRQBALANCE_BANNED_CPULIST` lists CPUs it never assigns
interrupts to, and when it is not set irqbalance uses "isolated and adaptive-ticks CPUs"
(`isolcpus=` and `nohz_full=`) as the banned set; an empty value bans nothing. The older
`IRQBALANCE_BANNED_CPUS` mask "will be discarded".

### The kernel's worked example

The isolation document fully isolates CPU 7 of an 8-CPU machine with this boot command
line, then moves CPU 7 into a cgroup v2 isolated partition. The same steps, for a group
named `latency` (not executed here; root):

```text
nohz_full=7 irqaffinity=0-6 isolcpus=managed_irq,7 nosmt
```

```bash
# As in Documentation/admin-guide/cpu-isolation.rst (Linux 7.3). Not executed here.
cd /sys/fs/cgroup
echo +cpuset > cgroup.subtree_control       # enable the cpuset controller below the root
mkdir latency
echo 7 > latency/cpuset.cpus
echo isolated > latency/cpuset.cpus.partition
cat latency/cpuset.cpus.partition            # "isolated", or "isolated invalid (<reason>)"
# A process joins by writing its PID to latency/cgroup.procs.
```

Read `cpuset.cpus.partition` back after writing it: the cgroup v2 documentation lists the
states `isolated` and `isolated invalid (<reason>)`, and the second is visible only there. Then pin
each critical thread inside the partition (`linux-threads-and-timers.md` section 4): an
isolated partition does no load balancing, so two threads left on one CPU stay there.

## 3. Real-time policies and the safety nets

- A runnable `SCHED_FIFO` or `SCHED_RR` thread preempts fair-class threads, and under
  `SCHED_FIFO` "continues to run until it voluntarily yields the CPU, typically by blocking
  on an event" (`core-api/real-time/theory.rst`). A spinning real-time thread can starve
  everything else on its CPU, kernel work included.
- **RT throttling and the fair server (Linux 7.3).** `/proc/sys/kernel/sched_rt_runtime_us`
  (default 950000 out of `sched_rt_period_us` 1000000) "only serves for admission control of
  deadline tasks" when `CONFIG_RT_GROUP_SCHED` is off, and the ratio must stay above 0.05
  "to preserve bandwidth for fair dl_server" (`sched-rt-group.rst`). The fair server is a
  per-CPU deadline reservation that runs fair-class tasks which real-time tasks would
  otherwise starve; `kernel/sched/deadline.c` initialises it with 50 ms of runtime per
  1000 ms period on every CPU, and the document points at
  `/sys/kernel/debug/sched/fair_server/cpuX/` for the values. So on a CPU where a fair-class
  task is waiting, a spinning real-time thread loses up to that share. The fix is to leave
  no fair-class task waiting on that CPU (isolation), not to disable the safety net.
- **cgroup CPU quotas do not bound real-time threads**: `cpu.max` "affects only processes
  under the fair-class scheduler and a BPF scheduler with the `cgroup_set_bandwidth`
  callback" (cgroup v2 document, 7.3). Bandwidth control of real-time processes in cgroup v2
  is not supported.
- `RLIMIT_RTTIME` is the per-process watchdog (`linux-threads-and-timers.md` section 4).

### PREEMPT_RT

- `CONFIG_PREEMPT_RT` ("Fully Preemptible Kernel (Real-Time)") is in `kernel/Kconfig.preempt`
  and needs `ARCH_SUPPORTS_RT`; x86, arm64 and riscv select that from Linux 6.12 (not in
  6.11), which is when a mainline kernel could be built real-time on them. It also depends
  on `EXPERT`.
- What it does (`theory.rst`): spinlocks become preemptible, priority-inheriting rtmutexes,
  interrupt handlers run in threads, and almost all kernel execution comes under the
  scheduler, which "reduces the latency between a high-priority task becoming runnable and
  its actual execution on the CPU".
- Who gains: threads that **sleep and are woken** with a deadline (timer- or
  interrupt-driven loops). A thread that never sleeps on an isolated `nohz_full` CPU does
  not go through that path. Measure with `rtla timerlat` or `cyclictest` on both kernels
  before choosing; a real-time kernel trades throughput for bounded latency.

## 4. Transparent huge pages and other memory settings

From `admin-guide/mm/transhuge.rst` (7.3):

- `/sys/kernel/mm/transparent_hugepage/enabled`: `always`, `madvise` or `never` (and
  per-size files under `hugepages-<size>kB/`); `defrag`: `always`, `defer`,
  `defer+madvise`, `madvise`, `never`. `khugepaged` collapses pages in the background.
- A process can opt out for itself: `prctl(PR_SET_THP_DISABLE, 1, 0, 0, 0)`, inherited by
  children and kept across `execve`.
- THP reduces TLB misses and can cost latency through allocation-time compaction and
  khugepaged; which effect wins is measured, not assumed. Explicit huge pages for the
  critical working set are in
  `.claude/skills/rust-memory-allocators/references/os-memory.md`.

## 5. Idle states and frequency

From `admin-guide/pm/cpuidle.rst` and `power/pm_qos_interface.rst` (7.3):

- **Global CPU latency request**: a process opens `/dev/cpu_dma_latency`, writes a binary
  signed 32-bit value in microseconds, and holds the descriptor; the request lasts until
  it is closed, and the effective limit is the minimum of all requests. Section 7 shows the
  holder in Rust.
- **Per CPU**: `/sys/devices/system/cpu/cpu<N>/power/pm_qos_resume_latency_us`; one shared
  request per CPU, "shared by the entire user space".
- **Per idle state**: the `disable` file of each state under the CPU's `cpuidle` directory.
- **Boot parameters**: `intel_idle.max_cstate=<n>`, `processor.max_cstate=<n>`; `idle=poll`
  is "somewhat drastic": on Intel hardware it "effectively prevents CPUs from using P-states
  ... that require any number of CPUs in a package to be idle, so it very well may hurt
  single-thread computations performance as well as energy-efficiency".
- Limit idle states only on the critical CPUs, and measure the achieved frequency after.

## 6. Measuring noise and wake-up latency

Two different questions, two tools (not executed here; they need root or tracing rights):

| Thread design | Question | Tool |
|---|---|---|
| Spins, never sleeps | what interrupts it, and for how long | `rtla osnoise` |
| Sleeps and is woken by a timer or interrupt | how late it runs | `rtla timerlat`, `cyclictest` |

```bash
# Not executed here. rtla is in the kernel tree (Documentation/tools/rtla, Linux 7.3).
rtla osnoise top -c 8-15 -d 10m -q          # per CPU: noise, max single, counts by cause
rtla osnoise hist -c 8-15 -d 10m            # distribution of individual noise samples
rtla timerlat top -c 8-15 -d 30m -q         # IRQ and thread latency per CPU
rtla timerlat hist -c 8-15 -d 30m
cyclictest --mlockall --priority=95 --interval=1000 --affinity=8-15 \
           --histogram=400 --duration=30m --default-system
perf sched record -- sleep 30 && perf sched latency   # per-task wait for a CPU
```

- `osnoise` runs a kernel thread per CPU that reads the time in a loop with interrupts
  enabled; a gap above the threshold (`-T`, default 5 µs) is noise. It counts NMI, IRQ,
  softirq and thread interference, and "when a noise happens without any interference
  from the operating system level, the hardware noise counter increases" (osnoise tracer
  document). `-a <us>` (auto mode) stops at the first larger sample and saves a trace; `-P f:1`
  sets the measuring threads' policy (the manual's example also shortens `-r` so the tool
  does not starve itself).
- `timerlat` threads run at `SCHED_FIFO` 95 by default; `-u` (user-space threads, the
  default unless `-k`) includes the return to user space. `--dma-latency <us>` sets
  `/dev/cpu_dma_latency` for the run, and the rtla manual notes that "cyclictest sets this
  value to 0 by default"; `--deepest-idle-state <n>` limits idle states on the measured
  CPUs only.
- **cyclictest** (rt-tests 2.11): by default it opens `/dev/cpu_dma_latency` and writes 0
  (its `--latency` option sets another value), which keeps every CPU out of deep idle
  states for the run and hides the wake-up cost production pays. `--default-system`
  ("Don't attempt to tune the system from cyclictest") measures the machine as it is.
- `perf sched latency` reports per task the runtime, the number of delays and the average
  and maximum time "a task was ready to run but was kept waiting"; `perf sched timehist`
  analyses each scheduling event.
- **`/proc/interrupts`**, read twice: on an isolated CPU running one busy thread, every
  row's count for that CPU should stand still, the local timer (`LOC`) included once
  `nohz_full` stopped the tick. The isolation document's tracefs recipe (enable
  `sched_switch` and `irq_vectors` events, run ten seconds, read
  `/sys/kernel/tracing/per_cpu/cpu<N>/trace`) shows each disturbance, and the `tick_stop`
  event says why the tick kept running.
- Run for hours under production load and report the maximum, not the mean.

## 7. The same measurement from inside a Rust process

A spinning thread that records every gap in its own clock reads is a permanent noise
monitor for a spare isolated CPU, or a self-test at start-up. It holds a CPU latency
request while it runs, when the process is allowed one.

```rust
//! Measuring, from inside the process, what takes a CPU away from a spinning thread:
//! the thread reads the monotonic clock in a loop and records every gap above a
//! threshold; /proc/interrupts read before and after names the interrupts that hit
//! its CPU. While it runs, a CPU latency QoS request is held if the process may open
//! /dev/cpu_dma_latency. Linux only.
use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::time::{Duration, Instant};

const THRESHOLD: Duration = Duration::from_micros(1);
const RUN: Duration = Duration::from_millis(500);

/// Holds a CPU latency QoS request for as long as it lives (the kernel drops the
/// request when the descriptor is closed).
struct LatencyRequest {
    _device: File,
}

impl LatencyRequest {
    fn new(max_exit_latency_us: i32) -> io::Result<Self> {
        let mut file = OpenOptions::new()
            .write(true)
            .open("/dev/cpu_dma_latency")?;
        // The device takes a binary signed 32-bit value in microseconds.
        file.write_all(&max_exit_latency_us.to_ne_bytes())?;
        Ok(Self { _device: file })
    }
}

fn current_cpu() -> usize {
    // SAFETY: sched_getcpu has no preconditions.
    usize::try_from(unsafe { libc::sched_getcpu() }).unwrap_or(0)
}

/// Interrupt counts of one CPU from the text of /proc/interrupts, keyed by the row
/// label (an IRQ number, LOC for the local timer, RES for rescheduling IPIs, ...).
fn interrupts_on(text: &str, cpu: usize) -> BTreeMap<String, u64> {
    let mut lines = text.lines();
    let column = lines.next().and_then(|header| {
        header
            .split_whitespace()
            .position(|c| c == format!("CPU{cpu}"))
    });
    let Some(column) = column else {
        return BTreeMap::new();
    };
    lines
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let label = fields.next()?.trim_end_matches(':').to_owned();
            let count = fields.nth(column)?.parse().ok()?;
            Some((label, count))
        })
        .collect()
}

fn involuntary_switches() -> u64 {
    std::fs::read_to_string("/proc/thread-self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find_map(|l| l.strip_prefix("nonvoluntary_ctxt_switches:"))
                .and_then(|v| v.trim().parse().ok())
        })
        .unwrap_or(0)
}

fn main() {
    let _qos = match LatencyRequest::new(0) {
        Ok(request) => Some(request),
        Err(error) => {
            println!("no CPU latency request: {error}");
            None
        }
    };

    let cpu = current_cpu();
    let read_interrupts = || std::fs::read_to_string("/proc/interrupts").unwrap_or_default();
    let irq_before = interrupts_on(&read_interrupts(), cpu);
    let switches_before = involuntary_switches();

    // Power-of-two buckets of gap length in nanoseconds; no allocation while spinning.
    let mut buckets = [0u64; 40];
    let (mut gaps, mut noise, mut longest) = (0u64, Duration::ZERO, Duration::ZERO);
    let start = Instant::now();
    let mut last = start;
    while last - start < RUN {
        let now = Instant::now();
        let gap = now - last;
        if gap > THRESHOLD {
            gaps += 1;
            noise += gap;
            longest = longest.max(gap);
            let ns = u64::try_from(gap.as_nanos()).unwrap_or(u64::MAX).max(1);
            buckets[(63 - ns.leading_zeros() as usize).min(39)] += 1;
        }
        last = now;
    }

    let switches = involuntary_switches() - switches_before;
    let moved_to = current_cpu();
    println!(
        "CPU {cpu}: {gaps} gaps above {THRESHOLD:?} in {RUN:?}, {:.3}% of the time, longest {longest:?}",
        100.0 * noise.as_secs_f64() / RUN.as_secs_f64()
    );
    println!("involuntary context switches: {switches}; now on CPU {moved_to}");
    for (index, count) in buckets.iter().enumerate().filter(|(_, c)| **c > 0) {
        println!("  [{}, {}) ns: {count}", 1u64 << index, 1u64 << (index + 1));
    }
    let irq_after = interrupts_on(&read_interrupts(), cpu);
    let mut deltas: Vec<_> = irq_after
        .iter()
        .filter_map(|(label, after)| {
            let delta = after - irq_before.get(label).copied().unwrap_or(0);
            (delta > 0).then_some((delta, label.as_str()))
        })
        .collect();
    deltas.sort_unstable_by(|a, b| b.cmp(a));
    if irq_after.is_empty() {
        println!("/proc/interrupts not readable here");
    } else {
        println!("interrupts on CPU {cpu} during the run: {deltas:?}");
    }
}
```

On the Playground (a shared virtual machine; the point is the shape of the output):

```text
no CPU latency request: No such file or directory (os error 2)
CPU 2: 642 gaps above 1µs in 500ms, 1.069% of the time, longest 176.811µs
involuntary context switches: 5; now on CPU 2
  [2048, 4096) ns: 59
  [4096, 8192) ns: 332
  [8192, 16384) ns: 241
  [16384, 32768) ns: 8
  [32768, 65536) ns: 1
  [131072, 262144) ns: 1
/proc/interrupts not readable here
```

On a correctly isolated CPU the expected result is few or no gaps, no involuntary context
switches, and no interrupt counts moving; anything else names its cause. The monitor
itself is a task on the CPU: run it on a spare isolated CPU, or before the real thread
starts.

## 8. Order of work and what each step costs

1. Measure first: `rtla osnoise` on the candidate CPUs, `rtla timerlat` for sleeping
   threads, the process's own fault and context-switch counters.
2. Fix the program (no faults, no system calls in the steady state).
3. Choose housekeeping CPUs generously, critical CPUs as whole cores on the NIC's NUMA node,
   never CPU 0.
4. Add one mechanism at a time, measure after each, and remove what changed nothing.

| Setting | Cost |
|---|---|
| Any isolation | CPUs lost to everything else; load less evenly spread |
| `isolcpus=domain` | fixed until reboot |
| cpuset isolated partition | can turn invalid; read the file back |
| `nohz_full` | dearer kernel entry and exit; threaded RCU; 1 Hz remote tick on a housekeeping CPU |
| Real-time policy | a spinning thread starves its CPU; the fair server still takes its share if fair tasks wait there |
| PREEMPT_RT | throughput |
| Idle states limited, `idle=poll` | power, heat, and possibly lower turbo frequency |
| THP off | no automatic huge pages for anything on the machine |
| `nosmt` | half the logical CPUs |

The record to keep with a release: `/proc/cmdline`, the sysfs and sysctl values read
back, kernel and firmware versions, `rtla` histograms with maxima from a run of hours,
`/proc/interrupts` deltas per isolated CPU, and the process's own start-up report
(`linux-threads-and-timers.md` section 3).
