# LLDB, WinDbg and Visual Studio

A verified map from GDB commands to LLDB 23, and an outline of the Windows debuggers. GDB itself is
in `gdb-and-rr.md`. Checked on 2026-11-27. The LLDB column was checked against LLDB's own "GDB to
LLDB command map", its manual page and the option tables in the LLDB 23 sources; the Windows part
against Microsoft Learn. **No session in this file was executed**: no debugger is available where it
was written.

## 1. LLDB in one page

- Command grammar is `noun verb [options] [-- arguments]`: `breakpoint set`, `thread backtrace`,
  `frame variable`. Any unique prefix works (`br s`, `th b`), and LLDB ships aliases that look like
  GDB (`b`, `bt`, `n`, `s`, `c`, `p`, `x`, `finish`, `up`, `down`).
- `frame variable` (alias `v`) reads variables from debug information without running code in the
  process. `expression` (aliases `expr`, `p`, `print`) compiles and runs an expression in the
  process. Prefer `v` on a hot or broken process and on core files.
- Init files: LLDB reads `~/.lldbinit` (or an application-specific `~/.lldbinit-lldb`). A
  `.lldbinit` in the current directory is read only when `--local-lldbinit` is given; `-x`
  (`--no-lldbinit`) reads none. Treat a project's `.lldbinit` as code, as with `.gdbinit`.
- LLDB on Linux and on Windows works but is less complete than on macOS; the project's page still
  describes Windows support as "under active development". On Linux, check that the feature you
  need works before standardising on it.

## 2. GDB to LLDB

### Running and attaching

| GDB | LLDB |
|---|---|
| `gdb --args ./app a b` | `lldb -- ./app a b` |
| `run`, `r` | `process launch`, `run`, `r` |
| `set args a b` | `settings set target.run-args a b` |
| `set env NAME value` | `settings set target.env-vars NAME=value`, `env NAME=value` |
| `attach 123` | `process attach --pid 123`, `attach -p 123` |
| `attach` by name, waiting for start | `process attach --name app --waitfor` |
| `gdb ./app core` | `lldb ./app --core core`, or `target create ./app --core core` |
| `target remote host:8000` | `gdb-remote host:8000` |
| `gdb -batch -ex 'bt' ...` | `lldb --batch -o 'bt' ...` |
| `kill`, `detach` | `process kill`, `process detach` |

### Stepping

| GDB | LLDB |
|---|---|
| `step`, `next` | `thread step-in` (`step`, `s`), `thread step-over` (`next`, `n`) |
| `stepi`, `nexti` | `thread step-inst` (`si`), `thread step-inst-over` (`ni`) |
| `finish` | `thread step-out`, `finish` |
| `until 12` | `thread until 12` |
| `return <expr>` | `thread return <expr>` |
| `skip function` | `settings set target.process.thread.step-avoid-regexp ^std::` (functions matching the expression are stepped over) |
| `set scheduler-locking step` or `on` | per command: `thread step-over --run-mode this-thread` (`-m`; the values are `this-thread`, `all-threads`, `while-stepping`) |
| `continue` | `process continue`, `c` |
| `reverse-continue` (with a recording) | `process continue --reverse` (LLDB 23 has the option; it needs a remote stub that supports reverse execution) |

### Breakpoints, watchpoints, exceptions, signals

| GDB | LLDB |
|---|---|
| `break main` | `breakpoint set --name main`, `b main` |
| `break file.cpp:12` | `breakpoint set --file file.cpp --line 12`, `b file.cpp:12` |
| `break` on all methods with a base name | `breakpoint set --method name` |
| `rbreak regex` | `breakpoint set --func-regex regex` |
| `break foo if x > 0` | `breakpoint set --name foo --condition 'x > 0'` |
| `tbreak foo` | `breakpoint set --name foo --one-shot true` |
| `break foo thread N` | `breakpoint set --name foo --thread-index N` |
| `ignore N count` | `breakpoint modify --ignore-count count N` |
| `commands N` | `breakpoint command add N` |
| `info break`, `delete 1`, `disable 1` | `breakpoint list`, `breakpoint delete 1`, `breakpoint disable 1` |
| `catch throw` | `breakpoint set --language-exception c++ --on-throw true` (`-E c++`; without further options it stops on throw, not on catch) |
| `catch catch` | `breakpoint set -E c++ --on-catch true --on-throw false` |
| `watch var` | `watchpoint set variable var` |
| `watch -l expr` | `watchpoint set expression -- address` |
| `rwatch`, `awatch` | `watchpoint set variable --watch read var`, `--watch read_write` (the values are `read`, `write`, `modify`, `read_write`) |
| `info watchpoints` | `watchpoint list` |
| `handle SIGUSR1 nostop noprint pass` | `process handle SIGUSR1 --stop false --notify false --pass true` |
| `display expr` | `target stop-hook add --one-liner "frame variable expr"`, `display expr` |

