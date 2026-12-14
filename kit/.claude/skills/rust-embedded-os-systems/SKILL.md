---
name: rust-embedded-os-systems
description: Rust below and beside the operating system, with deadlines - no_std and no_main, core and alloc, targets and their atomics (thumbv6m and riscv32imc have no compare-and-swap), panic handlers and the abort strategy, heaps with bounded allocation time, cortex-m-rt and riscv-rt start-up, memory.x and linker scripts, flip-link, edition-2024 unsafe attributes and static mut rules, code size; volatile MMIO, svd2rust PACs, interrupt priorities, sharing with the main loop (atomics, critical sections, a load/store-only interrupt ring, portable-atomic), DMA rules, cycle counting with DWT and mcycle; embedded-hal 1.0 drivers tested on the host, HAL crates, RTIC 2, Embassy, esp-rs; probe-rs, defmt and RTT, semihosting, QEMU boards, on-target tests; on Linux, libc, rustix and nix, a start-up placement check, pinning, SCHED_FIFO, mlockall and its address-space limit, timer slack, absolute-time periodic loops, timerfd and eventfd housekeeping, capabilities, systemd and cgroup v2 limits; kernel tuning for determinism (cpuset isolated partitions and isolcpus, nohz_full, rcu_nocbs, IRQ affinity, RT throttling and the fair server, PREEMPT_RT, C-states and PM QoS, THP) verified with rtla, cyclictest, perf sched and an in-process noise monitor; Rust for Linux status, aya and libbpf-rs, sched_ext with scx, windows-drivers-rs and Rust operating systems; rust-vmm, Firecracker, Cloud Hypervisor, crosvm; static musl images, Docker options and seccomp; Kubernetes CPU, topology and memory managers, Slurm binding, KEDA and Terraform; wasmtime and wasmer embedding. Use when writing or reviewing firmware, interrupt handlers or no_std libraries, when a Linux service must get deterministic CPU time, memory and timers from the host, when proposing host, VM, container or cluster settings for a latency-critical Rust process, or when deciding whether code belongs in the kernel.
---

# Rust embedded and operating-system programming

Two places where a deadline meets the hardware or the kernel directly: a microcontroller
with no operating system, and a Linux host tuned so that one Rust thread owns a core. The
same questions apply to both: what runs before your code, what can interrupt it, what it
shares and how, and how to prove the worst case. Depth is in `references/`; this page is the
map and the rules.

Facts were checked on 2026-11-30 against primary sources for Rust 1.100.0 (edition 2024;
Rust 1.100.1 was released on 2026-11-27; the Playground then served 1.100.0 and now serves
1.100.1, and Compiler Explorer has 1.100.0), Linux 7.3 (the current stable series; 6.18 and 6.12 are the newest long-term ones),
Kubernetes 1.37, Slurm 26.11, and the crate and tool versions named in each file. Ten Rust
code blocks are complete and compiled: five Linux programs built, run and linted on the Rust
Playground; three `no_std` libraries whose host tests ran there under Clippy and Miri and
which were also built for bare-metal targets on Compiler Explorer; a panic handler built
for three bare-metal targets there and linted on the Playground; and a Cortex-M critical
section built for `thumbv6m-none-eabi` and `thumbv7em-none-eabihf`. Three framework
skeletons (cortex-m-rt, RTIC, Embassy) use crates neither service has and say "not
compiled". **No device, probe, kernel setting, VM, container or cluster was touched.**
Revised on 2026-12-07: every compiled block was built and run again (Playground stable
1.100.1, Miri under Stacked and Tree Borrows; Compiler Explorer rustc 1.100.0, with the
`--print cfg` facts re-printed), and versions and releases were re-checked that day.

Before acting: the repo's own target, runtime crate, HAL, linker script, framework and
`rust-version` win (`.claude/brainiac/BRAINIAC.md`). Flashing, erasing or resetting a device,
loading a kernel module, a BPF program or a BPF scheduler, and changing boot parameters,
sysctls, IRQ affinity, cpusets, container or cluster settings are the user's or the
operator's actions: describe them with the measurement that justifies them, never run them
from code, a build or a test (`.claude/rules/rust/hot-path.md`). `unsafe` for registers, system
calls and statics follows foundation 1 of `.claude/brainiac/rust.md`.

## Which file to read

