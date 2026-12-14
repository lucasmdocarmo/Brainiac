# Kernel-side programming for user-space engineers: eBPF, sched_ext, modules, drivers, Rust

What a C++ engineer needs to know about running code in the Linux kernel: when to do it, which
mechanism, what its limits are, and what it means for latency. BPF tracing tools as a way to observe a
program (bpftrace, the bcc tools) belong to the profiling and observability skill
(`.claude/skills/cpp-profiling-observability/references/ebpf-and-tracing.md`); this file is about
writing and loading kernel-side code.

**Loading code into a kernel is the user's decision, on the user's machine.** A BPF program, a BPF
scheduler or a kernel module runs with the kernel's privileges on every task of the machine. Nothing
here is to be loaded as a side effect of a build or a test; the commands are shown for review, need
root or specific capabilities, and were not executed for this skill.

Checked on 2026-11-27 against the Linux 7.3 documentation (`Documentation/bpf/`,
`Documentation/scheduler/sched-ext.rst`, `Documentation/kbuild/modules.rst`,
`Documentation/process/`, `Documentation/driver-api/`, `Documentation/rust/`), the libbpf 1.8.0
sources and the libbpf-bootstrap repository. The BPF program below was compiled without warnings for
the BPF target with Clang 23.1 and GCC 16.2 on Compiler Explorer, and the loader with GCC 16.2 and
Clang 23.1 against libbpf 1.2.2 headers (the version Compiler Explorer has); neither was loaded into a
kernel, which needs privileges the sandbox does not give.

## 1. Choosing a mechanism

| Need | Mechanism | Why |
|---|---|---|
| Observe the kernel or a process: count, time, sample, trace | BPF tracing program (or `bpftrace`, `perf`) | Checked by the verifier before it runs, removable at any time, no reboot |
| Filter, redirect or modify packets early | XDP or tc BPF program; `AF_XDP` to bring frames to user space | `.claude/skills/cpp-low-latency-networking/references/kernel-bypass.md` |
| A scheduling policy for one workload | `sched_ext` BPF scheduler | The kernel falls back to its own scheduler if the BPF one fails |
| Drive a device from user space | VFIO, UIO, or a vendor's user-space driver | No kernel code of your own |
| A new device driver, file system or anything needing kernel APIs BPF does not expose | Kernel module, ideally upstream | No safety net: a bug is a kernel crash or silent corruption |

The order of the table is the order of preference. For a user-space engineer, almost everything
legitimate is in the first three rows.

## 2. eBPF with libbpf

### The model

A BPF program is a function compiled to BPF bytecode, attached to a **hook** (a tracepoint, a function
entry, a network device, a scheduler callback). When the hook fires the program runs to completion in
the context of whatever triggered it. It keeps state in **maps** and reports to user space through
maps or a ring buffer. Before it is accepted, the in-kernel **verifier** proves that it terminates and
only touches memory it is allowed to; accepted programs are JIT-compiled to native code where the
architecture supports it.

libbpf is the loader library (version 1.8.0, October 2026). Its documentation describes four phases:
open (parse the object file; globals and map sizes can still be adjusted), load (create maps, apply
relocations, verify), attach, and tear-down. `bpftool gen skeleton <object>` generates a header with
typed access to the program's maps and globals and `open`, `load`, `attach`, `destroy` functions; the
documentation calls the skeleton the recommended way to work with BPF programs.

### Program types a systems engineer meets

Section names are what `SEC("...")` takes; libbpf derives the program and attach type from them
(`Documentation/bpf/libbpf/program_types.rst`).

| Section name | Attaches to | Stability of the attach point (BPF design Q&A) |
|---|---|---|
| `tracepoint/<category>/<name>` | a static kernel tracepoint | tracepoints are **not** a stable ABI |
| `raw_tp/<name>`, `tp_btf/<name>` | the same tracepoints with raw or BTF-typed arguments | not stable |
| `kprobe/<function>`, `kretprobe/<function>` | entry or return of almost any kernel function | not stable: functions are renamed, inlined, removed |
| `fentry/<function>`, `fexit/<function>` | function entry and exit through BTF trampolines | not stable |
| `uprobe/...`, `usdt/<path>:<provider>:<name>` | a user-space function or a static probe in a binary | as stable as the binary |
| `perf_event` | a perf event (sampling) | |
| `xdp`, `tc/ingress`, `tc/egress` | a network device, before or inside the stack | helper set is stable |
| `lsm/<hook>` | a security module hook | |
| `struct_ops/<name>` | a kernel callback table implemented in BPF (TCP congestion control, `sched_ext`) | defined per subsystem |
| `iter/<target>` | an iterator over kernel objects (tasks, maps, sockets) | |

