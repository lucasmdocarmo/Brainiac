# GDB in depth, and rr record and replay

The GDB commands that matter for C++ programs with threads and optimisation, with the exact
behaviour from the manual of GDB 18.1 (current on 2026-11-27), and `rr` 5.10.0 with its
requirements. LLDB equivalents are in `lldb-windbg-visual-studio.md`; core files and debug
information in `core-dumps-and-debug-info.md`. The GDB and rr sessions here were **not executed**:
no debugger is available where this file was written. Every command and option was checked against
the manual or the tool's source named at the end. The C++ program in section 6 was compiled and run.

A debugger stops the process. Attaching to a process that serves production traffic stops that
traffic for as long as it is stopped, and `gdb -p`, `gcore` and `rr` are decisions for the person
who owns the process.

## 1. Build for the debugger

| Goal | Flags (GCC, Clang) | What you get |
|---|---|---|
| Edit, compile, debug cycle | `-Og -g` (GCC), `-O0 -g` or `-Og -g` (Clang) | GCC's manual names `-Og` "the optimization level of choice for the standard edit-compile-debug cycle"; unlike `-O0` it enables variable tracking. Clang 23.1's manual page: `-Og` runs the same optimisations as `-O1` and also sets `-fextend-variable-liveness`, which keeps user variables live longer so the debugger can show them |
| Release binary that can be debugged post mortem | the release flags plus `-g`, with the debug information split off (`core-dumps-and-debug-info.md`) | the same optimised code plus debug information: `-g` is meant not to change the generated code (GCC has `-fcompare-debug` to test exactly that) |
| Macros visible in the debugger | `-g3` or `-ggdb3` | level 3 adds macro definitions (`info macro NAME`, `macro expand EXPR`) |
| Stacks that unwind fast and everywhere | `-fno-omit-frame-pointer` | profilers and sanitizers use the frame pointer; GDB itself unwinds from call frame information and does not need it |

- `-g` is level 2. `-ggdb` asks for the most expressive format with GDB extensions; on Linux both
  produce DWARF, version 5 by default in GCC 16.
- Never compare a `-O0` build with the release build to locate a release-only bug: it is a
  different program. Debug the release build with its debug information.

## 2. Starting, attaching, automating

```bash
# not executed here; options from the GDB 18 manual ("Invoking GDB", "Mode Options")
gdb --args ./app --config prod.toml          # arguments after --args belong to the program
gdb -p 12345                                 # attach to a running process
gdb ./app core.12345                         # post mortem
gdb -q -batch -ex 'thread apply all bt' -p 12345 > stacks.txt   # snapshot and detach
gdb -nx ./app                                # read no init file at all
```

- `start` runs to `main`; `starti` stops at the first instruction of the process, before any
  static initialiser has run, which is what an initialisation-order problem needs.
- `run` uses a shell to expand arguments. GDB disables address space randomisation for programs
  it starts (`set disable-randomization on` is the default), so addresses repeat between runs;
  a bug that depends on layout may need `set disable-randomization off`.
- Attaching needs permission. With the Yama security module, `/proc/sys/kernel/yama/ptrace_scope`
  0 allows attaching to any process of the same user, 1 (a common distribution default) only to
  descendants or to processes that named the debugger with `prctl(PR_SET_PTRACER, ...)`, 2 requires
  `CAP_SYS_PTRACE`, 3 disables attaching. Changing it is an administrator's action; starting the
  program under GDB, or running GDB with the needed capability, are the alternatives.
- `set logging enabled on` copies the session to `gdb.txt` (`set logging file` names it).

### Init files are code

GDB executes commands from a system init file, from the user's init file, and from `.gdbinit` in
the current directory. Object files can also bring scripts: `objfile-gdb.py` (or `.gdb`, `.scm`)
next to the binary, and a `.debug_gdb_scripts` section. Python in those files runs with the user's
privileges.

- GDB loads the current-directory `.gdbinit` and auto-load scripts only from directories on
  `auto-load safe-path`, which by default is `$debugdir:$datadir/auto-load`. Otherwise it prints
  "auto-loading has been declined".
- Do not widen that with `set auto-load safe-path /` or `add-auto-load-safe-path` for a directory
  you did not write. A freshly cloned repository or an unpacked crash bundle is untrusted input.
