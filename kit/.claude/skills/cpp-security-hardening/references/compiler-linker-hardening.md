# Compiler and linker hardening: each flag, what it stops, what it costs, how to verify it

Checked on 2026-11-27 (examples re-run and claims re-checked on 2026-11-30)
against the GCC 16.2 manual, the Clang 23.1 documentation, the GNU ld
manual page, Microsoft Learn, the Linux kernel documentation, the glibc manual and the OpenSSF
"Compiler Options Hardening Guide for C and C++". The `readelf` outputs and the run-time messages
quoted were produced on Compiler Explorer with GCC 16.2 and Clang 23.1 (x86-64, glibc 2.39).
The short flag table for build files is in
`.claude/skills/cpp-build-tooling/references/warnings-hardening-sanitizers.md`; this file explains
each mechanism at the level needed to decide and to review.

These options do not remove defects. They assume the attacker already has one (an overflow, a
dangling pointer) and make the step from "memory was corrupted" to "the attacker runs code or
reads secrets" fail, or turn it into an immediate, clean termination. Whether to enable one is the
repo's decision (`.claude/rules/cpp/security.md`); propose, measure, then change the release preset.

## 1. What each mitigation is for

| Attacker's step | Mitigation that breaks it |
|---|---|
| overwrite a return address through a stack buffer | stack protector; shadow stack (CET, GCS); PAC return-address signing |
| jump over the stack guard page with one large allocation | stack clash protection |
| overflow a buffer through a libc call | `_FORTIFY_SOURCE` |
| know where code and data are | PIE with ASLR |
| run injected bytes as code | non-executable stack and data (`-z noexecstack`, `/NXCOMPAT`) |
| overwrite a GOT entry or another relocated pointer | RELRO with `-z now` |
| redirect an indirect call or a virtual call | Clang CFI, Control Flow Guard, IBT, BTI |
| chain existing code fragments ending in `ret` | shadow stack, PAC; fewer usable fragments with `-fzero-call-used-regs` |
| read stale stack contents through an uninitialised variable | `-ftrivial-auto-var-init`, C++26 |
| leak data through speculative execution | Spectre options (section 6) |

## 2. GCC and Clang on Linux: source-level instrumentation

### `_FORTIFY_SOURCE`

A glibc feature-test macro (not a compiler option): with it, calls such as `memcpy`, `strcpy`,
`sprintf`, `read` are replaced by checking variants when the compiler knows the size of the
destination object. A violation prints `*** buffer overflow detected ***` and aborts (measured).

- Levels (`feature_test_macros(7)`): **1** checks that should not change conforming programs;
  **2** adds checks under which some conforming programs may fail; **3** also covers
  destinations whose size is only known as an expression at run time, such as a `malloc` with a
  variable size. Level 3 needs GCC 12 or Clang 9 and glibc 2.33.
- It needs optimisation (`-O1` or higher). GCC with `-fhardened -O0` says so:
  "'_FORTIFY_SOURCE' is not enabled by '-fhardened' because optimizations are turned off"
  (measured).
- Distribution compilers often predefine it; the OpenSSF guide therefore writes
  `-U_FORTIFY_SOURCE -D_FORTIFY_SOURCE=3` to avoid a redefinition warning.
- It protects calls into libc, not a hand-written loop and not `std::copy` into a raw buffer.
- Cost (OpenSSF guide): levels 1 and 2 are expected to be negligible, about 0.1%; level 3 can
  cost more where fortified calls are hot, because the object size has to be computed at run time.

### Stack protector

A guard value is placed between the locals and the return address when the function is entered
and compared before it returns; a mismatch prints `*** stack smashing detected ***` and aborts
(measured).

| Option | Functions instrumented (GCC manual) |
|---|---|
| `-fstack-protector` | those that call `alloca` or have buffers of 8 bytes or more |
| `-fstack-protector-strong` | additionally those with any local array or with a reference to a local's address |
| `-fstack-protector-all` | all |
| `-fstack-protector-explicit` | only those with the `stack_protect` attribute |

