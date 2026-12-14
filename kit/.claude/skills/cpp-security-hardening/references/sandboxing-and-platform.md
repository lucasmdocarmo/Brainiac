# Sandboxing, privilege, WebAssembly, and the kernel protections user space meets

Checked on 2026-11-30 against the Linux man-pages 6.19 (`seccomp(2)`, `PR_SET_NO_NEW_PRIVS(2const)`,
`capabilities(7)`, `namespaces(7)`, `landlock(7)`, `io_uring_enter(2)`), the kernel documentation
(Landlock, seccomp, No New Privileges, Yama, mseal, Spectre side channels, kernel parameters,
`sysctl/kernel`, `sysctl/vm`), the glibc NEWS file, the WebAssembly security page, the Wasmtime
documentation and C API headers, and the wasi-sdk and emsdk release lists. The program in
section 3 was compiled without warnings and run on GCC 16.2 and Clang 23.1 (libstdc++ and libc++)
on Compiler Explorer's Linux machines, and under ASan and UBSan with leak detection off (section
3 explains why); on MSVC 19.51 it compiles to its non-Linux branch. Linux is the platform covered;
Windows and macOS sandboxing were not examined. Every machine-wide setting below belongs to the
administrator: describe it, do not change it.

## 1. The shape of a sandboxed service

A sandbox limits what a compromised process can do next. The defects of
`memory-safety-bug-classes.md` turn into "the attacker runs code inside this process"; the sandbox
decides whether that also means "reads the private keys on disk", "opens a connection to the
internet" or "attaches to a neighbouring process".

The order that works:

1. **Start-up, with privileges**: read configuration and keys, open the log, bind and connect
   sockets, map and lock memory, set CPU affinity and scheduling policy.
2. **Drop what is no longer needed**: switch to an unprivileged user, drop capabilities, set
   `no_new_privs`.
3. **Restrict**: Landlock for the file system, a seccomp filter for system calls.
4. **Only then accept input.**

Landlock's documentation states that files and directories opened before the sandboxing are not
subject to its restrictions, so a descriptor opened in step 1 stays usable. That suits a
low-latency process: everything the hot path touches is opened, mapped and locked before step 3,
and nothing on the hot path needs a privilege at all.

## 2. The mechanisms

| Mechanism | What it limits | Who sets it | Notes |
|---|---|---|---|
| `prctl(PR_SET_NO_NEW_PRIVS, 1)` | `execve` can no longer grant privileges (set-user-ID bits, file capabilities) | the process itself | inherited across `fork`, `clone` and `execve`, cannot be unset; required before an unprivileged process may install a seccomp filter (`EACCES` otherwise) or a Landlock ruleset |
| capabilities | the parts of root's power a process holds, one by one | the binary's file capabilities or the launcher; the process can drop them | latency work commonly needs `CAP_IPC_LOCK` (lock memory, huge pages), `CAP_SYS_NICE` (real-time policies), `CAP_NET_RAW` (raw and packet sockets); keep only those, and only as long as needed. `CAP_SYS_ADMIN` is the one the man page calls "overloaded": never the answer to "it needs a privilege" |
| namespaces | what the process can see: mounts, process IDs, network, IPC, host name, user IDs, cgroups, clocks | a launcher or container runtime | creating most namespace types requires `CAP_SYS_ADMIN`; a user namespace needs no privilege since Linux 3.8. Containers in outline: `.claude/skills/cpp-os-kernel-tuning/SKILL.md` |
| seccomp-bpf | which system calls, with which arguments, the process may make | the process itself, or the launcher before `execve` | section 4 |
| Landlock | file-system access below chosen directories; TCP bind and connect (ABI 4); abstract Unix sockets and signals (ABI 6) | the process itself, unprivileged | Linux 5.13 and later, if built in and enabled at boot (`lsm=` must list it); section 3 |
| SELinux, AppArmor | the whole system's mandatory access policy | the administrator | a policy for the service is a deployment artefact, written with the operations team |

## 3. An example: no new privileges, Landlock, seccomp