- For a core or binary of unknown origin: `gdb -nx -iex 'set auto-load off'`.
- A core file and its executable are also untrusted input to the tools that parse them.

## 3. Stopping where it matters

### Breakpoints

```gdb
break order_book.cpp:412 if qty > 1000000        # condition evaluated in the process's context
break OrderBook::add                             # every overload, in any namespace or class that matches
break -qualified parse                           # only the function with exactly this qualified name
tbreak main                                      # deleted after the first hit
rbreak ^risk::check_                             # all functions matching a regular expression
break feed.cpp:88 thread 3                       # only when thread 3 gets there
ignore 2 999                                     # skip the next 999 hits of breakpoint 2
condition 2 side == Side::Buy                    # change the condition later
commands 2
  silent
  printf "px=%ld qty=%ld\n", price, qty
  continue
end
dprintf feed.cpp:88,"seq=%lu gap=%d\n", seq, gap # printf without editing the source
save breakpoints bp.gdb                          # reload with: source bp.gdb
```

- A conditional breakpoint stops the process on every pass to evaluate the condition; on a hot
  line that changes timing by orders of magnitude and can make a race disappear. `dprintf` has the
  same cost. Prefer a watchpoint, a catchpoint, or `rr`.
- A breakpoint on a line of an inlined function is set at every inlined copy.
- `set breakpoint pending on` lets a breakpoint wait for a shared library that is not loaded yet.

### Watchpoints

```gdb
watch -l book->levels[3].qty        # watch the memory location, not the expression's scope
rwatch -l config.max_position       # stop on read
awatch -l state                     # stop on read or write
watch -l total thread 4             # only when thread 4 changes it (hardware watchpoints only)
```

- A hardware watchpoint uses a debug register: it does not slow the program and reports at the
  instruction that wrote. The processor has few of them and each covers a few bytes; GDB reports
  "Could not insert watchpoint" at resume when too many are set.
- A software watchpoint single-steps the program ("hundreds of times slower" in the manual's
  words) and, in a multi-threaded program, sees only the current thread. If `watch` answers
  "Watchpoint" instead of "Hardware watchpoint", narrow the expression.
- Without `-l`, a watchpoint on a local is deleted when its frame ends.
- `watch -l` on the corrupted address, then `reverse-continue` under `rr`, goes straight to the
  write that corrupted it. That is the fastest known way to find a memory corruption that can be
  reproduced once (section 7).

### Catchpoints

```gdb
catch throw                 # stop when any C++ exception is thrown
catch throw std::out_of_range   # only exceptions whose type matches the regular expression
catch catch                 # stop where an exception is caught
catch rethrow
catch syscall mmap munmap brk   # stop at entry to and return from these system calls
catch syscall group:network
catch signal SIGPIPE
catch fork
catch exec
catch load libstrategy      # when a shared library whose name matches is loaded
```

- `catch throw` stops in the unwinder's allocation path: use `up` to reach the `throw` expression.
  `$_exception` holds the exception object at an exception catchpoint.
- `catch syscall` with a list is how to prove that a hot thread enters the kernel and from where:
  `catch syscall`, then `thread apply 7 bt` at each stop. (Counting is cheaper with `strace -c` or
  `perf trace`.)

### Signals

`info signals` shows how GDB treats each signal; `handle SIGUSR1 nostop noprint pass` changes it.
After a stop on a signal, `p $_siginfo` shows the `siginfo_t`: `p $_siginfo._sifields._sigfault.si_addr`
is the faulting address of a `SIGSEGV`. `$_exitcode` and `$_exitsignal` are set when the program
ends.

## 4. Looking

```gdb
bt                          # backtrace; `bt -full` adds locals, `bt 20` limits depth
frame 3                     # select a frame; up / down move
info frame                  # where the frame's saved registers and CFA are
info locals / info args
p *order                    # print; p -pretty -- *order formats one command
p/x flags                   # hex; /t binary, /d decimal, /c char, /a address with symbol
p levels[0]@8               # eight consecutive elements starting at levels[0]
p *vec._M_impl._M_start@vec.size()   # raw libstdc++ vector contents when printers are missing
p/r book                    # raw: bypass pretty-printers
ptype /o struct Order       # layout with offsets, sizes and holes
info vtbl instrument        # virtual tables of the object's dynamic type
set print object on         # show the dynamic type behind a base pointer
x/16gx $rsp                 # examine memory: 16 eight-byte words in hex
x/8i $pc                    # disassemble from the program counter
info symbol 0x55555555a3c0  # which symbol an address belongs to
info line *0x55555555a3c0   # which source line
info sharedlibrary          # loaded libraries and whether their symbols were read
info proc mappings          # the address space
```

