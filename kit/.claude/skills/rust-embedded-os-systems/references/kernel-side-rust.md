# Rust on the kernel side: Rust for Linux, eBPF, sched_ext, Windows drivers, OS projects

What exists for running Rust code inside a kernel or next to it, how mature each piece is
today, and what it means for a team that writes latency-critical user-space services.
Checked on 2026-11-30 against the Linux 7.3 tree on git.kernel.org (`Documentation/rust/`
at v6.18, v6.19, v7.0 and v7.3, `Documentation/process/changes.rst`,
`Documentation/scheduler/sched-ext.rst`, `samples/rust/`, and the presence of the in-tree
Rust drivers named below), docs.rs for aya 0.16.0 and the aya book, the libbpf-rs and
windows-drivers-rs READMEs, the scx repository at v1.1.5 (README files), crates.io for
every version, and the READMEs and commit feeds of the operating-system projects in
section 6. Crate versions and the scx release re-checked on 2026-12-07 (unchanged).

**Loading a kernel module, a BPF program or a BPF scheduler is the user's decision on the
user's machine**, made with the privileges the machine's owner grants. Nothing here was
loaded or built: kernel code needs a configured kernel tree and the target kernel, which
the compile services do not have. No example in this file is compiled; the module and BPF
material is described in prose with names checked against the sources above.

## 1. Choosing a mechanism

Prefer, in this order, the least invasive tool that answers the need:

1. **A BPF program** (observe, filter, steer packets, choose a socket): verified by the
   kernel before it runs, removable at run time.
2. **A sched_ext scheduler** for the non-real-time part of a machine (section 4).
3. **A user-space driver** through VFIO or kernel bypass for a device the hot path owns
   (`.claude/skills/rust-async-io-networking/references/kernel-bypass.md`).
4. **A kernel module**, last: kernel code runs with the kernel's privileges, and there is
   no stable in-kernel API for modules outside the tree.

## 2. Rust for Linux: status in mainline

- Rust support was merged in Linux 6.1 (the 6.19 documentation says so in its section "The
  Rust experiment"). That section, which called the support experimental, is in the
  documentation of 6.18 and 6.19 and **absent from 7.0 and later**.
- It is optional: `CONFIG_RUST`. Minimum tools for 7.3 (`process/changes.rst`): rustc
  1.85.0, bindgen 0.71.1, and Clang/LLVM 17.0.1 (bindgen uses libclang).
  `make LLVM=1 rustavailable` explains what is missing (quick-start guide).
- Architectures (`rust/arch-support.rst`, 7.3), all "Maintained": arm (ARMv7 little-endian
  only), arm64 (little-endian only), loongarch, riscv (`riscv64` and LLVM/Clang only), s390
  (`CONFIG_EXPOLINE` must be disabled), um, x86 (`x86_64` only).
- In-tree Rust code at v7.3 includes the Android Binder driver (`drivers/android/binder/`),
  the `nova-core` GPU driver, the `tyr` DRM driver, the `rnull` null block driver, the
  `ax88796b_rust` PHY driver, the DRM panic QR code generator (`drm_panic_qr.rs`) and a
  cpufreq driver (`rcpufreq_dt.rs`). `samples/rust/` holds samples for a minimal module, a
  misc device, DMA, debugfs, configfs, I2C, PCI, platform, USB, faux, auxiliary, serdev and
  SoC drivers.

What kernel Rust looks like (from `samples/rust/rust_minimal.rs` at v7.3, described rather
than copied): a `module!` invocation names the type, the module name, authors, description,
licence and parameters; the type implements `kernel::Module`, whose `init(&'static
ThisModule) -> Result<Self>` is the load path, and its `Drop` is the unload path.
Allocation is explicit and fallible: `KVec::push(value, GFP_KERNEL)` returns a `Result`.
Code uses the kernel's own `kernel` crate, never `std`, and can use only the subsystems for
which Rust abstractions exist in that kernel version: check `rust/kernel/` and
`samples/rust/` of the tree you build against.

For a user-space latency engineer the practical points are: Rust in the kernel is kernel
code under the kernel's rules (GPL, the kernel's review, no stable API for out-of-tree
code), and it does not change the user-space tuning in `kernel-tuning.md`.