<!-- test: gcc | -g -O1 -fsanitize=address,undefined -fno-sanitize-recover=all | env ASAN_OPTIONS=detect_leaks=0 | expect /socket refused with EPERM=1/ | exit 0 -->
<!-- test: clang | -g -O1 -fsanitize=address,undefined -fno-sanitize-recover=all | env ASAN_OPTIONS=detect_leaks=0 | expect /socket refused with EPERM=1/ | exit 0 -->
```cpp
// C++20
// Linux: after start-up and before the first input, give up the ability to gain privileges,
// confine file access with Landlock (best effort across kernel versions), and remove the
// system calls this process never needs with a seccomp filter.
#include <cstdio>

#if defined(__linux__)
#include <cerrno>
#include <cstddef>
#include <cstdint>
#include <fcntl.h>
#include <linux/audit.h>
#include <linux/filter.h>
#include <linux/landlock.h>
#include <linux/seccomp.h>
#include <sys/prctl.h>
#include <sys/socket.h>
#include <sys/syscall.h>
#include <unistd.h>

#if defined(__x86_64__)
constexpr std::uint32_t native_arch = AUDIT_ARCH_X86_64;
constexpr std::uint32_t x32_bit = 0x40000000U;            // __X32_SYSCALL_BIT: x32 shares the arch value
#elif defined(__aarch64__)
constexpr std::uint32_t native_arch = AUDIT_ARCH_AARCH64;
constexpr std::uint32_t x32_bit = 0;
#else
#error "add the AUDIT_ARCH_* value for this architecture"
#endif

// Set once, inherited by children, never cleared: execve can no longer grant privileges.
// Required before an unprivileged process may install a seccomp filter or a Landlock ruleset.
[[nodiscard]] bool forbid_new_privileges() { return prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) == 0; }

// 0 when the kernel has no Landlock (ENOSYS) or it is disabled (EOPNOTSUPP).
[[nodiscard]] int landlock_abi() {
    const long abi = syscall(SYS_landlock_create_ruleset, nullptr, 0, LANDLOCK_CREATE_RULESET_VERSION);
    return abi < 0 ? 0 : static_cast<int>(abi);
}

// Handles every file-system right this kernel and these headers know, and grants back only
// reading below `readable_directory`. A right that is not handled is not restricted at all.
[[nodiscard]] bool confine_files_to(const char* readable_directory, int abi) {
    std::uint64_t handled =
        LANDLOCK_ACCESS_FS_EXECUTE | LANDLOCK_ACCESS_FS_WRITE_FILE | LANDLOCK_ACCESS_FS_READ_FILE |
        LANDLOCK_ACCESS_FS_READ_DIR | LANDLOCK_ACCESS_FS_REMOVE_DIR | LANDLOCK_ACCESS_FS_REMOVE_FILE |
        LANDLOCK_ACCESS_FS_MAKE_CHAR | LANDLOCK_ACCESS_FS_MAKE_DIR | LANDLOCK_ACCESS_FS_MAKE_REG |
        LANDLOCK_ACCESS_FS_MAKE_SOCK | LANDLOCK_ACCESS_FS_MAKE_FIFO | LANDLOCK_ACCESS_FS_MAKE_BLOCK |
        LANDLOCK_ACCESS_FS_MAKE_SYM;                                        // ABI 1 (Linux 5.13)
#if defined(LANDLOCK_ACCESS_FS_REFER)
    if (abi >= 2) { handled |= LANDLOCK_ACCESS_FS_REFER; }                 // ABI 2 (5.19)
#endif
#if defined(LANDLOCK_ACCESS_FS_TRUNCATE)
    if (abi >= 3) { handled |= LANDLOCK_ACCESS_FS_TRUNCATE; }              // ABI 3 (6.2)
#endif
#if defined(LANDLOCK_ACCESS_FS_IOCTL_DEV)
    if (abi >= 5) { handled |= LANDLOCK_ACCESS_FS_IOCTL_DEV; }             // ABI 5 (6.10)
#endif
#if defined(LANDLOCK_ACCESS_FS_RESOLVE_UNIX)
    if (abi >= 9) { handled |= LANDLOCK_ACCESS_FS_RESOLVE_UNIX; }          // ABI 9 (7.1)
#endif
    landlock_ruleset_attr ruleset{};
    ruleset.handled_access_fs = handled;
    const int ruleset_fd = static_cast<int>(syscall(SYS_landlock_create_ruleset, &ruleset, sizeof ruleset, 0));
    if (ruleset_fd < 0) { return false; }

    landlock_path_beneath_attr allowed{};
    allowed.allowed_access = LANDLOCK_ACCESS_FS_READ_FILE | LANDLOCK_ACCESS_FS_READ_DIR;
    allowed.parent_fd = open(readable_directory, O_PATH | O_CLOEXEC);
    bool ok = allowed.parent_fd >= 0 &&
              syscall(SYS_landlock_add_rule, ruleset_fd, LANDLOCK_RULE_PATH_BENEATH, &allowed, 0) == 0;
    if (allowed.parent_fd >= 0 && close(allowed.parent_fd) != 0) { ok = false; }
    ok = ok && syscall(SYS_landlock_restrict_self, ruleset_fd, 0) == 0;
    const bool closed = close(ruleset_fd) == 0;                            // every result is checked
    return ok && closed;
}

// Kills the process on a foreign architecture or an x32 call, makes socket(2) and
// io_uring_setup(2) fail with EPERM, allows the rest. A production filter is an allow-list.
[[nodiscard]] bool refuse_new_sockets() {
    sock_filter program[] = {
        BPF_STMT(BPF_LD | BPF_W | BPF_ABS, offsetof(seccomp_data, arch)),
        BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, native_arch, 1, 0),
        BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_KILL_PROCESS),
        BPF_STMT(BPF_LD | BPF_W | BPF_ABS, offsetof(seccomp_data, nr)),
        BPF_JUMP(BPF_JMP | BPF_JGE | BPF_K, x32_bit == 0 ? 0xFFFFFFFFU : x32_bit, 0, 1),
        BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_KILL_PROCESS),
        BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, SYS_socket, 1, 0),
        BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, SYS_io_uring_setup, 0, 1),     // io_uring can open sockets too
        BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ERRNO | (EPERM & SECCOMP_RET_DATA)),
        BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ALLOW),
    };
    const sock_fprog filter{static_cast<unsigned short>(sizeof program / sizeof program[0]), program};
    return syscall(SYS_seccomp, SECCOMP_SET_MODE_FILTER, SECCOMP_FILTER_FLAG_TSYNC, &filter) == 0;
}

[[nodiscard]] bool can_open(const char* path) {
    const int fd = open(path, O_RDONLY | O_CLOEXEC);
    if (fd < 0) { return false; }
    return close(fd) == 0;
}

int main() {
    if (!forbid_new_privileges()) { return 1; }
    std::printf("before: /usr/lib/os-release=%d /etc/passwd=%d\n", can_open("/usr/lib/os-release"),
                can_open("/etc/passwd"));
    const int abi = landlock_abi();
    std::printf("landlock_abi=%d\n", abi);
    if (abi > 0) {
        if (!confine_files_to("/usr", abi)) { return 2; }
        std::printf("after landlock: /usr/lib/os-release=%d /etc/passwd=%d\n", can_open("/usr/lib/os-release"),
                    can_open("/etc/passwd"));
    }
    if (!refuse_new_sockets()) { return 3; }
    const int fd = socket(AF_INET, SOCK_STREAM, 0);
    const bool refused = fd < 0 && errno == EPERM;
    if (fd >= 0 && close(fd) != 0) { return 5; }
    std::printf("after seccomp: socket refused with EPERM=%d\n", refused);
    return refused ? 0 : 4;
}
#else
int main() {
    std::puts("Linux only");
    return 0;
}
#endif
```