The design Q&A states the general rule: BPF instructions, program arguments and the set of helper
functions are stable ABI; tracing programs that walk kernel data structures are the exception, and
kfuncs (kernel functions exposed to BPF, the way new functionality is added) are not stable.

### Maps

A map is a kernel object shared between the program, other programs and user space
(`Documentation/bpf/maps.rst` and the per-type pages). The ones used most:

| Type | Use |
|---|---|
| `BPF_MAP_TYPE_HASH`, `BPF_MAP_TYPE_ARRAY` | keyed state and fixed tables |
| `BPF_MAP_TYPE_PERCPU_HASH`, `BPF_MAP_TYPE_PERCPU_ARRAY` | one value per CPU: counters updated without any atomic operation or lock; user space reads all CPUs' values and sums them |
| `BPF_MAP_TYPE_LRU_HASH` | bounded state that evicts old entries |
| `BPF_MAP_TYPE_RINGBUF` (Linux 5.8) | events to user space. One buffer shared by all CPUs, multi-producer single-consumer, preserves the order of events; designed to replace per-CPU perf buffers (`Documentation/bpf/ringbuf.rst`) |
| `BPF_MAP_TYPE_STACK_TRACE` | stack traces by identifier, for profilers |
| `BPF_MAP_TYPE_XSKMAP`, `BPF_MAP_TYPE_DEVMAP`, `BPF_MAP_TYPE_CPUMAP` | XDP redirection targets |
| `BPF_MAP_TYPE_STRUCT_OPS` | the table of a `struct_ops` program |

Global variables of the program are maps too: read-only data (`const volatile` globals, `.rodata`),
`.data` and `.bss`, which libbpf creates and memory-maps into the loader.

### Verifier limits to design for

From `Documentation/bpf/bpf_design_QA.rst` and `verifier.rst` (Linux 7.3):

- **Stack: 512 bytes** per program. Larger state goes into a map.
- **Size: 4096 instructions** (`BPF_MAXINSNS`) for unprivileged programs; for privileged ones the limit
  is on analysis effort, currently one million instructions explored. A program can be rejected as too
  complex although it is short, because every branch multiplies the states to explore.
- **Loops** must be provably bounded (verifier support since Linux 5.3); the `bpf_loop` helper (Linux
  5.17) runs a callback a bounded number of times without the verifier unrolling it.
- **Every pointer is checked.** A map lookup result must be tested for null before use; packet and
  context accesses must be preceded by a bounds check the verifier can follow; reading arbitrary
  kernel memory goes through `bpf_probe_read_kernel` or BTF-typed access.
- **No arbitrary calls.** Only helpers and kfuncs allowed for the program type. Helpers that are
  restricted to GPL-compatible programs need the license section to say so
  (`Documentation/bpf/bpf_licensing.rst`).
- **Privilege**: `CAP_BPF` covers privileged BPF operations and `CAP_PERFMON` the
  performance-monitoring ones; both were added in Linux 5.8 to split them from `CAP_SYS_ADMIN`
  (capabilities(7)). Which of them a given program type needs is decided at load time, and a missing
  one is reported as `EPERM`. `kernel.unprivileged_bpf_disabled` (1: unprivileged `bpf()` calls
  disabled until reboot; 2: disabled, changeable by an administrator) controls what is left for
  unprivileged users.

### CO-RE: compile once, run everywhere

Kernel structures change between versions and configurations, so a program compiled against one
kernel's headers reads wrong offsets on another. CO-RE solves this with BTF, the kernel's compact type
information (`CONFIG_DEBUG_INFO_BTF=y`, exposed at `/sys/kernel/btf/vmlinux`):

- `bpftool btf dump file /sys/kernel/btf/vmlinux format c > vmlinux.h` produces one header with every
  kernel type, replacing the kernel headers (libbpf overview).
- The compiler records which fields the program accesses; at load time libbpf compares them with the
  running kernel's BTF and patches the offsets. `bpf_core_read()` and the `BPF_CORE_READ` macro are
  the relocatable way to read a field.
- The result is one object file that loads on kernels with different layouts. It does not make a
  removed field reappear: code that depends on kernel internals still needs a check per supported
  kernel (`bpf_core_field_exists`) and testing on each.

### A minimal program and its loader