## 3. eBPF from Rust

### aya

`aya` 0.16.0, `aya-ebpf` 0.3.0, `aya-log` 0.4.0, `aya-build` 0.2.1 (all need Rust 1.98). From
its documentation: aya "does not rely on libbpf nor bcc", is built "purely in Rust, using
only the libc crate to execute syscalls", and supports BTF, "transparently enabled when
supported by the target kernel"; the aya book lists "Compile Once, Run Everywhere (CO-RE)
relocations, applied to eBPF programs at load time using the target kernel's BTF" and
bindings to kernel types generated with `aya-tool`. `aya-tool` is not on crates.io: the
book installs it from the aya Git repository (a step the user takes).

Program types in aya 0.16.0 (its `programs` module): `Xdp`, `SchedClassifier` (TC),
`SocketFilter`, `ReusePortSocketFilter`, `SkReuseport`, `SkLookup`, `SockOps`, `SkMsg`,
`SkSkb`, `FlowDissector`, the cgroup programs (`CgroupSkb`, `CgroupSock`, `CgroupSockAddr`,
`CgroupSockopt`, `CgroupSysctl`, `CgroupDevice`), `KProbe`, `UProbe`, `TracePoint`,
`RawTracePoint`, `BtfTracePoint`, `FEntry`, `FExit`, `Lsm`, `LsmCgroup`, `PerfEvent`,
`Iter`, `Extension`, `LircMode2`. There is no `struct_ops` program type in that list, so
sched_ext schedulers (which are `struct_ops`) are not written with aya 0.16.

Maps: arrays, hash maps, LPM trie, Bloom filter, queue, stack, stack traces, ring buffer
("as of Linux 5.8, this is the preferred way" to send events), perf event arrays, socket
maps, XDP maps, and the cgroup, inode and socket storage maps.

What a BPF program may do (aya book): 512 bytes of stack (256 with tail calls), no heap,
no `core::fmt`, no panics, no `main`; most code reads kernel memory and is `unsafe`.

Project layout and the user-space loader are in
`.claude/skills/rust-debugging-profiling-observability/references/ebpf-and-tracing.md`
(the `aya-template` layout, `Ebpf` and the uprobe example); this file does not repeat them.

### libbpf-rs

`libbpf-rs` 0.27.2 and `libbpf-cargo` 0.27.2 (MSRV 1.82; LGPL-2.1-only or BSD-2-Clause)
wrap libbpf (`libbpf-sys` 2.0.0+v1.8.0): the BPF program is written in C, and
`libbpf-cargo` generates a Rust skeleton for loading it. Choose it when the BPF side
already exists in C, when you need libbpf's full feature set (the scx schedulers in
section 4 use it), or when the team writes BPF in C.

### What BPF is good for on a latency path, and what it costs

- **Before the network stack**: an `Xdp` program drops, redirects or steers packets at the
  driver; `SkReuseport` chooses which socket of an `SO_REUSEPORT` group receives a packet,
  so that a flow lands on the thread (and core) that owns it. AF_XDP and kernel bypass are in
  `.claude/skills/rust-async-io-networking/references/kernel-bypass.md`.
- **Observation**: tracepoints and probes for scheduler delay, faults and system calls on
  the hot CPUs.
- **Cost**: a BPF program runs on the CPU and in the context of the event that triggers it.
  Attached to a per-packet or per-call event of the hot path, it is part of the hot path:
  measure with and without it.
- **Privileges**: `CAP_BPF` ("employ privileged BPF operations", Linux 5.8) and
  `CAP_PERFMON` for performance monitoring (`capabilities(7)`), plus what the program type
  requires; before 5.8 it was `CAP_SYS_ADMIN`. A container runtime's default seccomp
  profile may block `bpf` and `perf_event_open` (`virtualization-and-containers.md`).

## 4. sched_ext: schedulers in BPF, user space in Rust

From `Documentation/scheduler/sched-ext.rst` (7.3) and the scx repository (v1.1.5,
2026-11-24):

- A scheduler class "whose behavior can be defined by a set of BPF programs", in mainline
  since 6.12 (`CONFIG_SCHED_CLASS_EXT`), loadable and removable at run time.
