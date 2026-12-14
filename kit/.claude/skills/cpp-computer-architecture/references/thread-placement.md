# Thread placement: affinity, SMT siblings, hybrid cores

Which logical CPU a thread runs on decides which caches it finds warm, whom it shares a core with,
which NUMA node its memory lands on, and, on hybrid processors, how fast the core is. This file covers
reading the topology, pinning from C++, hyper-thread siblings and performance and efficiency cores.

Checked on 2026-11-26 against the Linux man pages, the kernel's sysfs documentation, hwloc's
documentation, Microsoft's documentation and Intel's *Optimization Reference Manual* (248966-051US,
"Intel ORM"). The program was compiled without warnings and run on GCC 16.2, Clang 23.1 and MSVC
19.51. Kernel-side isolation (`isolcpus`, `nohz_full`, interrupt affinity, real-time scheduling
policies) is a separate subject: see `.claude/skills/cpp-os-kernel-tuning/SKILL.md` and
`.claude/skills/low-latency-hpc-engineering/references/os-and-kernel-tuning.md`. NUMA memory policy
is in `.claude/skills/cpp-memory-allocators/references/os-memory.md`.

## 1. Read the topology first

A "CPU" to the operating system is a logical CPU: one hardware thread. Several of them can belong
to one core, cores to a package (socket), and CPUs to NUMA nodes. The numbering is not regular:
sibling threads may be `0,1` on one machine and `0,64` on another. Never derive it; read it.

```bash
# read-only, not executed here; options from lscpu(1), numactl(8) and the kernel's sysfs documentation
lscpu -e                                  # one row per logical CPU, with its core, socket and node
lscpu -C                                  # caches and which CPUs share them
numactl --hardware                        # NUMA nodes: CPUs, memory, distances
cat /sys/devices/system/cpu/cpu0/topology/core_cpus_list      # the hardware threads of CPU 0's core
cat /sys/devices/system/cpu/cpu0/topology/package_cpus_list   # the CPUs of its package
cat /sys/devices/system/cpu/smt/active                        # 1 when SMT is in use
lstopo-no-graphics                        # hwloc: the whole tree, with caches and I/O devices
```

`core_cpus_list` and `package_cpus_list` are the current names; `thread_siblings_list` and
`core_siblings_list` are the deprecated ones for the same data (kernel ABI documentation). hwloc
(2.16.0 on 2026-11-26) is the portable way to get the same tree from code or the command line;
`hwloc-bind package:0.core:1 -- ./app` binds by topological name instead of by CPU number, and
`hwloc-bind --no-smt package:0 -- ./app` uses one hardware thread per core.

## 2. Pinning from C++

```cpp
// C++20
#include <cstdio>
#include <fstream>
#include <string>
#include <thread>

#if defined(__linux__)
#include <pthread.h>
#include <sched.h>

namespace {

// Pins the calling thread to one logical CPU. Returns 0 or an errno value.
[[nodiscard]] int pin_current_thread(int cpu) noexcept {
    cpu_set_t set;
    CPU_ZERO(&set);
    CPU_SET(cpu, &set);
    return pthread_setaffinity_np(pthread_self(), sizeof(set), &set);
}

// The first CPU this thread is allowed on: the cpuset of a container or `taskset` may exclude CPU 0.
[[nodiscard]] int first_allowed_cpu() noexcept {
    cpu_set_t set;
    CPU_ZERO(&set);
    if (sched_getaffinity(0, sizeof(set), &set) != 0) {
        return -1;
    }
    for (int cpu = 0; cpu < CPU_SETSIZE; ++cpu) {
        if (CPU_ISSET(cpu, &set)) {
            return cpu;
        }
    }
    return -1;
}

[[nodiscard]] std::string read_line(const std::string& path) {
    std::ifstream file{path};
    std::string text;
    std::getline(file, text);
    return text.empty() ? "(not available)" : text;
}

}   // namespace

int main() {
    const int cpu = first_allowed_cpu();
    if (cpu < 0) {
        std::puts("no allowed CPU found");
        return 1;
    }
    bool ok = true;
    std::jthread worker{[cpu, &ok] {
        // Pin first, then allocate and touch the thread's memory, so that first touch places it
        // on this CPU's NUMA node.
        const int error = pin_current_thread(cpu);
        ok = error == 0 && sched_getcpu() == cpu;
        const std::string base = "/sys/devices/system/cpu/cpu" + std::to_string(cpu) + "/";
        std::printf("pinned to CPU %d (error %d), now on CPU %d\n", cpu, error, sched_getcpu());
        std::printf("hardware threads of this core: %s\n", read_line(base + "topology/core_cpus_list").c_str());
        std::printf("CPUs of this package: %s\n", read_line(base + "topology/package_cpus_list").c_str());
        std::printf("capacity (when the kernel exposes it): %s\n", read_line(base + "cpu_capacity").c_str());
    }};
    worker.join();
    std::printf("checks %s\n", ok ? "passed" : "FAILED");
    return ok ? 0 : 1;
}
#elif defined(_WIN32)
#include <windows.h>

int main() {
    // One bit per logical processor of the thread's processor group; 0 means failure.
    const DWORD_PTR previous = SetThreadAffinityMask(GetCurrentThread(), DWORD_PTR{1});
    std::printf("previous mask %llx, now on processor %lu\n", static_cast<unsigned long long>(previous),
                GetCurrentProcessorNumber());
    return previous != 0 ? 0 : 1;
}
#else
int main() {
    std::puts("no affinity interface used on this platform");
    return 0;
}
#endif
```