The kernel side counts, per CPU, how often a thread of one process was switched out, and whether the
CPU then went idle or another task took it. On an isolated CPU the second counter should stay at zero;
this is the in-kernel version of the check in `verifying-isolation.md`.

```c
// SPDX-License-Identifier: GPL-2.0
// Kernel side of a BPF program: each time a thread of one process is switched out, record
// whether the CPU went idle or another task took it. Counters are per CPU.
// Build: clang -O2 -g --target=bpf -c count.bpf.c -o count.bpf.o
#include <linux/bpf.h>
#include <bpf/bpf_helpers.h>

// Record of the sched:sched_switch tracepoint on a 64-bit kernel, as listed in
// /sys/kernel/tracing/events/sched/sched_switch/format. A CO-RE build includes vmlinux.h and
// uses the kernel's own struct trace_event_raw_sched_switch instead of this copy.
struct sched_switch_args {
    __u64 common;            // common_type, common_flags, common_preempt_count, common_pid
    char prev_comm[16];
    __s32 prev_pid;
    __s32 prev_prio;
    __s64 prev_state;
    char next_comm[16];
    __s32 next_pid;          // 0 is the idle task
    __s32 next_prio;
};

struct counts {
    __u64 to_idle;           // the thread stopped running and nothing else wanted the CPU
    __u64 displaced;         // another task ran on the CPU instead
};

// One value per CPU: the program needs no lock and no atomic operation.
struct {
    __uint(type, BPF_MAP_TYPE_PERCPU_ARRAY);
    __uint(max_entries, 1);
    __type(key, __u32);
    __type(value, struct counts);
} switch_counts SEC(".maps");

// Written by the loader before the program is loaded; constant afterwards, so the verifier
// can remove the branch that does not apply.
const volatile __u32 target_tgid = 0;

SEC("tracepoint/sched/sched_switch")
int on_sched_switch(struct sched_switch_args *args)
{
    // The tracepoint fires in the context of the thread that is being switched out.
    __u32 tgid = bpf_get_current_pid_tgid() >> 32;
    if (target_tgid != 0 && tgid != target_tgid)
        return 0;

    __u32 key = 0;
    struct counts *slot = bpf_map_lookup_elem(&switch_counts, &key);
    if (!slot)               // the verifier rejects a dereference without this check
        return 0;

    if (args->next_pid == 0)
        slot->to_idle += 1;
    else
        slot->displaced += 1;
    return 0;
}

char LICENSE[] SEC("license") = "GPL";
```

The loader, in C++, with the generic libbpf API so that it needs no generated file:

