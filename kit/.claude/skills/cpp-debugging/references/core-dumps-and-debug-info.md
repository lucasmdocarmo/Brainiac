# Core dumps, debug information, symbolisation and stack traces

How to make sure a crash in production leaves evidence that can be read: the core file, the exact
binary, and debug information that matches it. Then how to turn addresses into source lines, and
how a program can print its own stack. Linux first; the Windows equivalents are in
`lldb-windbg-visual-studio.md`. Checked on 2026-11-27 against the Linux man-pages, systemd, GDB 18,
binutils, elfutils 0.198, GCC 16.2, LLVM 23.1 and the DWARF standard's site (sources at the end).
The three C++ programs were compiled and run on Compiler Explorer; shell commands were **not
executed here**.

Machine-wide settings in this file (`core_pattern`, `coredump.conf`, limits in
`/etc/security/limits.conf`, `ptrace_scope`) belong to the administrator. Describe the change and
let the owner of the machine make it.

## 1. What must be kept for every release

A core file is a memory image. It contains no code for shared libraries (file-backed pages are
left out by default) and no debug information. To read it you need:

1. the core file,
2. the **same** executable and shared libraries, byte for byte,
3. their debug information.

The build ID ties them together: a hash that the linker writes into a note of each executable and
shared library when it is given `--build-id`. Whether the compiler driver passes that option by
default depends on how the toolchain was configured, so pass `-Wl,--build-id` explicitly and check
the result. The kernel keeps the ELF headers in the
core (bit 4 of `coredump_filter`), so tools can list the build IDs of everything that was mapped.

Release checklist:

- [ ] build with `-g` in the release configuration; debug information does not change the code
- [ ] split the debug information out, keyed by build ID (section 4)
- [ ] archive unstripped binaries or `.debug` files for every build that can reach production, for
      as long as that build can produce a crash
- [ ] make the process log its build ID and version at start-up (program below)
- [ ] decide where cores go and how large they may be (section 2), and test it by killing a
      canary process with `SIGABRT`

<!-- only: gcc clang libcxx msvc -->
<!-- test: gcc | -O2 -g | expect /build id: [0-9a-f]{16,}/ | exit 0 -->
<!-- test: clang | -O2 -g | expect /build id: none/ | exit 0 -->
<!-- test: clang | -O2 -g -Wl,--build-id | expect /build id: [0-9a-f]{16,}/ | exit 0 -->
```cpp
// C++20
// Prints the GNU build ID of the running executable, read from its own program headers.
#include <cstdio>

#if defined(__linux__)
#include <link.h>

#include <cstddef>
#include <cstring>

namespace {

constexpr std::size_t align4(std::size_t value) { return (value + 3U) & ~std::size_t{3}; }

// Called once per loaded object; the first one is the main program (dl_iterate_phdr(3)).
int print_build_id(dl_phdr_info* info, std::size_t, void* found) {
    for (int i = 0; i < info->dlpi_phnum; ++i) {
        const ElfW(Phdr)& header = info->dlpi_phdr[i];
        if (header.p_type != PT_NOTE) continue;
        const auto* cursor = reinterpret_cast<const unsigned char*>(info->dlpi_addr + header.p_vaddr);
        const unsigned char* const end = cursor + header.p_memsz;
        while (static_cast<std::size_t>(end - cursor) >= sizeof(ElfW(Nhdr))) {
            ElfW(Nhdr) note;
            std::memcpy(&note, cursor, sizeof note);
            const unsigned char* const name = cursor + sizeof note;
            const std::size_t name_size = align4(note.n_namesz);
            const std::size_t desc_size = align4(note.n_descsz);
            if (static_cast<std::size_t>(end - name) < name_size + desc_size) break;
            const unsigned char* const desc = name + name_size;
            if (note.n_type == NT_GNU_BUILD_ID && note.n_namesz == 4 && std::memcmp(name, "GNU", 4) == 0) {
                std::printf("build id: ");
                for (std::size_t b = 0; b < note.n_descsz; ++b) std::printf("%02x", desc[b]);
                std::printf("\n");
                *static_cast<bool*>(found) = true;
                return 1;  // non-zero stops the iteration
            }
            cursor = desc + desc_size;
        }
    }
    return 1;  // only the main program is of interest
}

}  // namespace

int main() {
    bool found = false;
    dl_iterate_phdr(print_build_id, &found);
    if (!found) std::puts("build id: none (linked without --build-id)");
    return 0;
}
#else
int main() {
    std::puts("build id: this example reads ELF notes and needs Linux");
    return 0;
}
#endif
```

