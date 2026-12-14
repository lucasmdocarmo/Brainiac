# Debugging, testing and emulation

A debug probe, OpenOCD and GDB on a Cortex-M; getting output out of the target (semihosting, RTT);
finding the cause of a HardFault; running firmware under QEMU; and testing driver logic on the host.
Checked on 2026-11-30 against the OpenOCD 0.12.0 user's guide (openocd.org/doc), the GDB manual
(sourceware.org/gdb, current), Arm's semihosting specification (ARM-software/abi-aa), Arm's
Cortex-M4 generic user guide and CMSIS 6.4.0, the QEMU documentation (the release is 11.1.3; pages
read from the current documentation tree) and the OpenOCD repository at tag v0.12.0. The C++
examples were compiled on Compiler Explorer (ARM GCC 16.2.0 for Cortex-M4; the host test also on
x86-64 GCC 16.2, Clang 23.1 and MSVC 19.51, run, and run under ASan and UBSan). **No command in this
file was executed here**: no probe, board or emulator was available. Connecting a probe, flashing,
erasing, changing option bytes and powering hardware are the user's actions.

## 1. Probes and the debug port

Cortex-M parts expose Arm's debug port over SWD (two signals, SWDIO and SWCLK) or JTAG; the
STM32F405/407 has both ("Serial wire debug (SWD) & JTAG", DS8626). The probe in between speaks one
of a few protocols: CMSIS-DAP (Arm's open protocol, implemented for example by Raspberry Pi's
debugprobe firmware, release 2.3.1), ST-LINK, SEGGER J-Link. OpenOCD drives all three.

```bash
# not executed here
openocd -f interface/stlink.cfg -f target/stm32f4x.cfg        # or interface/cmsis-dap.cfg
```

The configuration files named exist in OpenOCD 0.12.0's `tcl/` tree (`interface/stlink.cfg`,
`interface/cmsis-dap.cfg`, `interface/jlink.cfg`, `target/stm32f4x.cfg`, and board files such as
`board/stm32f4discovery.cfg`); the user's guide shows the general form `openocd -f
interface/ADAPTER.cfg -f board/MYBOARD.cfg`. OpenOCD then listens for GDB on port 3333, for telnet
on 4444 and for Tcl on 6666 (defaults, "Server Configuration"). OpenOCD's last release is 0.12.0
(January 2023); development continues in its repository, and many vendors ship builds of later
sources, so check the version of the binary in use before relying on a command.

## 2. GDB through OpenOCD

```text
(gdb) target extended-remote :3333     # connect to OpenOCD
(gdb) monitor reset halt               # an OpenOCD command: reset and stop at the reset vector
(gdb) load                             # write the ELF's loadable sections to the target
(gdb) break firmware_main
(gdb) continue
```

- `reset halt` stops the core "immediately"; `reset init` also runs the target's reset-init script;
  `reset run` lets it run (OpenOCD guide, "General Commands").
- Flashing without GDB: `program filename [preverify] [verify] [reset] [exit] [offset]`, "a helper
  script that simplifies using OpenOCD as a standalone programmer", for example `openocd -f ... -c
  "program firmware.elf verify reset exit"`; or `flash write_image [erase] [unlock] filename
  [offset] [type]` with types `bin`, `ihex`, `elf`, `s19` (OpenOCD guide, "Flash Commands"). Not
  executed here.
- **Breakpoints in flash** cannot be software breakpoints (the code cannot be patched in place), so
  they use the core's hardware comparators. GDB decides by itself when the target supplies a memory
  map: `set breakpoint auto-hw on` "is the default behavior" and uses "the target memory map to
  decide if software or hardware breakpoint must be used". The comparators are few and fixed per
  part: breakpoints use the Flash Patch and Breakpoint unit (FPB), data watchpoints the DWT, which
  reports its count in `DWT_CTRL.NUMCOMP` (bits 31:28, CMSIS); the part's documentation gives both
  numbers. `set remote hardware-breakpoint-limit` and `set remote hardware-watchpoint-limit` tell
  GDB the limits.
- **Optimised code**: debug the build that ships, with `-g` and `-Og` or the release level, and
  expect variables to be "optimized out"; `-O0` changes timing and code size enough to hide or
  create problems (`registers-and-interrupts.md`, section 2).
- RTOS awareness (each task appears as a GDB thread): `$_TARGETNAME configure -rtos auto`, with
  FreeRTOS and Zephyr among the supported kernels in OpenOCD 0.12.0; some kernels need extra symbols
  linked in (OpenOCD guide, "RTOS Support"). `.claude/skills/cpp-debugging/SKILL.md` covers GDB
  itself in depth.

## 3. Getting output out of the target

| Channel | How it works | Cost on the target | Use |
|---|---|---|---|
| UART | the firmware writes bytes to a serial port | the driver's time per byte (87 µs per character at 115200 baud), interrupts or DMA | logs in the field |
| Semihosting | a trap instruction that the debugger services: `BKPT #0xAB` on M-profile (Arm semihosting specification) | **the core stops** for every call until the debugger has handled it | bench only: printing from early bring-up, running tests that report through the host |
| RTT (SEGGER Real Time Transfer) | the firmware writes into ring buffers in RAM, found through a control block; the probe reads them while the core runs | a copy into RAM; the probe's memory reads compete for the bus | high-rate logs and data while debugging |
| ITM/SWO | the core's trace output on a dedicated pin (Cortex-M3/M4/M7: `ITM_Type` is in CMSIS `core_cm4.h`, not in `core_cm0plus.h`) | a write to a stimulus register per word | trace and printf-style output where the pin is available |

