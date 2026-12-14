# Linux from Rust: placement, scheduling, memory locking, timers

How a latency-critical Rust process takes what the machine offers: which crate reaches which
system call, the order of the start-up steps, and four complete programs (a placement
check, a hot-thread start-up, a periodic loop, a housekeeping thread). Checked on
2026-11-30 against the man-pages project on man7.org (`sched(7)`, `sched_setaffinity(2)`,
`pthread_setaffinity_np(3)`, `pthread_setschedparam(3)`, `mlock(2)`, `getrlimit(2)`,
`getrusage(2)`, `clock_nanosleep(2)`, `timerfd_create(2)`, `eventfd(2)`,
`PR_SET_TIMERSLACK(2const)`, `PR_SET_THP_DISABLE(2const)`, `capabilities(7)`,
`systemd.exec(5)`, man7.org's copy from systemd 262~devel), the Linux 7.3 sources (`mm/mlock.c`,
`include/uapi/linux/capability.h`, `include/uapi/linux/sched.h`) and documentation
(`admin-guide/cgroup-v2.rst`, `admin-guide/mm/transhuge.rst`), the `std::thread`
documentation of Rust 1.100.0, docs.rs for rustix 1.1.6, libc 0.2.191, thread-priority
3.1.1, caps 0.5.6, core_affinity 0.8.3, windows-sys 0.61.2, and the nix 0.32.0 sources.

The four programs were built and run on the Rust Playground (stable 1.100.0, edition 2024,
release mode) and are clean under rustfmt and Clippy. The Playground is an unprivileged
sandbox (Linux 7.0, 4 CPUs, no capabilities, `RLIMIT_MEMLOCK` 8 MiB, `RLIMIT_RTPRIO` 0), so
the privileged steps take their refusal path there, which is the path every such program
needs anyway; the outputs quoted are from those runs. Miri cannot run them (they are
system calls); the `unsafe` blocks were reviewed against the man pages. Shell commands and
systemd settings are **not executed here**. All four were run again on 2026-12-07 (stable
1.100.1, release mode, Clippy clean) with the same behaviour.

What the process may do to itself is in this file. What changes the machine (boot
parameters, sysctls, IRQ affinity, cpusets) is in `kernel-tuning.md`, and it is the
administrator's decision.

## 1. Which crate for which call

| Crate (version) | Reach | Use it for |
|---|---|---|
| `std` (1.100) | portable | `available_parallelism` (accounts for the affinity mask and cgroup quotas, per its docs), `thread::Builder::stack_size`, `JoinHandleExt::as_pthread_t` |
| `libc` 0.2.191 | every call, all `unsafe` | `sched_setscheduler`, `pthread_setschedparam`, `CPU_SET`/`CPU_ISSET` (also `unsafe fn`s), `prctl`, `getrusage(RUSAGE_THREAD)`, anything the others lack |
| `rustix` 1.1.6 | safe, typed | `thread::sched_setaffinity`/`sched_getaffinity`/`CpuSet`/`sched_getcpu`, `mm::mlockall`, `time::timerfd_*`, `event::eventfd`, `thread::clock_nanosleep_absolute`, `thread::capabilities`, `process::getrlimit`/`prlimit`. Each module is a Cargo feature (`thread`, `mm`, `time`, `event`, `process`). Its docs list `sched_setscheduler` as not wrapped (a libc internal) and `mbind`/`set_mempolicy` as not implemented yet |
| `nix` 0.32.0 | safe wrappers over libc | `sched::{sched_setaffinity, CpuSet, sched_getcpu}`, `sys::mman::mlockall`, `sys::timerfd`, `sys::eventfd`; no `sched_setscheduler`. docs.rs has no build of 0.32.0: read the source |
| `core_affinity` 0.8.3 | portable pinning | `get_core_ids`, `set_for_current` (Linux, Windows, macOS); last release 2025-03 |
| `thread-priority` 3.1.1 | portable priority | `set_current_thread_priority`; `unix::set_thread_priority_and_policy` for real-time policies |
| `caps` 0.5.6 | capabilities | `has_cap`, `read`, `drop`, `raise` over the effective, permitted, inheritable, ambient and bounding sets |

Pick one of rustix, nix and libc per code base where possible, and reach for `libc` only for
what the chosen one lacks. The examples below use `libc` because it is the one available
on the Playground with every module (its rustix build lacks those features).

## 2. The start-up sequence

Each step exists because of a kernel rule cited later in this file.

1. **Read what was given** (section 3): allowed CPUs and their siblings, NUMA nodes, the
   NIC's node, cgroup limits, resource limits, capabilities. Log it; refuse to start or run
   degraded *and say so* when it is wrong.
2. **Configure the allocator and create the non-critical threads first** (logging,
   telemetry, housekeeping), pinned to the housekeeping CPUs. A thread inherits its creator's
   affinity mask (`pthread_setaffinity_np(3)`), so create them before narrowing the main
   thread.
3. **Create each critical thread with an explicit stack size**; inside it, pin it, set its
   policy, pre-fault its stack, allocate and touch its working set (section 4).
4. **Lock memory after everything exists**: `mlockall(MCL_CURRENT | MCL_FUTURE)`.
5. **Warm up** (run the code paths once with representative data), then enter the steady
   state: no allocation, no system call, no page fault. Verify with the thread's own
   counters.