On Compiler Explorer the GCC 16.2 build prints a 40-digit hexadecimal ID (the value `readelf -n`
shows as "Build ID"). The Clang 23.1 build there prints "none" until `-Wl,--build-id` is added:
that installation's driver does not pass the option by itself.

## 2. Getting a core file on Linux

A fatal signal produces a core only if all of these hold (core(5)):

| Condition | Check or setting |
|---|---|
| the soft `RLIMIT_CORE` limit is not 0 | `ulimit -c` in the shell that starts the process; `LimitCORE=` in a systemd unit; `setrlimit` in the program. Ignored when cores are piped to a program |
| the process is dumpable | a set-user-ID or file-capability program is not, unless `prctl(PR_SET_DUMPABLE, 1)` was called or `/proc/sys/fs/suid_dumpable` allows it |
| the target directory is writable and the file system has room | by default the core is written in the process's current directory |
| `core_pattern` names somewhere useful | `/proc/sys/kernel/core_pattern` |

`core_pattern` is either a file name template or, when it starts with `|`, a program that receives
the core on standard input. Template specifiers include `%e` (the thread's `comm` name, at most 15
characters), `%E` (executable path with `/` replaced by `!`), `%p` (PID), `%P` (PID in the initial
namespace), `%s` (signal number), `%t` (time, seconds since the epoch), `%h` (host name), `%u`
(real UID). The default is `core`; if the pattern has no `%p` and `core_uses_pid` is non-zero,
`.PID` is appended.

Which memory is written is controlled per process by `/proc/<pid>/coredump_filter`, inherited by
children:

| Bit | Mappings |
|---|---|
| 0, 1 | anonymous private, anonymous shared |
| 2, 3 | file-backed private, file-backed shared |
| 4 | ELF headers |
| 5, 6 | private huge pages, shared huge pages |
| 7, 8 | private DAX pages, shared DAX pages |

The default is `0x33` (bits 0, 1, 4, 5). Consequences for a low-latency process:

- Shared huge pages (bit 6) and file-backed shared mappings (bit 3) are **not** dumped by default.
  A ring buffer or order book kept in a `MAP_SHARED` hugetlbfs or `/dev/shm` mapping is missing
  from the core unless the process sets the bits: write `0x7f` to `/proc/self/coredump_filter` at
  start-up if those regions must be inspectable.
- The opposite problem is size and time. A process with tens of gigabytes of pre-faulted, locked
  memory writes a core of that size, and the dying process exists until it has been written.
  Exclude regions that are not needed for diagnosis with `madvise(addr, len, MADV_DONTDUMP)` (for
  example a large market-data history buffer), and make sure the failover logic does not wait for
  the dying process.
- Sanitizer builds disable cores by default (`sanitizers-memory.md` section 2.8).

### systemd-coredump

On distributions that use it, `kernel.core_pattern` pipes to `systemd-coredump`, which logs the
event (with a stack trace when it can) to the journal and stores the compressed core under
`/var/lib/systemd/coredump/`. `RLIMIT_CORE` is not enforced for piped cores. Limits come from
`coredump.conf`: `Storage=`, `Compress=` (default yes), `ProcessSizeMax=` and `ExternalSizeMax=`
(defaults 32G on 64-bit systems in the current manual): a larger core is **not kept**, which is
the usual reason "there is no core" for a big process.

```bash
# not executed here; commands from coredumpctl(1)
coredumpctl list                     # recorded crashes; the COREFILE column says whether the core still exists
coredumpctl info 12345               # metadata and the stack trace captured at crash time
coredumpctl debug 12345              # open the debugger (gdb by default; --debugger= or $SYSTEMD_DEBUGGER)
coredumpctl dump 12345 --output=app.core
```