| Question | File |
|---|---|
| `core`, `alloc`, `std`; which targets have which atomics; panic handlers; a heap or not; what cortex-m-rt and riscv-rt do before `main`; `memory.x`; stack overflow; edition 2024 attributes; code size | `references/no-std-and-startup.md` |
| `volatile` and MMIO, PACs, NVIC priorities, sharing with interrupt handlers, critical sections, portable-atomic, an interrupt-to-main ring, DMA, counting cycles | `references/interrupts-and-shared-state.md` |
| embedded-hal 1.0 drivers and host tests, HAL crates, RTIC 2, Embassy, Espressif chips, priority assignment | `references/hal-rtic-embassy.md` |
| probe-rs, defmt and RTT costs, semihosting, QEMU boards, tests on host, QEMU and target, size and stack | `references/embedded-tooling.md` |
| libc, rustix or nix; the start-up sequence; placement check; pinning; `SCHED_FIFO`; `mlockall`; timer slack; periodic loops; timerfd and eventfd; capabilities; systemd | `references/linux-threads-and-timers.md` |
| CPU isolation, `nohz_full`, RCU, IRQs, RT throttling and the fair server, PREEMPT_RT, THP, idle states; `rtla`, `cyclictest`, `perf sched`; an in-process noise monitor | `references/kernel-tuning.md` |
| Rust for Linux status, aya, libbpf-rs, sched_ext and scx, Windows drivers, Rust operating systems | `references/kernel-side-rust.md` |
| Steal time, rust-vmm, Firecracker, Cloud Hypervisor, crosvm; namespaces; static images; Docker options and seccomp | `references/virtualization-and-containers.md` |
| Kubernetes CPU, topology and memory managers, huge pages; Slurm binding; KEDA; Terraform | `references/orchestration.md` |
| wasmtime and wasmer as in-process sandboxes: fuel, epochs, pooling, bounds checks | `references/webassembly-runtimes.md` |

Related subjects elsewhere in the kit:

| Subject | Where |
|---|---|
| Overview of OS scheduling, syscalls, `mmap`, signals, eBPF and `no_std` | `.claude/skills/advanced-rust-engineering/references/schedulers-and-os.md` |
| Container build, cgroup quota arithmetic, probes, operators | `.claude/skills/advanced-rust-engineering/references/kubernetes-and-deployment.md` |
| `mmap`, huge pages, `mlock`, pre-faulting, NUMA first touch; `GlobalAlloc` and `Allocator` | `.claude/skills/rust-memory-allocators/references/os-memory.md`, `allocator-traits.md` |
| SPSC and other queues, memory orderings, false sharing | `.claude/skills/rust-lock-free-concurrency/SKILL.md` |
| Sockets, busy polling, io_uring, kernel bypass | `.claude/skills/rust-async-io-networking/SKILL.md` |
| Cross compilation, QEMU user mode, binary size, linkers | `.claude/skills/rust-compiler-codegen-build/references/cross-compilation.md`, `binary-size-and-linking.md` |
| perf, bpftrace, aya uprobes, latency histograms | `.claude/skills/rust-debugging-profiling-observability/SKILL.md` |

The unsafe, FFI and security material (Miri, sanitizers in depth, `unsafe` audit) belongs
to the kit's unsafe and FFI skill.

## What takes time from a deadline

On a microcontroller:

- **Interrupt latency added by masking**: every critical section, RTIC lock and log call
  that masks interrupts delays every interrupt it masks by its full length.
- **Arithmetic the core lacks**: division on Armv6-M and floating point without an FPU are
  library calls (`__aeabi_uidivmod`, `__aeabi_dadd`).
- **Flash wait states and caches**: code and constants fetched from flash; DMA and caches on
  Cortex-M7 need barriers or cache maintenance.
- **Logging over a probe**: RTT in blocking mode stops the program when the buffer fills.
- **Allocation**: unless the allocator's time is bounded (TLSF), a heap call has none.

On a Linux host:

- **The kernel's own work on the CPU**: interrupts, the tick, kernel threads, RCU, other
  tasks; a sleeping thread's wake-up through idle states.
- **What the thread asks for**: system calls, page faults (first touch, swap,
  compaction), locks that sleep.
- **Policy limits**: a cgroup CPU quota that stops the group; the 50 µs timer slack of a
  fair-class thread; the fair server's share on a CPU where fair tasks wait.
- **Virtualisation and containers**: steal time, exits, seccomp-blocked fast paths.

## Rules

**Bare metal**

- **Build every `no_std` library for the weakest target it supports**; `fetch_add` and
  compare-and-swap do not exist on `thumbv6m-none-eabi` or `riscv32imc-unknown-none-elf`.
- **One panic handler, chosen for the product**: record the cause, then reset; never loop
  forever in the field.
- **Static allocation first**; a heap only with a bounded-time allocator and a reason.
- **No references to `static mut`** (denied in edition 2024): atomics, critical-section
  mutexes, `StaticCell`, framework resources.
- **Measure size and stack per release** (`cargo size`, `paint-stack`); link with flip-link
  or a stack limit so an overflow faults instead of corrupting statics.

**Interrupts and shared state**

- **One owner per register**; `modify` on a register an interrupt also writes happens with
  interrupts masked, or through set/clear registers.
- **Single-writer words are atomics; streams are a load/store-only ring; everything else
  is a critical section**, and the longest critical section is in the latency budget.
- **Interrupt handlers acknowledge, move, signal, return**: no logging, no formatting, no
  waiting.
