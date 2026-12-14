# Reading assembly, inline assembly and the timing instructions

Enough x86-64, AArch64 and RISC-V to read what the compiler made of a hot function; inline assembly
on GCC and Clang and what replaces it on MSVC; and the instructions used for timing and waiting
(`rdtsc`, `rdtscp`, `lfence`, `pause` and their equivalents), with their measured costs.

Checked on 2026-11-26. All assembly in this file is compiler output from that day (GCC 16.2 and
Clang 23.1, `-O2`). The two programs were compiled without warnings on GCC 16.2, Clang 23.1 and MSVC
19.51 and run on x86-64; the second was also compiled, not run, for AArch64 (GCC 16.2, Clang 23.1)
and RV64 (GCC 16.2, Clang 23.1). The calling conventions are in
`references/abi-and-calling-conventions.md`; how to produce listings, optimisation reports and
compiler-internal dumps is the subject of `.claude/skills/cpp-compilers-codegen/SKILL.md`.

## 1. Getting the listing

```bash
# not executed here; options from the GCC manual and objdump(1)
g++ -O2 -S -masm=intel -fverbose-asm hot.cpp -o hot.s      # GCC: Intel syntax, with variable names as comments
clang++ -O2 -S -masm=intel hot.cpp -o hot.s
objdump -d -C -M intel --no-show-raw-insn hot.o            # from an object file, names demangled
objdump -d -C -S hot.o                                     # mixed with source (needs -g)
cl /O2 /FA /c hot.cpp                                      # MSVC: writes hot.asm
```

Always read the build the product ships: same compiler, same flags, same `-march`. A listing from
a different optimisation level describes a different program.

## 2. x86-64

**Registers.** Sixteen general-purpose registers, each with narrower views:

| 64-bit | 32-bit | 16-bit | 8-bit | Role in the System V calling convention |
|---|---|---|---|---|
| `rax` | `eax` | `ax` | `al` | result |
| `rdi`, `rsi`, `rdx`, `rcx`, `r8`, `r9` | `edi`, `esi`, `edx`, `ecx`, `r8d`, `r9d` | `di` ... | `dil` ... | arguments 1 to 6 (`rdx` also the second result register) |
| `r10`, `r11` | `r10d`, `r11d` | | | scratch |
| `rbx`, `rbp`, `r12` to `r15` | | | | callee-saved |
| `rsp` | | | | stack pointer |

Writing a 32-bit register clears the upper 32 bits of the 64-bit register (Intel ORM, 64-bit mode
guidelines: `xor eax, eax` "zeros the upper 32 bits"); writing an 8 or 16-bit view keeps the rest,
which creates a dependency on the old value. This is why compilers prefer 32-bit operations and
why `movzx` appears after byte loads. Vector registers are `xmm0` to `xmm15` (128 bits), their
256-bit extensions `ymm` and 512-bit `zmm` (32 of them with AVX-512, plus mask registers `k0` to
`k7`).

**Two syntaxes.** GNU tools default to AT&T; Intel's manuals, MSVC and this kit use Intel syntax.

| | Intel | AT&T |
|---|---|---|
| Order | destination first: `mov rax, rdi` | source first: `movq %rdi, %rax` |
| Memory operand | `[rdi + rcx*8 + 16]` | `16(%rdi,%rcx,8)` |
| Operand size | from the registers, or `QWORD PTR` | a suffix on the mnemonic (`b`, `w`, `l`, `q`) |
| Immediate | `42` | `$42` |

**Idioms worth recognising.**

