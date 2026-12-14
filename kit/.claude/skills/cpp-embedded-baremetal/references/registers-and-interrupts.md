# Registers, interrupts and data shared with interrupt handlers

Memory-mapped I/O within the language rules, the Cortex-M interrupt model, how an interrupt handler
and the main loop share data without a race, and what interrupt latency is made of and how to
measure it. Checked on 2026-11-30 against cppreference (`volatile`), the C++20 and C++23 working
drafts N4861 and N4950 ([expr.ass], [depr.volatile.type]) and the current C++26 draft, P2327R1, the
GCC 16.2 manual (Code Gen Options, ARM and RISC-V function attributes), Arm's Cortex-M4 Devices
Generic User Guide (DUI 0553A), Arm's CMSIS 6.4.0 headers and NVIC documentation, and an
Arm-authored article on Cortex-M interrupt latency. Every code block was compiled on Compiler
Explorer with ARM GCC 16.2.0 for Cortex-M4 (and Cortex-M0+ where the difference matters); the
portable ones also on GCC 16.2, Clang 23.1 and MSVC 19.51 on x86-64, and those with `main` were run
there, including under ASan and UBSan. The assembly quoted is from those runs.

## 1. What `volatile` does and does not do

cppreference: every access through a volatile glvalue "is treated as a visible side-effect for the
purposes of optimization (that is, within a single thread of execution, volatile accesses cannot be
optimized out or reordered with another visible side effect that is sequenced-before or
sequenced-after the volatile access. This makes volatile objects suitable for communication with a
signal handler, but not with another thread of execution".

For a register that means:

- **Each access in the source is one access in the program**, in source order relative to other
  volatile accesses. That is what a status register polled in a loop, or a data register whose read
  pops a FIFO, needs.
- **No atomicity.** `reg |= mask` is a read followed by a write: N4950 [expr.ass]/6 says "the object
  designated by E1 is accessed twice". An interrupt handler that writes the same register between
  the two accesses loses its update.
- **No ordering of non-volatile accesses.** The compiler may move ordinary loads and stores across a
  volatile access; a buffer filled with ordinary stores and then handed to hardware by a volatile
  write needs a compiler barrier, and on cores with write buffers or caches a hardware barrier
  (section 4).
- **No ordering between cores or bus masters.** That is the job of `std::atomic`, of barrier
  instructions and of cache maintenance (DMA on Cortex-M7: `peripherals-from-the-manual.md`).

### The C++20 deprecations and what C++23 changed

| Expression on a `volatile` scalar | C++20 (N4861) | C++23 (N4950) | GCC 16.2 / Clang 23.1, `-std=c++20`, `-std=c++23` and `-std=c++26` |
|---|---|---|---|
| `++reg`, `reg++`, `--reg`, `reg--` | deprecated | deprecated | warning in all three modes (`-Wvolatile` / `-Wdeprecated-volatile`) |
| `reg = value;` (result unused) | fine | fine | no warning |
| `x = (reg = value);` (result used) | deprecated | deprecated | warning |
| `reg \|= mask;`, `reg += n;` (result unused) | deprecated: "Such expressions are deprecated if E1 has volatile-qualified type" | fine: "An assignment whose left operand is of a volatile-qualified type is deprecated ... unless the ... assignment is a discarded-value expression"; [depr.volatile.type] marks `brachiosaur += neck;` "OK" | no warning in any mode |
| `x = (reg \|= mask);` (result used) | deprecated | deprecated | GCC warns; Clang 23.1 did not |
| `volatile` parameter or return type, `volatile` structured binding | deprecated | deprecated | warning in both modes tested (C++20, C++23) |

P2327R1 ("De-deprecating volatile compound operations") proposed restoring only the bitwise
operators `|=`, `&=` and `^=`; the C++23 text as published restores every compound assignment used
as a statement. Both compilers apply the change in `-std=c++20` mode as well. Practical rules: write
`reg |= mask;` as a statement, never use the value of an assignment to a volatile object, and write
`count = count + 1;` instead of `++count` on a volatile variable.

## 2. Register access in C++

Converting an integer to a pointer is allowed with `reinterpret_cast`, and its result is
implementation-defined; `reinterpret_cast` is not allowed in a constant expression. So a register
address can be a `constexpr` integer, but not a `constexpr` pointer, and register objects are
created at the point of use. A template on the address gives names and types with nothing left at
run time:

```cpp
// C++20
// A register abstraction that compiles to the same instructions as hand-written volatile access.
#include <cstdint>

namespace mmio {

// A 32-bit memory-mapped register at a fixed address. The address is a template argument
// because reinterpret_cast is not allowed in a constant expression.
template <std::uintptr_t Address>
struct Register {
    static volatile std::uint32_t& word() {
        return *reinterpret_cast<volatile std::uint32_t*>(Address);
    }
    static std::uint32_t read() { return word(); }
    static void write(std::uint32_t value) { word() = value; }
    // One volatile read, then one volatile write. Not atomic: an interrupt handler that
    // writes the same register between the two loses its update or has it overwritten.
    static void modify(std::uint32_t clear_mask, std::uint32_t set_bits) {
        word() = (word() & ~clear_mask) | set_bits;
    }
};

template <typename Reg, unsigned Offset, unsigned Width>
struct Field {
    static_assert(Width > 0 && Width < 32 && Offset + Width <= 32, "field must fit in 32 bits");
    static constexpr std::uint32_t mask = ((std::uint32_t{1} << Width) - 1) << Offset;
    static constexpr std::uint32_t encode(std::uint32_t value) { return (value << Offset) & mask; }
    static std::uint32_t read() { return (Reg::read() & mask) >> Offset; }
    static void write(std::uint32_t value) { Reg::modify(mask, encode(value)); }
};

}  // namespace mmio

// STM32F40x GPIOA: base 0x40020000, MODER at offset 0x00, BSRR at 0x18 (ST stm32f407xx.h).
using GpioaModer = mmio::Register<0x4002'0000>;
using GpioaBsrr = mmio::Register<0x4002'0018>;
using Pa5Mode = mmio::Field<GpioaModer, 10, 2>;   // MODER5: bits 11:10
using Pa6Mode = mmio::Field<GpioaModer, 12, 2>;   // MODER6: bits 13:12

constexpr std::uint32_t mode_output = 0b01;

void pa5_as_output() { Pa5Mode::write(mode_output); }

// Two fields of one register in one read-modify-write.
void pa5_pa6_as_outputs() {
    GpioaModer::modify(Pa5Mode::mask | Pa6Mode::mask,
                       Pa5Mode::encode(mode_output) | Pa6Mode::encode(mode_output));
}

// BSRR is write-only: bits 0..15 set pins, bits 16..31 reset them. One store, no read,
// so nothing an interrupt handler does to other pins of the port can be lost.
void pa5_high() { GpioaBsrr::write(std::uint32_t{1} << 5); }
void pa5_low() { GpioaBsrr::write(std::uint32_t{1} << (5 + 16)); }

// The same as pa5_as_output, written by hand, for comparing the generated code.
void pa5_as_output_by_hand() {
    auto* const moder = reinterpret_cast<volatile std::uint32_t*>(0x4002'0000);
    *moder = (*moder & ~(std::uint32_t{3} << 10)) | (std::uint32_t{1} << 10);
}
```

ARM GCC 16.2, `-O2 -mcpu=cortex-m4 -mthumb`: `pa5_as_output` and `pa5_as_output_by_hand` compile to
the same five instructions (`ldr`, `ldr`, `bic`, `orr`, `str`); `pa5_pa6_as_outputs` is one
read-modify-write for both fields; `pa5_high` is one `str` at offset 24 from the port base. The same
at `-Os` and `-Og`. At `-O0` every layer is a call (`bl mmio::Field<...>::write`), so "zero
overhead" is a property of optimised builds: a debug build at `-O0` can miss deadlines the release
build meets. Build debug images at `-Og`, or measure the timing-critical paths in the build that is
being debugged.

Rules for register code:

- **One read-modify-write per register**, combining fields, not one per field.
- **Never read-modify-write a register with side effects on read or with write-1-to-clear bits.**
  Writing back a status bit that read as 1 clears it; reading a data register can pop a FIFO or
  clear a flag. Write the exact value the reference manual asks for.
- **Prefer set/reset registers** where the hardware has them (GPIO `BSRR` on STM32): a single write,
  nothing to lose when an interrupt handler touches other bits.
- **Access width as documented.** A 32-bit register accessed as bytes, or the reverse, can fault or
  write neighbouring registers. With `-fstrict-volatile-bitfields`, accesses to volatile bit-fields
  "use a single access of the width of the field's type, aligned to a natural alignment if
  possible"; without it "the compiler uses the most efficient instruction", which may touch
  "memory-mapped registers unrelated to the one being updated". "The default value of this option is
  determined by the application binary interface for the target processor" (GCC manual).
- **Bit-fields for registers**: their layout is implementation-defined ([class.bit]) and each
  assignment is a separate read-modify-write of the containing word:

```cpp
// C++20
// Two fields of GPIOA_MODER (STM32F40x, 0x40020000) written through bit-fields and through masks.
#include <cstdint>

struct ModerBits {   // how bit-fields are allocated is implementation-defined ([class.bit])
    std::uint32_t mode0 : 2;
    std::uint32_t mode1 : 2;
    std::uint32_t mode2 : 2;
    std::uint32_t mode3 : 2;
    std::uint32_t mode4 : 2;
    std::uint32_t mode5 : 2;
    std::uint32_t mode6 : 2;
    std::uint32_t rest : 18;
};
static_assert(sizeof(ModerBits) == 4);

void two_fields_with_bitfields() {
    auto* const moder = reinterpret_cast<volatile ModerBits*>(0x4002'0000);
    moder->mode5 = 1;   // one read-modify-write of the 32-bit word
    moder->mode6 = 1;   // and a second one
}

void two_fields_with_masks() {
    auto* const moder = reinterpret_cast<volatile std::uint32_t*>(0x4002'0000);
    *moder = (*moder & ~(std::uint32_t{0xF} << 10)) | (std::uint32_t{0x5} << 10);
}
```

`two_fields_with_bitfields` compiles to two load, insert, store sequences (`ldr`, `bfi`, `str`
twice); `two_fields_with_masks` to one (`ldr`, `bic`, `orr`, `str`). Masks and shifts, generated
from the vendor's register description, keep both the layout and the number of accesses explicit.

Vendor headers already describe every register: CMSIS device headers such as ST's `stm32f407xx.h`
give `GPIOA->MODER` and `GPIO_MODER_MODER2_Pos`; SVD files describe the same registers in
machine-readable form for generators. A C++ layer over them (the template above, `constexpr` masks,
`enum class` field values) adds types without changing the accesses.

## 3. The Cortex-M interrupt model

From DUI 0553A, 2.3 and 4.2:

- **Exception entry** pushes a frame of eight words (R0-R3, R12, LR, PC and xPSR, without floating
  point) on the current stack, fetches the handler address from the vector table in parallel, and
  puts an `EXC_RETURN` value in LR; returning to that value ends the exception. With the FPU in use
  the frame also holds S0-S15 and FPSCR. Cortex-M4 can defer saving them until the handler uses the
  FPU (lazy stacking: enabled by default per Arm's latency article below; the FreeRTOS Cortex-M4F
  port sets the `ASPEN` and `LSPEN` bits of FPCCR).
- **Handlers are ordinary AAPCS functions**: the hardware saves exactly the caller-saved registers,
  so no attribute is needed. GCC's `interrupt` attribute on Arm takes `IRQ`, `FIQ`, `SWI`, `ABORT`
  or `UNDEF`; "On ARMv7-M the interrupt type is ignored, and the attribute means the function may be
  called with a word-aligned stack pointer" (GCC manual, ARM Function Attributes).
- **Tail-chaining**: "if there is a pending exception that meets the requirements for exception
  entry, the stack pop is skipped and control transfers to the new exception handler".
  **Late-arriving**: a higher-priority exception that arrives during stacking is taken first,
  without stacking twice.
- **Priorities**: "a lower priority value indicating a higher priority" (2.3.5); every interrupt
  defaults to 0, the highest configurable priority (CMSIS). The registers are 8 bits wide but only
  the top bits are implemented: two on Cortex-M0, three to eight on Cortex-M3/M4/M7 (CMSIS NVIC
  documentation; read the number back by writing 0xFF). `PRIGROUP` splits the bits into a
  pre-emption group and a sub-priority; FreeRTOS's Cortex-M ports require all bits to be pre-emption
  bits (`NVIC_SetPriorityGrouping(0)`).
- **Masking**: PRIMASK masks every exception with configurable priority; BASEPRI masks only those at
  or below a priority (CMSIS defines `__set_BASEPRI` only for cores with Thumb-2,
  `__ARM_ARCH_ISA_THUMB >= 2`: ARMv7-M and ARMv8-M Mainline, not ARMv6-M), so the most urgent
  handlers keep running during a critical section.

Other architectures differ. RISC-V traps go to `mtvec` and a handler must save what it uses and
return with `mret`; GCC's `interrupt` attribute does both:

```cpp
// C++20
// RISC-V: a machine-mode interrupt handler needs the attribute; an ordinary function does not
// save the registers it uses and returns with ret instead of mret.
#include <cstdint>

volatile std::uint32_t timer_ticks;

extern "C" [[gnu::interrupt("machine")]] void machine_timer_handler() {
    timer_ticks = timer_ticks + 1;
}

extern "C" void plain_function() {
    timer_ticks = timer_ticks + 1;
}
```

RISC-V GCC 16.2 at `-O2`: `machine_timer_handler` saves and restores the registers it uses (`a4`,
`a5`, `t0`) around the increment and ends with `mret`; `plain_function` is three instructions and
`ret`. Clang 23.1 also ends the handler with `mret`.

## 4. Barriers

Two kinds, not to be confused:

- **Compiler barriers** stop the compiler moving memory accesses: an `asm volatile("" ::: "memory")`
  or any inline assembly with a `"memory"` clobber (the CMSIS `__disable_irq()` is `cpsid i` with
  one), or `std::atomic_signal_fence`. They emit no instruction.
- **Hardware barriers** (DUI 0553A 2.2.4: the processor "can reorder some memory accesses", "has
  multiple bus interfaces", and some accesses "are buffered"): `DMB` "ensures that outstanding
  memory transactions complete before subsequent memory transactions", `DSB` "before subsequent
  instructions execute", `ISB` makes "the effect of all completed memory transactions ...
  recognizable by subsequent instructions".

Where a Cortex-M program needs a hardware barrier:

| Situation | Barrier | Source |
|---|---|---|
| after changing the MPU configuration | `DSB` then `ISB` | DUI 0553A 2.2.4 |
| after enabling the FPU in CPACR | `DSB` then `ISB` | DUI 0553A 4.6.6 |
| before `WFI` or `WFE`, so no memory transaction is outstanding during sleep | `DSB` | AN321 3.3 |
| after changing `SLEEPDEEP` or `SLEEPONEXIT` in the SCR, before sleeping or the exception exit | `DSB` | AN321 3.3 |
| after writing VTOR, when an exception must use the new table at once | `DSB` architecturally; Cortex-M0+, M3 and M4 already give accesses to the system control space that behaviour | AN321 4.11 |
| after changing a vector table entry, before enabling that exception | `DSB` | AN321 3.3 |
| after disabling an interrupt in the NVIC, when it must not be taken any more | `DSB` then `ISB` | AN321 4.6 |
| after changing an exception's priority | `DSB` | AN321 3.3 |
| between enabling a peripheral's clock and accessing the peripheral (STM32F40x) | `DSB` (or the stated number of NOPs, or a dummy read of the RCC register) | ST errata ES0182 2.2.13 |
| ordering CPU writes to a buffer before the write that starts a DMA, on a core with caches or write buffering in the path | `DMB` or `DSB`, plus cache maintenance on Cortex-M7 | DUI 0553A 2.2.4; CMSIS `SCB_CleanDCache_by_Addr` |

`std::atomic` with acquire or release ordering emits `dmb ish` on ARMv6-M and ARMv7-M (section 6).
Arm's AN321 also lists delays that barriers cannot fix and that the device documentation must cover:
from enabling a peripheral's clock until the peripheral can be accessed, and from a write that
disables an interrupt at a peripheral until the request stops. For the first, ST's errata for the
STM32F40x give a `DSB`, a number of NOPs or a dummy read of the register (table above); for the
second, AN321 4.9 gives a
sequence: disable at the peripheral, read the peripheral register back, disable and clear the
interrupt in the NVIC, and repeat the clear while the NVIC still shows it pending.

## 5. Interrupt latency and jitter

**What the hardware takes.** Arm's article on Cortex-M interrupt latency (Joseph Yiu, Arm Community
blog, 2016) gives the cycles "from the interrupt request being asserted until the first instruction
of the handler is ready", with zero-wait-state memory:

| Core | Cycles | Conditions stated |
|---|---|---|
| Cortex-M0 | 16 | zero wait state memory, no other bus master, interrupt not blocked |
| Cortex-M0+ | 15 | the same |
| Cortex-M3 | 12 | the same |
| Cortex-M4 | 12 | the same, with lazy FP stacking enabled (the default) |

At 168 MHz, 12 cycles are about 71 ns. These are the floor; the article lists what adds to them:
wait states, other bus masters, an unaligned or bit-band transfer in progress, a running handler of
equal or higher priority, and the software in the handler. To them a design adds:

- **Masking**: every critical section that sets PRIMASK delays every interrupt by its length. Keep
  them to a few instructions, and use BASEPRI to leave the urgent interrupts unmasked.
- **Higher-priority handlers**: the worst case of a handler includes every higher-priority handler
  that can run before and during it (`rtos-and-real-time.md`, section 6).
- **Flash wait states and caches**: the handler's first instructions come from flash. On the
  STM32F40x the ART accelerator gives performance "equivalent to 0 wait state program execution from
  flash memory at a CPU frequency up to 168 MHz" on CoreMark (DS8626 3.2) through a prefetch queue
  and branch cache; a cache miss still waits. Handlers placed in RAM or TCM do not.
- **The RTOS**: a kernel that masks interrupts up to `configMAX_SYSCALL_INTERRUPT_PRIORITY` delays
  the handlers at or below that priority; handlers above it are never delayed by the kernel but
  cannot call it (`rtos-and-real-time.md`).
- **Low-power modes**: waking from a deep-sleep mode restarts clocks; the part's datasheet gives the
  wake-up times.

**Measuring it on the target**, from the most to the least direct:

1. A GPIO set at the start of the handler and a logic analyser or oscilloscope on the event pin and
   the GPIO pin; the time between the two edges, over millions of events, with the maximum.
2. A timer that both starts the event and keeps counting: the handler reads the counter as its first
   action; the count is the latency in timer ticks.
3. The core's cycle counter around a piece of code, for execution time distributions:

```cpp
// C++20
// The Cortex-M cycle counter (DWT CYCCNT), on cores that have one (ARMv7-M and ARMv8-M
// Mainline; not Cortex-M0/M0+). Addresses and bits from Arm's CMSIS core_cm4.h:
// DCB/CoreDebug at 0xE000EDF0 with DEMCR at +0x0C (TRCENA bit 24); DWT at 0xE0001000 with
// CTRL at +0x00 (CYCCNTENA bit 0, NOCYCCNT bit 25) and CYCCNT at +0x04.
#include <cstdint>

namespace cycle_counter {

inline volatile std::uint32_t& demcr() { return *reinterpret_cast<volatile std::uint32_t*>(0xE000'EDFC); }
inline volatile std::uint32_t& dwt_ctrl() { return *reinterpret_cast<volatile std::uint32_t*>(0xE000'1000); }
inline volatile std::uint32_t& dwt_cyccnt() { return *reinterpret_cast<volatile std::uint32_t*>(0xE000'1004); }

constexpr std::uint32_t demcr_trcena = std::uint32_t{1} << 24;
constexpr std::uint32_t ctrl_cyccntena = std::uint32_t{1} << 0;
constexpr std::uint32_t ctrl_nocyccnt = std::uint32_t{1} << 25;

// Returns false on a core without a cycle counter.
inline bool start() {
    demcr() = demcr() | demcr_trcena;   // enables the DWT block
    if ((dwt_ctrl() & ctrl_nocyccnt) != 0) {
        return false;
    }
    dwt_cyccnt() = 0;
    dwt_ctrl() = dwt_ctrl() | ctrl_cyccntena;
    return true;
}

// Unsigned subtraction of two readings is correct across one wrap of the 32-bit counter.
inline std::uint32_t now() { return dwt_cyccnt(); }

}  // namespace cycle_counter

void control_step();   // the code being measured

std::uint32_t measure_once() {
    const std::uint32_t start = cycle_counter::now();
    control_step();
    return cycle_counter::now() - start;
}
```

ARM GCC 16.2 at `-O2`: `measure_once` is two loads of `0xE0001004` around the call and a subtract.
Cortex-M0 and M0+ have no `CYCCNT` (`core_cm0plus.h` has no such register); `DWT_CTRL.NUMCOMP` (bits
31:28) also says how many comparators the DWT has, which is the number of hardware watchpoints a
debugger can use. CMSIS's `core_cm7.h` also declares a lock access register (`DWT->LAR`) in the
Cortex-M7 DWT: if the counter does not start on a Cortex-M7 part, that register and the core's
technical reference manual are where to look.

Record the distribution, not an average, in a structure that costs constant time per sample and
allocates nothing:

```cpp
// C++20
// A fixed-size latency histogram for a microcontroller: no allocation, constant time per sample,
// the exact maximum kept. Bucket k counts samples in [2^k, 2^(k+1)) cycles (bucket 0 also holds 0).
#include <array>
#include <bit>
#include <cstddef>
#include <cstdint>

class CycleHistogram {
public:
    void record(std::uint32_t cycles) {
        ++counts_[bucket_of(cycles)];
        ++samples_;
        if (cycles > max_) {
            max_ = cycles;
        }
    }

    std::uint32_t max() const { return max_; }
    std::uint32_t samples() const { return samples_; }
    std::uint32_t count_in_bucket(std::size_t bucket) const { return counts_[bucket]; }

    // Smallest power of two that at least `per_million` parts per million of the samples stay
    // under: an upper bound for that percentile, at the resolution of the buckets.
    std::uint64_t percentile_bound(std::uint32_t per_million) const {
        const std::uint64_t needed = (std::uint64_t{samples_} * per_million + 999'999) / 1'000'000;
        std::uint64_t seen = 0;
        for (std::size_t k = 0; k < counts_.size(); ++k) {
            seen += counts_[k];
            if (seen >= needed) {
                return std::uint64_t{1} << (k + 1);
            }
        }
        return std::uint64_t{1} << counts_.size();
    }

private:
    static std::size_t bucket_of(std::uint32_t cycles) {
        return cycles == 0 ? 0 : static_cast<std::size_t>(31 - std::countl_zero(cycles));
    }

    std::array<std::uint32_t, 32> counts_{};
    std::uint32_t samples_ = 0;
    std::uint32_t max_ = 0;
};

int main() {
    CycleHistogram histogram;
    for (std::uint32_t i = 0; i < 9'999; ++i) {
        histogram.record(100 + i % 20);   // most samples: 100..119 cycles
    }
    histogram.record(5'000);              // one outlier
    const bool ok = histogram.samples() == 10'000 && histogram.max() == 5'000 &&
                    histogram.count_in_bucket(6) == 9'999 &&   // 64..127
                    histogram.percentile_bound(990'000) == 128 &&     // p99 under 128 cycles
                    histogram.percentile_bound(1'000'000) == 8'192;   // all under 8192
    return ok ? 0 : 1;
}
```

Run on GCC 16.2 and Clang 23.1 (x86-64), under ASan and UBSan, and compiled with MSVC 19.51; for
Cortex-M4 and Cortex-M0+ with ARM GCC 16.2. `nm -u` on the Cortex-M objects is a reminder of what
small code needs from the toolchain: `memset` (zeroing the histogram) on both, and `__aeabi_llsl` (a
64-bit shift from libgcc) on Cortex-M0+.

An observed maximum is a **lower bound** on the worst case, not a proof of it. Run long, under the
worst load (every interrupt source active, DMA running, flash being written if the product does
that), and keep the histograms with the release (`rtos-and-real-time.md`, section 6).

## 6. Sharing data with an interrupt handler

The C++ memory model describes threads and signal handlers, not interrupt handlers. On a single-core
microcontroller an interrupt handler behaves like a signal handler that can run between any two
instructions of the main program: the same rules keep the code correct, and they are what the
compiler understands.

**Lock-free atomics.** What ARM GCC 16.2 generates:

| | Cortex-M0+ (ARMv6-M) | Cortex-M3, Cortex-M4 (ARMv7-M) |
|---|---|---|
| `ATOMIC_INT_LOCK_FREE` | 1 (sometimes) | 2 (always) |
| `std::atomic<std::uint32_t>::is_always_lock_free` | `false` | `true` (also for 8-bit) |
| relaxed load / store of 32 bits | `ldr` / `str` | `ldr` / `str` |
| acquire load / release store | `ldr` + `dmb ish` / `dmb ish` + `str` | the same |
| `fetch_add` | call to `__atomic_fetch_add_4` | `ldrex`/`strex` loop, inline |
| `std::atomic_flag::test_and_set` | call to `__atomic_test_and_set` | inline |
| 64-bit load | call to `__atomic_load_8` | call to `__atomic_load_8` (`ATOMIC_LLONG_LOCK_FREE` is 1) |

The calls need a library (libatomic was not built for the Compiler Explorer toolchain), and a
library implementation for a core without exclusive-access instructions has to mask interrupts. The
standard requires `std::atomic_flag` to be lock-free; on ARMv6-M this toolchain still emits a call.
Consequences:

- Share **single words through atomic loads and stores**: they are plain loads and stores on every
  Cortex-M. Do read-modify-write in one place only (the handler or the main loop), never both.
- On ARMv6-M, **no `fetch_add`, `exchange` or `compare_exchange` on shared data**; use a critical
  section, or redesign so each side only writes its own variable.
- **64-bit values** (a tick count, a timestamp) are two words: read them inside a critical section.
- `volatile` alone gives neither atomicity nor ordering of the surrounding non-volatile data; use it
  for registers, and `std::atomic` (or a critical section) for data.

**A queue from a handler to the main loop**, with only loads and stores of the indices, so it is the
same on Cortex-M0+ and Cortex-M4 (no library call, no `ldrex`/`strex` in either build):

```cpp
// C++20
// A byte queue between one interrupt handler (producer) and the main loop (consumer).
// Only atomic loads and stores of 32-bit indices, no read-modify-write: on ARMv6-M (Cortex-M0,
// M0+), where std::atomic<std::uint32_t> is not always lock-free because its read-modify-write
// operations need a library call, these loads and stores still compile to plain LDR and STR.
#include <array>
#include <atomic>
#include <cstddef>
#include <cstdint>
#include <optional>

template <std::size_t Capacity>
class IsrByteQueue {
    static_assert(Capacity >= 2 && (Capacity & (Capacity - 1)) == 0,
                  "a power of two, so the free-running indices wrap correctly");

public:
    // Producer side: call only from the one interrupt handler.
    bool push(std::uint8_t byte) {
        const std::uint32_t head = head_.load(std::memory_order_relaxed);
        const std::uint32_t tail = tail_.load(std::memory_order_acquire);
        if (head - tail == Capacity) {
            return false;   // full: the handler counts an overrun; it never waits
        }
        buffer_[head % Capacity] = byte;
        head_.store(head + 1, std::memory_order_release);   // publishes the byte
        return true;
    }

    // Consumer side: call only from the main loop (or one task).
    std::optional<std::uint8_t> pop() {
        const std::uint32_t tail = tail_.load(std::memory_order_relaxed);
        const std::uint32_t head = head_.load(std::memory_order_acquire);
        if (head == tail) {
            return std::nullopt;
        }
        const std::uint8_t byte = buffer_[tail % Capacity];
        tail_.store(tail + 1, std::memory_order_release);   // gives the slot back
        return byte;
    }

private:
    std::array<std::uint8_t, Capacity> buffer_{};
    std::atomic<std::uint32_t> head_{0};   // written by the producer only
    std::atomic<std::uint32_t> tail_{0};   // written by the consumer only
};

IsrByteQueue<64> uart_rx;

// What the receive interrupt handler does with each byte.
void on_byte_received(std::uint8_t byte, std::uint32_t& overruns) {
    if (!uart_rx.push(byte)) {
        ++overruns;
    }
}

int main() {
    // A host test of the logic: fill, overflow, drain, and wrap the indices.
    std::uint32_t overruns = 0;
    for (int i = 0; i < 70; ++i) {
        on_byte_received(static_cast<std::uint8_t>(i), overruns);
    }
    int drained = 0;
    while (const auto byte = uart_rx.pop()) {
        if (*byte != drained) {
            return 1;
        }
        ++drained;
    }
    for (int round = 0; round < 1000; ++round) {   // indices advance far past the capacity
        on_byte_received(static_cast<std::uint8_t>(round), overruns);
        const auto byte = uart_rx.pop();
        if (!byte || *byte != static_cast<std::uint8_t>(round)) {
            return 2;
        }
    }
    return (drained == 64 && overruns == 6) ? 0 : 3;
}
```

Run on GCC 16.2 and Clang 23.1 (x86-64), under ASan and UBSan, compiled with MSVC 19.51, and for
Cortex-M0+ and Cortex-M4 with ARM GCC 16.2. It is the single-producer single-consumer ring of
`.claude/skills/cpp-lock-free-concurrency/SKILL.md` reduced to one core: the release store publishes
the byte, the acquire load sees it. A full queue is the handler's problem: it counts and drops, it
never waits.

**Critical sections, and sleeping without losing a wake-up** (Cortex-M, GCC or Clang inline
assembly):

```cpp
// C++20
// Cortex-M (GCC or Clang inline assembly): an interrupt-masking critical section that nests,
// a 64-bit tick count shared with an interrupt handler, and sleeping without losing a wake-up.
#include <atomic>
#include <cstdint>

namespace cortex_m {

inline std::uint32_t read_primask() {
    std::uint32_t value;
    asm volatile("mrs %0, primask" : "=r"(value)::"memory");
    return value;
}
inline void disable_interrupts() { asm volatile("cpsid i" ::: "memory"); }
inline void enable_interrupts() { asm volatile("cpsie i" ::: "memory"); }
// Arm AN321: a DSB before WFI, so no memory transaction is outstanding when the core sleeps.
inline void wait_for_interrupt() { asm volatile("dsb 0xF\n\twfi" ::: "memory"); }

// Masks every interrupt with configurable priority for the lifetime of the object and puts
// PRIMASK back as it was, so it nests and is safe to use where interrupts are already masked.
// The "memory" clobbers stop the compiler moving memory accesses across the boundaries.
class InterruptLock {
public:
    InterruptLock() : was_masked_{(read_primask() & 1u) != 0} { disable_interrupts(); }
    ~InterruptLock() {
        if (!was_masked_) {
            enable_interrupts();
        }
    }
    InterruptLock(const InterruptLock&) = delete;
    InterruptLock& operator=(const InterruptLock&) = delete;

private:
    bool was_masked_;
};

}  // namespace cortex_m

namespace {

// Written by the SysTick handler. A 64-bit value is two words on a 32-bit core, so a reader
// that is interrupted between the two loads can see half of an update.
volatile std::uint64_t tick_count = 0;
std::atomic<bool> work_pending{false};   // loads and stores only: plain LDRB/STRB

}  // namespace

extern "C" void SysTick_Handler() {
    tick_count = tick_count + 1;
    work_pending.store(true, std::memory_order_relaxed);
}

std::uint64_t ticks_now() {
    const cortex_m::InterruptLock lock;   // a few cycles of masking: both words are consistent
    return tick_count;
}

void idle_until_work() {
    // PRIMASK set: an interrupt that becomes pending still wakes WFI, but its handler runs only
    // after interrupts are enabled again, so the check and the sleep cannot race.
    cortex_m::disable_interrupts();
    while (!work_pending.load(std::memory_order_relaxed)) {
        cortex_m::wait_for_interrupt();
        cortex_m::enable_interrupts();   // the pending handler runs here
        cortex_m::disable_interrupts();
    }
    work_pending.store(false, std::memory_order_relaxed);
    cortex_m::enable_interrupts();
}
```

Compiled for Cortex-M0+ and Cortex-M4 with ARM GCC 16.2. `ticks_now` is `mrs`, `cpsid i`, a two-word
load (`ldrd` on M4, `ldmia` on M0+), and `cpsie i` only if interrupts were enabled on entry.
`idle_until_work` relies on DUI 0553A 2.5.2: with PRIMASK set, an interrupt that arrives "wakes up
but does not execute the interrupt handler until the processor sets PRIMASK to zero", so the flag
cannot be set between the check and the `wfi`. For a critical section that must not delay the most
urgent interrupts, raise BASEPRI instead of setting PRIMASK (ARMv7-M; CMSIS `__set_BASEPRI`).

## Sources

- cppreference `language/cv`; N4861 and N4950 [expr.ass] and [depr.volatile.type]; eel.is current
  draft [depr.volatile.type]; P2327R1 (open-std.org, 2021).
- GCC 16.2 manual: Code Gen Options (`-fstrict-volatile-bitfields`), ARM Function Attributes
  (`interrupt`), RISC-V Function Attributes (`interrupt`).
- Arm: Cortex-M4 Devices Generic User Guide DUI 0553A (2.1, 2.2.4, 2.3, 2.5, 4.2, 4.3, 4.6.6);
  Application Note 321, "ARM Cortex-M Programming Guide to Memory Barrier Instructions", DAI 0321A,
  2012 (3.3, 4.6, 4.9, 4.11); CMSIS 6.4.0 `core_cm4.h`, `core_cm0plus.h`, `core_cm7.h`,
  `cmsis_gcc.h` and the NVIC documentation; J. Yiu, "A Beginner's Guide on Interrupt Latency - and
  Interrupt Latency of the Arm Cortex-M processors", Arm Community blog, 1 April 2016.
- ST: DS8626 Rev 12 (3.2 ART accelerator); errata ES0182 Rev 19 (2.2.13).
- FreeRTOS-Kernel V11.3.3 `portable/GCC/ARM_CM4F/port.c` (FPCCR, priority grouping check).
- Compiler Explorer runs, 2026-11-30: ARM GCC 16.2.0 (Cortex-M0+, Cortex-M4), RISC-V GCC 16.2 and
  Clang 23.1, x86-64 GCC 16.2, Clang 23.1, MSVC 19.51.