6. **Timers, shutdown and statistics go through descriptors on a non-critical thread**
   (section 6); the hot thread only reads flags.

The same settings can come from the service manager instead of the code. systemd's
`systemd.exec(5)` documents `CPUAffinity=`, `NUMAPolicy=`,
`CPUSchedulingPolicy=` (`other`, `batch`, `idle`, `fifo`, `rr`, `ext`),
`CPUSchedulingPriority=`, `LimitMEMLOCK=`, `LimitRTPRIO=`, `LimitRTTIME=`,
`AmbientCapabilities=` and `TimerSlackNSec=`. They apply to the whole process; per-thread
affinity and policy still need code. The unit file is the operator's.

## 3. What did the process get?

```rust
//! Start-up placement check for a latency-critical Linux process: which CPUs, memory
//! nodes, limits and privileges did it actually get? It reads /proc and /sys and calls
//! sched_getaffinity, prints what it found, and lists every problem. Set NIC=<interface>
//! to compare the NIC's NUMA node with the CPUs'. Linux only.
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::Path;

/// Capability numbers from include/uapi/linux/capability.h.
const CAP_IPC_LOCK: u32 = 14;
const CAP_SYS_NICE: u32 = 23;

/// Parses a kernel CPU or node list such as "0-3,8-11". None for malformed text.
fn parse_list(text: &str) -> Option<BTreeSet<usize>> {
    let mut set = BTreeSet::new();
    for part in text.trim().split(',').filter(|p| !p.is_empty()) {
        match part.split_once('-') {
            Some((low, high)) => {
                let low: usize = low.trim().parse().ok()?;
                let high: usize = high.trim().parse().ok()?;
                if low > high {
                    return None;
                }
                set.extend(low..=high);
            }
            None => {
                set.insert(part.trim().parse().ok()?);
            }
        }
    }
    Some(set)
}

fn read_trimmed(path: impl AsRef<Path>) -> io::Result<String> {
    fs::read_to_string(path).map(|text| text.trim().to_owned())
}

/// One "Key:\tvalue" line of /proc/self/status.
fn status_field(key: &str) -> Option<String> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    status
        .lines()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix(':'))
        .map(|value| value.trim().to_owned())
}

/// The CPUs the calling thread may run on.
fn allowed_cpus() -> io::Result<BTreeSet<usize>> {
    // SAFETY: cpu_set_t is a plain bit array; all zeroes is the empty set.
    let mut set: libc::cpu_set_t = unsafe { std::mem::zeroed() };
    // SAFETY: pid 0 is the calling thread; the pointer and size describe `set`.
    let result = unsafe { libc::sched_getaffinity(0, size_of::<libc::cpu_set_t>(), &mut set) };
    if result != 0 {
        return Err(io::Error::last_os_error());
    }
    let size = usize::try_from(libc::CPU_SETSIZE).unwrap_or(0);
    // SAFETY: CPU_ISSET only reads `set`, and every index is below CPU_SETSIZE.
    Ok((0..size)
        .filter(|&cpu| unsafe { libc::CPU_ISSET(cpu, &set) })
        .collect())
}

/// Soft limit of a resource; None means unlimited.
fn soft_limit(resource: libc::__rlimit_resource_t) -> io::Result<Option<u64>> {
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: `limit` is a valid, writable rlimit.
    if unsafe { libc::getrlimit(resource, &mut limit) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((limit.rlim_cur != libc::RLIM_INFINITY).then_some(limit.rlim_cur))
}

fn has_capability(bit: u32) -> bool {
    status_field("CapEff")
        .and_then(|hex| u64::from_str_radix(&hex, 16).ok())
        .is_some_and(|mask| mask & (1 << bit) != 0)
}

/// NUMA node of each CPU, from /sys/devices/system/node/node<N>/cpulist.
fn cpu_nodes() -> Vec<(usize, BTreeSet<usize>)> {
    let Ok(online) = read_trimmed("/sys/devices/system/node/online") else {
        return Vec::new();
    };
    parse_list(&online)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|node| {
            let list = read_trimmed(format!("/sys/devices/system/node/node{node}/cpulist")).ok()?;
            Some((node, parse_list(&list)?))
        })
        .collect()
}

fn main() {
    let mut problems: Vec<String> = Vec::new();

    let allowed = match allowed_cpus() {
        Ok(set) => set,
        Err(error) => {
            println!("sched_getaffinity failed: {error}");
            return;
        }
    };
    println!("allowed CPUs: {allowed:?}");

    // A hardware thread whose sibling is outside our set shares its core with
    // whatever the scheduler puts on that sibling.
    for &cpu in &allowed {
        let path = format!("/sys/devices/system/cpu/cpu{cpu}/topology/core_cpus_list");
        match read_trimmed(&path).ok().as_deref().and_then(parse_list) {
            Some(siblings) if !siblings.is_subset(&allowed) => problems.push(format!(
                "CPU {cpu} shares its core with {siblings:?}, not all of them ours"
            )),
            Some(_) => {}
            None => problems.push(format!("core topology of CPU {cpu} unknown")),
        }
    }

    let nodes = cpu_nodes();
    let used: BTreeSet<usize> = nodes
        .iter()
        .filter(|(_, cpus)| !cpus.is_disjoint(&allowed))
        .map(|(node, _)| *node)
        .collect();
    println!("NUMA nodes of those CPUs: {used:?}");
    if used.len() != 1 {
        problems.push(format!("CPUs span NUMA nodes {used:?} (or nodes unknown)"));
    }
    let mems = status_field("Mems_allowed_list").and_then(|list| parse_list(&list));
    println!("memory nodes allowed: {mems:?}");
    if mems.as_ref() != Some(&used) {
        problems.push("allowed memory nodes differ from the CPUs' node".into());
    }
    if let Ok(nic) = std::env::var("NIC") {
        let node = read_trimmed(format!("/sys/class/net/{nic}/device/numa_node"));
        println!("NIC {nic} NUMA node: {node:?}");
        match node.ok().and_then(|n| n.parse::<usize>().ok()) {
            Some(node) if used.len() == 1 && used.contains(&node) => {}
            _ => problems.push(format!(
                "NIC {nic} is not on the CPUs' NUMA node, or unknown"
            )),
        }
    }

    // cgroup v2: a CPU quota stops every fair-class thread of the group when used up.
    let cpu_max = read_trimmed("/sys/fs/cgroup/cpu.max");
    println!("cpu.max: {cpu_max:?}");
    if matches!(&cpu_max, Ok(value) if !value.starts_with("max")) {
        problems.push("a CPU quota (cpu.max) applies to this cgroup".into());
    }
    if let Ok(stat) = fs::read_to_string("/sys/fs/cgroup/cpu.stat") {
        let throttled = stat
            .lines()
            .find_map(|line| line.strip_prefix("nr_throttled "))
            .and_then(|value| value.trim().parse::<u64>().ok());
        println!("nr_throttled: {throttled:?}");
        if throttled.is_some_and(|count| count > 0) {
            problems.push("the cgroup has been throttled".into());
        }
    }

    let memlock = soft_limit(libc::RLIMIT_MEMLOCK);
    let rtprio = soft_limit(libc::RLIMIT_RTPRIO);
    let (ipc_lock, sys_nice) = (has_capability(CAP_IPC_LOCK), has_capability(CAP_SYS_NICE));
    println!("RLIMIT_MEMLOCK {memlock:?}, CAP_IPC_LOCK {ipc_lock}");
    println!("RLIMIT_RTPRIO {rtprio:?}, CAP_SYS_NICE {sys_nice}");
    if !ipc_lock && !matches!(memlock, Ok(None)) {
        problems.push("memory locking is limited (no CAP_IPC_LOCK, finite RLIMIT_MEMLOCK)".into());
    }
    if !sys_nice && matches!(rtprio, Ok(Some(0))) {
        problems.push("no real-time priority allowed (RLIMIT_RTPRIO 0, no CAP_SYS_NICE)".into());
    }

    // Boot-time isolation, for the record: these files are empty when not configured.
    for file in ["isolated", "nohz_full"] {
        let path = format!("/sys/devices/system/cpu/{file}");
        let cpus = read_trimmed(&path).ok().and_then(|list| parse_list(&list));
        let ours = cpus.map(|set| set.intersection(&allowed).count());
        println!("{file}: {ours:?} of our CPUs");
    }

    if problems.is_empty() {
        println!("verdict: placement as required");
    } else {
        println!("verdict: {} problem(s)", problems.len());
        for problem in &problems {
            println!("  - {problem}");
        }
    }
}
```