- `finish` runs to the caller and prints the returned value; `until` and `advance LOCATION` run
  forward without a breakpoint; `return` pops the frame without running the rest (the program
  state is then yours to answer for).
- `call f(x)` and expressions that call functions run code in the stopped process. In a process
  that crashed while holding the allocator's lock, a call that allocates deadlocks the session.
  In a core file there is no process: function calls are impossible, and that includes
  pretty-printers written to call member functions.
- `skip -gfile /usr/include/c++/*` and `skip -rfunction ^std::` make `step` pass over library
  code. `set step-mode on` stops in functions without line information instead of stepping over.
- `tui enable`, then `layout src`, `layout asm`, `layout split`, `layout regs` give a full-screen
  view.

### Pretty-printers

libstdc++ ships Python printers for its containers; they are found through the auto-load
mechanism when the library's `-gdb.py` file is on the safe path (`info pretty-printer` lists what
is registered). For your own types, a printer is a class with `to_string` and optionally
`children` and `display_hint`, registered through `gdb.printing`:

```python
# price_printers.py -- not executed here; API as in the GDB 18 manual, "Writing a Pretty-Printer"
import gdb
import gdb.printing


class PricePrinter(gdb.ValuePrinter):
    """Print a fixed-point Price as a decimal number."""

    def __init__(self, val):
        self.__val = val

    def to_string(self):
        ticks = int(self.__val["ticks_"])
        return "%d.%04d" % (ticks // 10000, ticks % 10000)


class LevelsPrinter(gdb.ValuePrinter):
    """Print a FixedLevels container as an array of its used elements."""

    def __init__(self, val):
        self.__val = val

    def to_string(self):
        return "FixedLevels of %d" % int(self.__val["size_"])

    def children(self):
        data = self.__val["data_"]
        for i in range(int(self.__val["size_"])):
            yield "[%d]" % i, data[i]

    def display_hint(self):
        return "array"


def build_pretty_printer():
    pp = gdb.printing.RegexpCollectionPrettyPrinter("pricing")
    pp.add_printer("Price", "^pricing::Price$", PricePrinter)
    pp.add_printer("FixedLevels", "^pricing::FixedLevels<.*>$", LevelsPrinter)
    return pp


gdb.printing.register_pretty_printer(gdb.current_objfile(), build_pretty_printer())
```

Rules for printers that survive real use: read members, never call functions of the process (so
the printer works on a core file); compute `children` lazily; do not trust the value (a printer
runs on corrupted objects, so bound every loop by a sane maximum); load it with `source
price_printers.py` or install it as `<objfile>-gdb.py` in a directory that is already trusted.

## 5. Threads

```gdb
info threads                         # id, target id (LWP), name, current frame of every thread
thread 7                             # select
thread name md-feed                  # name it for this session
thread apply all bt                  # every stack
thread apply all -q -s bt 5          # -q: no thread header; -s: skip threads where the command fails
thread apply 3 5-7 p errno
taas p $_thread                      # alias: thread apply all -s
tfaas p $sp                          # every frame of every thread
thread find md-                      # threads whose name or target id matches
```

**All-stop mode** (the default): when any thread stops, GDB stops all of them; when you resume, all
run, and a `step` in one thread lets the others run freely. `set scheduler-locking` controls the
others:

| Mode | Meaning |
|---|---|
| `off` | no locking: any thread may run at any time |
| `on` | only the current thread runs when the process is resumed |
| `step` | like `on` for stepping commands, `off` for `continue`, `until`, `finish` |
| `replay` | like `on` in replay mode, `off` otherwise. **This is the default** |

Holding all other threads (`on`) while one thread waits for a lock they hold deadlocks the session,
not the program: switch back to `off` to continue.