Clang's heuristic for the plain option is character arrays larger than `ssp-buffer-size`
(default 8) and `alloca`; `-strong` covers arrays of any type and size, `alloca` and
address-taken locals. `no_stack_protector` exempts one function on both compilers.

- It detects a linear overwrite that reaches the guard, at function exit. An overflow that
  corrupts a neighbouring local and is used before the function returns is not stopped, and a
  write that skips the guard (an index, not a run) is not seen.
- Cost: a load and a store on entry, a load, compare and branch on exit, in each instrumented
  function. The OpenSSF guide recommends `-strong` as the balance; `-all` puts the sequence into
  every small function and is the variant to keep away from latency-sensitive code.

### `-fstack-clash-protection`

The compiler touches each page of a large stack allocation in order, so the allocation cannot
step over the guard page into another mapping (GCC manual). GCC notes that most targets do not
fully support it, and that `-fstack-check` is a different option meant for Ada that does not
protect against this attack.

- Cost (OpenSSF guide): none observed for functions that allocate less than the guard gap at a
  time; functions with large frames or large `alloca` or variable-length allocations get probe
  loops. A hot function with a multi-page frame is a design smell independent of this flag.

### `-ftrivial-auto-var-init=zero`, `-fzero-call-used-regs`, `-fstrict-flex-arrays`

- `-ftrivial-auto-var-init`: see `hardened-library-and-language.md` section 5 for the semantics,
  the difference between GCC and Clang, and the cost of clearing large buffers.
- `-fzero-call-used-regs=choice` clears call-clobbered registers at function return, to remove
  leftover values and reduce what return-oriented code can use. GCC's default is `skip`; Clang
  supports it on AArch64, RISC-V and x86. The OpenSSF guide suggests `used-gpr` and notes a
  possible performance impact: it adds instructions to every return.
- `-fstrict-flex-arrays=3` makes only a trailing `[]` a flexible array member, so that
  `_FORTIFY_SOURCE` and `-fsanitize=bounds` can treat `char buf[1]` at the end of a struct as one
  element (GCC 13, Clang 16 per the OpenSSF guide). It breaks code that relies on the old idiom.

## 3. Control flow: CET, branch protection, Clang CFI

### x86: `-fcf-protection`

`-fcf-protection=full` (the meaning of the bare option) is `branch` plus `return` (GCC manual):

- **branch (IBT)**: the compiler emits `endbr64` at every valid indirect-branch target; with
  enforcement, an indirect jump or call to anything else faults.
- **return (shadow stack)**: no extra code in normal functions; the binary is marked as
  compatible, and the CPU keeps a second, protected copy of each return address and compares on
  `ret`.

The macro `__CET__` is 1 for branch, 2 for return, 3 for both (measured: 3 with `-fhardened`).
What is actually enforced is decided elsewhere:

- The linker marks the output IBT- or SHSTK-compatible only if **every** input object carries the
  note. One assembly file or prebuilt library without it silently clears the property.
  `-Wl,-z,cet-report=error` turns that into a link error (GNU ld).
- The Linux kernel documentation states that the 64-bit kernel supports user-space shadow stack
  and kernel IBT only: **user-space IBT is not enforced by Linux**. Shadow stack additionally
  needs CPU support (`user_shstk` in `/proc/cpuinfo`), a kernel built with it, and a C library
  that enables it; glibc controls it with the tunable `glibc.cpu.x86_shstk` (`on`, `off`,
  `permissive`). `/proc/<pid>/status` shows `x86_Thread_features: shstk` for a thread that has it.
- Cost: `endbr64` is a four-byte instruction that executes as a no-op where IBT is not enforced;
  the OpenSSF guide calls the performance implications "typically mild due to hardware
  assistance". Code that manipulates return addresses (hand-written context switches, some
  coroutine and fibre libraries, unwinders) must be shadow-stack aware.

