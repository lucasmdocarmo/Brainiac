# Domain 6 — Schedulers and OS-Level Programming

Read this when the question touches the kernel: scheduling, pinning, syscalls, cgroups,
signals, mmap, io_uring, eBPF, or `no_std`.

## The two schedulers

Every async Rust service has two schedulers stacked, and confusing them causes most
"my runtime is slow" misdiagnoses:

```
   application tasks
        |  scheduled by the runtime (tokio work-stealing, or thread-per-core)
   OS threads (workers)
        |  scheduled by the kernel (CFS/EEVDF), preemptive
   CPU cores
```

The runtime cannot fix a problem in the layer below. If the kernel deschedules a worker
mid-critical-section, no amount of task-level tuning helps — that is a pinning,
priority, or cgroup-quota problem.

## Linux CFS/EEVDF and cgroup throttling

Linux began moving from CFS to EEVDF in kernel 6.6; both are fair-share schedulers with
a virtual-runtime notion. What matters operationally is **cgroup CPU bandwidth
control** (cgroup v2):

- `cpu.max` holds `$MAX $PERIOD` in microseconds: the group may run for `$MAX` in each
  `$PERIOD`. The default period is 100000 (100 ms). Exhaust the quota and every thread
  in the cgroup is throttled until the next period — with the default period, a stop
  of up to nearly 100 ms.
- This is a cause of p99/p999 spikes in containerized services that application
  profiles do not show. Check `cat /sys/fs/cgroup/cpu.stat` for `nr_throttled` and
  `throttled_usec`.
- More threads make it worse, not better: 32 busy threads sharing a 2-CPU quota
  (200 ms of CPU per 100 ms period) use it up in about 6 ms and then stall for the
  remaining 94 ms.

The fix is to size the thread pool to the quota, not to the machine:

```rust
// edition 2024, stable; Cargo.toml: tokio = { version = "1", features = ["full"] }
fn worker_threads() -> usize {
    // On Linux this takes the affinity mask and the cgroup CPU quota into account when
    // it can read them. One thread is the safe answer when the query fails.
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

fn main() {
    // An explicit builder puts the thread count in the code, where a reviewer sees it.
    // This is the same source tokio's default uses: apply your own limit here.
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(worker_threads())
        .enable_all()
        .build()
        .expect("the tokio runtime should start: it needs only threads and an I/O driver");
    rt.block_on(async { /* service */ });
}
```

`available_parallelism` takes the CPU affinity mask and cgroup CPU quotas into account
on Linux when it can query them; its documentation lists the cases where it over- or
undercounts. Tokio's default worker count (tokio 1.54) comes from the same function,
or from the `TOKIO_WORKER_THREADS` environment variable, and `num_cpus::get()` (1.17)
also checks affinity and cgroups. So the default is already quota-aware; set
`worker_threads` yourself when the service must use fewer threads than that, and size
every other pool (rayon, blocking threads, your own) against the same number.

## Real-time scheduling and pinning

For hard latency targets on dedicated hardware:

| Lever | Effect | Risk |
| --- | --- | --- |
| `sched_setaffinity` (pin thread to core) | Removes migration, keeps L1/L2 warm | Under-utilization if the shard is idle |
| `isolcpus=` + `nohz_full=` boot params | Keeps other tasks off those cores and stops the tick whenever possible | Requires host control; wasted cores when idle |
| `SCHED_FIFO`/`SCHED_RR` with a priority | Preempts normal tasks | A spinning RT thread starves the other threads on its core, kernel work included; only a safety net remains (RT throttling up to Linux 6.11, the fair server from 6.12; by default either leaves waiting normal tasks 50 ms per second); needs `CAP_SYS_NICE` (or an `RLIMIT_RTPRIO` allowance) and a watchdog |
| `mlockall(MCL_CURRENT|MCL_FUTURE)` | Pages stay in RAM: no fault to bring one back from swap | Higher RSS commitment |
| Transparent hugepages off, explicit hugepages on | Larger TLB reach without the kernel's background THP work | Manual reservation |
| IRQ affinity moved off the hot cores (`/proc/irq/<n>/smp_affinity_list` lists the CPUs allowed for interrupt `n`; `irqaffinity=` sets the default at boot) | Device interrupts are no longer handled on those cores | Host-level access; an interrupt controller without affinity support keeps its default; `irqbalance` may move interrupts again unless the cores are excluded (it skips `isolcpus` and `nohz_full` CPUs by default, and `IRQBALANCE_BANNED_CPULIST` names others) |

```rust
// Cargo.toml: core_affinity = "0.8"
// Not compiled for this page: core_affinity is not on the Rust Playground. Both calls
// were checked against the core_affinity 0.8.3 documentation on docs.rs
// (`get_core_ids() -> Option<Vec<CoreId>>`, `set_for_current(CoreId) -> bool`,
// `CoreId { pub id: usize }`), and the function compiles against a stand-in module with
// those signatures.
// `run_decoder` is the caller's function.
fn spawn_decoder() -> std::io::Result<std::thread::JoinHandle<()>> {
    // The fourth core this process may use, when there is one; unpinned otherwise.
    let core = core_affinity::get_core_ids().and_then(|ids| ids.get(3).copied());
    std::thread::Builder::new()
        // The name shows up in `perf` output and under /proc.
        .name("md-decoder".into())
        .spawn(move || {
            if let Some(core) = core {
                // Pin before the thread allocates its working set, so first-touch
                // placement puts that memory on this core's NUMA node. A failure is
                // reported in release builds too: an unpinned decoder changes the latency.
                if !core_affinity::set_for_current(core) {
                    eprintln!("md-decoder: pinning to core {} failed", core.id);
                }
            }
            run_decoder();
        })
}
```

