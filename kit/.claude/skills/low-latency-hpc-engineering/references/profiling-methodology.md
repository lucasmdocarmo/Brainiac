# Profiling Methodology

How to find out what is actually happening, in an order that converges. The tools change; the
method does not.

Profiling your own process as an ordinary user is fine to run. System-wide collection (`-a`),
attaching to other users' processes, eBPF tools and the `sysctl` changes below need root or
extra capabilities and affect the whole machine: the user decides and runs those. Tool names and
options were checked on 2026-11-26 against the tools' own documentation (the perf man pages, the
pmu-tools, FlameGraph, bcc, bpftrace, heaptrack, Hotspot and LIKWID repositories, the Valgrind
manual, vendor documentation); they vary with the tool version, so check `--help` on the target.
This skill covers the method and the first command per question;
`.claude/skills/cpp-profiling-observability/SKILL.md` owns each tool in depth.

## Contents

1. The diagnostic order
2. `perf` as the default instrument
3. Top-down Microarchitecture Analysis (TMA)
4. Sampling profiles and flamegraphs
5. Off-CPU analysis: where the time is not
6. Memory and allocation profiling
7. Vendor tools: VTune, uProf, Nsight, Streamline
8. eBPF, tracing, and continuous profiling in production
9. HPC-specific profilers
10. Reading a profile someone else pasted
11. Common measurement mistakes

---

## 1. The diagnostic order

```
0. What is the metric and what is the target?         (no target ⇒ no diagnosis)
1. Is the process CPU-bound or off-CPU?               pidstat, /proc/<pid>/schedstat, off-CPU flamegraph
2. If CPU-bound: which code?                          perf record → flamegraph
3. Why are those cycles wasted?                       perf stat / TMA → mechanism
4. Is the mechanism confirmed by a second signal?     targeted counters, perf c2c, perf mem
5. Fix, re-measure, confirm the counter moved.
```

Step 1 is skipped constantly and it is where half of all "slow" systems live: the process is not
running at all, it is waiting on a lock, a syscall, a disk, a peer, or the scheduler. A CPU profile
of a blocked process shows a flat, uninformative graph and sends people optimizing the wrong 5%.

## 2. `perf` as the default instrument

```bash
# Permissions: machine-wide settings that only the machine's administrator changes.
# Read the current values first; lowering them lets every user observe more of the system.
cat /proc/sys/kernel/perf_event_paranoid      # 2 or higher: only your own user-space events
cat /proc/sys/kernel/kptr_restrict
#   sysctl -w kernel.perf_event_paranoid=1    (root; -1 allows everything)
#   sysctl -w kernel.kptr_restrict=0          (root; exposes kernel addresses)

# 1. Coarse counters: the 20-second orientation
perf stat -d ./app                            # default counters plus L1 and LLC data-cache events
                                              # (-d -d adds dTLB and iTLB events)
perf stat -e cycles,instructions,branch-misses,cache-misses,\
dTLB-load-misses,page-faults,context-switches ./app

# 2. Where the cycles are
perf record -F 999 --call-graph dwarf ./app        # DWARF unwinding: works without frame pointers,
                                                   # larger data and more overhead
perf record -F 999 -g ./app                        # frame-pointer unwinding: cheaper, needs
                                                   # -fno-omit-frame-pointer
perf report --stdio --sort=overhead,symbol

# 3. Attribute to source and instruction
perf annotate --stdio <symbol>

# 4. Cache-line contention between cores (the false-sharing tool: cache-to-cache, HITM analysis)
perf c2c record -a -- sleep 5 && perf c2c report --stdio

# 5. Which memory accesses miss and where they are served from
perf mem record ./app && perf mem report --stdio

# 6. Scheduler behaviour: waits, migrations, runqueue delay
perf sched record -- ./app && perf sched latency
```

Build for profilability, always: `-g -fno-omit-frame-pointer` (C++), `-C force-frame-pointers=yes
-C debuginfo=2` or `[profile.release] debug = true` (Rust). Frame pointers cost a register and a
few instructions per call; the cost is usually small, so measure it once for your code. They buy
cheap, correct stacks.

Sampling frequency: 99 or 999 Hz (odd numbers avoid lockstep with periodic timers). Sample count,
not duration, determines confidence - a symbol with 12 samples is noise.

## 3. Top-down Microarchitecture Analysis (TMA)

TMA classifies every pipeline slot and tells you which of four structures to fix. It is the
fastest path from "slow" to "mechanism".