### AArch64: `-mbranch-protection`

Default `none`. `standard` enables every feature at its standard level (GCC manual):

- `pac-ret`: return addresses saved to memory are signed with a key and checked before return
  (`+leaf` includes leaf functions, `+b-key` uses the B key). Armv8.3 pointer authentication; the
  keys are per process and preserved across `fork` (kernel documentation).
- `bti`: branch target identification, the counterpart of IBT.
- `gcs`: code compatible with the guarded control stack, the counterpart of the shadow stack.

Not measured here (the compilers on Compiler Explorer used for this skill target x86-64).

### Clang CFI: `-fsanitize=cfi`

Compile-time-computed sets of valid targets, checked before each indirect or virtual call and
before casts. Schemes (Clang documentation): `cfi-vcall`, `cfi-nvcall`, `cfi-derived-cast`,
`cfi-unrelated-cast`, `cfi-icall`, `cfi-mfcall`, and `cfi-cast-strict`.

- **It requires LTO** (`-flto` or `-flto=thin`), and the cast and virtual-call schemes require a
  `-fvisibility=` option, normally `hidden`. Without them the driver refuses: "invalid argument
  '-fsanitize=cfi' only allowed with '-flto'" and "... only allowed with '-fvisibility='"
  (measured).
- Every translation unit that defines a virtual function of a checked class must be built with
  LTO and linked statically into the same module. Classes that cross a shared-library boundary
  need the cross-DSO mode, which the documentation describes as experimental with an unstable ABI.
- A violation traps by default (exit by `SIGILL`, measured); `-fno-sanitize-trap=cfi` prints a
  diagnostic instead and needs the UBSan run-time.
- Cost: the documentation reports less than 1% measured on the Dromaeo suite with an instrumented
  Chromium, and names `xalancbmk` from SPEC 2006 as the virtual-call-heavy benchmark to look at.
  The larger cost is the build: whole-program LTO for every binary
  (`.claude/skills/cpp-compilers-codegen/SKILL.md`).
- `-fsanitize=kcfi` is a separate indirect-call scheme that needs no LTO; the documentation
  describes it as designed for low-level system software such as operating-system kernels.

Related Clang options: `-fsanitize=safe-stack` moves address-taken locals to a second stack so
that an overflow cannot reach return addresses (the documentation reports less than 0.1% average
overhead and lists compatibility limits); `-fsanitize=shadow-call-stack` keeps return addresses on
a separate stack and is implemented for AArch64, RISC-V and Hexagon, with the AArch64
implementation described as production ready.

## 4. Linker options and the loader

| Option | Effect (GNU ld manual) | Cost |
|---|---|---|
| `-fPIE` and `-pie` | position-independent executable; the kernel can load it at a random base | OpenSSF guide: can affect performance on 32-bit architectures |
| `-Wl,-z,relro` | creates a `PT_GNU_RELRO` segment: the relocated data it covers is made read-only after relocation | none at run time |
| `-Wl,-z,now` | all symbols are resolved when the program starts or the library is loaded, instead of at first call; with `relro` the whole GOT becomes read-only ("full RELRO") | start-up time grows with the number of imported functions |
| `-Wl,-z,noexecstack` | marks the output as not needing an executable stack | none |
| `-Wl,-z,separate-code` | code in its own `PT_LOAD` segment on pages disjoint from data | a little file size and address space |
| `-Wl,-z,nodlopen` | the object cannot be loaded with `dlopen` | none |
| `-Wl,--as-needed` | libraries that resolve no symbol are not recorded as dependencies | none |

Points that matter in practice:

- **Lazy binding is the linker's default** ("Lazy binding is the default", GNU ld). With it, the
  first call of each imported function runs the dynamic linker's symbol lookup in the calling
  thread. For a latency-sensitive process `-z now` is therefore a performance option as much as
  a security one: it moves that work to start-up. (`LD_BIND_NOW=1` has the same effect for a
  binary you cannot relink.)
