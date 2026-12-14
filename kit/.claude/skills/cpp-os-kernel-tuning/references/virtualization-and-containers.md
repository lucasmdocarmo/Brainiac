# Virtual machines and containers for latency-sensitive C++

What a hypervisor and a container runtime put between a program and the hardware, which settings
remove most of it, and how to measure what is left. Kubernetes, Slurm and the other orchestrators are in
`orchestration.md`.

Host and hypervisor configuration, container run options and device assignment are decisions for
whoever owns the machine; the commands and fragments here are for review and were not executed for this
skill ("not executed here"). Checked on 2026-11-27 against the Linux 7.3 documentation
(`Documentation/virt/`, `Documentation/core-api/real-time/hardware.rst`, `Documentation/driver-api/`),
the QEMU documentation (master, development version 11.1.92), libvirt's domain XML reference, the
Docker documentation and the Moby sources, man-pages, and the distroless repository.

## 1. Two different things

| | Virtual machine | Container |
|---|---|---|
| What it is | A guest kernel running on virtual CPUs and virtual devices that a hypervisor provides | Ordinary processes of the host kernel, placed in namespaces and cgroups |
| Kernel | Its own: guest boot parameters, guest scheduler | The host's: the container cannot set a boot parameter or a machine-wide sysctl |
| Cost on the CPU path | Exits to the hypervisor for privileged operations; a vCPU is a host thread that the host can preempt | None for user-space code; system calls go straight to the host kernel |
| Cost on the I/O path | Emulated or paravirtual devices, unless a device is passed through | Virtual network devices and address translation, unless the host network is used |
| Tuning lives in | Host (isolation, pinning, huge pages) **and** guest (everything in this skill again) | Host only, plus the run options that let the process use it |

Every Linux tuning file of this skill applies to the host. In a virtual machine it applies a second
time inside the guest, and the guest's result can never be better than what the host gives its vCPUs.

## 2. KVM and QEMU: the parts that matter

- **KVM** is the kernel's hypervisor interface: `open("/dev/kvm")`, then `KVM_CREATE_VM`, then
  `KVM_CREATE_VCPU` per virtual CPU, each returning a file descriptor driven by ioctls
  (`Documentation/virt/kvm/api.rst`). The thread that calls `KVM_RUN` on a vCPU descriptor **is** the
  vCPU: the kernel's real-time document says each guest CPU is represented as a thread on the host.
- **QEMU** is the user-space program that owns those descriptors, emulates the machine and its
  devices, and runs one thread per vCPU plus I/O threads and an emulator thread. Its accelerators
  include KVM (hardware virtualisation) and TCG (a JIT that emulates any CPU); the default is TCG, so
  hardware virtualisation must be asked for (`-accel kvm` or `-enable-kvm`). `-cpu host` passes the
  host CPU's features through.
- **libvirt** describes a guest in XML and starts QEMU with the matching options.

### Giving a guest dedicated resources

| Goal | libvirt domain XML | QEMU option | Note |
|---|---|---|---|
| Each vCPU on its own host CPU | `<cputune><vcpupin vcpu='0' cpuset='8'/>...` | affinity of the vCPU threads, set from outside | Without it a vCPU is pinned to all host CPUs by default |
| QEMU's own threads off those CPUs | `<emulatorpin cpuset='0-3'/>`, `<iothreadpin iothread='1' cpuset='0-3'/>` | | Device emulation otherwise competes with the vCPUs |
| Real-time policy for vCPU threads | `<vcpusched vcpus='0-3' scheduler='fifo' priority='1'/>` (values `batch`, `idle`, `fifo`, `rr`; a priority is required for the real-time ones) | | The kernel document warns that a real-time vCPU thread starves lower-priority host threads bound to the same CPU; test over long periods |
| Host CPU model in the guest | `<cpu mode='host-passthrough'/>` | `-cpu host` | The guest cannot then be reproduced on other hardware |
| Guest memory on huge pages | `<memoryBacking><hugepages/>` | `-object memory-backend-file,...,mem-path=<hugetlbfs>,prealloc=on` | Guest memory comes from the host's reserved huge pages; with `prealloc=on` it is allocated when the guest starts, not on first touch |
| Guest memory locked | `<memoryBacking><locked/>` | `-overcommit mem-lock=on` | QEMU's text: it "reduces the worst-case latency for guest"; needs a host that is not overcommitted. libvirt notes it must remove the locked-memory limit of the QEMU process |
| No page merging | `<memoryBacking><nosharepages/>` | `merge=off` on the memory backend | Keeps KSM away from the guest (`power-memory-firmware.md`) |
| Guest controls host idle states | | `-overcommit cpu-pm=on` | QEMU's text: lower latency for the guest, higher for other processes on the same host CPU; for hosts that are not overcommitted |