On the Playground this printed:

```text
allowed CPUs: {0, 1, 2, 3}
NUMA nodes of those CPUs: {0}
memory nodes allowed: Some({0})
cpu.max: Ok("max 100000")
nr_throttled: Some(0)
RLIMIT_MEMLOCK Ok(Some(8388608)), CAP_IPC_LOCK false
RLIMIT_RTPRIO Ok(Some(0)), CAP_SYS_NICE false
isolated: Some(0) of our CPUs
nohz_full: Some(0) of our CPUs
verdict: 2 problem(s)
  - memory locking is limited (no CAP_IPC_LOCK, finite RLIMIT_MEMLOCK)
  - no real-time priority allowed (RLIMIT_RTPRIO 0, no CAP_SYS_NICE)
```

The list parser was also run on fixed inputs (`0-3,8-11`, an empty list, `3-1`, `a`,
spaces, an empty element). One detail from writing it: with Rust 1.100's change of the
never-type fallback, `let (low, high) = (a.parse().ok()?, b.parse().ok()?)` no longer
infers `usize` from the later use and fails to compile (`!: FromStr`); the annotated
`let low: usize` form is what is published.

Why each check: the NIC, the memory and the hot thread should share a NUMA node, and the
SMT sibling of a hot CPU should not be running someone else's work
(`kernel-tuning.md` section 2). A CPU quota (`cpu.max` other than `max`) "affects only
processes under the fair-class scheduler" (cgroup v2 documentation, Linux 7.3), and when it
runs out every fair-class thread of the group stops until the next period; `nr_throttled`
counts that.

## 4. The hot thread: pin, policy, pre-fault, lock, prove