```
Level 1
├─ Retiring          → doing work. If still slow: are the instructions efficient (vectorized)?
├─ Bad Speculation   → branch mispredicts, machine clears
├─ Front-End Bound   → fetch/decode/µop-cache/ITLB
└─ Back-End Bound
   ├─ Core Bound     → ports, divider, dependency chains, insufficient ILP
   └─ Memory Bound
      ├─ L1/L2/L3 Bound   → blocking, layout, prefetch
      ├─ DRAM Bound       → distinguish latency-bound (MLP too low) from bandwidth-bound (at STREAM ceiling)
      └─ Store Bound      → store-buffer full, 4K aliasing, non-temporal candidates
```

Getting the numbers:

```bash
# Intel: pmu-tools (github.com/andikleen/pmu-tools) provides toplev, a TMA implementation.
# Obtaining it is a download from outside the repository: the user's decision.
./toplev.py -l2 ./app                   # -l1 to -l3 and deeper; more levels need more counters
./toplev.py -l3 --no-multiplex ./app    # without counter multiplexing

# Newer perf builds expose the metric groups directly
perf stat --topdown -a -- ./app
perf stat -M TopdownL1 -- ./app
perf stat -M TopdownL2 -- ./app

# AMD: perf has pipeline-utilization metric groups for Zen 4, 5 and 6 cores
perf stat -M PipelineL1 -- ./app
perf stat -M PipelineL2 -- ./app
# AMD precise samples: Instruction-Based Sampling through perf (perf-amd-ibs(1), Linux 7.3). The
# manual says the IBS PMUs need CAP_PERFMON or CAP_SYS_ADMIN, as they lack user/kernel filtering.
perf record -e ibs_op/cnt_ctl=1/ -c 100000 -- ./app     # micro-op samples, precise IP (a process
                                                        # profile like this needs Linux 6.2 or later)
perf report
# AMD uProf's own command line (AMDuProfCLI) is not shown here: take it from AMD's user guide or
# `AMDuProfCLI --help` for the installed version

# Arm: the same TopdownL1 group name where the kernel has metrics for the core
perf stat -M TopdownL1 -- ./app         # availability varies by core and kernel

# Any vendor: see which metric groups this perf and this CPU offer
perf list metricgroup
```

Interpretation guide, with the fix each category implies:

| Dominant category | Typical cause | First fixes |
|---|---|---|
| Retiring high, still slow | scalar code doing too many instructions | vectorize, better algorithm, fewer passes |
| Bad Speculation dominant | unpredictable data-dependent branch | sort/partition data, branchless select, specialize |
| Front-End Bound dominant | code bloat, indirect calls, cold i-cache | PGO/BOLT, devirtualize, inline the hot path, shrink it |
| Core Bound | dependency chains, port saturation, divides | multiple accumulators, strength-reduce, reciprocal + Newton, rebalance ports |
| L1/L2 Bound | poor blocking, stride, layout | tile for L2, SoA, reorder fields |
| DRAM Bound + low MLP | pointer chasing | flatten structures, batch traversals, software prefetch |
| DRAM Bound + at STREAM ceiling | genuinely bandwidth-limited | move fewer bytes, smaller types, streaming stores |
| Store Bound | store buffer full, 4K aliasing | non-temporal stores, separate write streams, pad offsets |

## 4. Sampling profiles and flamegraphs

```bash
# Classic (Brendan Gregg's FlameGraph scripts)
perf record -F 999 -g -- ./app
perf script | stackcollapse-perf.pl | flamegraph.pl > cpu.svg

# Rust convenience wrapper (the flamegraph crate)
cargo flamegraph --bin=myapp -- args

# samply: a command-line CPU profiler that opens the result in the Firefox Profiler UI
samply record ./app

# Interactive alternatives
hotspot ./perf.data          # KDAB Hotspot: a GUI over perf.data (flamegraph, caller/callee)
```

Read a flamegraph by **width, not height**: width is aggregate samples, height is only stack depth.
Look for the widest plateau near the top - that is where cycles are actually spent. Wide frames deep
in the middle usually mean a call path worth cutting rather than a function worth optimizing.

Differential flamegraphs (`difffolded.pl`) are the fastest way to explain a regression between two
builds; generate them as part of a performance-regression investigation rather than reasoning from
two separate graphs.

Inverted ("icicle") graphs merge callees across callers - useful when the cost is spread across many
call sites (allocation, memcpy, locking).

## 5. Off-CPU analysis

CPU profiles cannot see waiting. When the wall-clock time exceeds the CPU time, the answer is here.

