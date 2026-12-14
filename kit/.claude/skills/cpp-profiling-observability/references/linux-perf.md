# Linux perf in depth

`perf` is the front end of the kernel's `perf_events` subsystem: hardware counters, software events,
tracepoints, dynamic probes and sampling with stack traces. This file is the reference for the
sub-commands a performance investigation of a C++ service uses. Every option was checked on 2026-11-27
against the perf manual sources in the Linux kernel tree (`tools/perf/Documentation/*.txt`, master
branch) and the kernel administration guide. perf ships with the kernel, so the version on a target
may lack an option or metric named here: check `perf <command> -h` there. **None of the commands in
this file were executed for this skill** (the compile service used has no perf); they are marked once
here instead of on every block.

Profiling a process you own with user-space events needs no privilege on a default kernel.
System-wide collection (`-a`), kernel samples, tracepoints, probes and BPF-based modes need more
(section 2). Changing a sysctl or adding a probe changes the machine for everyone on it: the user
decides and runs those.

## 1. Build the binary so that it can be profiled

- **Symbols**: keep the symbol table (do not strip the binary you profile) and build with `-g`.
  Debug information is separate from the generated code; it makes source lines, inlined frames
  and `perf annotate` with source possible.
- **The same optimisation level as production.** A profile of an `-O0` build describes a different
  program.
- **Stack walking**: choose one of the three methods in section 6 before the build, because the
  cheapest one needs `-fno-omit-frame-pointer`. Flags and their code-generation cost:
  `.claude/skills/cpp-compilers-codegen/SKILL.md`.
- **Split debug information** is found by build-id. `perf archive` collects the objects named in a
  `perf.data` file so that a profile recorded on a production host can be analysed on another.

## 2. Permissions

`/proc/sys/kernel/perf_event_paranoid` controls what a user without `CAP_PERFMON` may do. From the
kernel's sysctl documentation (default 2):

| Value | Effect |
|---|---|
| -1 | allow use of (almost) all events by all users; ignore the mlock limit |
| >= 0 | disallow ftrace function tracepoints and raw tracepoint access without `CAP_PERFMON` |
| >= 1 | disallow CPU event access without `CAP_PERFMON` (per-process monitoring is still allowed) |
| >= 2 | disallow kernel profiling without `CAP_PERFMON` |

So at the default 2 you can count and sample your own processes in user space (`cycles:u`), and you
cannot sample the kernel, use `-a`, or read tracepoints. Some distributions ship a higher value that
forbids unprivileged use altogether: read the file.

- `CAP_PERFMON` (Linux 5.8) is the capability for performance monitoring; `CAP_SYS_ADMIN` still
  works and the kernel documentation discourages it. The kernel's perf-security guide describes
  giving the `perf` binary `cap_perfmon,cap_sys_ptrace,cap_syslog` for a `perf_users` group. That is
  an administrator's change.
- `kernel.kptr_restrict` hides kernel addresses; kernel symbols in a report need access to
  `/proc/kallsyms` (`CAP_SYSLOG`).
- `perf probe --add`, `--del` and `--list` need access to tracefs and kallsyms, that is, root or a
  privileged user.
- `kernel.perf_event_max_sample_rate` caps `-F`; `kernel.perf_cpu_time_max_percent` lets the kernel
  lower the rate when sampling costs too much CPU ("perf: interrupt took too long" in the kernel
  log means samples were throttled); `kernel.perf_event_mlock_kb` is the per-CPU ring buffer
  size not counted against the mlock limit (default 512 plus one page).
- In a container the system call is often filtered by the seccomp profile as well; the error is
  then `EPERM` or `EACCES` whatever the sysctl says.
- In a virtual machine hardware events exist only if the hypervisor exposes a virtual PMU.
  `perf stat` prints `<not supported>` for events it cannot open; software events
  (`task-clock`, `page-faults`, `context-switches`, `cpu-migrations`) still work.

## 3. Events

`perf list [hw|sw|cache|tracepoint|pmu|sdt|metric|metricgroup|event_glob]` shows what the machine
offers.