```rust
//! Starting a latency-critical thread on Linux in an order where each step sticks: pin
//! it, give it a real-time policy, pre-fault its stack and working set, lock memory,
//! warm up, then prove that the steady state takes no page faults and is not
//! preempted. Each privileged step reports a refusal instead of failing silently.
use std::hint::black_box;
use std::io;
use std::sync::mpsc;
use std::thread;

/// Explicit, because under mlockall(MCL_FUTURE) every thread stack is locked memory.
const HOT_STACK: usize = 256 * 1024;
/// The part of that stack the hot loop is allowed to use; touched before the loop.
const STACK_BUDGET: usize = 128 * 1024;

fn page_size() -> usize {
    // SAFETY: sysconf has no memory-safety preconditions.
    let size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    usize::try_from(size).unwrap_or(4096)
}

/// The highest-numbered CPU in the calling thread's affinity mask.
fn last_allowed_cpu() -> io::Result<usize> {
    // SAFETY: cpu_set_t is a plain bit array; all zeroes is the empty set.
    let mut set: libc::cpu_set_t = unsafe { std::mem::zeroed() };
    // SAFETY: pid 0 is the calling thread; the pointer and size describe `set`.
    if unsafe { libc::sched_getaffinity(0, size_of::<libc::cpu_set_t>(), &mut set) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let size = usize::try_from(libc::CPU_SETSIZE).unwrap_or(0);
    // SAFETY: CPU_ISSET only reads `set`; every index is below CPU_SETSIZE.
    (0..size)
        .rev()
        .find(|&cpu| unsafe { libc::CPU_ISSET(cpu, &set) })
        .ok_or_else(|| io::Error::other("empty affinity mask"))
}

/// Restricts the calling thread to one CPU.
fn pin_current_thread(cpu: usize) -> io::Result<()> {
    // SAFETY: cpu_set_t is a plain bit array; all zeroes is the empty set.
    let mut set: libc::cpu_set_t = unsafe { std::mem::zeroed() };
    // SAFETY: CPU_SET writes one bit of `set`; callers pass a CPU below CPU_SETSIZE.
    unsafe { libc::CPU_SET(cpu, &mut set) };
    // SAFETY: pid 0 is the calling thread; the pointer and size describe `set`.
    let result = unsafe { libc::sched_setaffinity(0, size_of::<libc::cpu_set_t>(), &set) };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// SCHED_FIFO for the calling thread. pthread functions return the error number.
fn set_fifo(priority: i32) -> io::Result<()> {
    // SAFETY: sched_get_priority_max has no memory-safety preconditions.
    let max = unsafe { libc::sched_get_priority_max(libc::SCHED_FIFO) };
    let param = libc::sched_param {
        sched_priority: priority.min(max),
    };
    // SAFETY: pthread_self is the calling thread, which is alive; `param` is valid.
    let error =
        unsafe { libc::pthread_setschedparam(libc::pthread_self(), libc::SCHED_FIFO, &param) };
    if error == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(error))
    }
}

/// Touches one byte per page of a stack region of `bytes`, so that the hot loop's
/// stack is already mapped. Not inlined, so that the region really is on the stack.
#[inline(never)]
fn prefault_stack(bytes: usize, page: usize) {
    let mut region = [0u8; STACK_BUDGET];
    for offset in (0..bytes.min(STACK_BUDGET)).step_by(page) {
        region[offset] = 1;
    }
    black_box(&mut region);
}

/// (minor faults, major faults, involuntary context switches) of the calling thread.
fn thread_counters() -> io::Result<(i64, i64, i64)> {
    // SAFETY: an all-zero rusage is valid; getrusage fills it.
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    // SAFETY: RUSAGE_THREAD reports the calling thread into a valid rusage.
    if unsafe { libc::getrusage(libc::RUSAGE_THREAD, &mut usage) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((usage.ru_minflt, usage.ru_majflt, usage.ru_nivcsw))
}

/// One line of /proc/self/status, such as "VmLck:  2048 kB".
fn status(key: &str) -> String {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with(key)).map(str::to_owned))
        .unwrap_or_default()
}

fn lock_memory(flags: i32) -> io::Result<()> {
    // SAFETY: mlockall has no memory-safety preconditions.
    if unsafe { libc::mlockall(flags) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

fn main() -> io::Result<()> {
    let page = page_size();
    // The hot CPU comes from configuration, checked against the mask we were given;
    // here, the highest CPU we may use. Never a CPU number hard-coded for one host.
    let cpu = last_allowed_cpu()?;
    let (ready_tx, ready_rx) = mpsc::channel::<()>();
    let (go_tx, go_rx) = mpsc::channel::<()>();

    // Threads that are not latency-critical are created before this one, so that
    // nothing is created (and no stack is mapped) once the hot path runs.
    let hot = thread::Builder::new()
        .name("hot".into())
        .stack_size(HOT_STACK)
        .spawn(move || -> io::Result<()> {
            match pin_current_thread(cpu) {
                // SAFETY: sched_getcpu has no preconditions.
                Ok(()) => println!("pinned to CPU {cpu}, running on {}", unsafe {
                    libc::sched_getcpu()
                }),
                Err(error) => println!("pinning refused: {error}"),
            }
            if let Err(error) = set_fifo(80) {
                println!("SCHED_FIFO refused: {error}; running under the fair class");
            }
            prefault_stack(STACK_BUDGET, page);
            // The working set is allocated and written once, before the steady state.
            let mut book = vec![0u64; 64 * 1024];
            book.iter_mut().for_each(|slot| *slot = 1);
            if ready_tx.send(()).is_err() || go_rx.recv().is_err() {
                return Ok(()); // the main thread has gone: nothing to run for
            }

            let before = thread_counters()?;
            let mut checksum = 0u64;
            for round in 0..2_000_u64 {
                for slot in book.iter_mut() {
                    *slot = slot.wrapping_mul(31).wrapping_add(round);
                    checksum ^= *slot;
                }
            }
            let after = thread_counters()?;
            black_box(checksum);
            println!(
                "steady state: {} minor faults, {} major faults, {} involuntary switches",
                after.0 - before.0,
                after.1 - before.1,
                after.2 - before.2
            );
            Ok(())
        })?;

    if ready_rx.recv().is_err() {
        // The hot thread returned before it was ready; join() says why.
        return hot
            .join()
            .map_err(|_| io::Error::other("hot thread panicked"))?;
    }
    // All threads exist and the working set is touched: lock it all now. Without
    // CAP_IPC_LOCK the kernel compares the whole address space (VmSize), not the
    // resident memory, with RLIMIT_MEMLOCK.
    match lock_memory(libc::MCL_CURRENT | libc::MCL_FUTURE) {
        Ok(()) => println!("mlockall applied; {}", status("VmLck")),
        Err(error) => println!("mlockall refused: {error}; {}", status("VmSize")),
    }
    // An error means the hot thread already returned; join() below reports why.
    let _ = go_tx.send(());
    match hot.join() {
        Ok(result) => result?,
        Err(_) => println!("hot thread panicked"),
    }

    // Under MCL_FUTURE every new mapping is locked, the stack of a new thread included.
    lock_memory(libc::MCL_FUTURE)?;
    let before = status("VmLck");
    let late = thread::Builder::new()
        .spawn(|| ())
        .map(|handle| handle.join());
    println!(
        "{before} -> thread with default stack: {:?} -> {}",
        late.is_ok(),
        status("VmLck")
    );
    Ok(())
}
```