- **DMA buffers are `'static` or owned by the transfer**, with fences at start and end.
- **Cycle counts measured on the target** (DWT CYCCNT, `mcycle`, a GPIO and a scope) for
  every handler on a deadline; QEMU timing is not target timing.

**Frameworks**

- **Drivers depend on embedded-hal traits and are tested on the host** with a fake bus.
- **Choose the execution model for the deadlines**: RTIC for static priorities and shared
  resources with analysis, Embassy for many I/O activities, interrupt executors or
  handlers for what must preempt.
- **Periodic work on an absolute schedule** (`Ticker`, monotonics, `TIMER_ABSTIME`).

**The Linux process**

- **Check placement at start-up and log it**: allowed CPUs, SMT siblings, NUMA nodes of
  CPUs, memory and NIC, `cpu.max`, `nr_throttled`, limits, capabilities. Refuse or degrade
  loudly.
- **Pin inside the allowed mask**, never to host-specific numbers.
- **Check every privileged call** (`SCHED_FIFO`, `mlockall`, the latency request) and decide
  what failure means.
- **Create threads with explicit stack sizes, then lock**: `MCL_FUTURE` locks every later
  stack, and `MCL_CURRENT` is checked against the whole address space without
  `CAP_IPC_LOCK`.
- **Prove the steady state**: zero faults and involuntary switches from `getrusage`, and no
  system calls.
- **Timers, signals and shutdown on a housekeeping thread** through timerfd, eventfd and
  epoll; the hot thread reads flags.
- **Set the timer slack to 1 ns** (or use a real-time policy) for a fair-class thread that
  sleeps on a deadline.

**The host and the cluster** (proposed to the operator, with measurements)

- **Isolate with a cpuset partition or `isolcpus`, plus `nohz_full` and IRQ affinity**, one
  mechanism at a time, measured with `rtla osnoise` or `rtla timerlat` for hours.
- **Keep fair-class tasks off real-time CPUs** instead of disabling RT throttling or the
  fair server.
- **Confine containers with cpusets, never CPU quotas**; add `SYS_NICE` and `IPC_LOCK`, not
  privilege; check seccomp before blaming code.
- **Kubernetes: Guaranteed QoS, integer CPUs, static CPU manager with `full-pcpus-only`,
  `single-numa-node` topology in pod scope, memory manager, huge pages.** Slurm:
  `--cpu-bind=verbose,...`, `--mem-bind=local`, per-thread pinning inside the mask.
- **Kernel code last**: a BPF program or a sched_ext policy before a module, and never a
  probe on the hot path without measuring it.

## How to see it

The user runs these; each is explained in the file named.

| Question | Tool | File |
|---|---|---|
| How big is the firmware, and what is in it? | `cargo size -- -A -x`, `cargo nm -- --size-sort` | `references/embedded-tooling.md` |
| How many cycles does this handler take? | DWT CYCCNT, `mcycle` | `references/interrupts-and-shared-state.md` |
| What is the interrupt latency? | GPIO at handler entry, logic analyser | `references/interrupts-and-shared-state.md` |
| Where does the MCU spend time? | `probe-rs profile` (halts the core per sample) | `references/embedded-tooling.md` |
| What did the process get? | the placement check program | `references/linux-threads-and-timers.md` |
| Does the hot thread fault or get preempted? | `getrusage(RUSAGE_THREAD)` before and after | `references/linux-threads-and-timers.md` |
| How late do periodic wake-ups run? | the absolute-time loop's histogram; `rtla timerlat`; `cyclictest --default-system` | `references/linux-threads-and-timers.md`, `references/kernel-tuning.md` |
| What interrupts a spinning thread? | `rtla osnoise`; the in-process noise monitor; `/proc/interrupts` twice | `references/kernel-tuning.md` |
| Is the container throttled? | `cpu.max`, `nr_throttled` in `cpu.stat` | `references/linux-threads-and-timers.md` |
| Is the hypervisor taking time? | `steal` in `/proc/stat` | `references/virtualization-and-containers.md` |

## What this costs

- **Isolation and exclusive cores** take CPUs from everything else, in a host and in a
  cluster; autoscaling a pinned tier is slow and can be refused at admission.
- **`nohz_full` and PREEMPT_RT** make kernel entries dearer and lower throughput.
- **Real-time priority and spinning** can starve kernel work on that CPU; locked memory
  cannot be reclaimed; limited idle states cost power and can lower turbo frequency.
- **Static allocation and no heap** mean fixed capacities decided up front.
- **Frameworks** (RTIC, Embassy) bring their model with them; leaving one is a rewrite.
- **Young crates**: some HALs, the Rust BPF scheduler framework and the Windows driver
  crates are early; each file gives versions and dates. Re-check them when proposing a
  dependency.
- **Portability**: the host material is Linux; the bare-metal material is per core and per
  chip.