- Semihosting with OpenOCD: `arm semihosting enable`; "Semihosting allows for code executing on an
  ARM target to use the I/O facilities on the host computer". With newlib, `--specs=rdimon.specs`
  links the semihosting system calls. The Cortex-M4 guide says `BKPT` "causes the processor to enter
  Debug state": a semihosting call with no debugger attached is not serviced, so semihosting code
  must never reach a product.
- RTT with OpenOCD 0.12.0: `rtt setup address size ID` (OpenOCD "searches for a control block with
  the identifier ID starting at the memory address address within the next size bytes"; the current
  development guide makes ID optional with the default "SEGGER RTT"), `rtt start`, then `rtt server
  start port channel` to expose a channel on a TCP port.

## 4. Finding the cause of a HardFault

When a fault escalates to HardFault, the core has stacked the eight-word frame (R0-R3, R12, LR, PC,
xPSR) on whichever stack was in use, and the System Control Block holds the reason: the Configurable
Fault Status Register (CFSR, `0xE000ED28`), the HardFault Status Register (HFSR, `0xE000ED2C`) and,
when the corresponding valid bits in CFSR are set, the faulting data address in MMFAR (`0xE000ED34`)
or BFAR (`0xE000ED38`), valid when CFSR's `MMARVALID` or `BFARVALID` bit is set (CMSIS `SCB_Type`;
DUI 0553A 4.3). The stacked PC locates the faulting code, except for an imprecise bus fault: with
`IMPRECISERR` set, "the return address in the stack frame is not related to the instruction that
caused the error" and BFAR is not written. `addr2line -e firmware.elf <pc>` or GDB's `info symbol`
turns the PC into a source location. Enable the separate MemManage, BusFault and UsageFault handlers
(SHCSR bits 16 to 18) to get the specific fault instead of HardFault.