- **Whether a compiler produces a PIE by default is a configuration choice.** Measured: the
  GCC 16.2 on Compiler Explorer produces a non-PIE `EXEC` and does not define `__PIE__`; its
  Clang 23.1 produces a PIE. Distribution compilers are usually configured for PIE. Check, do not
  assume.
- **ASLR is a kernel setting**: `/proc/sys/kernel/randomize_va_space` is 0 (off), 1 (stack, mmap
  base, vDSO and, for PIE, the code) or 2 (also the heap; the default when `CONFIG_COMPAT_BRK` is
  off). A non-PIE executable keeps its code at a fixed address at every setting.
- **An executable stack is a property any one object file can force.** An assembly file without a
  `.note.GNU-stack` section, or a nested-function trampoline, makes the linker mark the stack
  executable; `-Wl,--warn-execstack` and `--error-execstack` report it. Measured: the default
  link shows `GNU_STACK ... RW`, and `-Wl,-z,execstack` shows `RWE`.
- **A hardened executable does not harden its libraries.** Each shared object has its own
  RELRO, its own CET notes and its own stack-protector coverage.

## 5. `-fhardened` and the OpenSSF baseline

GCC 14 and later, GNU/Linux targets only. The GCC 16.2 manual lists what it enables:
`-D_FORTIFY_SOURCE=3` (2 when glibc is older than 2.35), `-D_GLIBCXX_ASSERTIONS`,
`-ftrivial-auto-var-init=zero`, `-fPIE -pie`, `-Wl,-z,relro,-z,now`, `-fstack-protector-strong`,
`-fstack-clash-protection`, and on x86 GNU/Linux `-fcf-protection=full`. The manual says the set
may change between major releases and that `--help=hardened` prints it.

- It does not override an option given explicitly: `-fhardened -fstack-protector` keeps the
  weaker protector. `-Whardened` reports what was not enabled.
- Clang 23.1 has no `-fhardened` in its command-line reference: spell the options out.
- The OpenSSF guide's recommended line for GCC and Clang (version of 2026-08-20, read
  2026-11-30) is:
  `-O2 -Wall -Wformat -Wformat=2 -Wconversion -Wimplicit-fallthrough -Werror=format-security
  -U_FORTIFY_SOURCE -D_FORTIFY_SOURCE=3 -D_GLIBCXX_ASSERTIONS
  -D_LIBCPP_HARDENING_MODE=_LIBCPP_HARDENING_MODE_FAST -fstrict-flex-arrays=3
  -fstack-clash-protection -fstack-protector-strong -Wl,-z,nodlopen -Wl,-z,noexecstack
  -Wl,-z,relro -Wl,-z,now -Wl,--as-needed -Wl,--no-copy-dt-needed-entries`.
  Its table of additions, by situation: `-fPIE -pie` for executables, `-fPIC -shared` for shared
  libraries; on GCC `-Wtrampolines -fzero-init-padding-bits=all`; on x86-64
  `-fcf-protection=full -fzero-call-used-regs=used-gpr`; on AArch64
  `-mbranch-protection=standard -fzero-call-used-regs=used-gpr`; and "for production code"
  `-fno-delete-null-pointer-checks -fno-strict-overflow -fno-strict-aliasing
  -ftrivial-auto-var-init=zero`. Compared with `-fhardened` it adds the warnings,
  `-fstrict-flex-arrays=3`, the register clearing, the extra linker options and the three
  `-fno-*` options. The guide itself notes that `-fno-strict-overflow` prevents some
  optimisations, and `-fno-strict-aliasing` turns off the type-based alias optimisations that the
  GCC manual says `-fstrict-aliasing` (on at `-O2`) activates. On a hot path, measure them like any
  other option (section 9) before adopting them, and do not add them as a side effect of another
  change (`.claude/rules/cpp/performance.md`).