Measured on Compiler Explorer (GCC and Clang): `landlock_abi=8`; before the ruleset both files
open, after it `/usr/lib/os-release` opens and `/etc/passwd` does not; after the filter,
`socket` fails with `EPERM`.

Points the example makes:

- **Landlock is best effort by design.** The kernel documentation asks programs to query the ABI
  version and use the rights it supports; landlock(7) lists them (ABI 1 in Linux 5.13, 2 in
  5.19, 3 in 6.2, 4 in 6.7, 5 in 6.10, 6 in 6.12, 7 in 6.15, 8 in 7.0, 9 in 7.1). ABI 7 and 8 add
  flags for `landlock_restrict_self`, not rights; ABI 9 adds the file-system right
  `LANDLOCK_ACCESS_FS_RESOLVE_UNIX`. A right that is not in `handled_access_fs` is simply not
  restricted: handling only the ABI 1 set on a newer kernel leaves, for example, truncation
  allowed everywhere.
- **The sandbox also binds your tools.** Under ASan, LeakSanitizer failed at exit ("Can't open
  /proc/2/task for reading") because Landlock had removed access to `/proc`; the measured runs
  above used `ASAN_OPTIONS=detect_leaks=0`. Debuggers, profilers and crash handlers meet the
  same walls; decide per build which sandbox applies, and test the production sandbox in a build
  without the sanitizers too.
- **The filter here is a deny-list for illustration.** Production filters allow a list and deny
  the rest, and the list comes from observing the real workload (`strace -f -c`, not executed
  here) plus a review of each call.

## 4. seccomp: what a filter does and does not see

- **Architecture first.** Check `seccomp_data.arch` before interpreting `nr`. On x86-64 the x32
  ABI uses the same `AUDIT_ARCH_X86_64` value and marks its calls with `__X32_SYSCALL_BIT`; the
  man page warns that a deny-list that ignores the bit can be bypassed.
- **Calls served by the vDSO** (`clock_gettime`, `gettimeofday`, `time` on many architectures)
  never enter the kernel, so a filter has no effect on them. That is also why they are the
  timestamp source of choice on a hot path.
- **io_uring operations are not system calls.** A filter sees `io_uring_setup` and
  `io_uring_enter`, not the operations submitted through the ring; `IORING_OP_SOCKET` (Linux
  5.19) creates a socket. A filter that forbids `socket` must also forbid `io_uring_setup`, or
  the process must not have a ring.
- **Every filter runs on every system call** (the man page: if several are installed, "they are
  all executed"). The cost is per call; a hot path that makes no system calls does not pay it.
  Filters are limited to 4096 instructions each (`BPF_MAXINSNS`).
- **`SECCOMP_FILTER_FLAG_TSYNC`** applies the filter to every thread of the process. Without it,
  threads started earlier keep running unfiltered.
- **`SECCOMP_RET_KILL_PROCESS`** (Linux 4.14) kills the whole process; the older
  `SECCOMP_RET_KILL_THREAD` kills one thread and leaves the rest running in a state nobody
  planned for.
- **libseccomp** generates these BPF programs from a function-call interface; it is the usual
  choice once the filter grows past a handful of rules.

**Speculation mitigations can follow a filter.** On x86 the kernel parameters
`spectre_v2_user=seccomp` and `spec_store_bypass_disable=seccomp` make every seccomp-filtered
thread enable the corresponding mitigation unless it opts out; the documented defaults are
`prctl`, which do not. `/sys/devices/system/cpu/vulnerabilities/spectre_v2` shows the active
policy ("IBPB: conditional" and "STIBP: conditional" apply to seccomp or explicitly restricted
tasks). Read it on the production machine before benchmarking a sandboxed process, and compare
the latency distribution with and without the filter. `SECCOMP_FILTER_FLAG_SPEC_ALLOW` (Linux
4.17) is the opt-out for the speculative store bypass mitigation; whether to use it is a security
decision, not a tuning knob.

## 5. WebAssembly as a sandbox, in outline

Compiling a component to WebAssembly and running it inside the process is a way to run code you
do not trust (a customer's strategy, a plug-in, a parser of a hostile format) without giving it
the process.

What the WebAssembly security model provides, per its specification site:

- each module runs in a sandbox and can reach the host only through the functions the host
  imports into it;
- control flow is structured and call targets are type-checked, so code injection and
  control-flow hijacking are not possible from inside;
- the call stack is protected: the page calls it "invulnerable to buffer overflows in the
  module heap", so returns go where they should.

What it does not provide: **memory safety inside the module.** Linear memory is bounds-checked as
a whole region, not per object, so a C++ buffer overflow inside the module still corrupts the
module's own data; the same page notes that other bug classes are not prevented. Compile the
module with the same care and the same tests as native code.

| Piece | State on 2026-11-30 | Role |
|---|---|---|
| wasi-sdk | release 34 (2026-08-25) | Clang-based toolchain for WASI targets |
| Emscripten (emsdk) | 7.0.1 | toolchain for browsers and Node.js, with JavaScript glue |
| Wasmtime | 51.0.0 (2026-11-20) | runtime; C API in `wasm.h` and `wasmtime.h`, C++ API in `wasmtime.hh` |

Embedding controls in Wasmtime's C API (header names from its repository): fuel metering
(`wasmtime_config_consume_fuel_set`, `wasmtime_context_set_fuel`), epoch-based interruption
(`wasmtime_config_epoch_interruption_set`, `wasmtime_context_set_epoch_deadline`), and resource
limits per store (`wasmtime_store_limiter`: memory size, table elements, instances). WASI starts
a module with no ambient authority: it can do only what the host grants, such as access to the
directories the host preopens (wasi.dev). Wasmtime's security page describes its defence in
depth: a guard region before linear memories, guard pages on stacks, and Spectre mitigations for
table bounds checks; with its default memory configuration, out-of-bounds accesses to linear
memory are caught by page faults rather than explicit bounds checks.

Hot-path cost: a call across the boundary, the copying of arguments into linear memory, and
whatever bounds checks the configuration needs. Measure the component in its runtime with the
latency harness before putting it on a path with a budget.

## 6. Kernel protections that user space meets

| Setting | What it does | Effect on a C++ service |
|---|---|---|
| `kernel.randomize_va_space` | ASLR: 0 off, 1 stack, mmap, vDSO and PIE code, 2 also the heap | `compiler-linker-hardening.md` section 4 |
| `kernel.yama.ptrace_scope` | 0 classic, 1 only descendants can be attached, 2 only with `CAP_SYS_PTRACE`, 3 no attach | attaching a debugger or `strace` to a running process; LeakSanitizer's own error message names this setting. A non-dumpable process (`PR_SET_DUMPABLE` 0) cannot be attached with `PTRACE_ATTACH` regardless |
| `kernel.kptr_restrict`, `kernel.dmesg_restrict` | hide kernel addresses and the kernel log from unprivileged users | symbolising kernel stacks needs privilege |
| `kernel.perf_event_paranoid` | default 2: unprivileged users see their own user-space events only | profiling set-up (`.claude/skills/cpp-profiling-observability/SKILL.md`) |
| `kernel.unprivileged_bpf_disabled` | 1 or 2: `bpf()` needs `CAP_BPF` or `CAP_SYS_ADMIN` | eBPF tooling needs privilege |
| `kernel.io_uring_disabled` | 1: unprivileged processes outside `io_uring_group` cannot create rings; 2: nobody can | io_uring event loops fail with `EPERM`: probe and fall back (`.claude/skills/cpp-low-latency-networking/SKILL.md`) |
| `vm.mmap_min_addr` | the lowest address user space may map; the documentation's reason is kernel null-dereference bugs, and it notes the value is 0 (no protection) unless set | a program that maps low addresses on purpose fails |
| shadow stack (x86 CET) | hardware return-address check for processes that enable it | `compiler-linker-hardening.md` section 3 |
| `mseal` | seals a mapping against `munmap`, `mmap` over it, `mremap`, `mprotect` and some destructive `madvise` operations | glibc 2.43 added the wrapper; the kernel returns `ENOSYS` where it is not implemented. The kernel documentation warns not to seal memory obtained from `malloc` |
| `/sys/devices/system/cpu/vulnerabilities/*` | which CPU vulnerabilities apply and which mitigations are on | the cost of kernel entries and context switches on this machine (section 4) |

## 7. Checklist

- Everything the process needs is opened, mapped, bound and locked before the sandbox goes up,
  and the sandbox goes up before the first input.
- `no_new_privs` is set; only the capabilities still needed remain, and none of them is
  `CAP_SYS_ADMIN`.
- The Landlock ruleset handles every right the running kernel supports; the code degrades
  explicitly when Landlock is absent, and logs that it did.
- The seccomp filter checks the architecture, handles x32, is an allow-list, uses TSYNC and
  `KILL_PROCESS`, and covers io_uring if the process may create rings.
- The sandboxed binary was benchmarked with the sandbox on, on a machine whose speculation
  policy matches production.
- Sanitizer and debugging builds have a documented sandbox configuration.

## Sources

- Linux man-pages 6.19: `seccomp(2)`, `PR_SET_NO_NEW_PRIVS(2const)`, `PR_SET_DUMPABLE(2const)`,
  `capabilities(7)`, `namespaces(7)`, `landlock(7)`, `io_uring_enter(2)`.
- Kernel documentation (docs.kernel.org, 7.4.0-rc4 build): "Landlock: unprivileged access
  control", "Seccomp BPF", "No New Privileges Flag", "Yama", "Introduction of mseal", "Spectre
  Side Channels", "The kernel's command-line parameters" (`spectre_v2_user`,
  `spec_store_bypass_disable`), `admin-guide/sysctl/kernel`, `admin-guide/sysctl/vm`.
- glibc NEWS (2.43: `mseal`).
- WebAssembly: "Security" (https://webassembly.org/docs/security/).
- Wasmtime: "Security", CLI options, C API headers `wasmtime/config.h` and `wasmtime/store.h`
  (https://github.com/bytecodealliance/wasmtime), release 51.0.0.
- wasi-sdk release 34; emsdk tags (7.0.1).
- libseccomp README (https://github.com/seccomp/libseccomp).