```cpp
// C++20
// User-space side for count.bpf.o: open, configure, load, attach, read the per-CPU counters.
// Links against libbpf 1.x (-lbpf). Loading needs CAP_BPF and CAP_PERFMON, or root.
#include <bpf/bpf.h>
#include <bpf/libbpf.h>
#include <unistd.h>

#include <cerrno>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <memory>
#include <vector>

struct Counts {              // must match struct counts in count.bpf.c
    std::uint64_t to_idle;
    std::uint64_t displaced;
};

struct ObjectCloser {
    void operator()(bpf_object* object) const { bpf_object__close(object); }
};
struct LinkDestroyer {
    void operator()(bpf_link* link) const { bpf_link__destroy(link); }
};

int main(int argc, char** argv) {
    if (argc != 3) {
        std::fprintf(stderr, "usage: %s <count.bpf.o> <pid>\n", argv[0]);
        return 2;
    }
    const auto target = static_cast<std::uint32_t>(std::strtoul(argv[2], nullptr, 10));

    // Open: parse the ELF file. Nothing is in the kernel yet. libbpf 1.x returns nullptr and
    // sets errno on failure.
    const std::unique_ptr<bpf_object, ObjectCloser> object(bpf_object__open_file(argv[1], nullptr));
    if (!object) {
        std::fprintf(stderr, "open: %s\n", std::strerror(errno));
        return 1;
    }

    // Configure: the const volatile global lives in the .rodata map, which can be written only
    // between open and load. The size passed must equal the whole section, which holds here
    // because target_tgid is the only read-only global. A generated skeleton
    // (bpftool gen skeleton) gives typed access instead: skel->rodata->target_tgid.
    bpf_map* const rodata = bpf_object__find_map_by_name(object.get(), ".rodata");
    if (rodata == nullptr || bpf_map__set_initial_value(rodata, &target, sizeof(target)) != 0) {
        std::fprintf(stderr, "cannot set target_tgid: %s\n", std::strerror(errno));
        return 1;
    }

    // Load: create the maps, apply relocations, run the verifier. A rejection is reported here.
    if (bpf_object__load(object.get()) != 0) {
        std::fprintf(stderr, "load: %s\n", std::strerror(errno));
        return 1;
    }

    // Attach: the SEC() name tells libbpf where. From here the program runs on every switch.
    bpf_program* const program = bpf_object__find_program_by_name(object.get(), "on_sched_switch");
    if (program == nullptr) {
        std::fprintf(stderr, "program not found in the object file\n");
        return 1;
    }
    const std::unique_ptr<bpf_link, LinkDestroyer> link(bpf_program__attach(program));
    if (!link) {
        std::fprintf(stderr, "attach: %s\n", std::strerror(errno));
        return 1;
    }

    bpf_map* const map = bpf_object__find_map_by_name(object.get(), "switch_counts");
    const int cpus = libbpf_num_possible_cpus();
    if (map == nullptr || cpus <= 0) {
        std::fprintf(stderr, "map or CPU count not available\n");
        return 1;
    }

    static_cast<void>(sleep(10));                // observation window; a signal only shortens it

    // A per-CPU map returns one value per possible CPU for a single key.
    std::vector<Counts> values(static_cast<std::size_t>(cpus));
    const std::uint32_t key = 0;
    if (bpf_map__lookup_elem(map, &key, sizeof(key), values.data(), values.size() * sizeof(Counts), 0) != 0) {
        std::fprintf(stderr, "lookup: %s\n", std::strerror(errno));
        return 1;
    }
    for (int cpu = 0; cpu < cpus; ++cpu) {
        const Counts& count = values[static_cast<std::size_t>(cpu)];
        if (count.to_idle != 0 || count.displaced != 0) {
            std::printf("cpu %d: to idle %llu, displaced by another task %llu\n", cpu,
                        static_cast<unsigned long long>(count.to_idle),
                        static_cast<unsigned long long>(count.displaced));
        }
    }
    return 0;                                    // link and object are released here: detach, unload
}
```

How these were checked and what was not:

- `count.bpf.c`: compiled with "BPF clang 23.1.0" and "BPF gcc 16.2" on Compiler Explorer with
  `-O2 -g -Wall -Wextra -Werror`. Compiler Explorer's libbpf package is the source tree, not an
  installed copy, so for that compilation the include was spelled `<bpf_helpers.h>`, the package's
  `src` directory was given with `-isystem` (an installed copy under `/usr/include` is a system
  header too) and the system's kernel headers with `-idirafter /usr/include` and
  `-idirafter /usr/include/x86_64-linux-gnu`; with an installed libbpf the spelling above is the
  right one.
- `loader.cpp`: compiled (not linked, not run) with GCC 16.2 and Clang 23.1,
  `-std=c++20 -Wall -Wextra -Wpedantic -Werror`, against libbpf 1.2.2 headers, with the two includes
  spelled `<bpf.h>` and `<libbpf.h>` for the same reason. Every function it calls was also checked in
  `libbpf.h` of release 1.8.0.
- Neither was loaded. The tracepoint record layout in the BPF file was compared with
  `include/trace/events/sched.h` of Linux 7.3 for a 64-bit kernel; a production program takes it from
  `vmlinux.h` instead of copying it.
- Build steps on a development machine, as libbpf-bootstrap's Makefile does them: compile the BPF file
  with `clang -O2 -g --target=bpf`, generate the skeleton with `bpftool gen skeleton`, then compile
  and link the loader with `-lbpf` (libbpf needs libelf and zlib).

### What a BPF program costs the traced code

A program attached to a hook runs on the CPU and in the context of the thread that hits the hook. A
tracepoint on `sched_switch` runs on every context switch of the machine; a kprobe on a hot function
runs on every call. The filter at the top of the program (process, CPU) limits the work, not the
entry. So:

- attach to the rarest event that answers the question, and prefer per-CPU maps and the ring buffer
  to anything that takes a lock;
- on isolated CPUs that never enter the kernel, kernel-side probes never fire, and cost nothing;
  user-space probes (uprobes) trap into the kernel on every hit and do not belong on a hot path;
- measure the overhead with the program attached and detached, like any other change.

## 3. `sched_ext`: schedulers written in BPF

In the mainline kernel since Linux 6.12 (`CONFIG_SCHED_CLASS_EXT`). A scheduler is a `struct_ops` BPF
program implementing `struct sched_ext_ops`; the scheduler document's summary:

- It can implement any scheduling algorithm and group CPUs as it likes; it is loaded and unloaded at
  run time.
- "The system integrity is maintained no matter what the BPF scheduler does": on an error, a stalled
  runnable task, or the SysRq-S key sequence, the kernel aborts the BPF scheduler and returns all
  tasks to the fair class.
- While one is loaded, tasks of `SCHED_NORMAL`, `SCHED_BATCH`, `SCHED_IDLE` and `SCHED_EXT` are
  scheduled by it; with the flag `SCX_OPS_SWITCH_PARTIAL` only `SCHED_EXT` tasks are. Real-time and
  deadline tasks are never handed to it: those classes rank above.
- Tasks are queued in dispatch queues (DSQs): one local queue per CPU, a global one, and any the
  scheduler creates. `ops.select_cpu()` picks a CPU on wake-up, `ops.enqueue()` places the task in a
  queue, `ops.dispatch()` refills a CPU's local queue when it runs empty.

```bash
# Read-only checks from the scheduler document:
cat /sys/kernel/sched_ext/state        # "enabled" while a BPF scheduler runs
cat /sys/kernel/sched_ext/root/ops     # its name
cat /sys/kernel/sched_ext/enable_seq   # how many times one has been loaded since boot
```

Kernel options the document lists: `CONFIG_BPF`, `CONFIG_SCHED_CLASS_EXT`, `CONFIG_BPF_SYSCALL`,
`CONFIG_BPF_JIT`, `CONFIG_DEBUG_INFO_BTF`, `CONFIG_BPF_JIT_ALWAYS_ON`, `CONFIG_BPF_JIT_DEFAULT_ON`.
Example schedulers are in `tools/sched_ext` of the kernel tree; the `scx` repository (release 1.1.5,
November 2026) holds larger ones with user-space parts in Rust, among them `scx_lavd`, `scx_bpfland`,
`scx_rusty` and `scx_layered`.

For low-latency work:

- It is a way to give the **non-real-time** part of a machine a policy that suits the workload (keep
  a service's threads on the cores that share a cache, prioritise wake-ups of latency-sensitive
  tasks) without patching the kernel.
- It does not replace isolation and real-time policy for the hot threads, which should not be in the
  fair or ext class at all.
- The interface between the kernel and the BPF scheduler has no stability guarantee (kfuncs); a
  scheduler is built for the kernel it runs on and tested on it. Losing the scheduler at run time is
  safe by design but changes behaviour abruptly, so monitor `state`.

## 4. Kernel modules, in outline

- **Build.** Against the configured kernel's build tree, with the kernel's own build system
  (`Documentation/kbuild/modules.rst`): a `Kbuild` or `Makefile` containing `obj-m := name.o`, then
  `make -C /lib/modules/$(uname -r)/build M=$PWD` and, to install, the same with `modules_install`
  (into `/lib/modules/<release>/updates/`). The compiler and its version must suit that kernel
  (`Documentation/process/changes.rst`: GCC 8.1 or Clang 17.0.1 as minimum for 7.3).
- **Load.** `modprobe name` (resolves dependencies), `insmod file.ko`, `rmmod name`; all need
  `CAP_SYS_MODULE`. With `CONFIG_MODULE_SIG_FORCE` or `module.sig_enforce=1` only modules signed with
  a trusted key load. An out-of-tree module sets taint flag `O`, an unsigned one `E`, a proprietary
  one `P` (`Documentation/admin-guide/tainted-kernels.rst`); the same document says bug reports from
  tainted kernels will often be ignored by developers.
- **No stable in-kernel API or ABI.** `Documentation/process/stable-api-nonsense.rst` states that
  Linux "does not have a binary kernel interface, nor does it have a stable kernel interface" inside
  the kernel; only the system-call interface to user space is stable. An out-of-tree module must be
  rebuilt for each kernel and adapted when internal interfaces change. The document's advice is to get
  the driver into the mainline tree.