On the host, the pinned CPUs are isolated exactly as for a native thread (`linux-cpu-isolation.md`):
a vCPU thread is a thread. Inside the guest, the guest kernel's own noise remains, so the guest also
isolates the vCPUs its critical threads use.

### Idle guests, halt polling and `idle=poll`

When a vCPU has nothing to run, the guest halts it and the host thread blocks; waking it again costs a
host scheduler wake-up on top of the guest's. Two mechanisms trade CPU time for that latency:

- **Host halt polling** (`Documentation/virt/kvm/halt-polling.rst`): after a vCPU halts, the host
  polls for a wake-up condition for up to `halt_poll_ns` (a KVM module parameter, per-architecture
  default, adjusted dynamically) before it lets the scheduler run something else.
- **Guest halt polling** (`Documentation/virt/guest-halt-polling.rst`): the guest's `haltpoll` cpuidle
  governor polls inside the guest before halting.
- A guest booted with `idle=poll` never halts its vCPUs; the kernel document notes that such a guest
  CPU spins until an event arrives. That removes the wake-up cost and makes each vCPU thread a
  permanent busy loop on the host: only sensible with one dedicated host CPU per vCPU.

### Devices: emulated, paravirtual, passed through

| Model | Path of a packet | Source |
|---|---|---|
| Emulated device | the hypervisor intercepts the guest's accesses to the device and emulates them | `Documentation/core-api/real-time/hardware.rst`; for compatibility, not for speed |
| **virtio** | guest driver and host exchange buffers through shared queues (virtqueues); virtio is "an open standard that defines a protocol for communication between drivers and devices" | `Documentation/driver-api/virtio/virtio.rst` |
| **vhost-net** | the host side of virtio-net runs in a host kernel module instead of in QEMU ("Host kernel accelerator for virtio net") | `drivers/vhost/Kconfig` |
| **vhost-user** | the host side runs in another user-space process (for example a DPDK application), connected through a Unix socket over which file descriptors for the shared virtqueues are passed; QEMU's example backs the guest's memory with a shared file mapping (`share=on`) | QEMU's vhost-user protocol document; DPDK's vhost library guide |
| **Passthrough of a device or an SR-IOV virtual function** | the guest drives real hardware through VFIO with the IOMMU; no host software on the data path | `Documentation/driver-api/vfio.rst`, `Documentation/PCI/pci-iov-howto.rst` |

The kernel's real-time document states the trade-off: emulated and virtio devices need a counterpart on
the host, which "adds latency because the host must intercept and either process the request directly
or schedule a thread for its completion"; passing the device through avoids those delays. A
passed-through device belongs to one guest and ties that guest to the host's hardware. A
latency-critical network path in a
guest therefore uses an SR-IOV virtual function (and kernel bypass on top of it,
`.claude/skills/cpp-low-latency-networking/references/kernel-bypass.md`), with virtio left for
management traffic.

## 3. Measuring the virtualisation tax

No figure is given here: it depends on the processor generation, the hypervisor configuration and the
workload's mix of computation, system calls and I/O. Measure the following, in this order.