Containers: the pattern is a host setting and the pipe handler runs in the host's namespaces; `%P`
gives the PID as the host sees it. Where cores from containers end up is a property of the host
configuration, so test it.

### A core without killing the process

`gcore PID` (shipped with GDB) attaches, writes a core and detaches; it honours `coredump_filter`
and `MADV_DONTDUMP` by default. The process is stopped while its memory is written, which for a
large process is long: on a latency-critical service it is an outage unless the instance was
already taken out of the flow. `gstack PID` (also shipped with GDB) prints every thread's stack;
`eu-stack -p PID` from elfutils does the same without GDB and also reads cores
(`eu-stack --core core -e ./app`).

## 3. Reading a core

```bash
# not executed here
gdb ./app core.12345
(gdb) info threads
(gdb) thread apply all bt            # every thread first: the crashing thread is often a victim
(gdb) p $_siginfo                    # signal, code and faulting address
(gdb) info sharedlibrary             # every library must show symbols; a wrong version shows nonsense stacks
(gdb) info proc mappings
```

- **Check that the binary matches before believing anything.** GDB warns when it can tell that the
  executable does not match the core, but a mismatched shared library gives plausible, wrong
  frames. `eu-unstrip -n --core core.12345` lists the build ID of
  every module in the core; compare with `readelf -n` of the files you loaded. With a sysroot copy
  of the production machine: `set sysroot /path/to/root` before loading the core.
- **A stack of `??` frames** means missing unwind information for that module, a corrupted stack,
  or a wrong library. Look at the raw stack: `x/64ga $sp` prints words with symbol names, where
  return addresses show up.
- **The signal tells the class of failure**: `SIGSEGV` with `si_addr` near 0 is a null pointer
  with a member offset; `SIGSEGV` at a garbage address is a wild pointer or use after free;
  `SIGBUS` is a failed access to a mapped file or a misaligned access on a strict architecture;
  `SIGABRT` is `abort()`: an assertion, `std::terminate`, a hardened-library check, or the
  allocator detecting corruption; `SIGILL` at a `ud2` instruction is a deliberate trap:
  `__builtin_trap`, a UBSan trap-mode check or a libc++ fast-mode hardening check; `SIGFPE` is integer division by zero or `INT_MIN / -1`.
- **`std::terminate`**: frame names tell which path was taken (an exception that left a `noexcept`
  function, a joinable `std::thread` destroyed, a pure virtual call). The stack at the `throw` is
  gone unless the unwinder found no handler at all; in that case the implementation may call
  `terminate` without unwinding, and the core then still has the throwing frames. Do not add a
  catch-all in `main` that turns a crash with a stack into an exit without one.
- No function can be called in a core (no process), so pretty-printers that call functions fail and
  `p container.size()` may not work: read the members.
- **Kernel log.** On x86 the kernel can log unhandled fatal signals (`dmesg` shows a "segfault at"
  line with the faulting address, instruction pointer, stack pointer and the mapped object).
  Whether it does is a system setting. The offset inside the object can be symbolised without a
  core (section 5).

## 4. Debug information: size, speed and separation

DWARF describes, for each address, the source line, the function and its inlined callers, and for
each variable where it lives at each address. GCC 16 and Clang 23 emit DWARF 5 by default on
Linux.