On the Playground:

```text
pinned to CPU 3, running on 3
SCHED_FIFO refused: Operation not permitted (os error 1); running under the fair class
mlockall refused: Cannot allocate memory (os error 12); VmSize:	   69608 kB
steady state: 0 minor faults, 0 major faults, 0 involuntary switches
VmLck:	       0 kB -> thread with default stack: true -> VmLck:	    2052 kB
```

The kernel rules behind it:

- **Affinity** is per thread; `sched_setaffinity(0, ...)` changes the calling thread. A
  child of `fork` inherits the mask and `execve` keeps it (`sched_setaffinity(2)`).
- **Real-time policy** needs `CAP_SYS_NICE` or a non-zero `RLIMIT_RTPRIO` soft limit, which
  caps the priority an unprivileged thread may set (`sched(7)`). `pthread_setschedparam`
  returns the error number instead of setting `errno`. Clamp the priority to
  `sched_get_priority_max`. `RLIMIT_RTTIME` (microseconds of CPU without a blocking system
  call) sends `SIGXCPU` at the soft limit: a watchdog for a spinning real-time thread that
  the operator can set. What else bounds a spinning `SCHED_FIFO` thread (RT throttling, the
  fair server) is in `kernel-tuning.md` section 4.
- **`mlockall(MCL_CURRENT)` checks the whole address space.** In Linux 7.3's `mm/mlock.c`
  the call proceeds only if `MCL_CURRENT` is not requested, or `total_vm` (the process's
  virtual size) is within `RLIMIT_MEMLOCK`, or the caller has `CAP_IPC_LOCK`; otherwise
  `ENOMEM`. Reserved but untouched address space counts: in the run above the resident set
  was a few MiB and the virtual size 68 MiB. In production, grant `CAP_IPC_LOCK` or raise
  the limit (`LimitMEMLOCK=infinity` in a systemd unit; Docker's `--ulimit memlock=<soft>:<hard>`
  passes byte values to the system call unconverted, per its reference).
- **`MCL_FUTURE` locks every later mapping**, thread stacks included: a new thread with the
  default stack (2 MiB on Tier 1 platforms, `std::thread` docs) added 2052 kB of locked
  memory in the run above, and `mlock(2)` warns that a later `mmap`, `sbrk` or `malloc` "may
  fail" once locked bytes exceed the limit. In a separate run with `MCL_FUTURE` in force
  and the 8 MiB limit, the third 2 MiB thread failed to spawn with `EAGAIN`. Give threads
  explicit stack sizes and create them before locking.
- **Pre-faulting**: `mlockall(MCL_CURRENT)` faults in every mapped page; without the lock,
  touch the stack budget and the working set once before the steady state. Heap, `mmap`,
  huge pages and NUMA first-touch are in
  `.claude/skills/rust-memory-allocators/references/os-memory.md`.
- **Proof**: `getrusage(RUSAGE_THREAD)` gives the thread's minor and major faults and
  involuntary context switches; zero over the steady state is the target (it was zero in
  this short run on the shared Playground, and one involuntary switch in a re-run on
  2026-12-07: an unisolated CPU gets preempted; a long run on the production host is the
  test).