| Kind | Examples | Notes |
|---|---|---|
| generic hardware | `cycles`, `instructions`, `branches`, `branch-misses`, `cache-references`, `cache-misses` | mapped by the kernel to a model-specific event; what `cache-misses` counts differs per CPU: read `perf list --details` |
| hardware cache | `L1-dcache-load-misses`, `LLC-load-misses`, `dTLB-load-misses`, `iTLB-load-misses` | not every combination exists on every CPU |
| software | `task-clock`, `cpu-clock`, `page-faults`, `minor-faults`, `major-faults`, `context-switches`, `cpu-migrations` | counted by the kernel; available in VMs |
| PMU-specific | names from `perf list pmu`, or `cpu/event=0xNN,umask=0xNN/` | the vendor's event tables; on hybrid CPUs the PMUs are `cpu_core` and `cpu_atom` |
| raw | `rNNN` | the raw register encoding; use only with the vendor's manual open |
| tracepoints | `sched:sched_switch`, `syscalls:sys_enter_futex`, `exceptions:page_fault_user` | static kernel instrumentation |
| probes | `probe:...`, `probe_<binary>:...`, `sdt_<provider>:...` | created with `perf probe` (section 9) |
| metrics | `perf stat -M <metric or group>` | formulas over events shipped with perf for the CPU model |

`stalled-cycles-frontend` and `stalled-cycles-backend` are generic names that many current x86
processors do not implement; use the top-down metrics (section 4) instead. `stalls-frontend` and
`stalls-backend` are not event names at all.

**Modifiers** follow a colon (from perf-list(1)): `u` user space, `k` kernel, `h` hypervisor,
`G` guest, `H` host, `p` precise level (repeat for a higher level), `P` maximum precise level,
`S` read sample value, `D` pin the event to the PMU. Examples: `cycles:u`, `cycles:pp`,
`instructions:uk`.

**Groups**: `-e '{cycles,instructions,branch-misses}'` schedules the events on the PMU together, so
ratios between them come from the same interval. Events outside a group can be measured at
different times when there are more events than counters.