| You see | It means |
|---|---|
| `xor eax, eax` | set to zero; also breaks any dependency on the old value and needs no execution port from Sandy Bridge on (Intel ORM 3.5.1.7) |
| `lea rax, [rdi + rsi*4 + 8]` | arithmetic, not a memory access: computes the address expression into `rax` without touching flags |
| `test rdi, rdi` then `je` | compare with zero and branch |
| `cmp` then `cmovl` / `setl` | a branchless select, or a condition turned into 0 or 1 |
| `movzx eax, BYTE PTR [rdi]` / `movsx` | load a narrow value with zero or sign extension |
| `imul rax, rdi, 1000` or `lea` chains | multiplication by a constant |
| `mov rax, <big constant>`; `mul`; `shr` | division by a constant, done as a multiplication |
| `idiv` / `div` | a real division: tens of cycles (`references/pipeline-and-branches.md`, section 3) |
| `call QWORD PTR [rax + 16]` | a virtual call: load the vtable pointer, call through a slot |
| `call foo@PLT` | a call through the procedure linkage table (another shared object, or an interposable symbol) |
| `rep movsb`, `rep stosb` | an inlined `memcpy` or `memset` |
| `endbr64` at function entry | a landing pad for indirect-branch tracking (`-fcf-protection=branch`); a no-op otherwise |
| `vzeroupper` before a call or return | clears the upper halves of the vector registers so that following SSE code does not pay a transition penalty (Intel ORM, chapter 15) |
| `nop` runs, `xchg ax, ax`, `nop DWORD PTR [rax]` | padding to align the next loop or function |
| `lock` prefix (`lock xadd`, `lock cmpxchg`) | an atomic read-modify-write |
| `ud2` | a trap: an unreachable path, or a failed check in trap mode |

**What to look for in a hot loop**: a `call` that should have been inlined; `idiv`; loads and stores
to `[rsp + ...]` inside the loop (a value living in memory instead of a register: aliasing, a
non-inlined reference parameter, or too many live values); a conditional jump on data; scalar
`ss`/`sd` instructions where packed `ps`/`pd` were expected; a bounds check or exception path
(`call __cxa_throw`, `std::__throw_...`) that was not hoisted.

## 3. AArch64

Fixed 4-byte instructions, three-operand form, a separate flags register written only by the
flag-setting instructions.

| Registers | Meaning |
|---|---|
| `x0` to `x30` | 64-bit general registers; `w0` to `w30` are their low 32 bits (writing `w` clears the upper half) |
| `sp`, `xzr`/`wzr` | stack pointer; a register that reads as zero and discards writes |
| `x29`, `x30` | frame pointer and link register (the return address) |
| `v0` to `v31` | 128-bit vector registers; `q`, `d`, `s`, `h`, `b` name their 128, 64, 32, 16 and 8-bit scalar views; with SVE the same registers extend to `z0` to `z31`, with predicates `p0` to `p15` |

| You see | It means |
|---|---|
| `ldr x0, [x1, 16]`, `str` | load and store; `ldp`/`stp` move a pair |
| `stp x29, x30, [sp, -32]!` ... `ldp x29, x30, [sp], 32` | prologue and epilogue: pre-indexed store (`!` writes the new address back), post-indexed load |
| `adrp x0, sym` + `add x0, x0, :lo12:sym` | the address of a global: page, then offset inside the page |
| `cmp` then `csel x0, x0, x1, le` | conditional select; `cset`, `cinc`, `csinv` are relatives. This is the branchless form the compilers use freely |
| `cbz x0, label`, `tbnz w0, 3, label` | compare-with-zero and test-bit branches without touching flags |
| `bl f`, `blr x1`, `ret` | call, indirect call, return through `x30` |
| `madd`, `msub` | multiply-add in one instruction; `fmadd` and vector `fmla` are the fused floating-point forms |
| `ldaxr`/`stlxr` in a loop, or `casal`, `ldaddal` | an atomic operation: the load-exclusive and store-exclusive pair, or one instruction with the LSE extension |
| `fmla v1.4s, v2.4s, v0.s[0]` | NEON: four 32-bit lanes (`.4s`), here multiplying by one lane of `v0` |
| `whilelo p7.s, x3, x2`, `ld1w z31.s, p7/z, [...]` | SVE: build a predicate for the remaining elements, load under it (`/z` zeroes inactive lanes, `/m` merges) |

The loop GCC 16.2 produced for the NEON function in `references/simd.md`:

