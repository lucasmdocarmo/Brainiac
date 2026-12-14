# Virtual machines and containers for latency-critical Rust

What a hypervisor or a container runtime takes from a hot thread, the Rust virtualisation
crates and monitors, and the images and runtime options for a static Rust service.
Checked on 2026-11-30 against the rust-vmm community and monorepo READMEs, the Firecracker
README and production host set-up guide, the Cloud Hypervisor README and `docs/cpu.md`,
the crosvm book, docs.rs for kvm-ioctls 0.25.1, the man-pages project (`namespaces(7)`,
`proc_stat(5)`), the Linux 7.3 cgroup v2 document, the Docker documentation (container run
reference, resource constraints, host network driver, seccomp), the default seccomp profile
in `moby/profiles`, the distroless READMEs, the Rust Reference ("Linkage"), the rustc
platform-support page, and crates.io and GitHub release data. `--print cfg` facts come
from rustc 1.100.0 on Compiler Explorer.

Nothing here was executed: no VM was started, no image built, no container run. Host
settings, VM definitions and container options are the operator's. Versions and the
default seccomp profile's rules were re-read on 2026-12-07.

## 1. The virtualisation tax, and how to see it

A guest's vCPU is a host thread. Everything in `kernel-tuning.md` applies to the host
CPUs that run vCPUs, and again inside the guest. On top of that:

- **Steal time**: `/proc/stat` in the guest has a `steal` column, "time spent in other
  operating systems when running in a virtualized environment" (`proc_stat(5)`). Steal that
  is not zero on the CPU of a hot thread means the host ran something else there.
- **Exits**: guest operations the hypervisor must handle (I/O, some instructions,
  interrupts) leave the guest. A minimal monitor with paravirtual (virtio) devices has fewer
  devices to emulate; device passthrough removes the monitor from the data path.
- **Pinning**: each vCPU on its own host core, emulator and I/O threads elsewhere, guest
  memory on the same NUMA node, and the guest's own isolation for its hot vCPUs.

Measure in the guest with the tools of `kernel-tuning.md` section 6, and compare with the
same measurement on bare metal on the same hardware.

## 2. Rust virtual machine monitors and their building blocks

### rust-vmm