- The guide's warnings are worth having independently of the rest: `-Wformat=2` with
  `-Werror=format-security` (a non-literal format string becomes an error), `-Wconversion`,
  `-Wimplicit-fallthrough`, and on GCC 12 or later `-Wbidi-chars=any` against bidirectional
  control characters hidden in source.

What the build's options actually defined can be printed by the build itself:

<!-- test: gcc | -O2 -fhardened | expect /_FORTIFY_SOURCE=3[\s\S]*stack protector: strong[\s\S]*__PIE__=2[\s\S]*__CET__=3[\s\S]*_GLIBCXX_ASSERTIONS/ | exit 0 -->
<!-- test: gcc | -O2 | expect /not compiled as PIE/ | exit 0 -->
<!-- test: clang | -O2 | expect /__PIE__=2/ | exit 0 -->
<!-- test: clang | -O2 -D_FORTIFY_SOURCE=3 -fstack-protector-strong -fcf-protection=full | expect /_FORTIFY_SOURCE=3[\s\S]*strong[\s\S]*__CET__=3/ | exit 0 -->
```cpp
// C++17
// Prints what the build's hardening options defined. Run it once per configuration.
#include <cstdio>

int main() {
#if defined(_FORTIFY_SOURCE)
    std::printf("_FORTIFY_SOURCE=%d\n", static_cast<int>(_FORTIFY_SOURCE));
#else
    std::puts("_FORTIFY_SOURCE not defined");
#endif
#if defined(__SSP_ALL__)
    std::puts("stack protector: all");
#elif defined(__SSP_STRONG__)
    std::puts("stack protector: strong");
#elif defined(__SSP__)
    std::puts("stack protector: default heuristic");
#else
    std::puts("stack protector: none reported");
#endif
#if defined(__PIE__)
    std::printf("__PIE__=%d\n", static_cast<int>(__PIE__));
#else
    std::puts("not compiled as PIE");
#endif
#if defined(__CET__)
    std::printf("__CET__=%d (1 = branch, 2 = return, 3 = both)\n", static_cast<int>(__CET__));
#endif
#if defined(_GLIBCXX_ASSERTIONS)
    std::puts("_GLIBCXX_ASSERTIONS");
#endif
#if defined(_LIBCPP_HARDENING_MODE)
    std::puts("_LIBCPP_HARDENING_MODE set");
#endif
#if defined(__OPTIMIZE__)
    std::puts("optimising");
#else
    std::puts("not optimising: _FORTIFY_SOURCE has no effect");
#endif
    return 0;
}
```

## 6. Speculative execution (outline)

These address information leaks through the CPU's speculation, not memory corruption, and they
are the most expensive options in this file. Use them where the code handles secrets and runs
attacker-influenced inputs in the same address space, and nowhere else.

| Compiler | Options |
|---|---|
| GCC (x86) | `-mindirect-branch=thunk` and `-mfunction-return=thunk` (retpoline-style thunks for indirect branches and returns), `-mharden-sls=` (straight-line speculation) |
| Clang (x86) | `-mretpoline`, `-mspeculative-load-hardening`, `-mharden-sls=` |
| MSVC | `/Qspectre` (off by default; mitigates "certain Spectre variant 1" patterns; needs the Spectre-mitigated libraries from the installer), `/Qspectre-load` ("the performance impact is high") |

Kernel-side mitigations and their state on a machine are listed under
`/sys/devices/system/cpu/vulnerabilities/`; they are the administrator's.

GCC also has options that guard the evaluation of conditions rather than memory
(`-fharden-compares`, `-fharden-conditional-branches`, `-fharden-control-flow-redundancy`): per
the manual, the first two compute each surviving comparison or branch condition a second time,
reversed, and trap when the results disagree; the third records the path taken through a function
and checks it against the control-flow graph. They add work to every conditional they cover and do
nothing against the memory-corruption classes of this skill.