1. **Steal time**, in the guest: the eighth value of each `cpu` line in `/proc/stat` ("steal:
   involuntary wait"). The hypervisor
   reports through `MSR_KVM_STEAL_TIME` the time in which the vCPU did not run although it was not
   idle. `vmstat` shows it as `st`, `top` as `st`, `mpstat` as `%steal`. On a correctly pinned,
   dedicated vCPU it stays at zero. If it grows, the host is running
   something else on that CPU and nothing inside the guest can fix it.
2. **Noise and wake-up latency in the guest and on the host**, with the same tool and settings
   (`rtla osnoise`, `rtla timerlat` or `cyclictest`, `verifying-isolation.md`). The difference between
   the two histograms is what the hypervisor adds for that kind of thread. A guest cannot see pauses
   during which its vCPU was not running except as jumps in time; the in-process noise monitor of
   `verifying-isolation.md` shows them as gaps.
3. **Exits**, on the host: `perf kvm stat record` and `perf kvm stat report` (or `live`) count exits
   from guest to hypervisor by reason. A busy-polling guest thread on a dedicated vCPU should cause
   almost none; a high rate names the cause (timer programming, interrupts, I/O, halts).
4. **The application's own latency distribution**, natively and in the guest on the same hardware,
   with the same build and load. This is the number that decides.

Also check inside the guest which clocksource the kernel chose
(`/sys/devices/system/clocksource/clocksource0/current_clocksource`): time reads are on every
measurement path, and their cost differs between clock sources.

Cloud instances are virtual machines whose host configuration is not yours to see. What the vendor
states (dedicated cores, pinned vCPUs, SR-IOV networking, placement in one zone or group) comes from
its documentation; what the instance really delivers comes from the four measurements above, repeated
over days, because neighbours change.

## 4. Containers

A container is not a kernel object. It is a set of processes that a runtime started with:

- **namespaces** (namespaces(7)), which give them their own view of a resource: mount points, process
  IDs, network devices and stacks, System V IPC and POSIX message queues, host name, user and group
  IDs, the cgroup root, and boot and monotonic clock offsets (eight types: mount, PID, network, IPC,
  UTS, user, cgroup, time);
- **cgroups**, which limit and account CPU, memory, I/O and the CPUs and memory nodes they may use
  (`thread-setup-cpp.md`, section 6);
- a reduced set of **capabilities** and a **seccomp** filter that removes system calls.

Consequences for a latency-critical process:

- User-space code runs at native speed. What differs is what the cgroup allows (CPU quota, cpuset,
  memory limits), which system calls and capabilities are available, and which network path is used.
- Kernel boot parameters, isolation, IRQ affinity, power settings and huge-page reservation are host
  work. The container can only be placed onto what the host prepared.
- A process can read its own limits and throttling counters (the cgroup program in
  `thread-setup-cpp.md`) and should log them at start-up.

### Docker run options that matter

All from the `docker container run` reference and the resource-constraints page.

| Option | Effect | Latency note |
|---|---|---|
| `--network=host` | The container uses the host's network namespace: no separate stack, no own IP address, published ports are ignored | Docker lists "to optimize performance" as a use: no address translation and no userland proxy. The default bridge network puts a software bridge and masquerading (address translation) in the path. Costs isolation: the process sees and binds on the host's interfaces. Linux hosts |
| `--cpuset-cpus=8-11` | CPUs the container may run on (cpuset controller) | Use the host's isolated CPUs; inside, threads still pin themselves one per CPU |
| `--cpuset-mems=0` | NUMA nodes memory may come from | Keep memory on the node of the CPUs |
| `--cpus=1.5`, `--cpu-quota`, `--cpu-period` | A CFS quota: `--cpus=1.5` equals period 100000 and quota 150000 | A quota stops all threads when it is used up (`cpu.max` in `thread-setup-cpp.md`). Do not set one on a latency-critical container; confine it with `--cpuset-cpus` instead |
| `--ulimit memlock=-1` (or `=<soft>:<hard>` in bytes) | `RLIMIT_MEMLOCK` for the container's processes; -1 is unlimited (the value handling is in Docker's go-units library) | Needed for `mlockall` without `CAP_IPC_LOCK`, and for io_uring registered buffers, which are charged to this limit |
| `--ulimit rtprio=99` | `RLIMIT_RTPRIO` | Lets the process ask for real-time priorities up to the limit |
| `--cap-add=SYS_NICE`, `--cap-add=IPC_LOCK` | Adds one capability | Neither is in Docker's default set (the list is `DefaultCapabilities` in the Moby sources). Prefer one capability over `--privileged`, which enables all of them and which Docker's reference advises against |
| `--cpu-rt-runtime=<us>` | Real-time runtime for the container, per daemon period | Docker documents it as requiring a kernel with `CONFIG_RT_GROUP_SCHED`, the daemon started with its own `--cpu-rt-runtime`, and `--cap-add=sys_nice`. It is the cgroup v1 real-time group interface |
| `--memory`, `--memory-swap` | Memory limit; setting both to the same value gives the container no swap | A limit that is reached is an out-of-memory kill |
| `--ipc=host`, `--shm-size` | Host IPC namespace; size of `/dev/shm` | For shared-memory transports between containers or with the host |
| `--security-opt seccomp=<profile>` | Replaces the default system-call filter | See below |