- **Transparent huge pages per process**: `prctl(PR_SET_THP_DISABLE, 1, 0, 0, 0)` disables
  THP for the process, inherited across `fork` and kept across `execve`
  (`admin-guide/mm/transhuge.rst`, Linux 7.3), without changing the machine's setting. Only
  do it when a measurement shows khugepaged or compaction stalls; THP also removes TLB
  misses.

## 5. Periodic work on an absolute schedule

```rust
//! A periodic task on an absolute schedule: clock_nanosleep(TIMER_ABSTIME) on
//! CLOCK_MONOTONIC, so that a late wake-up does not shift every later period. Each
//! wake-up's lateness goes into a fixed histogram (no allocation in the loop), and an
//! overrun skips the missed periods instead of running them back to back. It runs
//! twice: with the inherited timer slack, then with the slack set to 1 ns. Linux only.
use std::io;

const PERIOD_NS: i64 = 1_000_000;
const ROUNDS: usize = 1_000;
const NS_PER_S: i64 = 1_000_000_000;

fn now() -> libc::timespec {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `ts` is valid for writes; CLOCK_MONOTONIC always exists on Linux.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    ts
}

fn add_ns(ts: libc::timespec, ns: i64) -> libc::timespec {
    let total = ts.tv_nsec + ns;
    libc::timespec {
        tv_sec: ts.tv_sec + total.div_euclid(NS_PER_S),
        tv_nsec: total.rem_euclid(NS_PER_S),
    }
}

fn diff_ns(later: libc::timespec, earlier: libc::timespec) -> i64 {
    (later.tv_sec - earlier.tv_sec) * NS_PER_S + (later.tv_nsec - earlier.tv_nsec)
}

/// Sleeps until `deadline`, resuming after signals. Returns the error number on failure.
fn sleep_until(deadline: &libc::timespec) -> io::Result<()> {
    loop {
        // SAFETY: `deadline` is a valid timespec; no remainder is requested.
        let error = unsafe {
            libc::clock_nanosleep(
                libc::CLOCK_MONOTONIC,
                libc::TIMER_ABSTIME,
                deadline,
                std::ptr::null_mut(),
            )
        };
        match error {
            0 => return Ok(()),
            libc::EINTR => continue,
            other => return Err(io::Error::from_raw_os_error(other)),
        }
    }
}

/// Power-of-two buckets: bucket i counts values in [2^i, 2^(i+1)) ns (0 goes to 0).
struct Histogram {
    buckets: [u64; 40],
    count: u64,
    max: i64,
}

impl Histogram {
    fn record(&mut self, ns: i64) {
        let value = u64::try_from(ns.max(1)).unwrap_or(1);
        let index = (63 - value.leading_zeros()) as usize;
        self.buckets[index.min(self.buckets.len() - 1)] += 1;
        self.count += 1;
        self.max = self.max.max(ns);
    }

    /// Upper bound of the bucket that holds the q-quantile.
    fn quantile(&self, q: f64) -> u64 {
        let rank = (q * self.count as f64).ceil() as u64;
        let mut seen = 0;
        for (index, &n) in self.buckets.iter().enumerate() {
            seen += n;
            if seen >= rank.max(1) {
                return (1u64 << (index + 1)) - 1;
            }
        }
        u64::MAX
    }
}

/// Runs ROUNDS periods and prints the lateness distribution.
fn run(label: &str) -> io::Result<()> {
    let mut histogram = Histogram {
        buckets: [0; 40],
        count: 0,
        max: 0,
    };
    let mut missed = 0;
    let mut checksum = 0u64;
    let mut deadline = add_ns(now(), PERIOD_NS);

    for round in 0..ROUNDS {
        sleep_until(&deadline)?;
        histogram.record(diff_ns(now(), deadline));

        // The periodic work: it must finish well inside the period.
        checksum = checksum.wrapping_mul(31).wrapping_add(round as u64);

        deadline = add_ns(deadline, PERIOD_NS);
        let behind = diff_ns(now(), deadline);
        if behind > 0 {
            // Overrun: skip to the next period still in the future.
            let skip = behind / PERIOD_NS + 1;
            deadline = add_ns(deadline, skip * PERIOD_NS);
            missed += skip;
        }
    }

    std::hint::black_box(checksum);
    println!(
        "{label}: lateness p50 <= {} ns, p99 <= {} ns, p99.9 <= {} ns, max {} ns, {} missed",
        histogram.quantile(0.50),
        histogram.quantile(0.99),
        histogram.quantile(0.999),
        histogram.max,
        missed
    );
    Ok(())
}

fn main() -> io::Result<()> {
    run("inherited timer slack")?;
    // Timer slack lets the kernel delay a fair-class thread's timer expiry to group
    // wake-ups (50 us inherited from init). Real-time policies do not use it.
    // SAFETY: PR_SET_TIMERSLACK takes one unsigned long and changes only this thread.
    if unsafe { libc::prctl(libc::PR_SET_TIMERSLACK, 1 as libc::c_ulong) } != 0 {
        return Err(io::Error::last_os_error());
    }
    run("timer slack 1 ns")
}
```

On the Playground (a shared virtual machine: the absolute numbers mean nothing for a tuned
host, the difference between the two lines does):