| DWARF 4 | DWARF 5 (from the standard's summary of changes) |
|---|---|
| `.debug_types` for type units | merged into `.debug_info` |
| `.debug_loc`, `.debug_ranges` | `.debug_loclists`, `.debug_rnglists`: more compact, no relocations |
| `.debug_pubnames`, `.debug_pubtypes` | `.debug_names`, an index a debugger can use directly |
| `.debug_macinfo` | `.debug_macro` |
| split DWARF as a GNU extension | split object files and package files in the standard |
| | call-site information including tail calls; a supplementary object file for shared debug information |

Other sections: `.debug_abbrev` (encoding tables), `.debug_line` (line number program),
`.debug_str` and `.debug_line_str` (strings), `.debug_addr` (address table), `.debug_frame` (call
frame information, below). A consumer older than the producer may not read version 5: tools from
an older distribution used on production cores are the usual victims. `-gdwarf-4` is the
compatibility switch.

### Unwinding: frame pointers and CFI

There are two ways to walk a stack.

- **Call frame information (CFI)**: tables that say, for every instruction, how to find the
  caller's frame and saved registers. `.eh_frame` is the copy used at run time by C++ exception
  handling and by `backtrace()`; it is part of the loaded image and survives stripping.
  `.debug_frame` is the debugger's copy and is removed with the debug information. On x86-64
  Linux the ABI makes `.eh_frame` present by default for C and C++ (`-fasynchronous-unwind-tables`:
  "exact at each instruction boundary", GCC manual), so GDB can unwind an optimised, stripped
  binary through any instruction.
- **Frame pointers**: with `-fno-omit-frame-pointer` each frame links to its caller through one
  register. Walking is a pointer chase with no tables, which is why profilers, eBPF tools and
  sanitizer allocation stacks use it. Cost: one general register and a push and pop per function.
  That cost is a measurement on your workload, not a constant.

Debuggers need CFI, not frame pointers. Hand-written assembly without CFI directives and code
generated at run time are where unwinding stops.

### Keeping it out of the shipped binary

```bash
# not executed here; options from objcopy(1), ld(1), the GDB manual ("Separate Debug Files")
g++ -O2 -g -o app main.cpp                         # link with debug information
objcopy --only-keep-debug app app.debug            # debug sections only
objcopy --strip-debug --add-gnu-debuglink=app.debug app   # strip, and record the debug file's name and CRC
readelf -n app | grep 'Build ID'                   # the key for the symbol store
readelf --debug-dump=links app                     # shows .gnu_debuglink
```

GDB finds separate debug files in two ways: by build ID, as
`<debug-dir>/.build-id/ab/cdef....debug` (first two hex digits as a directory) under each global
debug directory such as `/usr/lib/debug`, and by debug link, next to the executable, in a `.debug`
subdirectory, or under the global directories. Store files by build ID: it survives renames.
`eu-strip -f app.debug app` does the split in one step.

| Technique | Flag or tool | Effect | Cost |
|---|---|---|---|
| compressed sections | `-gz` (GCC and Clang; `zlib` or `zstd`), linker `--compress-debug-sections=zstd` | smaller objects and binaries | consumers must support the compression; decompression at load |
| split DWARF | `-gsplit-dwarf` | most debug information goes to `.dwo` files beside the objects and is never read by the linker: faster links | the `.dwo` files, or a `.dwp` package made from them with `dwp` or `llvm-dwp`, must be kept with the binary's debug data |
| duplicate removal | `dwz` | rewrites DWARF in a smaller form and moves information common to several files into a shared file referenced by `.gnu_debugaltlink` | a post-link step; the shared file must travel with the others |
| debugger index | `gdb-add-index app`, or linker `--gdb-index` | GDB starts faster on a large binary | a larger file |
| less information | `-g1` | line tables and function names only, no variables: enough for backtraces | no locals in the debugger |
| reproducible paths | `-fdebug-prefix-map=old=new`, `-ffile-prefix-map=old=new` | build directories do not leak into the binary | the debugger needs `set substitute-path` or a source map to find sources |
| minimal symbols in the stripped binary | a `.gnu_debugdata` section (MiniDebugInfo) | function names in backtraces without any separate file | an LZMA-compressed symbol table in the binary |

### debuginfod

`debuginfod` is an HTTP server (part of elfutils) that serves debug information, executables and
source files by build ID. Clients read the space-separated list of servers from
`DEBUGINFOD_URLS`.

- GDB: `set debuginfod enabled on|off|ask`; the default is `ask` in an interactive session and `off`
  otherwise. Files are cached in the user's cache directory.
- `debuginfod-find debuginfo <build-id or path>`, `debuginfod-find executable ...`,
  `debuginfod-find source <build-id> /path/to/file.cpp` fetch by hand.
- `llvm-symbolizer` uses it when built with libcurl and `DEBUGINFOD_URLS` is set (`--debuginfod`).
- Running a private server over the release archive gives every engineer symbols for every
  production build without copying files. Two cautions: a client sends the build IDs of what it
  debugs to every configured server, so a public server learns which binaries you have; and what a
  server returns is parsed by the debugger, so only configure servers you trust. Enabling it by
  default in a shared environment is a decision for whoever owns that environment.

## 5. Symbolisation

Turning an address into function, file and line, with inlined frames.

```bash
# not executed here; options from addr2line(1) and the llvm-symbolizer guide
addr2line -e app.debug -f -C -i -p 0x4012ab 0x401ef0
llvm-symbolizer --obj=app.debug --inlines --pretty-print 0x4012ab
llvm-symbolizer --obj=app.debug < addresses.txt
```

- `-f` function names, `-C` demangle, `-i` inlined callers, `-p` one line per location, `-a` print
  the address too. `-i` matters at `-O2`: the function that crashed is usually inlined into the one
  whose name the symbol table shows.
- **Position-independent executables and shared libraries are loaded at a random base.** The
  tools want an address relative to the file. From a run-time address subtract the module's load
  base (first column of the module's line in `/proc/<pid>/maps`, or the "module+offset" form that
  sanitizers and the kernel log print). In GDB with the core loaded this is done for you:
  `info symbol ADDR`, `info line *ADDR`.
- A return address points **after** the call instruction. For frames above the innermost, look up
  `address - 1` to get the line of the call, not the next line. GDB and the sanitizer run-times do
  this themselves.
- Use the debug file that matches the build ID of the module in the report. A near match gives
  confident wrong lines.
- `llvm-dwarfdump --lookup=0x4012ab app.debug` shows the DWARF entries that cover an address;
  `llvm-dwarfdump --verify` checks the debug information itself, which is the first step when a
  debugger shows impossible values.

## 6. A process that reports its own crash

### `std::stacktrace` (C++23)

`<stacktrace>` provides `std::stacktrace::current()`, iteration over `std::stacktrace_entry`
(`description()`, `source_file()`, `source_line()`), `std::to_string` and stream output. Support on
2026-11-27, measured on Compiler Explorer with the program below:

| Library | State | What it needs |
|---|---|---|
| libstdc++ (GCC 12 and later; measured 15 and 16) | `__cpp_lib_stacktrace` 202011 | link with `-lstdc++exp` (GCC 14 and later; a static library only); without it the link fails with undefined references |
| MSVC STL (19.51) | `__cpp_lib_stacktrace` 202011 | `/std:c++latest`; file and line need the PDB at run time |
| libc++ 23 | **not implemented**: no header content, the feature-test macro is not defined | use Boost.Stacktrace, cpptrace or libbacktrace |

<!-- flags: -lstdc++exp -g -->
<!-- msvc-flags: /Zi -->
<!-- test: gcc | -O1 -g -lstdc++exp | expect /main at .*example.cpp/ | exit 0 -->
```cpp
// C++23
// Prints the current stack with std::stacktrace where the library has it.
#include <cstdio>
#include <version>

#if defined(__cpp_lib_stacktrace) && __cpp_lib_stacktrace >= 202011L
#include <stacktrace>
#include <string>

#if defined(_MSC_VER) && !defined(__clang__)
#  define NOINLINE __declspec(noinline)
#else
#  define NOINLINE [[gnu::noinline]]
#endif

namespace {

NOINLINE void report(const char* what) {
    // skip = 1 leaves report() itself out of the trace
    const auto trace = std::stacktrace::current(1);
    std::printf("%s\n%s\n", what, std::to_string(trace).c_str());
}

NOINLINE void reject_order(int quantity) {
    if (quantity <= 0) report("rejected: non-positive quantity");
}

}  // namespace

int main() {
    reject_order(0);
    return 0;
}
#else
int main() {
    std::puts("this standard library has no <stacktrace>");
    return 0;
}
#endif
```

With GCC 16.2 the output names `reject_order`, `main` with file and line, and the libc start-up
frames. Know what it costs before using it in a service:

- `current()` walks the stack and **allocates** (the entries live in a `std::vector`-like
  container); `std::to_string` and `description()` read debug information and allocate much more.
  Never on a hot path, and capture-now-format-later (store the trace, format it on another thread)
  if it is taken on a warm one.
- It is **not async-signal-safe**. Do not call it from a signal handler.
- File and line need debug information present at run time (in the binary, or a PDB beside it). A
  stripped binary prints addresses and, at best, exported names.
- Frames inlined by the optimiser appear or not depending on the implementation.

### A crash handler

The safest crash reporting is the kernel's: let the process die and collect the core. A handler
inside the process runs in a damaged address space, possibly with the allocator's lock held, and
may do only async-signal-safe things (signal-safety(7)). If the service must print a stack to its
log before dying, this is the shape:

<!-- only: gcc clang libcxx msvc -->
<!-- test: gcc | -O1 -g -rdynamic | args crash | expect /fatal signal 11[\s\S]*store_through/ | exit 139 -->
<!-- test: clang | -O1 -g -rdynamic | args crash | expect /fatal signal 11[\s\S]*store_through/ | exit 139 -->
<!-- test: gcc | -O1 -g -rdynamic | args abort | expect /fatal signal 06[\s\S]*abort/ | exit 134 -->
```cpp
// C++20
// Fatal-signal handler: writes a backtrace with async-signal-safe calls only, then lets the
// default action run so that the core file shows the original fault.
#include <cstdio>
#include <string_view>

#if defined(__linux__)
#include <execinfo.h>
#include <signal.h>
#include <unistd.h>

#include <cstddef>
#include <cstdlib>

namespace {

alignas(16) char handler_stack[64 * 1024];  // a stack overflow leaves no room on the normal stack

void write_all(const char* text, std::size_t length) {
    while (length > 0) {
        const ssize_t written = write(STDERR_FILENO, text, length);
        if (written <= 0) return;
        text += written;
        length -= static_cast<std::size_t>(written);
    }
}

void on_fatal_signal(int signal_number, siginfo_t*, void*) {
    char banner[] = "fatal signal 00\n";
    banner[13] = static_cast<char>('0' + (signal_number / 10) % 10);
    banner[14] = static_cast<char>('0' + signal_number % 10);
    write_all(banner, sizeof banner - 1);
    void* frames[64];
    const int count = backtrace(frames, 64);
    backtrace_symbols_fd(frames, count, STDERR_FILENO);  // writes to the descriptor, no malloc
    // SA_RESETHAND restored the default action. Returning re-executes the faulting instruction
    // (or lets abort() finish), and the kernel then writes the core with the original context.
}

bool install_crash_handler() {
    void* warm_up[1];
    backtrace(warm_up, 1);  // loads the unwinder now, so the handler does not allocate (backtrace(3))

    stack_t alternate{};
    alternate.ss_sp = handler_stack;
    alternate.ss_size = sizeof handler_stack;
    if (sigaltstack(&alternate, nullptr) != 0) return false;  // per thread: call on every thread

    struct sigaction action {};
    action.sa_sigaction = on_fatal_signal;
    action.sa_flags = SA_SIGINFO | SA_ONSTACK | SA_RESETHAND;
    sigemptyset(&action.sa_mask);
    for (const int signal_number : {SIGSEGV, SIGBUS, SIGILL, SIGFPE, SIGABRT}) {
        if (sigaction(signal_number, &action, nullptr) != 0) return false;
    }
    return true;
}

}  // namespace

// External linkage: -rdynamic puts the name in the dynamic symbol table, where
// backtrace_symbols_fd finds it. Functions with internal linkage print as bare addresses.
[[gnu::noinline]] void store_through(int* target, int value) { *target = value; }

int main(int argc, char** argv) {
    if (!install_crash_handler()) return 1;
    const std::string_view which = argc > 1 ? argv[1] : "";
    if (which == "crash") {
        int* volatile nowhere = nullptr;
        store_through(nowhere, 1);
    }
    if (which == "abort") std::abort();
    std::puts("handler installed, nothing failed");
    return 0;
}
#else
int main(int, char**) {
    std::puts("this example uses POSIX signals and needs Linux");
    return 0;
}
#endif
```

Run with `crash` on Compiler Explorer (GCC 16.2 and Clang 23.1, linked with `-rdynamic`), it writes
"fatal signal 11", then one line per frame in the form `module(mangled_function+offset)[address]`,
and the process then dies from `SIGSEGV` (exit status 139), so a core is still produced. With
`abort`, "fatal signal 06", frames through `abort` and `gsignal`, and status 134. A first version
kept `store_through` in an unnamed namespace, and its frame printed as a bare address.

What this handler deliberately does not do, and why:

- No `printf`, no `std::string`, no `std::stacktrace`, no `new`: none is async-signal-safe.
- No symbolisation to file and line. `backtrace_symbols_fd` prints `module(function+offset)
  [address]` using the dynamic symbol table (`-rdynamic` exports the executable's functions);
  resolve lines offline with section 5.
- No attempt to flush application buffers or shut down cleanly: the state is unknown.
- The alternate stack is per thread: every thread that should survive a stack overflow long
  enough to report needs its own `sigaltstack`.
- `backtrace()` itself assumes a sane stack; man-pages notes that omitted frame pointers and
  tail calls can hide frames.

For a fleet, the robust design moves the work out of the crashing process: Crashpad (Chromium's
crash-reporting system; Breakpad is the older project with the same purpose) runs a separate handler process that writes a minidump
of the crashed one and uploads it; minidumps are small because they hold stacks and selected memory
only, and they are symbolised on a server with symbol files produced at build time. Its
documentation and that of the service that receives the dumps decide the details; treat a minidump
as sensitive, since stack memory contains user data and secrets.

## 7. System-call and library traces as evidence

Not every failure needs a debugger. `strace` shows what the process asked the kernel and what the
kernel answered.

```bash
# not executed here; options from strace(1) and ltrace(1)
strace -f -tt -T -e trace=%network,%file -o trace.txt ./app   # follow threads and children, timestamps, time in call
strace -f -c -p 12345                                         # attach, count calls and errors; Ctrl-C prints the table
strace -f -e trace=%memory -k -p 12345                        # memory calls with a stack trace for each
ltrace -e malloc -e free ./app                                # library calls through the PLT
```

- Classes are written with a percent sign in current strace: `%file`, `%network`, `%process`,
  `%memory`, `%signal`, `%ipc`, `%desc`.
- `strace` stops the traced thread twice per system call through `ptrace`. The slowdown is large
  for call-heavy code and it changes timing: fine for "which file does it fail to open", wrong for
  anything latency-related and for finding races. `perf trace` and eBPF tools observe system calls
  with far less disturbance.
- Attaching needs the same `ptrace` permission as a debugger, and a process can have only one
  tracer: not while GDB or `rr` is attached.
- `ldd` runs the dynamic loader on the file to resolve its libraries; ldd(1) itself warns never to
  use it on an untrusted executable, because that can execute code from the file. Use
  `objdump -p file | grep NEEDED` or `readelf -d file` to list dependencies of a binary you do not
  trust.

## Sources

- Linux man-pages: core(5), proc_pid_coredump_filter(5), getrlimit(2), madvise(2), sigaction(2),
  sigaltstack(2), signal-safety(7), backtrace(3), dl_iterate_phdr(3), elf(5), ldd(1), strace(1),
  ltrace(1), gcore(1), gstack(1); https://man7.org/linux/man-pages/
- systemd: coredumpctl(1), systemd-coredump(8), coredump.conf(5).
- "Debugging with GDB" (GDB 18): Separate Debug Files, MiniDebugInfo, Index Files, Core File
  Generation, Debuginfod, Debuginfod Settings, Signals, Files.
- GNU binutils manual pages: readelf(1), objcopy(1), ld(1), addr2line(1); dwz(1).
- elfutils 0.198: debuginfod(8), debuginfod-find(1), `src/stack.c` (options of `eu-stack`);
  https://sourceware.org/elfutils/
- GCC 16.2 manual: "Options for Debugging Your Program", "Options for Code Generation Conventions"
  (`-fasynchronous-unwind-tables`); libstdc++ manual, "Using: Linking" (`-lstdc++exp`) and the
  C++23 status table.
- LLVM 23.1: llvm-symbolizer, llvm-dwarfdump command guides; libc++ 23.1 C++23 status.
- DWARF: "DWARF Version 5" summary of changes; https://dwarfstd.org/dwarf5std.html
- cppreference: `<stacktrace>`, `std::basic_stacktrace`, compiler support for C++23.
- Crashpad and Breakpad project documentation (chromium.googlesource.com/crashpad/crashpad,
  github.com/google/breakpad).