On Compiler Explorer the Linux build printed `pinned to CPU 0 (error 0), now on CPU 0`; the sysfs
topology files were not available inside its sandbox, so the program printed its fallback text for
them, which is what the same code would do in a restricted container.

What the man pages say, and what follows from it:

- **`sched_setaffinity(pid, size, mask)`** sets the mask of one thread; `pid` 0 means the calling
  thread, and a thread id from `gettid` names another. **`pthread_setaffinity_np`** is the same
  call for a `pthread_t` and returns the error number instead of setting `errno`. Both fail with
  `EINVAL` when the mask has no CPU that is present and permitted by the thread's cpuset.
- **The mask is inherited.** A thread created by `pthread_create` "inherits a copy of its
  creator's CPU affinity mask", and a child of `fork` inherits its parent's. Pin a thread from
  inside itself at the start of its function, or threads it creates later (a library's worker
  pool, the allocator's background thread) land on the same CPU. For the same reason, start helper
  threads before pinning the main thread, or give each its own mask.
- **A cpuset can be narrower than the machine.** In a container, or under `taskset`, CPU 0 may
  not be allowed. Start from `sched_getaffinity`, as the program does, never from "0 to
  `hardware_concurrency() - 1`".
- **`cpu_set_t` holds 1,024 CPUs.** For larger machines use the dynamically sized set
  (`CPU_ALLOC`, `CPU_SET_S`).
- **`std::thread` has no affinity interface.** Use `native_handle()` with
  `pthread_setaffinity_np`, or pin from inside the thread.
- **Pin, then touch.** Memory is placed on the NUMA node of the thread that first writes it. A
  worker must be pinned before it allocates and initialises its buffers; memory initialised by
  the main thread and handed to pinned workers sits on the main thread's node.
- **Affinity is not isolation.** It says where this thread may run, not that nothing else runs
  there. Other threads, kernel threads and interrupts still use the CPU unless the machine is
  configured to keep them away; the `sched_setaffinity` page names the `isolcpus` boot option
  for that. Those settings are the administrator's.
- **Check it.** `sched_getcpu()` in the thread; `taskset -cp <tid>` from outside.

Command-line equivalents (not executed here): `taskset -c 2,3 ./app` sets the mask of a new
process; `numactl --physcpubind=2,3 --membind=0 ./app` sets CPUs and memory node together.

**Windows.** `SetThreadAffinityMask(thread, mask)` takes one bit per logical processor of the
thread's processor group and returns the previous mask, or 0 on failure; a machine with more than 64
logical processors has several groups, and a thread belongs to one by default. CPU sets
(`SetThreadSelectedCpuSets`) are the newer, softer interface. The program's Windows branch printed
`previous mask 3, now on processor 0` on Compiler Explorer.

## 3. Hyper-thread siblings

Two hardware threads of one core share the core's caches and all its execution units; the reorder
buffer and the load and store buffers are split between them, and the first-level caches hold both
threads' data (Intel ORM 2.8.2.1; details in `references/pipeline-and-branches.md`, section 2).

For a latency-critical thread this means:

- **A busy sibling slows it down and makes its timing depend on someone else's workload.** Give
  the critical thread a whole core: pin it to one hardware thread and keep the sibling idle, by
  leaving it out of every other thread's mask, or by running without SMT. The kernel has the
  switch (`/sys/devices/system/cpu/smt/control`, boot option `nosmt`); using it is the
  administrator's decision and costs the machine its extra hardware threads.
- **Do not put two critical threads on the two siblings of one core** by accident. With the
  numbering unknown, "CPUs 2 and 3" may be exactly that. Read `core_cpus_list`.
- **Siblings share a first-level cache**, so a producer and a consumer placed on siblings pass
  data without any line leaving the core, at the price of sharing its execution resources. Whether
  that helps is a measurement, not a rule; false-sharing experiments run on siblings show nothing
  (`references/memory-hierarchy.md`, section 7).
- **A spinning sibling should execute `pause`**, which hands the core's shared resources to the
  other thread (Intel ORM 2.7.4; `references/reading-assembly.md`, section 7).
- **Throughput work is different**: when more threads than cores have work to do, the extra
  hardware threads usually raise total throughput. State which goal the placement serves.
- **Security**: some speculative-execution attacks cross sibling threads, which is why the kernel
  has the STIBP control (`references/pipeline-and-branches.md`, section 8).

## 4. Hybrid processors: performance and efficiency cores

Intel's client processors since Alder Lake combine P-cores (Golden Cove and its successors) with
E-cores (Gracemont and its successors) under one instruction set. From Intel ORM 2.3:

- The two core types expose the same instruction set ("symmetric ISA"). To keep it so, the
  common baseline leaves out what the E-cores lack: AVX-512 and TSX. E-cores support AVX2.
- P-cores can have Hyper-Threading enabled. The last-level cache is organised in modules, a
  module being one P-core or four E-cores.
- Intel's guidance to schedulers: an E-core is "designed to provide better performance than a
  logical P-core with both hardware sibling hyper-threads busy".
- Intel Thread Director gives the operating system run-time feedback about each thread; Linux
  receives per-CPU performance and efficiency capabilities, each a number from 0 to 255 that can
  change at run time, through the Hardware Feedback Interface (kernel documentation, "Hardware
  Feedback Interface").

Arm systems with cores of different sizes are the same idea; the kernel describes CPU
heterogeneity through `/sys/devices/system/cpu/cpuN/cpu_capacity`.

Which CPUs are which, on Linux:

```bash
# read-only, not executed here; paths from the kernel's perf documentation for hybrid CPUs
cat /sys/bus/event_source/devices/cpu_core/cpus      # the P-core CPUs, for example 0-15
cat /sys/bus/event_source/devices/cpu_atom/cpus      # the E-core CPUs, for example 16-23
perf stat -e cpu_core/cycles/,cpu_atom/cycles/ ./app # where the program actually ran
```

What a hybrid machine does to latency:

- **The same code has two speeds.** A thread that the scheduler moves from a P-core to an E-core
  executes the same instructions on a narrower core with smaller caches. A latency distribution
  measured without controlling placement mixes both populations, and its tail is the E-core.
- **Microbenchmarks lie in both directions** unless pinned: a run that lands on an E-core looks
  like a regression.
- **Counter events are per core type.** `perf` names two PMUs; an event may exist on one and not
  the other.
- **Run-time dispatch sees one ISA**, so feature detection is safe; a kernel tuned for the P-core
  (`-mtune`, cache block sizes) is not tuned for the E-core.

The trade-off, stated by Intel itself: "Software must avoid setting hard affinities on either
threads or processes to allow the operating system to provide the optimal core selection" (Intel
ORM 2.3.3). That is advice for general applications. A latency-critical service on a hybrid
machine is the exception that has to be argued: pin the critical threads to P-core CPUs read from
sysfs at start-up (never a hard-coded list), leave everything else to the scheduler, and record the
measurement that justified it. Server processors with a single core type (P-core Xeons, E-core
Xeons, EPYC) do not raise the question; check `lscpu` to know which kind you are on.

## 5. A placement plan for a latency-critical process

1. Read the topology at start-up: allowed CPUs, cores and their siblings, packages, NUMA nodes,
   core types. Log it.
2. Choose one core per critical thread, on the NUMA node of the device it serves (the network
   card's node is in `/sys/class/net/<device>/device/numa_node`), with the sibling left idle.
3. Start non-critical threads first, on the remaining CPUs.
4. In each critical thread: pin, then allocate and pre-fault its memory, then start work.
5. Verify from outside (`taskset -cp`, `numastat -p`, `perf stat --per-core -a` to see what else
   runs on those cores).
6. Measure the latency distribution with and without the plan. Keep the plan only if the tail
   improved; pinning removes the scheduler's freedom to route around a busy CPU, so a wrong plan
   is worse than none.

## 6. Review checklist

- Does the code read the topology, or assume a numbering?
- Is the affinity set from inside the thread, before it allocates, and is the return value checked?
- Do threads created later inherit a mask they should not have?
- Could two critical threads be siblings of one core? Is a critical thread's sibling kept idle?
- On a hybrid machine: are critical threads on P-cores, taken from sysfs, and are benchmarks pinned?
- Is the placement backed by a before-and-after latency distribution?
- Does anything in the change require machine-wide settings? Those are described for the
  administrator, not applied by the program.

## Sources

- `sched_setaffinity(2)`, `pthread_setaffinity_np(3)`, `CPU_SET(3)`, `getcpu(2)`, `taskset(1)`,
  `lscpu(1)`, `numactl(8)`, `perf-stat(1)` (man7.org).
- Linux kernel: `Documentation/ABI/stable/sysfs-devices-system-cpu` (topology names),
  `Documentation/ABI/testing/sysfs-devices-system-cpu` (`cpu_capacity`, `smt/control`),
  `tools/perf/Documentation/intel-hybrid.txt`, "Hardware Feedback Interface"
  (docs.kernel.org/arch/x86/intel-hfi.html), kernel parameters (`nosmt`).
- Intel, *Optimization Reference Manual*, volume 1, 248966-051US, October 2026: 2.3, 2.3.2, 2.3.3,
  2.7.4, 2.8.2.1.
- hwloc (https://www.open-mpi.org/projects/hwloc/): `lstopo`, `hwloc-bind(1)`.
- Microsoft: "SetThreadAffinityMask", "CPU Sets" (learn.microsoft.com).