```text
inherited timer slack: lateness p50 <= 65535 ns, p99 <= 65535 ns, p99.9 <= 262143 ns, max 226866 ns, 0 missed
timer slack 1 ns: lateness p50 <= 16383 ns, p99 <= 16383 ns, p99.9 <= 32767 ns, max 213751 ns, 0 missed
```

- `TIMER_ABSTIME` makes the deadline absolute, so lateness does not accumulate; if the
  deadline has passed, the call returns at once (`clock_nanosleep(2)`). It returns the error
  number directly (not `-1`/`errno`), and `EINTR` after a signal handler.
- **Timer slack**: the kernel may delay a thread's timer expiries by its "current" slack to
  group wake-ups; init's value, 50 µs, is inherited by every process. It applies to
  `clock_nanosleep`, `nanosleep`, `epoll_wait`, `poll`, `select` and futex waits, and "is
  not applied to threads that are scheduled under a real-time scheduling policy"
  (`PR_SET_TIMERSLACK(2const)`). Setting it to 1 ns moved the median from the 32-64 µs
  bucket to the 8-16 µs bucket above. systemd sets it per service with `TimerSlackNSec=`.
- What is left after the slack is the wake-up path: idle-state exit, the interrupt, the
  scheduler. Measuring and shrinking it is `kernel-tuning.md` section 6.
- Decide the overrun policy (skip missed periods, as here, or run them late) and count it.

## 6. The housekeeping thread: timerfd, eventfd, epoll

```rust
//! The housekeeping side of a latency-critical process: a non-critical thread sleeps
//! in epoll_wait on a periodic timerfd (publish statistics) and an eventfd (shutdown),
//! while the hot thread never sleeps, never makes a system call and only polls an
//! atomic flag. Linux only.
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

const TIMER: u64 = 1;
const SHUTDOWN: u64 = 2;

fn check(result: i32) -> io::Result<i32> {
    if result < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(result)
    }
}

/// Takes ownership of a descriptor a system call just returned.
fn owned(fd: i32) -> OwnedFd {
    // SAFETY: `fd` was just returned by the kernel, is open and has no other owner.
    unsafe { OwnedFd::from_raw_fd(fd) }
}

fn periodic_timer(period: Duration) -> io::Result<OwnedFd> {
    // SAFETY: plain system call; the descriptor is checked before use.
    let fd = owned(check(unsafe {
        libc::timerfd_create(libc::CLOCK_MONOTONIC, libc::TFD_CLOEXEC)
    })?);
    // Both fields fit: the period is seconds long at most, nanoseconds are below 1e9.
    let interval = libc::timespec {
        tv_sec: period.as_secs() as libc::time_t,
        tv_nsec: period.subsec_nanos() as libc::c_long,
    };
    let spec = libc::itimerspec {
        it_interval: interval,
        it_value: interval,
    };
    // SAFETY: the descriptor is a timerfd; `spec` is valid; no old value requested.
    check(unsafe { libc::timerfd_settime(fd.as_raw_fd(), 0, &spec, std::ptr::null_mut()) })?;
    Ok(fd)
}

fn read_u64(fd: &OwnedFd) -> io::Result<u64> {
    let mut value = 0u64;
    // SAFETY: the buffer is 8 writable bytes, the size timerfd and eventfd require.
    let n = unsafe { libc::read(fd.as_raw_fd(), (&raw mut value).cast(), 8) };
    if n == 8 {
        Ok(value)
    } else {
        Err(io::Error::last_os_error())
    }
}

fn write_u64(fd: &OwnedFd, value: u64) -> io::Result<()> {
    // SAFETY: the buffer is 8 readable bytes, the size eventfd requires.
    let n = unsafe { libc::write(fd.as_raw_fd(), (&raw const value).cast(), 8) };
    if n == 8 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

fn watch(epoll: &OwnedFd, fd: &OwnedFd, token: u64) -> io::Result<()> {
    let mut event = libc::epoll_event {
        events: libc::EPOLLIN as u32,
        u64: token,
    };
    // SAFETY: both descriptors are open; `event` is valid for the call.
    check(unsafe {
        libc::epoll_ctl(
            epoll.as_raw_fd(),
            libc::EPOLL_CTL_ADD,
            fd.as_raw_fd(),
            &mut event,
        )
    })?;
    Ok(())
}

/// Waits for the timer or the shutdown request; publishes the hot thread's progress.
fn housekeeping(shutdown: &OwnedFd, stop: &AtomicBool, done: &AtomicU64) -> io::Result<()> {
    // SAFETY: plain system call; the descriptor is checked before use.
    let epoll = owned(check(unsafe { libc::epoll_create1(libc::EPOLL_CLOEXEC) })?);
    let timer = periodic_timer(Duration::from_millis(10))?;
    watch(&epoll, &timer, TIMER)?;
    watch(&epoll, shutdown, SHUTDOWN)?;
    let mut events = [libc::epoll_event { events: 0, u64: 0 }; 4];
    loop {
        // SAFETY: `events` has room for 4 entries; -1 waits without a time-out.
        let n = check(unsafe { libc::epoll_wait(epoll.as_raw_fd(), events.as_mut_ptr(), 4, -1) });
        let n = match n {
            Ok(n) => n as usize,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        for event in &events[..n] {
            match event.u64 {
                TIMER => {
                    let expirations = read_u64(&timer)?;
                    let count = done.load(Ordering::Relaxed);
                    println!("tick x{expirations}: hot thread at {count} items");
                }
                _ => {
                    read_u64(shutdown)?;
                    stop.store(true, Ordering::Release);
                    return Ok(());
                }
            }
        }
    }
}

fn main() -> io::Result<()> {
    let stop = Arc::new(AtomicBool::new(false));
    let done = Arc::new(AtomicU64::new(0));
    // SAFETY: plain system call; the descriptor is checked before use.
    let shutdown = Arc::new(owned(check(unsafe {
        libc::eventfd(0, libc::EFD_CLOEXEC)
    })?));

    let hot = {
        let (stop, done) = (Arc::clone(&stop), Arc::clone(&done));
        thread::spawn(move || {
            let mut local = 0u64;
            while !stop.load(Ordering::Acquire) {
                local = std::hint::black_box(local) + 1;
                if local.is_multiple_of(1024) {
                    // Single writer: a plain store, no read-modify-write.
                    done.store(local, Ordering::Relaxed);
                }
                std::hint::spin_loop();
            }
            local
        })
    };
    let keeper = {
        let (stop, done, shutdown) = (Arc::clone(&stop), Arc::clone(&done), Arc::clone(&shutdown));
        thread::spawn(move || housekeeping(&shutdown, &stop, &done))
    };

    thread::sleep(Duration::from_millis(35));
    write_u64(&shutdown, 1)?;
    let keeper_result = keeper
        .join()
        .map_err(|_| io::Error::other("housekeeping panicked"))?;
    keeper_result?;
    let total = hot
        .join()
        .map_err(|_| io::Error::other("hot thread panicked"))?;
    println!("stopped cleanly after {total} items");
    Ok(())
}
```