```asm
.L3:
    ldr   q2, [x1, x3]              ; 16 bytes of `in`
    ldr   q1, [x0, x3]              ; 16 bytes of `out`
    fmla  v1.4s, v2.4s, v0.s[0]     ; out += in * factor, four lanes, fused
    str   q1, [x0, x3]
    add   x3, x3, 16
    cmp   x5, x3
    bne   .L3
```

## 4. RISC-V (RV64)

Fixed 4-byte instructions (2-byte with the C extension), no flags register: a conditional branch
compares two registers itself.

| Registers | Meaning |
|---|---|
| `zero` | always 0 |
| `ra`, `sp`, `gp`, `tp` | return address, stack pointer, global pointer, thread pointer |
| `a0` to `a7` | arguments; `a0`, `a1` also results |
| `t0` to `t6` | temporaries (caller-saved) |
| `s0` to `s11` | callee-saved; `s0` is the frame pointer when one is used |
| `fa0` to `fa7`, `ft*`, `fs*` | the floating-point equivalents; `v0` to `v31` with the V extension |

| You see | It means |
|---|---|
| `ld a0, 8(a1)`, `sd`, `lw`, `sw`, `lbu` | loads and stores of 64, 32 and 8 bits (`u` = zero-extended) |
| `addi sp, sp, -16` ... `addi sp, sp, 16` | allocate and free a stack frame |
| `beq`, `bne`, `blt`, `bge`, `bltu`, `bgeu` | compare two registers and branch |
| `slt`, `sltu`, `sgt` | set to 0 or 1 from a comparison: the building block of branchless code in the base ISA |
| `czero.eqz`, `czero.nez` | conditional zero (Zicond extension): with an add or an or, a conditional move |
| `min`, `max`, `sh1add`, `andn` | bit-manipulation extensions (Zbb, Zba) |
| `li`, `la`, `mv`, `j`, `ret`, `call` | pseudo-instructions the assembler expands (`ret` is `jalr zero, ra, 0`) |
| `lr.d` / `sc.d`, `amoadd.d` | atomics: load-reserved and store-conditional, or one atomic memory operation (A extension) |
| `vsetvli a5, a2, e32, m1, ta, ma` | V extension: ask how many 32-bit elements this pass may handle; the vector instructions that follow use that length |

The target is spelled in `-march`: `rv64gc` is the base integer ISA with M, A, F, D (together
"G") and compressed instructions; add `v` for vectors. GCC 16.2 also accepts profile names such as
`-march=rva23u64`. What a base-ISA build costs is visible in
`references/pipeline-and-branches.md`, section 5: `min(a, b)` is a branch with `rv64gc`, four
instructions with Zicond and one instruction with `rva23u64`.

## 5. Inline assembly

**GCC and Clang** accept extended `asm`:

```text
asm [volatile] ( template : outputs : inputs : clobbers );
```

- The **template** is text for the assembler; `%0`, `%1` name the operands in order.
- Each **operand** is `"constraint"(expression)`. Outputs start with `=` (written) or `+` (read and
  written). Common constraints: `r` any general register, `m` memory, `i` immediate; on x86 `a`,
  `b`, `c`, `d`, `S`, `D` name `rax`, `rbx`, `rcx`, `rdx`, `rsi`, `rdi`.
- **Clobbers** list what else the code changes: a register name, `"cc"` for the flags, `"memory"`
  if it reads or writes memory that is not an operand.
- `volatile` says the statement has effects beyond its outputs; without it the compiler may delete
  or move a statement whose outputs are unused.

The compiler does not parse the template. A missing clobber is not diagnosed: it is a miscompile
that appears when inlining or register allocation changes. Rules:

- **Prefer an intrinsic or a built-in.** `__rdtsc()`, `_mm_pause()`, `_mm_lfence()`,
  `__builtin_popcountll`, `__builtin_ia32_pause`, the `<immintrin.h>` and `<arm_acle.h>`
  families: the compiler understands them, can schedule around them, and they work on MSVC.