```cpp
// C++20
// Cortex-M3/M4/M7 (Thumb-2): record why and where a HardFault happened, then reset.
// Register addresses from CMSIS core_cm4.h: SCB at 0xE000ED00, AIRCR +0x0C, CFSR +0x28,
// HFSR +0x2C, MMFAR +0x34, BFAR +0x38. The reset sequence is CMSIS's __NVIC_SystemReset.
#include <cstdint>

struct FaultRecord {
    std::uint32_t magic;
    std::uint32_t r0, r1, r2, r3, r12, lr, pc, xpsr;   // the frame the core stacked
    std::uint32_t cfsr, hfsr, mmfar, bfar;            // why, and at which data address
};

constexpr std::uint32_t fault_record_magic = 0xFA17'5EED;

// .noinit is not zeroed by the startup code (startup-and-linker-scripts.md), so the record is
// still there after the reset below, on parts whose RAM keeps its contents through it.
[[gnu::section(".noinit")]] FaultRecord last_fault;

namespace {

std::uint32_t read_word(std::uintptr_t address) {
    return *reinterpret_cast<volatile std::uint32_t*>(address);
}

}  // namespace

extern "C" [[noreturn]] void record_fault_and_reset(const std::uint32_t* frame) {
    last_fault = FaultRecord{fault_record_magic, frame[0], frame[1], frame[2], frame[3], frame[4],
                             frame[5], frame[6], frame[7], read_word(0xE000'ED28),
                             read_word(0xE000'ED2C), read_word(0xE000'ED34), read_word(0xE000'ED38)};
    asm volatile("dsb 0xF" ::: "memory");
    const std::uint32_t priority_group = read_word(0xE000'ED0C) & (0x7u << 8);
    *reinterpret_cast<volatile std::uint32_t*>(0xE000'ED0C) =
        (0x5FAu << 16) | priority_group | (1u << 2);   // VECTKEY, keep PRIGROUP, SYSRESETREQ
    asm volatile("dsb 0xF" ::: "memory");
    for (;;) {
    }
}

// Which stack holds the frame: bit 2 of the EXC_RETURN value in LR (0: MSP, 1: PSP). Naked, so
// no prologue changes the stack pointer before it is read.
extern "C" [[gnu::naked]] void HardFault_Handler() {
    asm volatile(
        "tst lr, #4\n\t"
        "ite eq\n\t"
        "mrseq r0, msp\n\t"
        "mrsne r0, psp\n\t"
        "b record_fault_and_reset\n\t");
}
```

ARM GCC 16.2: the handler is exactly the five instructions written, at `-O2` and at `-O0`, because
it is `naked`; `last_fault` is placed in a `NOBITS` section `.noinit`. Without `naked`, the prologue
a compiler emits at `-O0` moves the stack pointer before it is read, and the recorded frame is
wrong; the skill pack this skill was checked against omits `naked` in the same handler. The `ite`
and conditional `mrs` instructions are Thumb-2: on Cortex-M0/M0+ use a branch instead. If the fault
was a stack overflow, the stacking itself may have faulted (the stacking-error bits in CFSR say so),
and the frame is not trustworthy.

After the reset, the startup code or the application checks `last_fault.magic`, reports the record
through the normal logging channel, and clears the magic.

**Undefined-behaviour checks on the target.** `-fsanitize=undefined -fsanitize-trap=all` needs no
run-time library: ARM GCC 16.2 compiled a signed multiplication, an indexed load and a shift with
the checks inline, no undefined symbol left, and a failing check executing `udf #255`, which ends in
the fault handler above. It costs code size and time on every checked operation, so it suits test
builds on the target; the host builds keep the full sanitizers
(`.claude/skills/cpp-debugging/references/sanitizers-ub-threads-realtime.md`).

## 5. QEMU for Cortex-M and RISC-V

QEMU 11.1.3 (download.qemu.org) emulates complete boards. M-profile machines in the Arm board list
(QEMU documentation):

| Machines | Core (QEMU documentation) |
|---|---|
| `mps2-an385`, `mps2-an511` | Cortex-M3 |
| `mps2-an386` | Cortex-M4 |
| `mps2-an500` | Cortex-M7 |
| `mps2-an505`; `mps2-an521` and `mps3-an524` | Cortex-M33; dual Cortex-M33 |
| `mps3-an547`; `mps3-an555` | Cortex-M55; Cortex-M85 (without PACBTI) |
| `stm32vldiscovery` (STM32F100RBT6), `netduino2` (STM32F205RFT6) | Cortex-M3 |
| `netduinoplus2`, `olimex-stm32-h405` (STM32F405RGT6), `b-l475e-iot01a` (STM32L475VG) | Cortex-M4F |
| `lm3s6965evb`, `lm3s811evb` (Stellaris), `microbit` (nRF51), `musca-a`, `musca-b1` | see each board's page |