### Looking

| GDB | LLDB |
|---|---|
| `bt`, `bt 5` | `thread backtrace` (`bt`), `thread backtrace --count 5` (`bt 5`) |
| `thread apply all bt` | `thread backtrace all`, `bt all` |
| `info threads`, `thread 3` | `thread list`, `thread select 3` |
| `frame 2`, `up`, `down` | `frame select 2` (`f 2`), `up`, `down` |
| `info frame` | `frame info` |
| `info locals`, `info args` | `frame variable --no-args`; `frame variable` shows both |
| `p var`, `p/x var` | `frame variable var`, `frame variable --format x var`; `p var`, `p/x var` |
| `p *ptr@10` | `parray 10 ptr` |
| `p global` | `target variable global` |
| `set print object on` | dynamic types are controlled by `settings set target.prefer-dynamic-value` and `frame variable -d` |
| `ptype T` | `image lookup --type T` |
| `x/4xw addr` | `memory read --size 4 --format x --count 4 addr`, `x/4xw addr` |
| `info registers` | `register read`; `register read --all` |
| `disassemble` | `disassemble --frame`; `disassemble --frame --mixed` interleaves source |
| `info symbol addr`, `info line *addr` | `image lookup --address addr`; add `-v` for the line entry and variable locations |
| `info sharedlibrary` | `image list` |
| `info proc mappings` | `memory region --all` |
| `gcore file` | `process save-core file` (`--style` selects how much memory is saved) |
| `source script.py` | `command script import script.py` |

Corrections to maps that circulate (found while checking one): `set scheduler-locking` does **not**
correspond to `target.process.thread.step-in-avoid-nodebug`; `set print pretty` does not correspond
to `target.max-children-count`; `bt full` is not `bt -e true` (`--extended` asks for an extended
backtrace such as queue history); and the `b` alias does not accept `-c`: a condition needs
`breakpoint set ... --condition`.

### Formatters

LLDB's counterpart of GDB pretty-printers is the data formatter subsystem: `type summary add`,
`type synthetic add` and `type format add`, with summaries written as format strings or Python
classes, loaded with `command script import`. Formatters for libc++ and libstdc++ containers are
built in. `frame variable --raw-output` shows the object without them.

### Editors

`lldb-dap` implements the Debug Adapter Protocol for editors such as Visual Studio Code. GDB 14 and
later has built-in support for the same protocol when it is built with Python (GDB 14 NEWS).

## 3. Windows: what is different

| Linux habit | Windows equivalent |
|---|---|
| DWARF inside the binary or a `.debug` file | a separate PDB file, written by the linker (`/DEBUG`) from `/Zi` or `/Z7` compiler output. `/Zi` "doesn't affect optimizations" (Microsoft): build release binaries with it and archive the PDBs |
| build ID | a GUID and age stored in the image and the PDB; the debugger refuses a PDB that does not match |
| debuginfod | a symbol server: `_NT_SYMBOL_PATH=srv*c:\symbols*https://msdl.microsoft.com/download/symbols` for Microsoft's public symbols; your own store for your PDBs |
| core file | a minidump (`.dmp`), "with heap" for full memory |
| `ulimit -c`, `core_pattern` | Windows Error Reporting `LocalDumps` registry key (`DumpFolder`, `DumpCount`, `DumpType`), per machine or per executable; needs administrator rights |
| `gcore` | Task Manager, Visual Studio "Save Dump As", `procdump -ma <pid>` (Sysinternals); `procdump -ma -e app.exe` writes a full dump on an unhandled exception |
| writing a dump from a crash handler | `MiniDumpWriteDump`; Microsoft's documentation says to call it "from a separate process if at all possible" because the crashed process may deadlock, for example on the loader lock |
| `rr` | Time Travel Debugging in WinDbg |
| Valgrind, guard-page allocators | Application Verifier and full page heap (`gflags /p /enable app.exe /full`) |

### WinDbg

WinDbg is Microsoft's debugger for user-mode and kernel-mode code and for dump analysis. The
commands worth knowing on day one:

| Command | Purpose |
|---|---|
| `.symfix`, `.sympath`, `.reload` | set the Microsoft symbol server, show or set the symbol path, reload symbols |
| `!analyze -v` | automatic analysis of the current exception or dump; `!analyze -hang` for a hung process |
| `.ecxr` | switch to the context record of the exception stored in the dump |
| `k`, `kb`, `kp`, `kv` | stack backtrace in several formats |
| `~`, `~3s`, `~*k`, `~*e <command>` | list threads, select thread 3, all stacks, run a command for every thread |
| `!uniqstack` | all thread stacks with duplicates removed: the quick view of a hung process |
| `!cs -l -o` | locked critical sections and their owners' stacks |
| `lm` | loaded modules and whether symbols were found |
| `dx` | display a C++ expression through the debugger data model (uses NatVis) |
| `ba w8 <address>` | processor (data) breakpoint on an 8-byte write; the documentation notes that each processor supports only a limited number |
| `.dump /ma file.dmp` | write a minidump with full memory |

**Time Travel Debugging** records a process and lets WinDbg step backwards: `g-` (go back), `t-`
(trace back), `p-` (step back), with data breakpoints working in reverse as under `rr`. Microsoft's
own comparison table lists "large overhead at record time" and large trace files (gigabytes for a
few minutes; the index is typically twice the trace). Unlike `rr` it does not serialise threads
onto one core, and it records one process. The traces contain the process's memory, so they are as
sensitive as a dump.

### Visual Studio

- **Data breakpoints** (C++): break when the bytes at an address change; the hardware limits how
  many can be active.
- **Conditional breakpoints, hit counts, tracepoints** (log without stopping, the equivalent of
  `dprintf`), **dependent** and **temporary** breakpoints, and function breakpoints by name.
- **Parallel Stacks** shows the call stacks of all threads merged into a graph, which makes a lock
  cycle or a pool of identical idle workers visible at a glance.
- **NatVis** files (`.natvis`, XML) describe how a type is displayed in the Locals and Watch
  windows and in `dx`: the counterpart of pretty-printers, evaluated without running code in the
  process.
- **Dump debugging**: Visual Studio opens minidumps. A dump with heap can be inspected like a
  stopped process; a dump without heap has stack variables only and needs binaries that "exactly
  match" the ones that produced it.
- **AddressSanitizer** reports open in the IDE; `ASAN_SAVE_DUMPS` produces a dump for later
  (`sanitizers-memory.md` section 7).

The compiler side of debugging on Windows (`/RTC`, `_ITERATOR_DEBUG_LEVEL`, `/fsanitize=address`) is
in `sanitizers-memory.md`; PDBs and symbol servers in section 3 above; `/Zi`, `/Z7` and `/ZI` and
the debug-information settings CMake applies for MSVC in
`.claude/skills/cpp-build-tooling/references/warnings-hardening-sanitizers.md` and
`.claude/skills/cpp-build-tooling/references/cmake-targets.md`.

## 4. Other debuggers named in the taxonomy

- **RenderDoc** (version 1.47, MIT licence) is a frame debugger for graphics APIs (Vulkan,
  Direct3D 11 and 12, OpenGL and OpenGL ES) on Windows, Linux and Android: it captures one frame
  and lets you inspect every draw call, texture and pipeline state. It does not debug C++ control
  flow; use it for wrong pixels, and a CPU debugger for wrong code.

## Sources

- LLDB: "GDB to LLDB command map", "Tutorial", "Variable Formatting", "Remote Debugging", "lldb-dap",
  the `lldb` manual page; https://lldb.llvm.org/
- LLDB 23 sources: `lldb/source/Commands/Options.td`,
  `lldb/include/lldb/Interpreter/CommandOptionArgumentTable.h`,
  `lldb/source/Interpreter/OptionGroupWatchpoint.cpp`, `lldb/source/Commands/CommandObjectProcess.cpp`
  (branch `release/23.x`).
- Microsoft Learn: "Install WinDbg", "Time Travel Debugging overview", "Time travel debugging
  navigation commands", "!analyze", ".ecxr", "k, kb, kc, kd, kp, kP, kv", "~e (Thread-Specific
  Command)", "!uniqstack", "!cs", "ba (Break on Access)", ".dump", "Microsoft public symbol server",
  "GFlags and PageHeap", "Application Verifier", "Collecting User-Mode Dumps", "MiniDumpWriteDump",
  "ProcDump", "Use the right type of breakpoint" (Visual Studio), "View threads in the Parallel
  Stacks window", "Create custom views of C++ objects (Natvis)", "Dump files in the Visual Studio
  debugger", "/Z7, /Zi, /ZI".
- RenderDoc: https://renderdoc.org/ ; release v1.47 (2026-10-31).