```bash
# Where threads block, and for how long
# (bcc's offcputime; -d puts a delimiter between kernel and user stacks, -f prints folded stacks.
#  Debian and Ubuntu install the bcc tools with the -bpfcc suffix.)
offcputime-bpfcc -df -p $(pgrep app) 30 | flamegraph.pl --colors=io > offcpu.svg

# Scheduler-level: runqueue latency (CPU starvation) vs voluntary sleeps
runqlat-bpfcc 10 1
perf sched latency --sort max

# Which syscalls dominate
strace -c -f -p <pid>                  # per-syscall counts and times; slows the process down
perf trace -p <pid>                    # perf's strace-like tool
bpftrace -e 'tracepoint:raw_syscalls:sys_enter { @[comm, args.id] = count(); }'

# Lock contention
perf lock record ./app && perf lock report      # kernel lock events
perf lock contention                            # see perf-lock(1) for its options
# User-space mutexes: an off-CPU profile shows the waits in futex; perf bench futex measures
# the futex operations themselves.
```

The combined picture - on-CPU flamegraph plus off-CPU flamegraph - accounts for 100% of wall time
and is what a latency investigation actually needs.

## 6. Memory and allocation profiling

```bash
# C++
heaptrack ./app                                         # writes heaptrack.app.<pid>.zst, or .gz when
                                                        # heaptrack was built without zstd or the
                                                        # zstd tool is not installed
heaptrack_gui heaptrack.app.<pid>.zst                   # allocations, leaks, temporary churn
valgrind --tool=massif ./app                            # heap over time (slow)
valgrind --tool=cachegrind ./app                        # simulated cache behaviour (slow, but deterministic)
LD_PRELOAD=libjemalloc.so MALLOC_CONF=prof:true ./app    # jemalloc heap profiles (needs a jemalloc
                                                         # built with profiling enabled)

# Rust: add the `dhat` crate as a dependency and install its allocator in the binary (see its
# documentation), or run the unmodified binary under Valgrind's DHAT:
valgrind --tool=dhat ./target/release/app
```

The three questions: how many allocations per operation, what is the p999 allocation latency, and
how much of the heap is short-lived churn that an arena would eliminate.

## 7. Vendor tools

| Tool | Platform | Best for |
|---|---|---|
| **Intel VTune Profiler** | Intel | Hotspots, Microarchitecture Exploration, Memory Access and threading analyses, GPU Offload analysis, with a UI |
| **Intel Advisor** | Intel | CPU and GPU roofline, vectorization analysis, offload modelling |
| **AMD uProf** | AMD | pipeline utilization, IBS-based sampling, power |
| **NVIDIA Nsight Systems** | any host + NVIDIA GPU | timeline across CPU, CUDA, NCCL, MPI - the first tool for a GPU job |
| **NVIDIA Nsight Compute** | NVIDIA GPU | per-kernel roofline, occupancy, memory-throughput analysis |
| **Arm Streamline; Linaro Forge (MAP, DDT; named Arm Forge until 2023)** | Arm; HPC clusters | Arm's performance analyzer; profiling (MAP) and parallel debugging (DDT) of MPI codes |
| **LIKWID** | Intel, AMD, ARMv8 and POWER9 processors | scriptable counter groups (`likwid-perfctr`), marker API, and `likwid-bench` microbenchmarks for ceilings |
| **LTTng** | Linux | open-source tracing framework for kernel and user-space events on one timeline |
| **Tracy** | any | real-time frame and sampling profiler with nanosecond resolution and remote telemetry; instrumented from C, C++ and other languages |
| **Perfetto** | Linux, Android | system-wide tracing with a tracing SDK for C++ and a browser UI |
| **Valgrind** | any | Memcheck (memory errors), Helgrind and DRD (thread errors), Cachegrind and Callgrind (simulated cache and call-graph profiles), Massif and DHAT (heap) |

`likwid-perfctr -C <cpus> -g <group> -m ./app` with the marker API around a specific kernel is a
short path to "this loop achieved X GFLOP/s and Y GB/s", which is the input a roofline needs.
Group names depend on the processor (`MEM_DP` exists for Skylake-X, for example, and reports
double-precision MFLOP/s and memory bandwidth): `likwid-perfctr -a` lists the groups for the
machine and `likwid-perfctr -H -g <group>` explains one. `likwid-bench -t stream -w S0:1GB:4`
runs the STREAM triad on 4 threads in socket domain 0 with 1 GB of data.

## 8. eBPF, tracing, and continuous profiling

Production systems need always-on, low-overhead observation, not an attached profiler during an
incident.

```bash
# Ad-hoc kernel-side questions
bpftrace -e 'kprobe:vfs_read { @bytes = hist(arg2); }'
bpftrace -e 'profile:hz:99 /pid == 1234/ { @[ustack] = count(); }'

# bcc tools (named with a -bpfcc suffix on Debian and Ubuntu):
#   biolatency (block I/O latency histogram), runqlat (run-queue latency histogram),
#   cachestat (page-cache hits and misses), tcpretrans (TCP retransmits),
#   funclatency (latency distribution of a function), offcputime (off-CPU time by stack)
```