**Multiplexing.** A core has a small number of counters. When more events are requested than fit,
the kernel rotates them and perf scales the counts up; the percentage perf prints at the end of a
line is the share of time that event was actually counted. A scaled count of a short or bursty run
is an estimate. Ask for fewer events, group the ones whose ratio matters, or run again with a
different set. The perf manual notes that top-down
collection uses the whole PMU and gives best results with the NMI watchdog disabled (an
administrator's change).

## 4. `perf stat`: count first

Counting has almost no overhead and no sampling error. Run it before any profile.

```bash
perf stat -d ./app                         # adds L1 and LLC data-cache events; -d -d adds TLB events
perf stat -r 10 ./bench                    # repeat, print mean and stddev (max 100 runs)
perf stat -r 10 --table ./bench            # also the time of each run
perf stat -e '{cycles:u,instructions:u,branches:u,branch-misses:u}' ./app
perf stat -e page-faults,context-switches,cpu-migrations -p <pid> -- sleep 10
perf stat -I 1000 -e cycles,instructions -p <pid>        # deltas every second: see phases
perf stat --per-thread -p <pid> -- sleep 10              # one line per thread
perf stat -x, -o stat.csv -e cycles,instructions ./app   # CSV for scripts
perf stat --topdown ./app                  # level-1 top-down breakdown
perf stat --topdown --td-level 2 ./app
perf stat -M tma_frontend_bound_group ./app              # drill into one level-1 node (Intel metric names)
```

Reading the default output:

- **`task-clock` and "CPUs utilized"**: below 1.0 for a single-threaded program means it was not on
  a CPU all the time: waiting, blocked or preempted. Stop and do off-CPU analysis
  (`references/method-and-benchmarking.md`).
- **`context-switches`, `cpu-migrations`, `page-faults`**: for a pinned hot thread in steady state
  all three should be flat. Any slope is a finding.
- **`instructions` per `cycles` (IPC)**: a ratio to compare between two runs of the same code on
  the same machine. There is no universal "good" value: it depends on the instruction mix and the
  core. More instructions at the same IPC is slower too, so compare both numbers.
- **`branch-misses`** as a share of branches, and **cache or TLB misses per thousand instructions**:
  again for comparison between versions, and as the lead for which sampling event to use next.

### Top-down analysis from perf

`perf stat --topdown` prints the four level-1 categories of the top-down method, in percent of
pipeline slots: `retiring`, `bad speculation`, `frontend bound`, `backend bound`. The method and how
to act on each category are in `references/method-and-benchmarking.md`. What the perf manual says
about the option:

- it enables `--metric-only` output, and is best used with an interval (`-I 1000`) because the
  bottleneck changes between phases;
- the categories only describe the real bottleneck "if the workload is actually bound by the CPU";
- on Intel Ice Lake and later the metrics come from a fixed counter and can be collected per
  thread; on older Intel cores and Atom they are per core and need `-a` and therefore privileges;
- `--td-level` selects a deeper level; deeper levels use more counters and are less accurate, and
  a single node can be drilled with its `_group` metric, which the manual says is more accurate
  than collecting a whole level;
- which metrics exist depends on the architecture and CPU model (`perf list metricgroup`).

`toplev` from pmu-tools (Andi Kleen, Intel CPUs) implements the full tree with the current event
formulas and prints only the nodes that cross their thresholds:

```bash
toplev -l2 ./app                    # level 2
toplev -l1 --single-thread ./app    # single-threaded workload, no system-wide permission needed
toplev -l3 --no-desc -I 100 -x, sleep 10     # level 3, CSV every 100 ms, whole system
toplev --all --core C0 taskset -c 0,1 ./app  # everything for one core
```

These lines follow the pmu-tools README (repository active, last commit 2026-07-24; no release tag
since 2022, it is used from a clone). The level option is `-l<N>`. On first use it downloads Intel's
event lists, which matters on a host without internet access. It is Intel-only; on AMD and Arm use
the metrics `perf stat` ships for the model.

## 5. `perf record`: sample

```bash
perf record -g ./app                                   # default event (cycles), frame-pointer stacks
perf record -F 999 -g -p <pid> -- sleep 30             # attach for 30 s at 999 Hz
perf record -e cycles:u --call-graph dwarf,16384 ./app
perf record --call-graph lbr ./app                     # Intel, user space only
perf record -e branch-misses:pp -c 10007 ./app         # every 10007th event, precise
perf record -b ./app                                   # taken-branch stacks (LBR) with each sample
perf record -e cycles -F 999 -g -a -- sleep 10         # whole system (privileged)
perf record --off-cpu -g -p <pid> -- sleep 30          # adds BPF-collected off-CPU time
perf record -z -o run1.data ...                        # compressed output, named file
```

- **Rate**: `-F` is samples per second per CPU; `-c` is a period in events. The tools' default
  frequency is 4000 Hz (`builtin-record.c`). An odd rate such as 99 or 999 avoids sampling in step
  with periodic activity. Higher rates cost more and are capped by
  `perf_event_max_sample_rate`.
- **What a sample is**: the instruction pointer (and stack) when the counter overflowed. With
  `cycles` the profile shows where CPU time went; with `cache-misses`, `branch-misses` or
  `page-faults` it shows where those events happened, which is usually the more useful second
  profile.
- **Skid**: the reported instruction is at or after the one that caused the overflow, by a few
  instructions on a normal counter. Precise sampling removes it (section 7). Until you use it, read
  the hot instruction in `perf annotate` as "this one or the one before".
- **`-g`** records call chains for kernel and user space; `--user-callchains` keeps only the user
  part.
- **`--off-cpu`** (needs a perf built with BPF support and the privilege to load BPF programs)
  records how long tasks slept, with the stack that blocked, as an event named `offcpu-time`. The
  manual states that BPF collects these stacks with frame pointers only.
- **Overhead** grows with rate, stack depth and above all with DWARF unwinding (section 6). Measure
  it: run the workload's own throughput or latency check with and without `perf record`.

## 6. Call stacks: frame pointers, DWARF, LBR

| | `--call-graph fp` (default) | `--call-graph dwarf[,size]` | `--call-graph lbr` |
|---|---|---|---|
| Needs | every frame built with `-fno-omit-frame-pointer`, including libraries | unwind tables (`.eh_frame`), which C++ binaries have; perf built with libunwind or libdw | hardware Last Branch Record; the manual names Intel from Haswell |
| How | the kernel follows the frame-pointer chain at sample time | the kernel copies a chunk of the user stack (8192 bytes by default) with each sample; perf unwinds it later | the CPU's record of recent calls |
| Cost | lowest at record time; one register reserved in the program | large `perf.data`, slow `perf report`, higher record overhead | low; no build change |
| Fails when | a library or hand-written assembly without frame pointers: truncated or wrong chains | the stack is deeper than the copied chunk: chains cut at the top | depth limited by the number of LBR entries; user space only; cannot be combined with `-b` |
| Depth | up to `kernel.perf_event_max_stack` frames (127), or `fp,<n>` | set by the copy size | hardware; `perf report --stitch-lbr` can reconstruct more, not always correctly |

Choosing:

- For a service you profile regularly, including in production, build everything with frame
  pointers. It is the only method the BPF-based tools and `--off-cpu` use, and its record cost is
  the lowest. What the reserved register costs your code is workload-dependent: measure it with
  your benchmark instead of quoting a figure.
- `dwarf` is for a one-off profile of a binary you cannot rebuild. Raise the copy size for deep
  stacks (`dwarf,32768`) and lower the rate to compensate.
- `lbr` gives complete enough stacks on supported Intel hardware with no rebuild.
- `fp,defer` (perf 6.19 and later: absent from the 6.18 manual, present from 6.19) collects the user
  chain when the thread returns to user space.

Inlined functions have no frame. `perf report` shows them from debug information when `--inline`
is on (the default); without `-g` at build time an inlined callee's time is reported under its
caller. This is the most common reason "the profile blames the wrong function".

`[unknown]` frames mean perf could not map an address: a stripped binary, a missing debug file, JIT
code without a map, or a broken chain. Fix symbols first; a profile with large `[unknown]` blocks is
not evidence.

## 7. Precise events: PEBS, IBS, SPE

- The `p` modifier requests precision (perf-list(1)): level 0 arbitrary skid, 1 constant skid,
  2 requested zero skid, 3 zero skid or randomisation against shadowing. `cycles:pp` is the usual
  request; `:P` asks for the highest level available.
- **Intel** implements precise sampling with PEBS; the manual says it supports up to level 2, and
  level 3 for some special cases.
- **AMD**: the core PMU is not precise and Instruction-Based Sampling is. `cycles:p` is forwarded
  to the IBS op PMU; `-e ibs_op//` and `-e ibs_fetch//` use it directly. The manual's general rule
  is that IBS has no user/kernel filter and so needs `CAP_PERFMON` or `CAP_SYS_ADMIN`; the Linux 7.3
  page also shows user-space-only profiles with a software filter (`ibs_op/swfilt=1/u`, up to Zen 5)
  and a hardware one (`ibs_op//u`, Zen 6 onward). It reports data-cache and TLB hit or miss, miss
  latency and the data source for each sampled micro-op (perf-amd-ibs(1)).
- **Arm**: the Statistical Profiling Extension, where the hardware and kernel support it
  (perf-arm-spe(1)).
- Weighted samples (`-W`) and data addresses (`-d`) are what `perf mem` and `perf c2c` build on.

## 8. Reading the result

### `perf report`

```bash
perf report --stdio --no-children --percent-limit 1    # self time, text
perf report --children                                 # default: inclusive time, sorted by it
perf report --sort comm,dso,symbol
perf report --sort symbol,srcline
perf report --hierarchy --sort dso,symbol
perf report --stdio --header | head -40                # what was recorded, how, on which machine
perf report -i run1.data --time 10.0,20.0              # a window of the recording
```

- **Children versus self.** With call chains the default view adds a `Children` column
  (inclusive: the function plus everything it called) and sorts by it. `main` is near 100 % there.
  `--no-children` shows self time: where the instruction pointer actually was. Use inclusive time to
  find the expensive subtree and self time to find the instructions.
- A flat profile with no entry above a few percent is a result: there is no single hot spot, and
  the next step is counting (instructions, misses) or a structural change, not micro-optimising the
  top line.

### `perf annotate`

```bash
perf annotate --stdio -s hot_function          # disassembly with sample percentages
perf annotate --stdio -l -s hot_function       # with matching source lines (slower)
perf annotate -M intel -s hot_function         # Intel syntax
perf annotate --data-type                      # samples by data type and member (needs DWARF)
```

Percentages are per function by default (`--percent-type` changes that). Remember skid: with a
non-precise event the hot line is often the instruction after an expensive load or a mispredicted
branch. Reading the assembly itself:
`.claude/skills/cpp-computer-architecture/references/reading-assembly.md`.

### `perf script`, `perf diff`

- `perf script` prints every sample as text; `-F` selects fields (`-F +pid`, `-F ip,sym,period`).
  It is the input of flame-graph tools and the Firefox Profiler (`references/flame-graphs.md`).
- `perf diff before.data after.data` compares two profiles per symbol (`-c` selects the
  computation, default `delta-abs`). The two runs must do the same amount of work for the deltas
  to mean anything.

### `perf top`

A live view: `perf top -p <pid>`, `-g` for call chains, `-K` to hide kernel symbols. Useful to see
whether a process is burning CPU right now and where; not a record to reason from.

## 9. Probes: uprobes and USDT

`perf probe` defines dynamic events from debug information, with no rebuild:

```bash
perf probe -x ./app --funcs                              # functions available
perf probe -x ./app -L 'Engine::on_order'                # source lines that can be probed
perf probe -x ./app -V 'Engine::on_order'                # variables visible there
perf probe -x ./app --add 'on_order=Engine::on_order qty'     # entry, capture an argument
perf probe -x ./app --add 'on_order_ret=Engine::on_order%return'
perf record -e probe_app:on_order -e probe_app:on_order_ret -p <pid> -- sleep 5
perf probe --del 'probe_app:*'
```

- A uprobe is a breakpoint: each hit traps into the kernel. The cost per hit is far above a
  function call, so a probe on a function called a million times a second changes the program. Use
  probes on rare events, or briefly.
- Member-function and template names must be quoted for the shell; inlined functions can be probed
  only where debug information records them.
- **USDT** (statically defined tracing) probes are markers compiled into the program
  (`DTRACE_PROBE` and related macros from `<sys/sdt.h>`, in the SystemTap SDT development package
  of most distributions; the header was not available on the compile service used here, so no
  example was compiled). Their arguments are recorded in an ELF note. perf must scan the binary
  first: `perf buildid-cache --add ./app`, then `perf list sdt`, then
  `perf probe sdt_<provider>:<name>`. The SystemTap documentation states that each probe
  expands to a single `nop` in the generated code plus an ELF note, and that the remaining cost is
  computing the arguments (`references/ebpf-and-tracing.md`).

## 10. Memory access: `perf mem` and `perf c2c`

Both sample individual loads and stores with their data address, using PEBS load-latency and precise
store events on Intel, IBS on AMD and SPE on Arm64.

```bash
perf mem record ./app
perf mem report --sort=mem,symbol_daddr,dcacheline       # where the data was found, which symbol, which line
perf mem record -t load --ldlat 50 ./app                 # only loads slower than 50 cycles

perf c2c record -g ./app                 # or: perf c2c record -g -p <pid> -- sleep 10
perf c2c report --stdio                  # shared data cache line table
perf c2c report --stdio -N               # with extra NUMA node information
```

- `perf mem` answers "which data misses". The manual warns that on Intel the reported latency is
  the *use* latency, which includes pipeline queueing, not the pure memory latency.
- `perf c2c` (cache to cache) finds contended cache lines. Its key column is **HITM**: a load that
  hit a line held *modified* in another core's cache. The report lists the hottest lines, then for
  each line the offsets accessed, the functions and source lines, the CPUs and the share of stores.
  Two fields written by different threads at different offsets of the same line is false sharing;
  the same offset is true sharing. `--double-cl` groups by pairs of lines for CPUs with an adjacent
  line prefetcher.
- Platform notes from the manual: on Arm64 the default display is peer snooping instead of HITM;
  on AMD it uses IBS and "is not supported on Zen3".
- These are samples: a line that is contended briefly can be missed. Record long enough and under
  the load that shows the problem.
- Fixing false sharing and the padding constant to use:
  `.claude/skills/cpp-lock-free-concurrency/references/false-sharing.md`.

## 11. Scheduler, locks, system calls

### `perf sched`

```bash
perf sched record -- sleep 10            # system-wide scheduler tracepoints (privileged, high volume)
perf sched latency --sort max            # per task: runtime, count, average and maximum delay
perf sched timehist -w                   # every switch: wait time, scheduling delay, run time; -w adds wake-ups
perf sched timehist -s                   # summary only
perf sched map                           # which task ran on which CPU, as a text map
```

"Scheduling delay" is the time a task was runnable and not running: for a latency-critical thread
that is supposed to own its core this must be near zero, and `timehist` shows what ran instead.
Recording every switch on a busy machine produces a lot of data; keep the window short.

### `perf lock`

`perf lock contention -a -b -- sleep 10` (BPF, privileged) reports contention on **kernel** locks:
its type filter lists spinlocks, rwlocks, rwsems, mutexes and rt-mutexes of the kernel. It does not
see a `std::mutex`. A contended user-space mutex appears to the kernel as `futex` system calls and
as the thread going off-CPU: measure it with `perf trace -s -e futex`, with off-CPU stacks
(`perf record --off-cpu`, or `offcputime` in `references/ebpf-and-tracing.md`), or with the
lock-instrumenting tools in `references/profilers-and-instrumentation.md`. Kernel lock contention is
still relevant: `mmap_lock` contention from page faults and `mmap`/`munmap` in a multithreaded
allocator shows up here.

### `perf trace`

An strace-like view built on tracepoints and the perf ring buffer instead of `ptrace`:

```bash
perf trace -s -p <pid> -- sleep 10                 # per-thread summary: count, min, avg, max per system call
perf trace -e futex,epoll_wait --duration 1 -p <pid>      # only these calls, only those longer than 1 ms
perf trace -F all --no-syscalls -p <pid>           # page faults, minor and major
perf trace --call-graph dwarf -e mmap,munmap,brk ./app    # who asks the kernel for memory
```

The summary is the fastest check of the rule "no system calls in steady state on the hot thread":
that thread's table should be empty or contain only the calls the design allows.

## 12. JIT code and other symbol problems

- **JIT-compiled code** has no ELF file. perf supports two interfaces: a text map
  `/tmp/perf-<pid>.map` with lines `START SIZE symbolname` (hex, no `0x`), written by the runtime;
  and the jitdump format, post-processed with `perf inject --jit -i perf.data -o perf.jit.data`,
  which also allows annotation.
- **Containers and namespaces**: perf resolves binaries through the target's mount namespace when
  it can; if symbols are missing, copy the binaries or use `perf archive`.
- **Kernel symbols** show as hex when `kptr_restrict` hides them from you.
- **Short-lived processes** started by the workload are followed by default (`perf stat` and
  `perf record` inherit to children; `--no-inherit` turns that off).

## 13. Common mistakes

| Mistake | What goes wrong | Do instead |
|---|---|---|
| reading a profile of an `-O0` or instrumented build | it describes another program | profile the release build with `-g` |
| `perf record -g` on a binary built without frame pointers | truncated, misattributed stacks that look plausible | `-fno-omit-frame-pointer`, or `--call-graph dwarf` / `lbr` |
| reading the `Children` column as self time | `main` and the event loop look "hot" | `--no-children` for self time |
| trusting the exact hot instruction of a non-precise sample | skid: it is often the next instruction | `:pp`, and read around it |
| asking for 20 events in one `perf stat` | heavy multiplexing, scaled estimates | groups of a few events, several runs |
| comparing IPC between different code | a ratio with a different denominator | compare time, instructions and misses for the same work |
| `perf lock` to find a hot `std::mutex` | it reports kernel locks | futex tracing, off-CPU stacks |
| a CPU profile of a thread that is mostly waiting | the waiting is invisible | check `task-clock` first, then off-CPU analysis |
| profiling with `-a` on a shared host and attributing all samples to the service | other tenants are in the profile | `-p`, or `--sort comm,dso` first |
| a uprobe on a hot function left in place | every call traps | remove probes after use; prefer sampling |

## Sources

- perf manual sources, Linux kernel tree `tools/perf/Documentation/`: perf-stat, perf-record,
  perf-report, perf-annotate, perf-script, perf-diff, perf-top, perf-list, perf-probe,
  perf-buildid-cache, perf-archive, perf-mem, perf-c2c, perf-lock, perf-sched, perf-trace,
  perf-inject, perf-amd-ibs, topdown.txt, jit-interface.txt, jitdump-specification.txt:
  https://github.com/torvalds/linux/tree/master/tools/perf/Documentation ; re-read at tag v7.3 on
  2026-11-30 for perf-record (`lbr`, `fp,defer`, also at v6.18 and v6.19), perf-amd-ibs, perf-c2c,
  perf-stat
- `tools/perf/builtin-record.c` (default frequency)
- Kernel administration guide: `Documentation/admin-guide/sysctl/kernel.rst`
  (`perf_event_paranoid`, `perf_event_max_sample_rate`, `perf_cpu_time_max_percent`,
  `perf_event_mlock_kb`, `perf_event_max_stack`, `kptr_restrict`) and
  `Documentation/admin-guide/perf-security.rst`: https://docs.kernel.org/admin-guide/
- perf_event_open(2): https://man7.org/linux/man-pages/man2/perf_event_open.2.html
- pmu-tools README (toplev, ocperf): https://github.com/andikleen/pmu-tools
- SystemTap wiki, UserSpaceProbeImplementation (SDT probes): https://sourceware.org/systemtap/wiki/UserSpaceProbeImplementation
- Kernel sources for two literal strings: `kernel/events/core.c` (the throttling message),
  `tools/perf/util/stat-display.c` (`<not supported>`, `<not counted>`)