- **The language is C** (the kernel's dialect, with its own library), or Rust (section 6). There is no C++ in the kernel: no runtime, no exceptions, no standard
  library. C++ expertise transfers as knowledge of memory, concurrency and hardware, not as code.
- **Failure mode.** No verifier and no fallback. A wrong pointer is an oops or corrupted data; a
  sleep in the wrong context or a long section with interrupts disabled is latency for every CPU it
  touches, which no user-space tuning can remove.

## 5. The device model and drivers, in outline

The driver model (`Documentation/driver-api/driver-model/`) describes hardware with three objects:
a **bus** type (PCI, USB, platform, virtio), **devices** found on a bus, and **drivers** registered for
a bus. Binding is matching a device to a driver: when either is registered, the bus's match callback
compares identifiers, and the driver's `probe` function is called for a match. Everything is visible
under `/sys`: `/sys/bus/<bus>/devices`, `/sys/bus/<bus>/drivers`, and per device its driver link,
NUMA node (`numa_node`), interrupts and power state.

What that gives a user-space engineer without writing a driver:

- Reading placement and configuration: `cat /sys/class/net/<if>/device/numa_node`, `lspci -vv`,
  the device's interrupts under `/proc/interrupts`.
- Rebinding a device to another driver through sysfs (`unbind`, `driver_override`, `bind`; described
  in `Documentation/ABI/testing/sysfs-bus-pci`), which is how a NIC is handed to `vfio-pci` for a
  user-space driver or for passthrough to a virtual machine. It disconnects the device from the
  host's network stack: an administrator's action.
- **VFIO** (`Documentation/driver-api/vfio.rst`): a framework "for exposing direct device access to
  userspace, in a secure, IOMMU protected environment", which is what makes user-space drivers and
  device assignment to guests safe.
- **SR-IOV**: one physical function exposing several virtual functions, enabled by writing the count
  to `/sys/bus/pci/devices/<address>/sriov_numvfs` (`Documentation/PCI/pci-iov-howto.rst`).

A driver's own latency properties (how long its interrupt handler runs, whether it supports
busy polling, XDP or polled I/O) come from its source and documentation; they are measured with the
tools in `verifying-isolation.md`, not assumed.

## 6. Rust in the kernel: status

- Rust support was merged in Linux 6.1 (December 2022). Through 6.19 the kernel's Rust documentation
  had a section titled "The Rust experiment" calling the support experimental; that section is not in
  the documentation of 7.0 and later.
- It is an optional build feature (`CONFIG_RUST`). For Linux 7.3 the minimum tools are rustc 1.85.0
  and bindgen 0.71.1, with Clang/LLVM 17.0.1 for bindgen's libclang
  (`Documentation/process/changes.rst`). Supported architectures in 7.3: x86 (64-bit only), arm64
  (little endian), arm (ARMv7, little endian), riscv (64-bit, Clang only), loongarch, s390 (with
  `CONFIG_EXPOLINE` disabled), um (`Documentation/rust/arch-support.rst`). powerpc (32-bit, and
  64-bit little endian) also selects `HAVE_RUST` in the 7.3 `arch/powerpc/Kconfig` without being
  listed in that document; treat it as less established.
- Rust code uses the kernel's own `kernel` crate, not the standard library, and can only use the
  subsystems for which safe abstractions have been written. Whether a given driver can be written in
  Rust depends on those abstractions existing in the target kernel version.
- For a C++ engineer the practical point is the same as for C modules: it is kernel code with the
  kernel's rules; the Rust kit of this project covers the language side.

## Sources

Linux 7.3: `Documentation/bpf/bpf_design_QA.rst`, `verifier.rst`, `maps.rst`, `ringbuf.rst`,
`btf.rst`, `bpf_licensing.rst`, `libbpf/libbpf_overview.rst`, `libbpf/program_types.rst`;
`Documentation/admin-guide/sysctl/kernel.rst` (`unprivileged_bpf_disabled`);
`include/trace/events/sched.h`; `Documentation/scheduler/sched-ext.rst`;
`Documentation/kbuild/modules.rst`; `Documentation/process/stable-api-nonsense.rst`, `changes.rst`;
`Documentation/admin-guide/tainted-kernels.rst`, `module-signing.rst`;
`Documentation/driver-api/driver-model/overview.rst`, `binding.rst`; `Documentation/driver-api/vfio.rst`;
`Documentation/PCI/pci-iov-howto.rst`; `Documentation/ABI/testing/sysfs-bus-pci`;
`Documentation/rust/index.rst` (also at v6.18, v6.19, v7.0),
`quick-start.rst`, `arch-support.rst`, `arch/powerpc/Kconfig` and `arch/s390/Kconfig` (`HAVE_RUST`). libbpf 1.8.0 `src/libbpf.h`, `src/libbpf.c`; libbpf-bootstrap
`examples/c/minimal.c`, `minimal.bpf.c`, `Makefile`. Release pages on GitHub for libbpf and scx.
capabilities(7). Release notes on kernelnewbies.org for Linux 5.3, 5.8, 5.17, 6.1 and 6.12.
