# eBPF tools, LTTng, DTrace, strace and ltrace

Tracing tools for an engineer who works in user space and needs to see what the kernel does on the
program's behalf: scheduling delay, blocking, system calls, page faults, I/O and network events.
Checked on 2026-11-27 against the bpftrace documentation (version 0.27.1), the bcc manual pages
(version 0.37.0), the LTTng documentation, the strace and ltrace manuals and the kernel
documentation. **No command in this file was executed for this skill**; every option and every piece
of bpftrace syntax was checked against the documentation named at the end.

## 1. What eBPF tracing is and what it costs

An eBPF program is a small verified program that the kernel runs when an event fires: a tracepoint,
a kernel or user function probe, a timer, a hardware counter overflow. It aggregates in the kernel
(counts, histograms, stacks in maps) and user space reads the result. Compared with dumping every
event to user space, only the summary crosses the boundary; that is why these tools are usable on a
production machine for a short window.

It is not free:

- **Cost is per event.** A tracepoint that fires a hundred times a second costs nothing measurable;
  one that fires on every scheduler switch or every `malloc` runs millions of times a second. The
  bcc manual pages say this for each tool: `runqlat` and `offcputime` warn that scheduler events
  are frequent and the overhead can become significant; `funclatency` warns to test before use.
- **A uprobe is a trap into the kernel** on every hit. Do not attach one to a function on a hot
  path and expect the latency distribution to stay the same.
- **A uretprobe rewrites the return address** on the stack on entry. The bpftrace documentation
  warns that this breaks runtimes that inspect their own stacks.
- **User stacks are walked with frame pointers.** A binary built without them gives truncated or
  wrong stacks from `ustack`, bcc `profile` and `offcputime`. bpftrace 0.27 has `dw_ustack` for
  DWARF unwinding, marked unstable and x86-64 only.
- **Measure the tool**: run the workload's own latency check with the tool attached before using
  it during business hours.

### Privileges

- The bcc manual pages state for each tool: "Since this uses BPF, only the root user can use this
  tool." bpftrace is normally run as root as well.
- The capabilities behind that (capabilities(7)): `CAP_BPF` (Linux 5.8) for privileged BPF
  operations, `CAP_PERFMON` (Linux 5.8) for performance monitoring including "various BPF
  operations that have performance implications"; before 5.8 both were part of `CAP_SYS_ADMIN`.
- `kernel.unprivileged_bpf_disabled` (kernel sysctl documentation): when it is 1 or 2, `bpf()`
  without `CAP_SYS_ADMIN` or `CAP_BPF` fails with `EPERM`.