## 7. MSVC

| Option | Default | Effect (Microsoft Learn) |
|---|---|---|
| `/GS` | on | security cookie in functions with a "GS buffer" (for example an array larger than 4 bytes with more than two elements whose element type is not a pointer); a corrupted cookie ends the process (measured: exit `0xC0000409`) |
| `/sdl` | off | superset of `/GS`: stricter cookie placement, some warnings as errors (C4700, use of an uninitialised local), extra run-time measures |
| `/guard:cf` | off | Control Flow Guard: indirect-call targets are checked against a table. Compiler and linker option. "There's a small runtime cost" |
| `/guard:ehcont` | off | exception-handling continuation metadata, so that the instruction pointer restored during unwinding can be validated; x64, Visual Studio 2019 16.7 and later; meant to go with shadow stacks |
| `/CETCOMPAT` (linker) | off | marks the image compatible with the CET shadow stack; x64 only; Visual Studio 2019 and later |
| `/DYNAMICBASE` (linker) | on | the image can be relocated at load time (ASLR) |
| `/HIGHENTROPYVA` (linker) | on for 64-bit images | 64-bit address-space randomisation; needs `/DYNAMICBASE` |
| `/NXCOMPAT` (linker) | on | compatible with Data Execution Prevention |
| `/Qspectre` | off | section 6 |

Verify with `dumpbin /headers /loadconfig image.exe` (not executed here): a CFG-enabled image
shows `Guard` in the DLL characteristics and "CF Instrumented" and "FID table present" among the
guard flags (Microsoft Learn, `/guard:cf`).

## 8. Verifying an ELF binary

Flags in a build file prove nothing about the artefact: a later option, a toolchain file or one
object without a note can undo them. Check the binary that ships, in CI.

| Property | Command | Hardened result (as measured) |
|---|---|---|
| PIE | `readelf -hW bin` | `Type: DYN (Position-Independent Executable file)`; a non-PIE shows `EXEC (Executable file)` |
| RELRO | `readelf -lW bin` | a `GNU_RELRO` program header |
| immediate binding | `readelf -dW bin` | `(BIND_NOW)` and `(FLAGS_1) Flags: NOW PIE` |
| non-executable stack | `readelf -lW bin` | `GNU_STACK ... RW`; `RWE` means executable |
| CET notes | `readelf -nW bin` | `Properties: x86 feature: IBT, SHSTK` |
| stack protector used | `readelf -sW bin` | a reference to `__stack_chk_fail` |
| fortified calls | `readelf -sW bin` | references to `__*_chk` functions such as `__memcpy_chk` |
| build ID | `readelf -nW bin` | `NT_GNU_BUILD_ID` |

- `GNU_RELRO` is a program header: look in `readelf -l`. The dynamic section (`readelf -d`) tells
  you about `BIND_NOW`, not about RELRO.
- "Full RELRO" is both: the segment and immediate binding. A binary can have the segment and
  still bind lazily, leaving the PLT's GOT entries writable (measured: Clang's default link has
  `GNU_RELRO` and `Flags: PIE` without `NOW`).
- The symbol checks say that at least one function is protected, not which ones. A function
  without a qualifying local has no protector under `-strong`, by design.
- `checksec` (slimm609/checksec, version 3.2.0, June 2026) reports the same properties in one
  line per file. The current syntax is `checksec file ./bin`, with `--output json` for CI; the
  `--file=` form belongs to the older shell-script versions. Not executed here.
- Do not run `ldd` on a binary you do not trust; `readelf -d` and `objdump -p` list dependencies
  without executing anything (`.claude/skills/cpp-debugging/SKILL.md`).

## 9. Cost on a hot path: what the sources say and how to measure