**Continuous profiling** (as of November 2026): Parca and Grafana Pyroscope are open-source
continuous-profiling systems built around pprof-compatible profiles. Pyroscope 2.0 (2026) made a
new storage architecture the default, writing profiles directly to object storage. OpenTelemetry
has a **Profiles signal** that entered public alpha in 2026: its data format converts to and from
pprof without loss, and the project's eBPF profiler runs as a Collector receiver. OpenTelemetry
itself says an alpha signal should not be used for critical production workloads. Practical
guidance: treat OTLP profiles as pre-production, and expect the correlation of profiles with
traces and metrics to be the reason to adopt them later.

Overhead: sampling profilers are designed for low overhead, but the cost depends on the sampling
rate and on stack depth. For latency-critical services, measure it on your own workload before
enabling fleet-wide, and never enable a new
tracer first on the machine carrying the tightest SLO.

## 9. HPC-specific profilers

Single-node tools do not answer "which of my 4096 ranks is late".

| Tool | Purpose |
|---|---|
| **HPCToolkit** | Statistical sampling of timers and hardware counters; from multicore desktops to GPU-accelerated supercomputers |
| **Score-P + Cube/Vampir** | Instrumentation and tracing for MPI/OpenMP; timeline visualization of communication |
| **TAU** | Portable profiling and tracing toolkit for parallel programs in Fortran, C, C++, Python and others |
| **Caliper** | Low-overhead source-code annotation API for C, C++, Fortran and Python, with built-in profiling configurations |
| **mpiP** | Lightweight statistical MPI profiler - the cheapest way to see collective vs point-to-point time |
| **Darshan** | Parallel I/O characterization: what your job did to the filesystem |
| **NVIDIA Nsight Systems (`nsys profile --trace=cuda,nvtx,mpi,nccl`; with `mpi`, name the implementation with `--mpi-impl=openmpi` or `mpich`)** | Multi-rank GPU timelines |

The first HPC question is always the split: **computation vs communication vs I/O vs imbalance**.
mpiP or a Score-P summary answers it in one run. Load imbalance masquerades as slow collectives -
`MPI_Barrier`/`MPI_Allreduce` time is often just the fastest ranks waiting for the slowest, and the
fix is in the decomposition, not the network.

## 10. Reading a profile someone else pasted

Work through this checklist before offering conclusions:

1. **Was the workload representative?** Duration, load level, data size, warm or cold caches.
2. **Was the binary optimized and symbolized?** A debug build's profile is a fiction. Missing
   symbols show as hex addresses or `[unknown]`.
3. **Are frame pointers present or was DWARF unwinding used?** Broken stacks produce plausible,
   wrong flamegraphs.
4. **On-CPU or wall-clock?** A `perf record` profile shows only running time.
5. **How many samples?** A percentage from a few hundred samples carries an error of several
   points (binomial: about ±5 points at 50% of 400 samples, 95% confidence).
6. **Is `swapper`/`idle` large?** Then the system was not saturated and the profile answers a
   different question than the one asked.
7. **Is the top frame a library?** `memcpy`, `malloc`, `__memmove_avx`, and locking primitives at
   the top mean the problem is *upstream* - the caller doing too many, too large, or too contended
   operations. Optimizing the leaf is almost never the answer.

## 11. Common measurement mistakes

- **Profiling a debug build**, or one with `-O0`/`opt-level=0`, then optimizing what the optimizer
  would have removed.
- **Frequency drift**: turbo, thermal throttling or a lower clock under heavy vector load changes
  the clock between runs. Report the achieved frequency (`perf stat` prints cycles and time; compute
  it) or pin frequency with `cpupower frequency-set`.
- **Sampling skid**: on some PMUs the attributed instruction is a few instructions after the real
  one. Use PEBS/IBS-based precise events (`perf record -e cycles:pp`) before blaming a specific line.
- **Multiplexing**: asking for more counters than the PMU has causes time-sharing and scaled,
  noisier numbers. `perf stat` shows the multiplexing percentage - if it is not 100%, split the run.
- **Container blindness**: counters may be unavailable or aggregated oddly in containers; cgroup
  limits and CPU quota throttling (`/sys/fs/cgroup/cpu.stat` `nr_throttled`) produce latency spikes
  that no in-process profiler will explain.
- **Measuring the profiler**: high-frequency sampling with DWARF unwinding on a deep-stack program
  can consume a large share of a core. Cross-check wall-clock with and without the profiler.