**Non-stop mode** leaves the other threads running when one stops, which is what a process with
heartbeats, a watchdog or a market connection needs:

```gdb
set non-stop on           # before `run` or `attach`: it cannot be switched once debugging has started
attach 12345
info threads              # running threads are shown as (running)
thread 7
interrupt                 # stops only the current thread; `interrupt -a` stops all
continue &                # resume in the background; `continue -a` resumes all threads
```

The manual warns that not every target supports it; GDB then falls back to all-stop. `set
schedule-multiple on` extends resuming to all attached processes.

For processes that fork: `set follow-fork-mode child|parent` chooses which side to follow and `set
detach-on-fork off` keeps both under the debugger.

## 6. Optimised code

What an optimised build does to the debugger, and what to do about each.

| Symptom | Cause | What to do |
|---|---|---|
| `<optimized out>` | at this address the variable has no location: it was folded, is dead, or the location list does not cover this instruction | `up` to a frame where it is live, or `finish` to see a returned value; read the register (`info registers`, `p $rdi` at a function's first instruction per the calling convention); `info scope` and `info address` say where a variable is supposed to live |
| stepping jumps back and forth | instructions of several lines are interleaved | `stepi`/`nexti` with `x/i $pc`, or `layout split` |
| frames missing from `bt` | inlining (GDB shows inlined calls as frames when the debug information describes them) and tail calls (a jump leaves no return address) | GDB reconstructs tail-call frames when call-site information allows; otherwise expect the gap. `-fno-optimize-sibling-calls` in a debug-friendly configuration |
| argument values are the ones at the crash, not at entry | the register was reused | `set print entry-values both` prints `name@entry` when the caller's call-site information allows |
| breakpoint by function name hits several times or "never" | one copy per inlining site; or the function was inlined everywhere and its out-of-line copy is never called | break on `file:line` |
| a variable changes "impossibly" | another thread, or undefined behaviour the optimiser exploited | `watch -l`; rebuild with sanitizers (`method-and-triage.md`) |

The honest limit: at `-O2` some values do not exist anywhere at some instructions, and no debugger
recovers them. To keep one value observable in a release build without changing the rest, store it
in a `volatile` local or pass it to a function the optimiser cannot see through, in a diagnostic
build; do not lower the optimisation level of the whole program and expect the same bug.

A small program for practising the commands of this file. It is correct; the interesting parts are
the fixed-point type and the container a printer has to understand.

```cpp
// C++20
// Target for the pretty-printers of section 4: build with -Og -g (or -O2 -g) and inspect `book`.
#include <array>
#include <cstddef>
#include <cstdint>
#include <cstdio>

namespace pricing {

class Price {
public:
    constexpr explicit Price(std::int64_t ticks) : ticks_(ticks) {}
    [[nodiscard]] constexpr std::int64_t ticks() const { return ticks_; }

private:
    std::int64_t ticks_;  // 1/10000 of a currency unit
};

template <std::size_t Capacity>
class FixedLevels {
public:
    [[nodiscard]] bool push(Price price) {
        if (size_ == Capacity) return false;
        data_[size_++] = price.ticks();
        return true;
    }
    [[nodiscard]] std::size_t size() const { return size_; }
    [[nodiscard]] std::int64_t best() const { return size_ == 0 ? 0 : data_[0]; }

private:
    std::array<std::int64_t, Capacity> data_{};
    std::size_t size_ = 0;
};

}  // namespace pricing

int main() {
    pricing::FixedLevels<8> book;
    for (std::int64_t i = 0; i < 5; ++i) {
        if (!book.push(pricing::Price{1012500 - i * 2500})) return 1;
    }
    std::printf("levels=%zu best=%lld\n", book.size(), static_cast<long long>(book.best()));
    return 0;
}
```

## 7. Reverse execution

GDB has its own recorder and can drive external ones.

- `record` (same as `record full`) starts GDB's software recording. The process must already be
  running (`start`, then `record`). It records every instruction, so it is slow, keeps 200000
  instructions by default (`set record full insn-number-max`), and does not support non-stop or
  background execution. Supported on GNU/Linux for x86, ARM, AArch64, PowerPC, S/390, RISC-V and
  others. Useful for a short window around a crash.
- `record btrace` (Intel processors; `record btrace pt` selects Intel Processor Trace, `bts` the
  older Branch Trace Store) records control flow only, with low overhead, in a ring buffer:
  `record instruction-history` and `record function-call-history` show how execution got here, but
  variables and registers are not available while going backwards.
- With a recording active: `reverse-continue`, `reverse-step`, `reverse-next`, `reverse-stepi`,
  `reverse-nexti`, `reverse-finish`, and `set exec-direction reverse` to make the ordinary commands
  run backwards. Breakpoints and watchpoints work in reverse.

For anything longer than a window, use `rr`.

## 8. rr

`rr` (version 5.10.0, released 2026-10-15; MIT licence; sponsored by Pernosco) records a tree of
Linux processes and replays the recording deterministically under GDB: same instructions, same
memory contents, same addresses, same thread interleaving, every time. Replay supports all of GDB's
reverse commands efficiently.

### What it needs

| Requirement | Detail (rr README and wiki, 2026-11-27) |
|---|---|
| Processor | Intel with Nehalem (2010) or later microarchitecture; "certain AMD Zen or later processors" (the wiki lists validated models and a `SpecLockMap` workaround script that needs root); "certain AArch64 microarchitectures (e.g. ARM Neoverse N1 or the Apple Silicon M-series)" |
| Performance counters | rr counts retired conditional branches with the hardware PMU. `/proc/sys/kernel/perf_event_paranoid` must be at most 2 with rr 5.9.0 or later and Linux 6.10 or later, at most 1 otherwise |
| Virtual machines | only if the hypervisor virtualises the PMU: "some configurations of VMware and KVM"; VirtualBox does not work, Xen's PMU virtualisation has bugs. Many cloud instance types do not expose the PMU |
| Containers | Docker needs `--cap-add=SYS_PTRACE --security-opt seccomp=unconfined`, with the security consequences the wiki warns about |
| Kernel | a stock Linux kernel; no kernel module |

Check before promising a recording: `perf stat -e br_inst_retired.conditional true` on Intel (or
`br_inst_retired.cond` on newer perf) and `perf stat -e ex_ret_cond true` on AMD Ryzen must show a
non-zero count. The sysctl is an administrator's setting.

### What it costs and cannot do

- **It runs all threads on one core.** The project's page: rr "emulates a single-core machine", so
  a parallel program is slowed by at least its degree of parallelism. The page gives 1.2x or less
  for Firefox test suites and says overhead "can vary dramatically". It is a debugging tool, not
  something to leave on a latency-critical service; record the failing test or a replay of the
  failing input.
- It cannot record a process that shares memory with a process outside the recorded tree
  (shared-memory IPC with an unrecorded peer, some kernel-bypass network stacks that map device
  memory). Record both ends inside one tree or replace the transport for the reproduction.
- It must know every system call the program makes; an unsupported one stops the recording.
- The recorded executable and libraries must not change before replay; `rr pack` copies them into
  the trace so that it can be moved or kept.
- Because scheduling is serialised and comparatively coarse, a race that needs two cores to touch
  memory at the same instant will not happen as it does natively. That is what chaos mode is for.
- The usage page warns that rr is "not designed to handle malicious code safely": it opens holes in
  seccomp and namespace sandboxes of the recorded program.

### Using it

```bash
# not executed here; commands and options from the rr wiki ("Usage") and `rr record --help`
rr record ./feed_replay --file gap_case.pcap      # trace saved under $_RR_TRACE_DIR, default ~/.local/share/rr
rr replay                                         # debug the latest trace under gdb
rr replay -e                                      # start at the end of the recording
rr -M replay -g 164788                            # start gdb at event 164788 (events are printed with -M)
rr ps                                             # processes in the trace
rr replay -p 2789                                 # debug that process, from its exec
rr pack                                           # make the trace self-contained
```

Inside the replay session the workflow for a corruption or a wrong value is three commands:

```gdb
continue                      # run to the crash or the failed assertion
watch -l book->levels[3].qty  # the value that is wrong
reverse-continue              # stops at the instruction that last wrote it
```

Repeat `reverse-continue` to walk the chain of writes backwards. Addresses are identical in every
replay, so an address noted in one session can be watched in the next. `when` prints the current
event number; `checkpoint` and `restart N` save and return to points in the replay; `run` restarts
the same replay with breakpoints intact. Calling a program function during replay works on a
temporary copy of the state and does not alter the recording.

### Chaos mode for intermittent failures

`rr record --chaos` (`-h`) "randomize[s] scheduling decisions to try to reproduce bugs": it varies
thread priorities and time slices so that orderings the default scheduler never produces occur.
Recipe for a failure that happens once in thousands of runs:

```bash
# not executed here
while rr record --chaos ./stress_test; do :; done    # loop until a recording fails
rr replay                                            # the failing run, as often as needed
```

`--num-cores=N` makes the program see N cores (rr still runs it on one), which matters for code
that sizes thread pools from the core count. The sanitizers and rr combine: `rr record` has
`--asan` and `--tsan` options to force the compatibility settings it otherwise chooses by
heuristics, so an ASan report can be replayed and walked backwards.

What chaos mode will not reproduce: failures that depend on real parallel timing at the hardware
level (weak memory ordering effects, false sharing), because execution is still serialised. Those
need the tools in `concurrency-debugging.md`.

## 9. Remote debugging

```bash
# not executed here; syntax from the GDB manual, "Using the gdbserver Program"
gdbserver :2345 ./app --config prod.toml       # on the target: run under gdbserver
gdbserver --attach :2345 12345                 # or attach to a running process
gdbserver --multi :2345                        # or wait for extended-remote sessions
gdb ./app -ex 'target remote target-host:2345' # on the development machine
gdb ./app -ex 'target remote | ssh -T target-host gdbserver - ./app'   # over ssh, no open port
```

- The connection is neither authenticated nor encrypted: anyone who can reach the port controls
  the process. Use the ssh form, or bind to a network only the developer reaches. `--once` stops
  listening after the first connection.
- The host GDB needs the same binaries as the target to read symbols: give it the unstripped
  executable and `set sysroot /path/to/copy/of/target/root` (or `set sysroot target:` to fetch
  libraries through the connection, slowly).
- `target extended-remote` keeps the connection after the program exits and allows `run` and
  `attach` from GDB.
- Cross debugging needs a GDB built with support for the target architecture.

## 10. On a low-latency system

- A stopped thread on a pinned core stops that core's work; other processes time out, exchanges
  disconnect, watchdogs fire. Prefer evidence that does not stop the process: a core taken on
  failure, a flight-recorder ring buffer dumped on a signal, `rr` on a replay of captured input.
- When a live look is unavoidable, take one snapshot and leave:
  `gdb -q -batch -ex 'thread apply all bt' -p PID`, or `gcore` (which also stops the process while
  it writes, for a time proportional to its mapped memory).
- Non-stop mode keeps heartbeats alive while one thread is examined.
- A deterministic replay harness (recorded market data in, decisions out) turns most production
  bugs into something `rr` can record on a workstation. Building that harness is the highest-value
  debugging investment for this kind of system.

## Sources

- "Debugging with GDB" (GDB 18): Invoking GDB, Starting, Set Breaks, Set Watchpoints, Set
  Catchpoints, Conditions, Break Commands, Dynamic Printf, Save Breakpoints, Signals, Threads,
  All-Stop Mode, Non-Stop Mode, Background Execution, Thread-Specific Breakpoints, Forks,
  Checkpoint/Restart, Reverse Execution, Process Record and Replay, Optimized Code, Inline
  Functions, Tail Call Frames, Skipping Over Functions and Files, Print Settings, Symbols, Memory,
  Debugging C++, Macros, TUI Commands, Convenience Vars, Logging Output, Auto-loading, Auto-loading
  safe path, Init File in the Current Directory, Python Auto-loading, Pretty Printing API, Writing
  a Pretty-Printer, gdb.printing, Server, Connecting, Core File Generation;
  https://sourceware.org/gdb/current/onlinedocs/gdb.html/
- GCC 16.2 manual: "Options for Debugging Your Program", "Options That Control Optimization" (`-Og`).
- Linux kernel documentation: "Yama" (`ptrace_scope`).
- rr: https://rr-project.org/ ; README, wiki pages "Usage", "Building And Installing", "Will rr
  work on my system", "Zen", "Docker" (github.com/rr-debugger/rr); `src/RecordCommand.cc` (option
  help text); release 5.10.0.