The STM32 models implement the core, ADC, EXTI, USART, SPI, SYSCFG, timers and, on STM32F4 only, RCC
"reset and enable only"; the documentation lists GPIO, DMA, I2C, the flash interface, PWR, the RTC,
the watchdogs and others as **not implemented**. Firmware that waits for a GPIO, a DMA completion or
the PLL lock behaves differently from the chip. The MPS2 and MPS3 boards "are FPGA based", and "the
details of the board as seen by the guest depend significantly on the FPGA image" (QEMU
documentation): firmware for them is linked for the memory map of the emulated image, which Arm
documents per image, not for an STM32.

```bash
# not executed here
qemu-system-arm -M mps2-an386 -nographic -kernel firmware.elf \
    -semihosting-config enable=on,target=native -s -S
arm-none-eabi-gdb firmware.elf -ex "target remote :1234"
```

`-s` is "shorthand for `-gdb tcp::1234`", `-S` does "not start CPU at startup", `-nographic` makes
QEMU "a simple command line application" with the serial port and monitor on standard I/O, and
`-semihosting-config` enables semihosting ("this allows guest direct access to the host filesystem,
so should only be used with a trusted guest"). `-device loader,file=fw.elf,cpu-num=0` loads an ELF
and sets that CPU's PC to its entry point (generic loader). For RISC-V, the `virt` machine loads
OpenSBI by default; with `-bios none` "QEMU will not automatically load any firmware" and bare-metal
code must provide everything. `-icount shift=N` runs "one instruction every 2^N ns of virtual time":
reproducible, and unrelated to the timing of real hardware.

**User-mode QEMU** (`qemu-arm`, `qemu-riscv32`, `qemu-aarch64` and the others) is a different tool:
it runs Linux programs built for another CPU and translates their system calls to the host's (QEMU
documentation, "User Mode Emulation"). It can run the host-style unit tests of section 6
cross-compiled for the target's instruction set with a Linux toolchain (the sysroot option `-L`;
`.claude/skills/cpp-compilers-codegen/references/templates-modules-cross.md`), which catches
compiler and instruction-set differences; it cannot run a bare-metal image.

**What QEMU proves**: that startup code, linker script, vector table and logic work together, in CI,
without hardware. **What it does not**: timing, interrupt latency, peripheral behaviour beyond the
model, flash wait states, power. Those are measured on the target.

## 6. Testing driver logic on the host

Most firmware bugs are in logic that does not need the hardware: protocol parsing, state machines,
buffer management, scaling and filtering. Build that code for the host as well, run its tests with
the host's sanitizers (`.claude/skills/cpp-testing/SKILL.md`), and keep the code that touches
registers thin. A template parameter for the register access lets the same driver code run against a
fake on the host and the real registers on the target, with no virtual call on the target:

```cpp
// C++20
// Driver logic written against a small register interface, so the same code is tested on the
// host with a fake and runs on the target with the real registers (STM32F40x USART2 here).
#include <array>
#include <cstddef>
#include <cstdint>
#include <span>

template <typename Registers>
class UartWriter {
public:
    explicit UartWriter(Registers& registers) : registers_{registers} {}

    void write(std::span<const std::uint8_t> bytes) {
        for (const std::uint8_t byte : bytes) {
            while (!registers_.transmit_empty()) {
            }
            registers_.write_data(byte);
        }
        while (!registers_.transmission_complete()) {
        }
    }

private:
    Registers& registers_;
};

// Target: SR at +0x00 (TXE bit 7, TC bit 6), DR at +0x04 of USART2 (ST's stm32f407xx.h).
struct Usart2Registers {
    static volatile std::uint32_t& word(std::uintptr_t offset) {
        return *reinterpret_cast<volatile std::uint32_t*>(0x4000'4400 + offset);
    }
    bool transmit_empty() const { return (word(0x00) & (1u << 7)) != 0; }
    bool transmission_complete() const { return (word(0x00) & (1u << 6)) != 0; }
    void write_data(std::uint8_t byte) { word(0x04) = byte; }
};

void send_on_target(std::span<const std::uint8_t> bytes) {
    Usart2Registers usart2;
    UartWriter<Usart2Registers>{usart2}.write(bytes);
}

// Host: records what was written; both status flags read as "busy" for a few polls after each
// write, as the hardware's do while a character shifts out. Every poll must move the fake
// towards "done": a status that never changes makes the driver's wait an infinite loop without
// side effects, which is undefined behaviour.
struct FakeRegisters {
    std::array<std::uint8_t, 64> written{};
    std::size_t count = 0;
    int polls_per_byte = 3;
    int busy_polls_left = 0;

    bool still_shifting() {
        if (busy_polls_left > 0) {
            --busy_polls_left;
            return true;
        }
        return false;
    }
    bool transmit_empty() { return !still_shifting(); }
    bool transmission_complete() { return !still_shifting(); }
    void write_data(std::uint8_t byte) {
        written[count++] = byte;
        busy_polls_left = polls_per_byte;
    }
};

int main() {
    FakeRegisters fake;
    UartWriter<FakeRegisters> writer{fake};
    constexpr std::array<std::uint8_t, 3> message{'o', 'k', '\n'};
    writer.write(message);
    return (fake.count == 3 && fake.written[0] == 'o' && fake.written[2] == '\n') ? 0 : 1;
}
```

Run on GCC 16.2 and Clang 23.1 (x86-64) and under ASan and UBSan with both, compiled with MSVC 19.51
and for Cortex-M4. In the target build `send_on_target` is two polling loops on `0x40004400` (`ldr`,
`lsls`, `bpl`) around a `str` to `0x40004404`: the template left nothing behind. The first version
of the fake kept "transmission complete" false forever; the driver's final wait was then an infinite
loop without side effects, which is undefined behaviour, and the test crashed with `SIGSEGV` on
Clang 23.1 and hung under GCC's sanitizers. A fake must change state as the hardware does.

On the target itself, run the same tests through the probe (results over semihosting or RTT) on
hardware in the loop, where timing, interrupts and real peripherals are part of the test.

## Sources

- OpenOCD user's guide (openocd.org/doc/html): Running, Server Configuration, General Commands
  (`reset`, `rtt`), Flash Commands (`program`, `flash write_image`), Architecture and Core Commands
  (`arm semihosting`); repository openocd-org/openocd tag v0.12.0 (`tcl/interface`, `tcl/target`,
  `tcl/board`); releases on openocd.org and GitHub.
- GDB manual (sourceware.org/gdb/current/onlinedocs): Set Breaks (`breakpoint auto-hw`), Connecting,
  Target Commands (`load`), Remote Configuration (hardware limits).
- Arm: semihosting specification (ARM-software/abi-aa `semihosting/semihosting.rst`, trap
  instructions); Cortex-M4 Devices Generic User Guide DUI 0553A (3.12.1 BKPT, 4.3 fault registers);
  CMSIS 6.4.0 `core_cm4.h` (`SCB_Type`, `DWT_CTRL_NUMCOMP`, `__NVIC_SystemReset`).
- QEMU documentation (qemu.org/docs): Arm System emulator board list, "Arm MPS2 and MPS3 boards",
  "STMicroelectronics STM32 boards", RISC-V `virt` and firmware, Generic Loader, invocation (`-s`,
  `-S`, `-gdb`, `-nographic`, `-semihosting-config`, `-icount`); download.qemu.org (11.1.3).
- ST DS8626 Rev 12 (debug features). Raspberry Pi debugprobe release 2.3.1 (GitHub).
- Compiler Explorer runs, 2026-11-30.