Pin before allocating the thread's working set, so first-touch NUMA placement puts the
memory on the local node. On a multi-socket machine, memory on a remote node is slower
to reach than local memory; `numactl --hardware` lists the nodes and `numastat` the
per-node hit and miss counts.

## Syscalls from Rust

- `rustix` — memory-safe and I/O-safe wrappers with configurable backends: on Linux
  the default `linux_raw` backend makes raw system calls without going through libc;
  works without `std` when its `std` feature is off (rustix 1.x).
- `nix` — safe wrappers over the `libc` crate's functions.
- `libc` — raw declarations; use when nothing else exposes the call.

A syscall costs a kernel entry and exit plus the cache disturbance that comes with it;
how much depends on the CPU, the kernel and its mitigations, so measure it (`perf
trace -s` or `strace -c` give counts and times). On a latency-critical path, count
syscalls per operation as deliberately as allocations.

## epoll versus io_uring

```
epoll:      one epoll_wait returns up to maxevents ready descriptors,
            then at least one read or write system call per ready descriptor
            (edge-triggered: repeat until the call returns EAGAIN)
io_uring:   fill SQEs in a shared ring, one io_uring_enter submits many operations,
            completions are read from the shared ring without a system call
```

epoll reports readiness and the I/O itself is still one system call per operation
(epoll(7)); io_uring carries the operation and its result in rings shared with the
kernel (io_uring(7)).

io_uring turns per-operation syscalls into per-batch syscalls, supports registered
buffers and files (removing per-op fd lookup and page pinning), and can run in
`IORING_SETUP_SQPOLL` mode where a kernel thread polls the submission queue and the
application submits without a syscall for as long as that thread stays awake (after
`sq_thread_idle` ms without work it sleeps and must be woken with `io_uring_enter`).
Crates: `io-uring` (raw, actively released), `compio` (an actively released runtime),
and `tokio-uring`, `glommio` and `monoio`, none of which has had a release since 2024
(crates.io, 2026-12-07; `async-and-runtimes.md` has the details). Caveats worth stating:
kernel-version dependent feature availability; some sandboxes and seccomp profiles block
it (Docker's default profile does), and the `kernel.io_uring_disabled` sysctl restricts
it to processes with `CAP_SYS_ADMIN` or in the `io_uring_group` group (value 1) or
disables it for everyone (value 2); and completion semantics
differ enough from readiness that porting is not mechanical.

## mmap

`memmap2` for file-backed mappings. Uses: zero-copy reads of large files, shared memory
between processes, persistent structures. The hazards to state whenever recommending
it: a page fault inside a "memory access" is a stall of unpredictable length (bad for
latency paths), `MAP_POPULATE` (`MmapOptions::populate`) or explicit prefault avoids
the first-touch storm, and a file-backed map whose file is modified, in or out of
process, is undefined behavior the type system cannot see — which is why memmap2's
file-backed constructors are `unsafe fn`: use them only when you control all writers.

## Signals

Signal handlers run in a context where almost nothing is legal (async-signal-safe
functions only — no allocation, no locks). The correct Rust pattern is the
self-pipe/atomic-flag: the handler does a single `write` to a pipe or sets an
`AtomicBool`, and the real work happens in normal code. `signal-hook` implements this;
in async, `tokio::signal` integrates it with the runtime. For a service, handle SIGTERM
(graceful drain) and SIGINT; SIGKILL and SIGSTOP cannot be caught, blocked or ignored.

## eBPF with aya

`aya` writes both the kernel-side program and the userspace loader in Rust. Use it to
observe what the application cannot: syscall latency distributions, TCP retransmits per
connection, scheduler run-queue delay, page-fault sources. The advantage over
application-level instrumentation is that it measures the layers below you, which is
often where unexplained tail latency lives. Loading eBPF programs needs privileges
(`CAP_BPF` since Linux 5.8, with further capabilities depending on the program type;
`CAP_SYS_ADMIN` before that). Aya uses the kernel's BTF, where the kernel provides
it, so one build can run on several kernel versions.

## `no_std`

```rust
// Fragment: the top of a no_std library crate.
#![no_std]
// Opts into Vec, Box and String. The final binary has to supply the allocator.
extern crate alloc;
// Atomics live in `core`, on the targets that support them.
use core::sync::atomic::{AtomicU32, Ordering};
```

`core` gives the language essentials; `alloc` adds heap types once a `#[global_allocator]`
exists; `std` adds OS abstractions. Targets: embedded, kernel modules, WASM, and any
library that wants to be usable in all of them. Building the standard library crates
yourself for a target needs Cargo's `-Z build-std`, which is nightly-only. Rust code
in the Linux kernel is `no_std`: it links `core` but not `std`, and uses the kernel's
own `kernel` crate for everything else.

## Diagnostic map: symptom to kernel tool

| Symptom | Tool | What it shows |
| --- | --- | --- |
| Periodic multi-ms stalls in a container | `cat /sys/fs/cgroup/cpu.stat` | `nr_throttled`, `throttled_usec` |
| Latency spikes with idle CPU | `perf sched record`, then `perf sched latency` | Scheduling latency per task |
| High sys time | `strace -c -f` or `perf trace` | Syscall counts and durations |
| Unexplained stalls on memory access | `perf stat -e page-faults` (`perf list sw` lists the other software counters) | How often the process faults |
| Cross-core cache fights | `perf c2c record/report` | The contended cache lines and the accesses that hit them |
| NUMA imbalance | `numastat` | Per-node hit and miss counts |
| Interrupt jitter | `cat /proc/interrupts`, read twice and compared | The per-CPU count of each interrupt: which ones land on the hot cores |

All of these are host-level tools, several need elevated privileges, and the
real-time and boot-parameter levers above change the machine for every process on
it: describe the command and what it shows, and leave running it to the user.