On the Playground it printed three ticks with the hot thread's progress, then
`stopped cleanly after 1681861 items` (the count varies by run).

- A `timerfd` read returns a `u64` with the number of expirations since the last read
  (`timerfd_create(2)`): more than 1 means the housekeeping thread fell behind.
- An `eventfd` holds a 64-bit counter: `write` adds, `read` returns and resets it (without
  `EFD_SEMAPHORE`); reads and writes are 8 bytes (`eventfd(2)`). It is the wake-up for a
  thread that sleeps in `epoll_wait`; the hot thread never sleeps, so it reads an atomic.
- The hot thread publishes progress with a plain `store` of a counter only it writes; no
  read-modify-write, no shared lock (`.claude/skills/rust-lock-free-concurrency/references/false-sharing.md`
  for keeping such counters on their own cache lines).
- Signals: handle `SIGTERM` on this thread too, with `signal-hook` 0.4.6 or a `signalfd`, and
  set the same flag.

## 7. Privileges and limits

| Need | Capability (`capabilities(7)`) | Without it |
|---|---|---|
| `SCHED_FIFO`/`SCHED_RR` | `CAP_SYS_NICE` | `RLIMIT_RTPRIO` soft limit above 0 |
| `SCHED_DEADLINE` | `CAP_SYS_NICE` | not possible |
| `mlock`/`mlockall` beyond the limit, huge pages via `memfd_create`/`mmap`/`shmctl` | `CAP_IPC_LOCK` | `RLIMIT_MEMLOCK`, checked against the whole address space for `MCL_CURRENT` |
| Affinity or policy of *other* processes, `mbind` with `MPOL_MF_MOVE_ALL` | `CAP_SYS_NICE` | only your own threads |
| Loading BPF programs, `perf_event_open` | `CAP_BPF`, `CAP_PERFMON` (Linux 5.8) | see `kernel-side-rust.md` |

Capability numbers from `include/uapi/linux/capability.h`: `CAP_IPC_LOCK` 14,
`CAP_SYS_NICE` 23, `CAP_PERFMON` 38, `CAP_BPF` 39. Grant the one capability needed, not
root: as a file capability, through `AmbientCapabilities=`, or with Docker's `--cap-add`
(`virtualization-and-containers.md`). These are the operator's grants.

## 8. Other platforms, in outline

- **Windows**: `windows-sys` (raw) and `windows` (wrapped), both 0.101.0 (2026-11-30), expose
  `SetThreadAffinityMask` and `SetThreadPriority` (`Win32::System::Threading`) and
  `VirtualLock` (`Win32::System::Memory`). There is no counterpart to `isolcpus`,
  `nohz_full` or cpusets in what was checked.
- **macOS**: no API to pin a thread to a CPU was verified for this skill; `objc2` 0.6.5 is
  the binding crate for Apple frameworks. `core_affinity` and `thread-priority` document
  their per-platform behaviour.

## 9. Mistakes this file prevents

- Pinning to a CPU number written for one host instead of one taken from the allowed mask.
- Setting `SCHED_FIFO` and not checking the result, so the service runs under the fair
  class and nobody knows.
- `mlockall` before the threads exist, or with default 2 MiB stacks under `MCL_FUTURE`, or
  without `CAP_IPC_LOCK` on a process with a large address space.
- `sleep(period)` after the work instead of an absolute deadline; leaving the 50 µs timer
  slack on a fair-class periodic thread.
- A hot thread that sleeps in `epoll_wait` or reads a timer descriptor itself.