- Keep inline assembly to instructions that have no intrinsic (a system register read, a specific
  encoding), one statement per purpose, inside a small `inline` function with a typed interface.
- Never jump out of or into an `asm` statement (except with `asm goto`), and never assume a value
  stays in a register between two statements.

**MSVC** supports inline assembly only for 32-bit x86: "Inline assembly is not supported on the ARM
and x64 processors" (Microsoft documentation). On x64 and ARM64 use intrinsics (`<intrin.h>`), or a
separate assembly file built with MASM.

The program reads a raw counter and issues a spin-wait hint on three architectures:

```cpp
// C++17
#include <cstdint>
#include <cstdio>

// A raw counter and a spin-wait hint for three architectures.
// GCC and Clang: extended inline assembly. MSVC has no inline assembler for x64 or ARM64: intrinsics.
#if defined(_MSC_VER) && !defined(__clang__) && defined(_M_X64)
#include <intrin.h>
[[nodiscard]] inline std::uint64_t raw_counter() noexcept { return __rdtsc(); }
inline void spin_hint() noexcept { _mm_pause(); }
#elif defined(__x86_64__)
[[nodiscard]] inline std::uint64_t raw_counter() noexcept {
    std::uint32_t low = 0;
    std::uint32_t high = 0;
    // Outputs: "=a" is EAX, "=d" is EDX. RDTSC writes exactly those two registers and no flags.
    __asm__ volatile("rdtsc" : "=a"(low), "=d"(high));
    return (static_cast<std::uint64_t>(high) << 32U) | low;
}
inline void spin_hint() noexcept { __asm__ volatile("pause"); }
#elif defined(__aarch64__)
[[nodiscard]] inline std::uint64_t raw_counter() noexcept {
    std::uint64_t ticks = 0;
    // The virtual counter; its frequency in Hz is in CNTFRQ_EL0. ISB first, so that earlier
    // instructions have completed before the counter is read.
    __asm__ volatile("isb\n\tmrs %0, cntvct_el0" : "=r"(ticks));
    return ticks;
}
inline void spin_hint() noexcept { __asm__ volatile("yield"); }
#elif defined(__riscv) && __riscv_xlen == 64
[[nodiscard]] inline std::uint64_t raw_counter() noexcept {
    std::uint64_t ticks = 0;
    __asm__ volatile("rdtime %0" : "=r"(ticks));   // wall-clock timer, not a cycle count
    return ticks;
}
inline void spin_hint() noexcept { __asm__ volatile(".insn i 0x0F, 0, x0, x0, 0x010"); }   // pause (Zihintpause)
#else
[[nodiscard]] inline std::uint64_t raw_counter() noexcept { return 0; }
inline void spin_hint() noexcept {}
#endif

int main() {
    const std::uint64_t first = raw_counter();
    for (int i = 0; i < 100; ++i) {
        spin_hint();
    }
    const std::uint64_t second = raw_counter();
    std::printf("counter advanced by %llu ticks over 100 spin hints\n",
                static_cast<unsigned long long>(second - first));
    return second >= first ? 0 : 1;
}
```

Notes on the choices, each checked against a primary source:

- **AArch64**: `cntvct_el0` is the virtual counter of the generic timer; the Linux kernel reads it
  after an `isb` so that the read is ordered, and uses `yield` as its `cpu_relax()` (kernel sources
  `arch/arm64/include/asm/arch_timer.h` and `asm/vdso/processor.h`). The counter ticks at the rate
  given in `cntfrq_el0`, not at the core's clock. The cycle counter of the performance monitoring
  unit is not readable from user space by default (`kernel.perf_user_access` is 0 on arm64).
- **RISC-V**: `rdtime` reads the `time` CSR, which the kernel documentation says "is always directly
  accessible to all modes". `rdcycle` and `rdinstret` are different: with the default
  `kernel.perf_user_access=1`, direct access "will trigger an illegal instruction"; counters are
  read through `perf`. The pause hint is the word `0x0100000f`, the encoding the kernel emits; it
  needs the Zihintpause extension to have an effect (GCC also offers `__builtin_riscv_pause()`).