- Tracing can read kernel and other processes' memory, and a few facilities can change behaviour
  (bpftrace's `--unsafe` mode, `perf lock --inject-delay`). On any machine that is not your own
  workstation, running these tools is the administrator's decision. Describe the command and what
  it shows; the user runs it.
- In containers the calls are usually blocked by seccomp and missing capabilities; trace from the
  host, filtering by PID or cgroup.

## 2. bcc tools

bcc (BPF Compiler Collection, iovisor; 0.37.0 of 2026-07-02) ships ready-made tools. Distributions
install them under different names (`runqlat`, `runqlat-bpfcc`, or in `/usr/share/bcc/tools/`). The
repository also carries `libbpf-tools`, compiled versions of many of the same tools that do not need
a compiler on the target.

| Tool | Question it answers | Synopsis (from its manual page) |
|---|---|---|
| `runqlat` | how long do tasks wait for a CPU after becoming runnable | `runqlat [-h] [-T] [-m] [-P] [--pidnss] [-L] [-p PID] [interval] [count]` |
| `offcputime` | which stacks block, and for how long in total | `offcputime [-h] [-p PID \| -t TID \| -u \| -k] [-U \| -K] [-d] [-f] [--stack-storage-size N] [-m MIN_BLOCK_TIME] [-M MAX_BLOCK_TIME] [--state STATE] [duration]` |
| `funclatency` | the latency distribution of one function, kernel or user | `funclatency [-h] [-p PID] [-i INTERVAL] [-d DURATION] [-T] [-u] [-m] [-F] [-r] [-v] pattern` |
| `biolatency` | block device I/O latency distribution | `biolatency [-h] [-F] [-T] [-Q] [-m] [-D] [-e] [-j] [-d DISK] [interval [count]]` |
| `tcpretrans` | which connections retransmit | `tcpretrans [-h] [-s] [-l] [-c] [-4 \| -6]` |
| `profile` | CPU profile by sampling stacks (49 Hz by default) | `profile [-adfhA] [-p PID \| -L TID] [-U \| -K] [-F FREQUENCY \| -c COUNT] [--stack-storage-size COUNT] [-C CPU] [duration]` |

### `runqlat`: scheduling delay

```bash
runqlat -p <pid> 1 10        # one histogram per second, ten times, for one process
runqlat -L -p <pid> 10 1     # one histogram per thread over ten seconds
runqlat -mT 1                # milliseconds, with timestamps, whole system
```

It measures the time from a task being enqueued (woken) to running, and the time a task that was
involuntarily switched out waits to run again. Output is a power-of-two histogram in microseconds.
For a latency-critical thread on an isolated core the whole distribution should be in the lowest
buckets; a second mode at hundreds of microseconds or milliseconds means the thread shares its core
or is woken on a core that was in a deep idle state. `perf sched timehist` then shows what ran in its
place.

### `offcputime`: where threads block

```bash
offcputime -p <pid> 10                    # ten seconds, kernel and user stacks, one process
offcputime -df -p <pid> 30 > out.stacks   # folded with a delimiter, for an off-CPU flame graph
offcputime -U -t <tid> 10                 # user stacks only, one thread
offcputime -m 1000 -p <pid> 10            # only blocks of at least 1000 microseconds
```

It records the stack at every switch-out and sums the time until the thread runs again, per stack.
The manual page notes that it only counts off-CPU periods that both began and ended while tracing,
that it needs Linux 4.6 or later, and that raising the minimum block time lowers overhead. Reading
and rendering the output: `references/flame-graphs.md`, section 4.

### `funclatency`: one function's distribution

```bash
funclatency -u -p <pid> 'c:pthread_mutex_lock'     # libc function, this process, microseconds
funclatency -m -i 5 -d 30 vfs_fsync                # kernel function, every 5 s for 30 s
```

The pattern is a kernel function, or `library:function` for user space (the manual's example is
`c:read` for libc); for a function of your own binary check `funclatency -h` on the target for the
accepted path form, and expect to give the mangled symbol for C++. Limits from the manual page: nested or recursive calls overwrite the entry timestamp
and give dubious output (`-l` exists to set the nesting level); the time includes time blocked; and
it traces every call, so on a function called at a high rate it is the wrong tool. Use `funccount`
first to see the rate, as the manual suggests.

### `biolatency` and `tcpretrans`

- `biolatency -D 1 10`: a histogram per disk each second. The default measures from issue to the
  device until completion; `-Q` includes time queued in the kernel. A log writer blocked in
  `fsync` shows up here as a second mode. The manual puts the overhead as negligible below about
  10 000 I/O operations per second and says to test above that.
- `tcpretrans`: one line per retransmitted segment with addresses, ports and TCP state; `-c` counts
  per flow; `-l` includes tail loss probes. It traces only the retransmit functions, so its cost is
  proportional to the retransmit rate, which should be near zero. A retransmitted segment is sent
  only after the sender has detected the loss, which takes at least a round trip and far longer when
  the retransmission timer has to expire: on a market-data or order connection that is a tail-latency
  event, and this tool tells you which connection. More in
  `.claude/skills/cpp-low-latency-networking/SKILL.md`.

### `profile`

`profile -F 99 -f -p <pid> 30 > out.folded` gives folded stacks directly (counted in the kernel, so
there is no `perf.data` to post-process). 49 Hz is the default "to avoid lock-step sampling".

## 3. bpftrace

bpftrace (0.27.1, 2026-10-24) is a small language for one-off questions. A program is a list of
`probe /filter/ { action }` clauses. Things that changed and that old examples get wrong:

- **Fields of `args` use a dot**: `args.filename`, not `args->filename`.
- **`delete` takes the map and the key**: `delete(@start, tid)`. The form `delete(@start[tid])` is
  deprecated. It returns false when the deletion fails (the key is absent). bpftrace 0.27.1 (the
  latest release, 2026-10-24) warns when that result is discarded and the deletion fails; the
  development branch's documentation warns at compile time whenever the result is unused. Writing
  `_ = delete(...)` (the discard expression, documented in 0.27.1) is silent in both.
- **Special probes are lower case**: `begin` and `end`.
- `nsecs` is a nanosecond timestamp; `hist(n)` is a power-of-two histogram, `lhist(n, min, max,
  step)` a linear one; `count()`, `sum(n)`, `avg(n)`, `min(n)`, `max(n)`, `stats(n)` aggregate.
- `$1`, `$2` are positional parameters given after the program text.
- `kstack` and `ustack` return stacks; `comm`, `pid`, `tid`, `cpu` identify the context.
- Maps are printed when the program exits (Ctrl-C).

One-liners, each checked against the language and standard-library documentation of 0.27:

```bash
# Which system calls does the process make, and how often (pass the PID as $1)
bpftrace -e 'tracepoint:raw_syscalls:sys_enter /pid == $1/ { @[args.id] = count(); }' <pid>

# Time spent in futex waits per thread, as a histogram in nanoseconds
bpftrace -e '
tracepoint:syscalls:sys_enter_futex /pid == $1/ { @start[tid] = nsecs; }
tracepoint:syscalls:sys_exit_futex /has_key(@start, tid)/ {
  @futex_ns[tid] = hist(nsecs - @start[tid]);
  _ = delete(@start, tid);
}' <pid>

# User stacks that cause page faults (sampled: one in ten)
bpftrace -e 'software:page-faults:10 /pid == $1/ { @[ustack] = count(); }' <pid>

# Sizes requested from malloc by one process
bpftrace -e 'uprobe:libc:malloc /pid == $1/ { @bytes = hist(arg0); }' <pid>

# Who calls malloc on a path that must not allocate (stacks need frame pointers)
bpftrace -e 'uprobe:libc:malloc /tid == $1/ { @[ustack] = count(); }' <tid>

# Latency of one function of the binary, in nanoseconds
bpftrace -e '
uprobe:/path/to/app:handle_request { @start[tid] = nsecs; }
uretprobe:/path/to/app:handle_request /has_key(@start, tid)/ {
  @ns = hist(nsecs - @start[tid]);
  _ = delete(@start, tid);
}'

# On-CPU user stacks of one process at 99 Hz
bpftrace -e 'profile:hz:99 /pid == $1/ { @[ustack] = count(); }' <pid>

# Off-CPU: kernel stacks at each switch-out of one process
bpftrace -e 'tracepoint:sched:sched_switch /pid == $1/ { @[kstack] = count(); }' <pid>

# A USDT probe in the application: print its two arguments
bpftrace -e 'usdt:/path/to/app:myprovider:order_done { printf("%d %d\n", arg0, arg1); }'

# List what can be probed
bpftrace -l 'tracepoint:sched:*'
bpftrace -lv 'tracepoint:syscalls:sys_enter_futex'      # with argument names
bpftrace -l 'uprobe:/path/to/app:*'
```

Notes that matter for C++:

- **Names.** A uprobe needs the symbol name. For C++ either give the mangled name (find it with
  `nm`), or use the documented `cpp` qualifier with the demangled name:
  `uprobe:/path/to/app:cpp:"MyApp::Server::handle_request"`. The documentation shows that form for
  `uprobe`; verify on the target that your version accepts it for `uretprobe` too.
- **Arguments.** `arg0`, `arg1` are the raw register arguments. For a non-static member function
  `arg0` is `this`; for a function returning a large object by value the hidden return pointer
  comes first. The documentation says the same: "the only way to know is to experiment". With DWARF
  in the binary, `bpftrace -lv 'uprobe:...'` lists named arguments available through `args`.
- **Inlined functions cannot be probed** by symbol: there is no entry point. `uprobe:binary@file:line`
  attaches to a source location when debug information is present.
- **Libraries**: `uprobe:libc:malloc` resolves the library through the loader cache. A program
  linked against another allocator does not call libc's `malloc`: probe that allocator's symbol in
  the right library or in the binary itself.
- **The system-call tracepoint for all calls** is `raw_syscalls:sys_enter` with the number in
  `args.id`; per-call tracepoints are `syscalls:sys_enter_<name>`.

### USDT probes in your own code

A statically defined probe marks a point of interest with named, typed arguments, and stays in the
release binary. From the SystemTap documentation: each probe expands to a single `nop` in the
generated code and a non-allocated ELF note describing the location and arguments; the remaining cost
is computing the arguments, avoided by passing values that are already live. Tools enable a probe by
replacing the `nop` with a trap, so an enabled probe costs what a uprobe costs.

```cpp
// Not compiled here: <sys/sdt.h> (SystemTap SDT) is not installed on the compile service used.
#include <sys/sdt.h>

void on_order_done(long order_id, long latency_ns)
{
    DTRACE_PROBE2(myprovider, order_done, order_id, latency_ns);
}
```

bpftrace attaches with `usdt:/path/to/app:myprovider:order_done`; its documentation covers probes
guarded by a semaphore, which are for arguments that are expensive to compute. perf's route is in
`references/linux-perf.md`, section 9.

Use USDT probes for events you will want to see in production without a rebuild (order accepted,
queue full, reconnect, slow path taken), not on every iteration of the hottest loop: disabled they
are nearly free, enabled they trap.

## 4. Writing your own BPF tools

bcc tools written in Python compile their BPF program on the target at start-up, which needs
compiler packages and kernel headers there. The current approach is libbpf with CO-RE (compile once,
run everywhere): the program is compiled ahead of time and relocated against the running kernel's
BTF type information. libbpf is at 1.8.0 (2026-10-05). Writing and loading kernel-side BPF
programs, with a compiled libbpf loader, is in
`.claude/skills/cpp-os-kernel-tuning/references/kernel-side-programming.md`.

## 5. LTTng

LTTng (Linux Trace Toolkit: next generation) is a tracer for the kernel (`lttng-modules`, out-of-tree
kernel modules) and for user space (`lttng-ust`), controlled by `lttng-tools` (2.16.0 was released
on 2026-08-27; 2.15.2 and 2.14.3 followed on 2026-09-08). Events are written to ring buffers and the
resulting trace is read afterwards with a viewer such as Babeltrace or Trace Compass. Its strength is a *time-correlated record
of every event* from kernel and application together, which is what a sampling profile cannot give.

- **User-space tracing (UST)**: define tracepoints with the `LTTNG_UST_TRACEPOINT_EVENT` macros in
  a provider header, call `lttng_ust_tracepoint(provider, name, args...)` in the code, link against
  `liblttng-ust`. Events are written to ring buffers held in shared memory.
- **Sessions** (command names from the LTTng documentation; not executed here):

  ```bash
  lttng create my-session
  lttng enable-event --userspace 'my_app:*'
  lttng enable-event --kernel sched_switch,sched_wakeup
  lttng start
  # ... run the workload ...
  lttng destroy
  ```

- **Privileges**: kernel tracing needs root or membership of the `tracing` group, whose members
  may use the kernel tracer through the root session daemon. User-space tracing of your own
  processes does not.
- **Ready-made helpers**: preloadable libraries such as `liblttng-ust-libc-wrapper` (malloc and
  free events), `liblttng-ust-pthread-wrapper` (mutex events), `liblttng-ust-cyg-profile` (function
  entry and exit for code built with `-finstrument-functions`), `liblttng-ust-dl`.
- **Trade-off**: more set-up than perf or bpftrace, kernel modules to install for kernel events, and
  a trace to analyse afterwards. Choose it when you need the exact interleaving of application
  events with scheduling and interrupts over a long period. The details of its buffering modes
  (discard or overwrite when a buffer is full) are in its documentation and were not examined for
  this skill.

## 6. DTrace

DTrace is the dynamic tracer that introduced this style of tool. Its home page describes it as
included by default with Solaris, Mac OS X and FreeBSD. On Linux, Oracle maintains a port whose
README calls it "the official Linux port of the DTrace tracing tool" (repository github.com/oracle/dtrace,
formerly `dtrace-utils`; the old address redirects there). On Linux hosts bpftrace and bcc cover the same
ground and are what distributions ship; DTrace matters when the target is FreeBSD or macOS, or when
existing D scripts must be reused. On macOS, system integrity protection restricts what DTrace may
attach to (not verified here; check Apple's documentation). The FlameGraph repository has
`stackcollapse.pl` for DTrace stack output.

## 7. `strace` and `ltrace`

`strace` (7.3, 2026-10-22) shows system calls and signals of a process. It is the quickest way to
answer "which system calls does this make" and the worst way to answer anything about timing: its
manual says plainly that a traced process runs more slowly than a non-traced one. It is built on
`ptrace`, so the traced thread stops twice per system call and the tracer is scheduled each time.
Latency measured under `strace` is the latency of `strace`.

```bash
strace -f -c -p <pid>                       # counts and time per system call, all threads; Ctrl-C to print
strace -f -c -e trace=%memory ./app         # only memory-mapping calls
strace -f -e trace=%network -p <pid>        # only network calls
strace -f -T -tt -e trace=futex -p <pid>    # each call with wall-clock time and time spent in it
strace -f -k -e trace=mmap,munmap,brk ./app # with a stack trace per call (if built with unwinding support)
strace -f -y -e trace=read,write -p <pid>   # show the path behind each file descriptor
strace -f -c --seccomp-bpf ./app            # stop only on the traced calls where the kernel supports it
```

- `-c` gives totals; `-w` makes the summary use wall-clock time between entry and exit instead of
  system time.
- `--seccomp-bpf` asks the kernel to stop the process only for the traced system calls. Per the
  manual it has no effect without `-f`, does not apply to processes attached with `-p`, and falls
  back to stopping on every call if the filter cannot be installed.
- `-e inject=` can make chosen calls fail or be delayed: a way to test error paths, on a test
  system.
- For a running latency-sensitive process prefer `perf trace -s` or a bpftrace tracepoint count
  (sections above): both avoid `ptrace`.

Uses on a hot-path investigation: prove the steady state makes no system calls
(`strace -f -c` over a quiet interval on a test instance must be empty for the hot thread), find the
`mmap`/`brk` behind an allocation, find an unexpected `clock_gettime` that is not going through the
vDSO, find a `write` to a log file from the wrong thread.

`ltrace` shows calls into shared libraries, also through `ptrace` and breakpoints; its manual lists
the same class of problems as strace and says it works only on Linux and on some architectures. It
does not see calls that were inlined, resolved inside the same object, or made into a statically
linked library. Library calls are usually far more frequent than system calls, so expect the
slowdown to be worse than with strace: measure before drawing any timing conclusion. For counting library calls on a real workload use a uprobe-based count
(`funccount`, or bpftrace with `count()`), and for allocations the tools in
`references/profilers-and-instrumentation.md`.

## 8. Choosing

| Question | First tool |
|---|---|
| does the hot thread make system calls, which, how often | `perf trace -s`; `strace -c` on a test instance |
| is the thread delayed by the scheduler | `runqlat -p`, `perf sched timehist` |
| what does it block on | `offcputime -p`, `perf record --off-cpu` |
| how long does this one function take, as a distribution | instrument it in the program (`references/latency-measurement.md`); `funclatency` for a rare function you cannot rebuild |
| who allocates on this path | `bpftrace` uprobe on the allocator with `ustack`; heaptrack |
| where do page faults come from | `perf record -e page-faults -g`; bpftrace `software:page-faults` |
| is disk I/O slow | `biolatency` |
| does a connection retransmit | `tcpretrans` |
| exact ordering of application and kernel events over minutes | LTTng |
| events in production without a rebuild | USDT probes, enabled on demand |

## Sources

- bpftrace: `docs/language.md`, `docs/stdlib.md`, `docs/tutorial_one_liners.md`, `man/adoc/bpftrace.adoc`,
  CHANGELOG, at the master branch on 2026-11-27: https://github.com/bpftrace/bpftrace
- bcc: `man/man8/runqlat.8`, `offcputime.8`, `funclatency.8`, `biolatency.8`, `tcpretrans.8`,
  `profile.8`, README: https://github.com/iovisor/bcc
- libbpf releases: https://github.com/libbpf/libbpf
- capabilities(7): https://man7.org/linux/man-pages/man7/capabilities.7.html ; kernel sysctl
  documentation (`unprivileged_bpf_disabled`): https://docs.kernel.org/admin-guide/sysctl/kernel.html
- SystemTap wiki, UserSpaceProbeImplementation: https://sourceware.org/systemtap/wiki/UserSpaceProbeImplementation
- LTTng documentation: https://lttng.org/docs/ ; releases: https://github.com/lttng/lttng-tools
- DTrace: https://dtrace.org/about/ ; https://github.com/oracle/dtrace (README, read 2026-11-30)
- strace(1) and its repository: https://github.com/strace/strace ; ltrace(1):
  https://man7.org/linux/man-pages/man1/ltrace.1.html
- Off-CPU analysis: https://www.brendangregg.com/offcpuanalysis.html
- RFC 8985, "The RACK-TLP Loss Detection Algorithm for TCP" (loss recovery that avoids waiting for the
  retransmission timeout): https://www.rfc-editor.org/rfc/rfc8985