**The default seccomp profile blocks system calls that low-latency code uses.** From Docker's seccomp
page and `default.json` in the Moby profiles repository (fetched 2026-11-27):

- `io_uring_setup`, `io_uring_enter` and `io_uring_register` are blocked ("due to security
  vulnerabilities that can be exploited to break out of containers").
- `mbind`, `set_mempolicy` and `get_mempolicy` are allowed only with `CAP_SYS_NICE`.
- `perf_event_open` is allowed only with `CAP_PERFMON` and `bpf` only with `CAP_BPF` (or with
  `CAP_SYS_ADMIN`, which allows both).
- `sched_setaffinity`, `sched_setscheduler`, `sched_setattr` and `mlockall` are in the allowed list;
  whether they succeed is then a matter of capabilities and limits.

A blocked call fails with `EPERM`, which looks like a missing privilege. When a program that works on
the host fails in a container, check the profile before the code. Changing the profile is a security
decision for the user; the narrow fix is a custom profile that adds the specific calls.

```bash
# Not executed here. A run command the user might review for a latency-critical service on a host
# whose CPUs 8-11 (NUMA node 0) are isolated:
docker run --rm --network=host --cpuset-cpus=8-11 --cpuset-mems=0 \
    --ulimit memlock=-1 --ulimit rtprio=99 \
    --cap-drop=ALL --cap-add=SYS_NICE --cap-add=IPC_LOCK --read-only \
    registry.example/app:1.2.3
# Inside: cat /sys/fs/cgroup/cpuset.cpus.effective /sys/fs/cgroup/cpu.max ; grep Cpus_allowed_list /proc/self/status
```

Dropping every capability and adding back the two that are needed is the form to prefer. With
`CAP_IPC_LOCK` the memlock limit is not needed for `mlockall`; it is kept for what is charged to the
limit regardless.

### Minimal images for C++ binaries

An image is a root file system. A C++ program needs in it only what it loads at run time.

| Base | Contains | Use for |
|---|---|---|
| `FROM scratch` | nothing | a fully static executable that needs no files from the system |
| `gcr.io/distroless/static-debian13` | CA certificates, `/etc/passwd` entry, `/tmp`, time-zone data; no libc (about 2 MiB) | a static executable that needs certificates or time zones |
| `gcr.io/distroless/base-debian13` | the above plus glibc and libssl | dynamically linked C programs |
| `gcr.io/distroless/cc-debian13` | the above plus `libgcc-s1`, `libstdc++6`, `libgomp1` (the Debian 13 packages) | dynamically linked C++ programs whose libstdc++ is not newer than the image's |

Contents from the distroless repository's README files and `cc/config.bzl`. The images have no shell,
so `ENTRYPOINT` must be in the JSON array form, and debugging uses the `:debug` tags or tools attached
from outside.

Rules for the C++ side:

- **Build in one stage, copy into another.** A multi-stage Dockerfile compiles in an image with the
  toolchain and copies only the executable into the final stage (`COPY --from=<stage>`), so compilers
  and headers never ship.
- **Mind which libstdc++ the binary needs.** A program built with a newer GCC than the image's
  libstdc++ fails to start with a missing `GLIBCXX_` version. Either build with the same distribution
  release as the runtime image, or link the C++ runtime statically with `-static-libstdc++
  -static-libgcc` (GCC's link options) and keep glibc dynamic.
- **Fully static (`-static`) with glibc has limits.** glibc looks up hosts, users and services through
  Name Service Switch modules, which are shared objects named `libnss_<service>.so.2` (glibc manual).
  glibc attaches a link-time warning to `dlopen` in a static program (it "requires at runtime the
  shared libraries from the glibc version used for linking"), and its installation notes call
  building NSS statically "not recommended". So a static glibc executable that resolves names is not
  guaranteed to be self-contained on `scratch`: test name resolution in the final image, or keep
  glibc dynamic and use the `base` or `cc` image. `-static-pie` produces a static
  position-independent executable.
- A smaller image starts and deploys faster and has less to patch. It does not make the process
  faster once running; do not claim a latency benefit for it.
- Sanitizer and debug builds need more of the system (symbolizer, debugger); keep a separate debug
  image.

## 5. QEMU for testing other architectures

Two modes, from the QEMU documentation:

- **User-mode emulation** (`qemu-<target>`, for example `qemu-arm`, `qemu-mips64el`): runs a single
  Linux program built for another CPU on the host kernel. QEMU translates the instructions and
  forwards system calls to the host, converting endianness and 32/64-bit layouts; it handles POSIX
  signals and threads. `-L <path>` sets the prefix under which the target's dynamic loader and
  libraries are found (a cross sysroot); `-cpu <model>` picks the CPU; `-g <port>` waits for a GDB
  connection. A static test binary needs no `-L`.
- **System emulation** (`qemu-system-<target>`): a whole machine with CPU, memory and devices, for
  kernels, firmware and anything that needs its own kernel. `-s` opens a GDB server on TCP port 1234
  and `-S` holds the CPU at start-up until the debugger continues.

What this is good for in a C++ project: running the unit tests of a cross-compiled build for
correctness (endianness, alignment, `char` signedness, atomics and memory ordering on a weakly ordered
architecture, size of `long`), in CI, without hardware. What it is not good for: any performance,
timing or latency statement. An emulated CPU has none of the target's caches, branch predictors or
timing, and with TCG the translated code's speed says nothing about the real processor. Concurrency
bugs that depend on real parallel timing may also not show. Benchmarks run on the target hardware.

CMake toolchain files, which a cross build is configured with, are covered in
`.claude/skills/cpp-build-tooling/SKILL.md`.

## Sources

Linux 7.3: `Documentation/virt/kvm/api.rst`, `Documentation/virt/kvm/halt-polling.rst`,
`Documentation/virt/guest-halt-polling.rst`, `Documentation/virt/kvm/x86/msr.rst`
(`MSR_KVM_STEAL_TIME`), `Documentation/filesystems/proc.rst` (`/proc/stat`),
`Documentation/core-api/real-time/hardware.rst`, `Documentation/driver-api/virtio/virtio.rst`,
`Documentation/driver-api/vfio.rst`, `Documentation/PCI/pci-iov-howto.rst`, `drivers/vhost/Kconfig`,
`tools/perf/Documentation/perf-kvm.txt`, `Documentation/admin-guide/cgroup-v2.rst`. QEMU
documentation (qemu.org, master): system emulation introduction and invocation, user-mode emulation,
vhost-user protocol. DPDK programmer's guide, vhost library. libvirt: domain XML format
(`formatdomain.html`). man-pages: namespaces(7), cgroup_namespaces(7), capabilities(7), vmstat(8), top(1), mpstat(1). Docker
documentation (docs.docker.com, fetched 2026-11-27): `docker container run` reference, running
containers (runtime privilege and capabilities), resource constraints, host network driver, bridge
network driver, seccomp security profiles, multi-stage builds, base images. Moby sources:
`daemon/pkg/oci/caps/defaults.go`; `moby/profiles` `seccomp/default.json`; `docker/go-units`
`ulimit.go`. Distroless repository: `README.md`, `base/README.md`, `cc/README.md`, `cc/config.bzl`.
GCC manual, "Options for Linking". glibc: manual chapter "System Databases and Name Service Switch",
`include/libc-symbols.h` and `dlfcn/dlopen.c` (the link warning), `INSTALL` (read from the GitHub
mirror of the glibc repository).