- **x86**: `rdtsc` writes `edx:eax` and nothing else, so no clobber is needed.

## 6. The timing instructions on x86

`std::chrono::steady_clock` is the default. On Linux it is `clock_gettime(CLOCK_MONOTONIC)`,
answered in user space through the vDSO from the TSC when the kernel trusts it. Reach for the raw
counter only when a measurement shows the clock call itself is the cost, and then deal with all of
the following.

| Instruction | What it does | Measured cost (cycles between consecutive executions; uops.info) |
|---|---|---|
| `rdtsc` | reads the time-stamp counter into `edx:eax`. Not serialising: it may execute before earlier instructions have finished | 25 on Skylake, 27 on Ice Lake, 26 on Alder Lake-P; 35 to 38 on Zen 2 to Zen 5 |
| `rdtscp` | the same, plus `IA32_TSC_AUX` into `ecx`; waits until all earlier instructions have executed, but later ones may start before it reads | 32 on Skylake, 36 on Ice Lake, 33 on Alder Lake-P; 65 to 71 on Zen 2 to Zen 5 |
| `lfence` | does not execute until all earlier instructions have completed; nothing later starts until it has | 4 on Skylake, 5 on Ice Lake, 12 on Alder Lake-P; 10 to 11 on Zen 2 to Zen 5 |
| `cpuid` | serialising, but changes four registers and always exits to the hypervisor in a virtual machine (Intel ORM 2.8.1) | not a timing tool |
| `serialize` | serialising, changes nothing; Sapphire Rapids and Alder Lake on; test `CPUID.(EAX=07H,ECX=0):EDX[14]` first (Intel ORM 2.8.1) | not measured here |

The ordering recipe is Intel's own (SDM, RDTSC and RDTSCP): `lfence; rdtsc` to read only after
earlier instructions have executed; `rdtscp; lfence` (or `rdtsc; lfence`) to keep later
instructions from starting before the read.