From its READMEs: rust-vmm is "a set of virtualization components" for building VMMs,
started to share code between crosvm and Firecracker, since used by Cloud Hypervisor and
others. The crates are moving into one repository, `rust-vmm/rust-vmm`; the old per-crate
repositories become archives (`rust-vmm/kvm` is archived with "The code now lives in
https://github.com/rust-vmm/rust-vmm/").

| Crate (version, 2026-11-30) | What it is (per the README) |
|---|---|
| `kvm-ioctls` 0.25.1, `kvm-bindings` 0.14.2 | "safe wrappers over the KVM API" and the FFI bindings under them |
| `vm-memory` 0.18.0 | guest memory abstractions |
| `vmm-sys-util` 0.15.0 | helpers shared by the VMMs |
| `virtio-queue` 0.18.0 | virtio queue implementation |
| `vhost` 0.18.1, `vhost-user-backend` 0.24.1 | vhost and vhost-user back-ends |
| `event-manager` 0.4.2 | event loop abstractions |
| `linux-loader` 0.14.0 | Linux kernel image loading |

The KVM flow in `kvm-ioctls` 0.25.1, in outline: `Kvm::new()` opens `/dev/kvm`,
`create_vm()` returns a `VmFd`, `unsafe set_user_memory_region(...)` maps guest memory (it
is `unsafe` because the kernel will write into that host memory), `create_vcpu(id)`
returns a `VcpuFd`, and `run()` returns a `VcpuExit` (`IoIn`, `IoOut`, `MmioRead`,
`MmioWrite`, `Hlt`, ...) that the monitor handles before running again. Each `run()` that
returns is an exit the guest waited for.

### Firecracker (v1.18.0, 2026-11-09)

"A virtual machine monitor (VMM) that uses the Linux Kernel Virtual Machine (KVM) to create
and run microVMs" with "a minimalist design" that "excludes unnecessary devices and
guest-facing functionality". Its production host set-up guide asks for the `jailer`
(cgroups, namespaces, dropped privileges), seccomp filters, and, against side channels,
disabling SMT and kernel same-page merging. A latency observation from the same guide: on
one of their aarch64 test hosts, enabling serial console logging on the host kernel
(`console=ttyAMA0`) slowed snapshot restore from 3 ms to 8.5 ms, so they recommend `quiet
loglevel=1` on the host command line.

### Cloud Hypervisor (v55.0, 2026-11-19)

"An open source Virtual Machine Monitor (VMM) that runs on top of the KVM hypervisor and the
Microsoft Hypervisor (MSHV)", "implemented in Rust and ... based on the Rust VMM crates";
its stated objectives include low latency. Its CPU documentation (main branch,
2026-11-30) has per-vCPU pinning, `--cpus boot=4,affinity=[0@[8],1@[9],2@[10],3@[11]]`,
and `kvm_hint_realtime=on`, which advertises `KVM_HINTS_REALTIME` so that a Linux guest
"disables the paravirtual spinlock, TLB flush and scheduler yield paths and can enable the
`cpuidle-haltpoll` driver"; the documentation says to use it only when each vCPU is pinned
to its own host CPU with nothing else running there (x86-64 with KVM only).

### crosvm

"A hosted (a.k.a. type-2) virtual machine monitor similar to QEMU-KVM or VirtualBox" from
the ChromeOS project; each virtual device runs "inside a minijail sandbox". Development
happens on chromium.googlesource.com, with a GitHub mirror; there are no GitHub releases.

QEMU for running other architectures is in `embedded-tooling.md` (system emulation) and
`.claude/skills/rust-compiler-codegen-build/references/cross-compilation.md` (user mode).

## 3. What a container is

A container is a process in its own namespaces and cgroups. `namespaces(7)` lists eight
namespace types: cgroup, IPC, network, mount, PID, time, user and UTS. None of them
isolates CPUs from each other: that is the cpuset controller, and the noise sources of
`kernel-tuning.md` (interrupts, the tick, kernel threads) belong to the host whatever the
container says.

## 4. Images for a static Rust binary

- `x86_64-unknown-linux-musl` (and `aarch64-unknown-linux-musl`) are Tier 2 with host tools,
  with musl 1.2.5 (platform support, 1.100). rustc 1.100.0 reports `target_feature="crt-static"`
  for the musl target and not for `x86_64-unknown-linux-gnu`: musl binaries link the C
  runtime statically by default, gnu ones dynamically (the Reference's "Linkage" chapter
  describes the `crt-static` target feature).
- Pure-Rust code builds for musl without more; C dependencies need a musl C toolchain.
- musl's own `malloc` replaces glibc's in such a binary; measure it against an explicit
  `#[global_allocator]` before shipping a multithreaded, allocation-heavy service
  (`.claude/skills/rust-memory-allocators/SKILL.md`; the deployment baseline
  `.claude/skills/advanced-rust-engineering/references/kubernetes-and-deployment.md` says
  the same).
- Base images (distroless README): `gcr.io/distroless/static-debian13` (about 2 MiB;
  ca-certificates, a `/etc/passwd` root entry, `/tmp`, tzdata) for static binaries;
  `gcr.io/distroless/cc-debian13` adds glibc and libgcc for dynamically linked ones. Tags
  `latest`, `nonroot`, `debug`, `debug-nonroot`. `scratch` is empty: no certificates, no
  time zones, no user database.
- The full multi-stage Dockerfile pattern (cache mounts, `--locked`, non-root user) is in
  the deployment baseline named above; for a static build, use the musl target in the build
  stage and `static-debian13:nonroot` or `scratch` in the final stage.
- `youki` 0.8.0 is an OCI container runtime written in Rust (crates.io); container runtime
  choice is the platform's.

## 5. Docker options for a latency-critical container

From the Docker documentation (container run reference, resource constraints, host
network driver, seccomp page) and the default seccomp profile:

| Option | Effect | Use for latency |
|---|---|---|
| `--cpuset-cpus=8-15` | the container may run only on those CPUs | **yes**: confinement without a quota; combine with host isolation |
| `--cpus=1.5` | "the equivalent of setting `--cpu-period="100000"` and `--cpu-quota="150000"`" | **no** for hot threads: a quota stops every fair-class thread of the group when used up (`cpu.stat` `nr_throttled`) |
| `--cap-add=sys_nice` | `CAP_SYS_NICE`: real-time policies, affinity of other processes | when the service sets `SCHED_FIFO`; also lets the default seccomp profile allow `mbind`, `set_mempolicy`, `get_mempolicy`, `set_mempolicy_home_node` (those rules carry `"includes": {"caps": ["CAP_SYS_NICE"]}`) |
| `--cap-add=ipc_lock` | `CAP_IPC_LOCK` | `mlockall` beyond `RLIMIT_MEMLOCK` |
| `--ulimit rtprio=<n>`, `--ulimit memlock=<soft>:<hard>` | `RLIMIT_RTPRIO`, `RLIMIT_MEMLOCK` | the unprivileged alternatives; Docker passes the values to the system call without conversion |
| `--cpu-rt-runtime=<us>` | real-time runtime for the container | only with `CONFIG_RT_GROUP_SCHED` (Docker checks for `/sys/fs/cgroup/cpu.rt_runtime_us`); the cgroup v2 cpu controller does not support real-time bandwidth control |
| `--network=host` | "the container shares the host's networking namespace" | removes the bridge and NAT path; the container's ports are the host's |
| `--security-opt seccomp=<file>` | replaces the default profile | the default blocks `io_uring_setup`, `io_uring_enter`, `io_uring_register` ("security vulnerabilities that can be exploited to break out of containers") whatever the capabilities; it allows `bpf` only with `CAP_BPF` and `perf_event_open` only with `CAP_PERFMON` (either also with `CAP_SYS_ADMIN`), so with Docker's default capabilities both fail. Adding the capability is narrower than a custom profile; either is a security decision for the platform's owners |

A real-time thread inside a container still needs the host prepared for it: the quota
does not bound it (`kernel-tuning.md` section 3), and the CPUs it spins on must be
isolated on the host.

## 6. Checklist

- The hot container is confined with a cpuset, not a CPU quota, and its CPUs are isolated
  on the host.
- Exactly the capabilities needed are added (`sys_nice`, `ipc_lock`), not `--privileged`.
- The process checks its placement at start-up (`linux-threads-and-timers.md` section 3)
  and logs `cpu.max` and `cpu.stat`.
- io_uring, BPF or NUMA calls that fail only in the container are checked against the
  seccomp profile before the code is blamed.
- In a VM: vCPUs pinned 1:1, steal time watched, the guest tuned like a host.