| Option | Where the cost is | Source for the size of it |
|---|---|---|
| `_FORTIFY_SOURCE=1`, `=2` | checked libc calls | OpenSSF guide: about 0.1% |
| `_FORTIFY_SOURCE=3` | run-time object size at fortified calls | OpenSSF guide: possible slowdown where such calls are hot |
| `-fstack-protector-strong` | entry and exit of functions with arrays or address-taken locals | OpenSSF guide: depends on how many functions are instrumented and how often they run |
| `-fstack-clash-protection` | large or variable frames | OpenSSF guide: none below the guard-gap size |
| `-fcf-protection` | one `endbr64` per indirect target | OpenSSF guide: "typically mild" |
| `-z now` | start-up | GNU ld: resolution moves to load time |
| Clang CFI | each virtual and indirect call | Clang: below 1% on one browser benchmark |
| library hardening | each checked access | `hardened-library-and-language.md` section 3 |
| `-ftrivial-auto-var-init`, C++26 | clearing large locals | measured: a 4096-byte `memset` per call |
| `-fzero-call-used-regs` | each return | OpenSSF guide: "can impact performance"; for `used-gpr` it cites the Linux kernel's report of under 1% on most workloads, and image growth under 1% on x86-64 and about 5% on arm64 |
| `/Qspectre-load`, speculative load hardening | every load | Microsoft Learn: "high" |

None of these numbers is about your code. Method:

1. Build two release binaries that differ in exactly one option. Confirm the difference with the
   program of section 5 and `readelf`, not by reading the build files.
2. Run the latency harness on both, pinned and warmed, and compare the distribution: p50, p99,
   p99.9, max (`.claude/skills/cpp-profiling-observability/SKILL.md`). `perf stat -d` on a fixed
   workload gives instructions and branches per operation, which separates "more instructions"
   from noise.
3. If an option costs, find where: `perf annotate` on the hot functions. The signatures are easy
   to spot: a load from `%fs:0x28` and a compare before `ret` (stack protector), a call to
   `__memcpy_chk`, `endbr64` at function entry, a probe loop touching the stack, a `memset`
   after the prologue.
4. Fix the place, not the build: remove the address-taken local or the array from the hot
   function, hoist the buffer out of the loop, pass a size the compiler can see. As a last
   resort exempt one function (`no_stack_protector`, `[[indeterminate]]` or `uninitialized` on
   one buffer, `nocf_check` on GCC) with a comment that names the measurement.
5. Keep the hardened configuration as the one that is benchmarked in CI, so that a regression
   shows up against it.

## Sources

- GCC 16.2 manual: "Program Instrumentation Options", "Options That Control Optimization",
  "AArch64 Options", "x86 Options", "Common Attributes"; GCC 14 and 16 release notes.
  https://gcc.gnu.org/onlinedocs/gcc-16.2.0/gcc/
- Clang 23.1: "Control Flow Integrity", "SafeStack", "ShadowCallStack", command-line reference.
  https://releases.llvm.org/23.1.0/tools/clang/docs/
- GNU ld manual page (`-z` options, `--warn-execstack`), `readelf(1)`.
- Linux man-pages 6.19: `feature_test_macros(7)`; kernel documentation: "Control-flow Enforcement
  Technology (CET) Shadow Stack", `admin-guide/sysctl/kernel` (`randomize_va_space`), "Pointer
  authentication in AArch64 Linux".
- glibc manual: "Hardware Capability Tunables" (`glibc.cpu.x86_shstk`); glibc NEWS 2.33, 2.39.
- Microsoft Learn: `/GS`, `/sdl`, `/guard:cf`, `/guard:ehcont`, `/CETCOMPAT`, `/DYNAMICBASE`,
  `/HIGHENTROPYVA`, `/NXCOMPAT`, `/Qspectre`, `/Qspectre-load`.
- OpenSSF Best Practices Working Group, "Compiler Options Hardening Guide for C and C++":
  https://best.openssf.org/Compiler-Hardening-Guides/Compiler-Options-Hardening-Guide-for-C-and-C++.html
- slimm609/checksec, README and release 3.2.0.