```cpp
// C++20
#include <chrono>
#include <cstdint>
#include <cstdio>

#if defined(__x86_64__) || defined(_M_X64)
#if defined(_MSC_VER) && !defined(__clang__)
#include <intrin.h>
#else
#include <cpuid.h>
#include <x86intrin.h>
#endif

namespace {

struct CpuidRegisters {
    unsigned eax = 0;
    unsigned ebx = 0;
    unsigned ecx = 0;
    unsigned edx = 0;
};

[[nodiscard]] CpuidRegisters cpuid(unsigned leaf, unsigned subleaf = 0) noexcept {
    CpuidRegisters r;
#if defined(_MSC_VER) && !defined(__clang__)
    int out[4] = {};
    __cpuidex(out, static_cast<int>(leaf), static_cast<int>(subleaf));
    r = {static_cast<unsigned>(out[0]), static_cast<unsigned>(out[1]), static_cast<unsigned>(out[2]),
         static_cast<unsigned>(out[3])};
#else
    __cpuid_count(leaf, subleaf, r.eax, r.ebx, r.ecx, r.edx);
#endif
    return r;
}

// CPUID.80000007H:EDX[8]: the counter runs at a constant rate in every power state.
[[nodiscard]] bool has_invariant_tsc() noexcept {
    return cpuid(0x80000000U).eax >= 0x80000007U && ((cpuid(0x80000007U).edx >> 8U) & 1U) != 0;
}

// CPUID.80000001H:EDX[27]: RDTSCP is available.
[[nodiscard]] bool has_rdtscp() noexcept {
    return cpuid(0x80000000U).eax >= 0x80000001U && ((cpuid(0x80000001U).edx >> 27U) & 1U) != 0;
}

// Start of an interval: LFENCE makes the read wait until earlier instructions have completed,
// and the second LFENCE keeps the measured code from starting before the read.
[[nodiscard]] std::uint64_t tsc_begin() noexcept {
    _mm_lfence();
    const std::uint64_t ticks = __rdtsc();
    _mm_lfence();
    return ticks;
}

// End of an interval: RDTSCP waits for earlier instructions by itself; LFENCE keeps later ones out.
[[nodiscard]] std::uint64_t tsc_end() noexcept {
    unsigned aux = 0;   // IA32_TSC_AUX: the operating system keeps a processor identifier there
    const std::uint64_t ticks = __rdtscp(&aux);
    _mm_lfence();
    return ticks;
}

// Ticks per nanosecond, measured against the monotonic clock over about 50 ms.
[[nodiscard]] double calibrate() {
    const auto wall_start = std::chrono::steady_clock::now();
    const std::uint64_t tsc_start = tsc_begin();
    while (std::chrono::steady_clock::now() - wall_start < std::chrono::milliseconds{50}) {
        _mm_pause();
    }
    const std::uint64_t tsc_stop = tsc_end();
    const std::chrono::duration<double, std::nano> wall = std::chrono::steady_clock::now() - wall_start;
    return static_cast<double>(tsc_stop - tsc_start) / wall.count();
}

}   // namespace

int main() {
    if (!has_rdtscp()) {
        std::puts("RDTSCP not available");
        return 0;
    }
    const bool invariant = has_invariant_tsc();
    const double ticks_per_ns = calibrate();

    // The cost of the measurement itself: the smallest of many empty intervals.
    std::uint64_t overhead = UINT64_MAX;
    for (int i = 0; i < 1000; ++i) {
        const std::uint64_t start = tsc_begin();
        const std::uint64_t stop = tsc_end();
        overhead = stop - start < overhead ? stop - start : overhead;
    }
    std::printf("invariant TSC: %s, %.3f ticks/ns, empty interval %llu ticks\n", invariant ? "yes" : "no",
                ticks_per_ns, static_cast<unsigned long long>(overhead));
    const bool ok = ticks_per_ns > 0.1 && ticks_per_ns < 20.0 && overhead < 100000;
    std::printf("checks %s\n", ok ? "passed" : "FAILED");
    return ok ? 0 : 1;
}
#else
int main() {
    std::puts("not an x86-64 build: use std::chrono::steady_clock");
    return 0;
}
#endif
```

On Compiler Explorer hosts the program printed `invariant TSC: yes`, 2.3 to 3.8 ticks/ns and an
empty interval of 36 to 56 ticks, depending on the host (runs on 2026-11-26 and 2026-11-30, GCC,
Clang and MSVC builds): the measurement itself costs about 15 ns there and cannot time anything
shorter.

What has to be true before TSC values mean time:

- **Invariant TSC** (`CPUID.80000007H:EDX[8]`): the counter runs at a constant rate in every
  power state. Linux shows the properties as `/proc/cpuinfo` flags: `constant_tsc` ("TSC ticks at
  a constant rate"), `nonstop_tsc` ("TSC does not stop in C states"), `tsc_reliable`
  (`arch/x86/include/asm/cpufeatures.h`).
- **Ticks are not core cycles.** The invariant TSC counts at a fixed reference rate while the core
  speeds up and slows down. Use it for time; use `perf` counters for cycles.
- **Calibrate** against the monotonic clock over tens of milliseconds, as the program does, and
  again if the machine is suspended or the process is migrated between hosts.
- **Sockets and virtual machines.** The kernel's timekeeping documentation: "It is recommended
  not to trust the TSCs to remain synchronized on NUMA or multiple socket systems", and a
  hypervisor may offset or scale the TSC a guest sees. `rdtscp` also returns an indicator of the
  processor it ran on (in `ecx`), which tells whether two readings came from the same CPU.
- **It can be forbidden.** With `CR4.TSD` set, `rdtsc` faults outside ring 0 (Intel SDM).
- **Out-of-order execution** blurs short intervals: without the fences the measured region can
  overlap its surroundings. With them, the fences themselves cost tens of cycles: subtract the
  measured empty interval, and report the minimum or a low percentile of many runs for the cost of
  code, the full distribution for the latency of a system.

## 7. `pause` and spin-wait loops

`pause` tells the core that it is in a spin-wait loop. It avoids the memory-order mis-speculation
penalty when the loop exits, saves power, and lets the sibling hardware thread use the core (Intel
SDM, PAUSE; Intel ORM 2.7.4). Its duration is not a constant:

| Core | Cycles per `pause` | Source |
|---|---|---|
| Intel Haswell | 9 | uops.info, `PAUSE` |
| Intel Skylake, Skylake-X, Ice Lake | 140 to 145 | uops.info; Intel ORM 2.7.4: "about 10 cycles" before, "as many as 140 cycles" in Skylake |
| Intel Alder Lake-P | 160 to 165 | uops.info |
| Intel Arrow Lake-P | 43 | uops.info |
| AMD Zen 2 to Zen 5 | 65 | uops.info |

Consequences:

- **A spin loop bounded by an iteration count waits 15 times longer on one machine than on
  another.** Bound it by time (a TSC or clock deadline), or by a small count followed by a
  blocking wait.
- **`pause` is slower to notice the event** than a bare loop by up to its own duration. A reader
  that must react within tens of nanoseconds on a dedicated, isolated core, with the sibling
  hardware thread idle or disabled, may spin without it; that is a decision to measure, and it
  burns the core.
- Intel's guidance for waits: spin for tens to a few hundreds of cycles, and for thousands of
  cycles or more call the operating system (Intel ORM 2.7.4). On hybrid processors Intel asks for
  `pause`, or `umwait`/`tpause` where available, in place of bare spin loops (Intel ORM 2.3.3).
- Spell it `_mm_pause()` (all three compilers, `<immintrin.h>` or `<intrin.h>`). The AArch64
  counterpart in the Linux kernel is `yield`; RISC-V has `pause` in Zihintpause.

## 8. Review checklist

- Was the listing taken from the shipping configuration?
- In the hot loop: any `call`, `div`, stack load or store, data-dependent jump, or scalar
  instruction that was expected to be vector?
- Is each inline-assembly statement necessary (no intrinsic exists), `volatile` when it has
  effects, with complete clobbers, and behind a typed function?
- Does code that reads the TSC check for the invariant TSC, calibrate, fence, and fall back to
  `steady_clock`?
- Is every spin loop bounded by time, and does it contain a pause hint unless a measurement on an
  isolated core justified leaving it out?

## Sources

- Intel, *Optimization Reference Manual*, volume 1, 248966-051US, October 2026: 2.3.3, 2.7.4, 2.8.1,
  3.5.1.7, chapter 15, and the 64-bit mode coding guidelines.
- Intel SDM volume 2, entries RDTSC, RDTSCP, LFENCE, PAUSE, SERIALIZE, CPUID, read in the HTML
  rendering at https://www.felixcloutier.com/x86/.
- uops.info, instruction pages `RDTSC`, `RDTSCP`, `LFENCE`, `PAUSE`.
- GCC 16 manual: "Extended Asm", "x86 Built-in Functions", "RISC-V Built-in Functions", "x86
  Options" (`-masm`, `-fcf-protection`), "RISC-V Options".
- Microsoft, "Inline Assembler", "__rdtsc" (learn.microsoft.com).
- Linux kernel: `arch/x86/include/asm/cpufeatures.h`; `arch/arm64/include/asm/arch_timer.h`;
  `arch/arm64/include/asm/vdso/processor.h`; `arch/riscv/include/asm/insn-def.h` and
  `asm/vdso/processor.h`; documentation "Timekeeping Virtualization for X86-Based Architectures"
  (docs.kernel.org/virt/kvm/x86/timekeeping.html) and `Documentation/admin-guide/sysctl/kernel.rst`
  (`perf_user_access`).
- Arm, *AAPCS64* (register names and roles); RISC-V ELF psABI (register names and roles).