- "The system integrity is maintained no matter what the BPF scheduler does": on an error,
  a stalled runnable task, or `SysRq-S`, the kernel aborts the BPF scheduler and reverts all
  tasks to the fair class.
- It schedules tasks of `SCHED_NORMAL`, `SCHED_BATCH`, `SCHED_IDLE` and `SCHED_EXT` (with
  `SCX_OPS_SWITCH_PARTIAL`, only `SCHED_EXT` ones); real-time and deadline tasks are not
  in that list. `cat /sys/kernel/sched_ext/state` shows whether one is enabled and
  `/sys/kernel/sched_ext/root/ops` its name.
- In scx v1.1.5 the schedulers in `scheds/rust/` (among them `scx_bpfland`, `scx_lavd`,
  `scx_layered`, `scx_rusty`, `scx_cosmos`, `scx_p2dq`) have their user-space part in Rust
  and their BPF part in C; the shared crate `scx_utils` 1.1.5 (GPL-2.0-only) depends on
  `libbpf-rs` 0.27.2. The README requires Rust 1.91 or later and points to `scx_rustsched`,
  a framework for writing the BPF side itself in Rust; its schedulers live under
  `scheds/experimental/`, whose README says they "are experimental" and that running them
  in production "is not recommended". `scx_rustland_core` 2.4.15 on crates.io is a
  "framework to implement sched_ext schedulers running in user space".

For low latency: sched_ext can give the *non-real-time* part of a machine a policy that
suits it (keep a service's threads on cores that share a cache, favour wake-ups of
latency-sensitive tasks) without patching the kernel. It does not replace isolation and
real-time policy for the hot threads, which should not be in the fair or ext class at all.
Its kernel interface carries no stability guarantee across kernel versions; a scheduler is
built and tested for the kernel it runs on, and the `state` file is worth monitoring.

## 5. Windows drivers in Rust, in outline

`windows-drivers-rs` (Microsoft; crates `wdk` 0.5.0, `wdk-sys` 0.5.2, `wdk-build` 0.6.0 with
MSRV 1.91, `wdk-macros` 0.5.2, all 2026-10-26). Its README: support for WDM, KMDF and UMDF
drivers in mind; "still in early stages of development and is not yet recommended for
production use". Kernel-mode crates set `panic = "abort"`, are `no_std`, define a panic
handler and optionally a global allocator; builds use `cargo make` today, with `cargo-wdk`
in preview as its replacement. Building and signing a driver needs the Windows Driver Kit,
which the user installs.

## 6. Operating systems written in Rust: pointers only

| Project | What its README says | Activity (last commit, 2026-11-30) |
|---|---|---|
| Redox OS | the `redox` repository "is the Build System for Redox OS"; the project points to its book and website | 2026-11-30 |
| Asterinas | "toward a production-grade Linux alternative—memory safe, high-performance" | 2026-11-30 |
| Tock | an embedded OS "for running multiple concurrent, mutually distrustful applications on Cortex-M and RISC-V" | 2026-11-30 |
| Hubris (Oxide Computer) | "a microcontroller operating environment designed for deeply-embedded systems with reliability requirements" | 2026-11-20 |
| Hermit | the kernel of a unikernel project | 2026-11-30 |
| Theseus | a research OS on "intralingual design" | 2024-09-22 |

Building your own kernel: the `x86_64` crate (0.15.5; 0.16.0-rc.0 in preview) wraps the
architecture's structures and instructions; `bootloader` 0.11.17 calls itself "an
experimental x86_64 bootloader" for BIOS and UEFI, needs a nightly toolchain with the
`llvm-tools` component, and builds the disk image from a build script (`UefiBoot`,
`BiosBoot`); `bootimage` 0.10.5 is the image builder for the older `bootloader` 0.9 line.

## 7. Mistakes this file prevents

- Writing a kernel module for something a BPF program, a cpuset or a user-space driver
  could do.
- Treating a probe on a per-message function as free.
- Expecting sched_ext to schedule real-time threads, or to replace CPU isolation.
- Assuming Rust kernel abstractions exist for a subsystem without checking the target
  kernel's `rust/kernel/`.
- Running experimental schedulers or early-stage driver frameworks in production because a
  README example worked.
