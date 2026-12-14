# Startup code and linker scripts

From reset to the first line of application code on a Cortex-M, and the linker script that puts
every byte where the hardware and the startup code expect it. Checked on 2026-11-30 against Arm's
Cortex-M4 Devices Generic User Guide (DUI 0553A: 2.3.4 vector table, 2.3.7 exception entry, 4.3.4
VTOR, 4.6.6 enabling the FPU), Arm's CMSIS 6.4.0 (startup-file documentation, `core_cm4.h`), the GNU
ld manual (Output Section LMA, Input Section Wildcards, Options, PHDRS), ST's STM32F405/407
datasheet DS8626 Rev 12 (memory map, boot modes) and ST's `stm32f407xx.h`, and the RISC-V ELF psABI
and privileged specification. The startup file, the linker script and three programs were compiled
and **linked** with ARM GCC 16.2.0 (`arm-unknown-eabi`) on Compiler Explorer, and the results read
back with `readelf` and `nm` there; the outputs quoted are from those links. Nothing was run on
hardware or in an emulator. Linker facts not specific to bare metal (ELF sections and segments,
`--gc-sections`, `KEEP`, `__start_`/`__stop_` symbols) are in
`.claude/skills/cpp-compilers-codegen/references/binaries-and-linking.md` and are not repeated.

## 1. What happens at reset on a Cortex-M

1. The core reads two words from the vector table, which "on system reset ... is fixed at address
   0x00000000" (DUI 0553A 2.3.4): word 0 is the initial main stack pointer ("On reset, the processor
   loads the MSP with the value from address 0x00000000", 2.1.3), word 1 the address of the reset
   handler. "The least-significant bit of each vector must be 1, indicating that the exception
   handler is Thumb code" (2.3.4); the linker sets that bit for Thumb functions, and the dump in
   section 3 shows it.
2. What sits at address 0 depends on the part. On the STM32F405/407, addresses `0x0000 0000` to
   `0x000F FFFF` are "aliased to Flash, system memory or SRAM depending on the BOOT pins" (DS8626
   memory map), so the image is linked at the flash address `0x0800 0000` and seen at 0.
3. The core then runs the reset handler in Thread mode ("The processor enters Thread mode when it
   comes out of reset", 2.1.1) on the main stack. Nothing else is set up: the C++ program's static
   storage holds whatever RAM held, the FPU is off ("The FPU is disabled from reset. You must enable
   it before you can use any floating-point instructions", 4.6.6), and the clock is whatever the
   part selects at reset (16 MHz HSI on STM32F40x, DS8626 3.12).

The reset handler's job, in this order:

| Step | Why first |
|---|---|
| enable the FPU (cores with one, built for hard or softfp float) | any floating-point instruction before it faults; a constructor may use one |
| copy `.data` from its load address in flash to its run address in RAM | initialised globals read garbage otherwise |
| zero `.bss` | zero-initialised globals are not zero otherwise |
| run `.preinit_array`, then `.init_array` | constructors of objects with static storage duration, which may read `.data` and `.bss` |
| call the application, which never returns | there is nothing to return to; static destructors never run |

Clock and memory-controller set-up (a CMSIS `SystemInit`) goes before the copy when `.data` or the
stack lives in memory that needs it (external RAM), or when the copy should run at full speed;
otherwise the application can do it first thing, where it can report failures.

## 2. The startup file

```cpp
// C++20
// startup.cpp: vector table and reset handler for a Cortex-M4 part, used with cortex-m4.ld.
// Build: -mcpu=cortex-m4 -mthumb -ffreestanding -fno-exceptions -fno-rtti -nostartfiles
#include <cstddef>
#include <cstdint>

extern "C" {
// Defined by the linker script. Only their addresses mean anything.
extern std::uint32_t __data_load_start[];
extern std::uint32_t __data_start[];
extern std::uint32_t __data_end[];
extern std::uint32_t __bss_start[];
extern std::uint32_t __bss_end[];
extern std::uint32_t __stack_top[];

using InitFunction = void (*)();
extern InitFunction __preinit_array_start[];
extern InitFunction __preinit_array_end[];
extern InitFunction __init_array_start[];
extern InitFunction __init_array_end[];

[[noreturn]] void Reset_Handler();
void Default_Handler();

// Every handler the application does not define resolves to Default_Handler.
void NMI_Handler() __attribute__((weak, alias("Default_Handler")));
void HardFault_Handler() __attribute__((weak, alias("Default_Handler")));
void MemManage_Handler() __attribute__((weak, alias("Default_Handler")));
void BusFault_Handler() __attribute__((weak, alias("Default_Handler")));
void UsageFault_Handler() __attribute__((weak, alias("Default_Handler")));
void SVC_Handler() __attribute__((weak, alias("Default_Handler")));
void DebugMon_Handler() __attribute__((weak, alias("Default_Handler")));
void PendSV_Handler() __attribute__((weak, alias("Default_Handler")));
void SysTick_Handler() __attribute__((weak, alias("Default_Handler")));
void USART2_IRQHandler() __attribute__((weak, alias("Default_Handler")));
}

// The application's entry point. In C++ the function main "shall not be used within a
// program" ([basic.start.main]), so the reset handler calls a function with another name.
[[noreturn]] void firmware_main();

namespace {

using Handler = void (*)();

// Entry 0 is the initial main stack pointer, entries 1..15 the system exceptions,
// then one entry per device interrupt. USART2 is device interrupt 38 on STM32F40x
// (USART2_IRQn in ST's stm32f407xx.h), so the table has 16 + 39 entries here.
constexpr std::size_t device_interrupt_count = 39;

struct VectorTable {
    const void* initial_stack_pointer;
    Handler system[15];
    Handler device[device_interrupt_count];
};
static_assert(sizeof(VectorTable) == 4 * (16 + device_interrupt_count),
              "the core reads the table as consecutive 32-bit words");

constexpr VectorTable make_vector_table() {
    VectorTable table{__stack_top, {}, {}};
    table.system[0] = Reset_Handler;       // exception 1
    table.system[1] = NMI_Handler;         // 2
    table.system[2] = HardFault_Handler;   // 3
    table.system[3] = MemManage_Handler;   // 4
    table.system[4] = BusFault_Handler;    // 5
    table.system[5] = UsageFault_Handler;  // 6
    // 7..10 reserved: left null
    table.system[10] = SVC_Handler;        // 11
    table.system[11] = DebugMon_Handler;   // 12
    // 13 reserved
    table.system[13] = PendSV_Handler;     // 14
    table.system[14] = SysTick_Handler;    // 15
    for (Handler& entry : table.device) {
        entry = Default_Handler;
    }
    table.device[38] = USART2_IRQHandler;
    return table;
}

}  // namespace

// constinit: the table is constant-initialised, so it is in the image, not built at run time.
// The section name matches KEEP(*(.isr_vector)) in the linker script.
[[gnu::section(".isr_vector"), gnu::used]] constinit const VectorTable vector_table =
    make_vector_table();

extern "C" {

void Default_Handler() {
    for (;;) {
        // An interrupt nobody handles: stop here, where a debugger shows which one (IPSR).
    }
}

// The compiler may turn the copy loops of Reset_Handler into calls to memcpy and memset
// (GCC documents that a freestanding environment must provide memcpy, memmove, memset and
// memcmp). With -nostdlib these definitions are the ones that get linked. Build this file with
// -ffreestanding, or GCC turns the loops below into calls to themselves.
void* memcpy(void* destination, const void* source, std::size_t count) {
    auto* out = static_cast<unsigned char*>(destination);
    const auto* in = static_cast<const unsigned char*>(source);
    while (count-- != 0) {
        *out++ = *in++;
    }
    return destination;
}

void* memset(void* destination, int value, std::size_t count) {
    auto* out = static_cast<unsigned char*>(destination);
    while (count-- != 0) {
        *out++ = static_cast<unsigned char>(value);
    }
    return destination;
}

[[noreturn]] void Reset_Handler() {
#if defined(__ARM_FP)
    // 0. The FPU is disabled from reset: give full access to coprocessors 10 and 11 (CPACR,
    //    0xE000ED88, bits 20-23) before any floating-point instruction runs, then DSB and ISB.
    auto& cpacr = *reinterpret_cast<volatile std::uint32_t*>(0xE000'ED88);
    cpacr = cpacr | (std::uint32_t{0xF} << 20);
    asm volatile("dsb 0xF\n\tisb 0xF" ::: "memory");
#endif
    // 1. Copy initialised data from its load address in flash to its run address in RAM.
    const std::uint32_t* source = __data_load_start;
    for (std::uint32_t* word = __data_start; word != __data_end; ++word) {
        *word = *source++;
    }
    // 2. Zero .bss.
    for (std::uint32_t* word = __bss_start; word != __bss_end; ++word) {
        *word = 0;
    }
    // 3. Run the constructors of objects with static storage duration.
    for (InitFunction* function = __preinit_array_start; function != __preinit_array_end;
         ++function) {
        (*function)();
    }
    for (InitFunction* function = __init_array_start; function != __init_array_end; ++function) {
        (*function)();
    }
    // 4. Hand over. Static destructors are never run: firmware does not exit.
    firmware_main();
}

}  // extern "C"
```

Points that are easy to get wrong:

- **The vector table is data, built at compile time.** `constinit` makes the compiler reject any
  initialiser that is not a constant expression, so the table cannot silently become a dynamic
  initialisation that runs from `.init_array` after the core has already needed it. Entry 0 is the
  address of a linker-script symbol, which is a constant expression; a `reinterpret_cast` from an
  integer would not be (it is not allowed in constant expressions), which is why the table is a
  struct with a `const void*` first member instead of an array of integers or casts.
- **`static_assert` on the table's size** fails on any target whose pointers are not 4 bytes: built
  for x86-64 it reports `(440 == 220)`. The size also has to match the device's interrupt count; a
  table that is too short makes the core fetch a handler address from whatever follows it.
- **Handlers are ordinary functions.** Exception entry stacks R0-R3, R12, LR, PC and xPSR in
  hardware (DUI 0553A 2.3.7), which is exactly the set the AAPCS lets a called function clobber, so
  a Cortex-M handler needs no attribute and no assembly wrapper (`registers-and-interrupts.md`).
- **Weak aliases** let the application define `USART2_IRQHandler` and replace the default; with
  `extern "C"` the alias names are unmangled.
- **The linker symbols are not C++ objects.** Declaring them as arrays of unknown bound and walking
  from start to end is the conventional contract with the toolchain; the C++ standard has nothing to
  say about it. Keep that contract in this one file.
- **`main` is not called**: [basic.start.main] forbids using `main` within the program, so the
  handler calls `firmware_main`.

## 3. The linker script

```ld
/* Linker script for an STM32F405/407 (Cortex-M4F): 1 MiB flash, 128 KiB of contiguous SRAM
   (SRAM1 + SRAM2) and 64 KiB of CCM data RAM. Addresses from ST's stm32f407xx.h.
   Use it with -nostartfiles: startup.cpp provides the vector table and Reset_Handler. */

ENTRY(Reset_Handler)

MEMORY
{
  FLASH  (rx)  : ORIGIN = 0x08000000, LENGTH = 1024K
  RAM    (rwx) : ORIGIN = 0x20000000, LENGTH = 128K
  CCMRAM (rw)  : ORIGIN = 0x10000000, LENGTH = 64K
}

/* The main stack is a sized section at the start of RAM: the linker reports
   "region RAM overflowed" when stack, data and bss together do not fit, and an
   overflow runs off the start of RAM instead of into .data or .bss. */
STACK_SIZE = 8K;

/* Program headers named explicitly. Without them GNU ld puts the vector table, code and the
   (writable-flagged) .init_array into one segment and warns about a read-write-execute segment. */
PHDRS
{
  code   PT_LOAD FLAGS(5);   /* read + execute */
  tables PT_LOAD FLAGS(4);   /* read only */
  stack  PT_LOAD FLAGS(6);   /* read + write */
  data   PT_LOAD FLAGS(6);
  bss    PT_LOAD FLAGS(6);
  ccm    PT_LOAD FLAGS(6);
}

SECTIONS
{
  /* The core reads the initial SP and the reset vector from the start of the boot
     memory; on this part flash at 0x08000000 is aliased there when booting from flash. */
  .isr_vector ORIGIN(FLASH) :
  {
    KEEP(*(.isr_vector))
  } > FLASH :code

  .text :
  {
    *(.text .text.*)
    *(.rodata .rodata.*)
    . = ALIGN(4);
  } > FLASH

  /* Exception index and table for unwinding (present even with -fno-exceptions
     when code from a library has them). */
  .ARM.extab : { *(.ARM.extab* .gnu.linkonce.armextab.*) } > FLASH :tables
  .ARM.exidx :
  {
    __exidx_start = .;
    *(.ARM.exidx* .gnu.linkonce.armexidx.*)
    __exidx_end = .;
  } > FLASH

  /* Constructors of objects with static storage duration, run by Reset_Handler. */
  .preinit_array :
  {
    . = ALIGN(4);
    __preinit_array_start = .;
    KEEP(*(.preinit_array))
    __preinit_array_end = .;
  } > FLASH

  .init_array :
  {
    . = ALIGN(4);
    __init_array_start = .;
    KEEP(*(SORT_BY_INIT_PRIORITY(.init_array.*)))
    KEEP(*(.init_array))
    __init_array_end = .;
  } > FLASH

  .stack (NOLOAD) :
  {
    . = ALIGN(8);
    . = . + STACK_SIZE;
    . = ALIGN(8);
    __stack_top = .;
  } > RAM :stack

  /* Initialised data: runs in RAM (VMA), stored in flash (LMA) after everything above. */
  .data :
  {
    . = ALIGN(4);
    __data_start = .;
    *(.data .data.*)
    . = ALIGN(4);
    __data_end = .;
  } > RAM AT > FLASH :data
  __data_load_start = LOADADDR(.data);

  /* Zero-initialised data: takes no space in the image. */
  .bss (NOLOAD) :
  {
    . = ALIGN(4);
    __bss_start = .;
    *(.bss .bss.*)
    *(COMMON)
    . = ALIGN(4);
    __bss_end = .;
  } > RAM :bss

  /* Not touched by the startup code: after a reset that keeps RAM powered it still holds what
     was written before, for example a fault record (whether RAM survives a given reset: RM). */
  .noinit (NOLOAD) :
  {
    *(.noinit .noinit.*)
  } > RAM

  /* CCM data RAM is on the core's data bus only: no code, and no buffers a DMA must reach. */
  .ccmram (NOLOAD) :
  {
    *(.ccmram .ccmram.*)
  } > CCMRAM :ccm
}
```

What each part does, from the GNU ld manual:

- **`MEMORY`** names regions with attributes; the attributes decide only where sections that the
  script does not place ("orphans") may go.
- **`> RAM AT > FLASH`** gives `.data` a run address (VMA) in RAM and a load address (LMA) at "the
  next free address" in flash. A fixed `AT(addr)` does not see sections added later between `.text`
  and `.data`, and they overlap. Without either, the LMA rules of "Output Section LMA" apply.
  `LOADADDR(.data)` is the symbol the copy loop reads from; inside a section, `.` is the VMA.
- **`KEEP`** protects a section from `--gc-sections`: nothing references the vector table or the
  constructor arrays by name, so without `KEEP` they are discarded.
- **`SORT_BY_INIT_PRIORITY`** sorts `.init_array.NNNNN` sections "into ascending numerical order of
  the GCC init_priority attribute" before the unsorted `.init_array`, which is GCC's own order. A
  section matching two patterns goes to "the first match in the linker script".
- **`NOLOAD`** sections occupy addresses but no bytes in the image; `.bss`, the stack and `.noinit`
  are `NOLOAD`.
- **`PHDRS`** names the program headers. Without it, GNU ld put the vector table, the code and
  `.init_array` (flagged writable by the compiler) into one segment and printed `warning: ... has a
  LOAD segment with RWX permissions`; with it, the segments are `R E` (code), `R` (constructor
  table), `RW` (stack, data, bss). `--no-warn-rwx-segments` would only hide the warning.
- **The stack is a section** at the start of RAM. The linker then checks stack plus `.data` plus
  `.bss` against the region and fails the link with "region `RAM' overflowed" when they do not fit,
  and a stack overflow runs below `0x2000 0000` into an area DS8626's memory map shows as reserved,
  instead of silently into `.data`. Whether an access there faults is for the reference manual to
  say; the dependable stack guards are an MPU region and, on ARMv8-M, the stack-limit registers
  (`__set_MSPLIM` in CMSIS).
- **`.noinit`** is not touched by the startup code: a place for a crash record or a boot counter
  that survives a software reset, on parts whose RAM keeps its contents through that reset.
- **CCM RAM** on the STM32F40x: DS8626's bus-matrix figure shows the 64 KB CCM data RAM attached to
  the core only, not to the bus matrix the DMA controllers use. Stacks and core-only data can go
  there; DMA buffers cannot.

Useful link options (GNU ld manual): `-Map=file` (or `-Map=-` for standard output) and `--cref` for
the map; `--print-memory-usage` for one line per region; `--print-gc-sections` to list what garbage
collection removed; `--orphan-handling=warn` or `=error` so a new section from a library cannot land
somewhere unplanned.

### The proof that it links and lays out as intended

A program that needs every step of the startup code: initialised data, zeroed data, a constructor
that is not `constexpr`, and a main loop with observable behaviour.

```cpp
// C++20
// app.cpp: needs every step of the startup code. Linked with startup.cpp and cortex-m4.ld.
#include <atomic>
#include <cstdint>

std::uint32_t boot_count = 7;            // .data: copied from flash by Reset_Handler
std::atomic<std::uint32_t> tick_count;   // .bss: zeroed by Reset_Handler

namespace {

class StatusLed {
public:
    StatusLed() : state_{0x5A} {}   // not constexpr: runs from .init_array
    std::uint32_t state() const { return state_; }

private:
    volatile std::uint32_t state_;
};

StatusLed status_led;

}  // namespace

[[noreturn]] void firmware_main() {
    for (;;) {
        // An atomic (or volatile) access in the loop is observable behaviour; a loop with
        // none may be assumed to terminate, and its stores may be removed.
        tick_count.fetch_add(boot_count + status_led.state(), std::memory_order_relaxed);
    }
}
```

Linked with `-std=c++20 -O2 -Wall -Wextra -Wpedantic -Werror -mcpu=cortex-m4 -mthumb
-mfloat-abi=hard -mfpu=fpv4-sp-d16 -ffreestanding -fno-exceptions -fno-rtti -ffunction-sections
-fdata-sections -nostartfiles -nostdlib startup.cpp -Wl,-T,cortex-m4.ld -Wl,--gc-sections
-Wl,--print-memory-usage` (ARM GCC 16.2.0):

```text
Memory region         Used Size  Region Size  %age Used
           FLASH:         436 B         1 MB      0.04%
             RAM:        8204 B       128 KB      6.26%
          CCMRAM:           0 B        64 KB      0.00%

Program Headers:                      (readelf -lW)
  Type   Offset   VirtAddr   PhysAddr   FileSiz MemSiz  Flg
  LOAD   0x001000 0x08000000 0x08000000 0x001ac 0x001ac R E    .isr_vector .text
  LOAD   0x0011ac 0x080001ac 0x080001ac 0x00004 0x00004 R      .init_array
  LOAD   0x001000 0x20000000 0x20000000 0x00000 0x02000 RW     .stack
  LOAD   0x002000 0x20002000 0x080001b0 0x00004 0x00004 RW     .data
  LOAD   0x000004 0x20002004 0x080001b4 0x00000 0x00008 RW     .bss
  LOAD   0x0000f4 0x00000000 0x00000000 0x00000 0x00000 RW     (CCM: empty in this program)

Hex dump of section '.isr_vector':    (readelf -x .isr_vector)
  0x08000000 00200020 e1000008 dd000008 dd000008
  0x08000010 dd000008 dd000008 dd000008 00000000

nm -n (excerpt):
08000000 r vector_table
080000e1 T Reset_Handler
080001ac D __init_array_start
080001b0 A __data_load_start
20002000 D __data_start
20002000 D boot_count
20002000 B __stack_top
20002004 B __bss_start
20002008 B tick_count
2000200c B __bss_end
```

Reading it: the first word of the table is `0x20002000` (little-endian `00200020`), the top of the 8
KiB stack; the second is `0x080000e1`, the reset handler with the Thumb bit set; reserved entries
are 0. `.data` runs at `0x20002000` and is loaded from `0x080001b0`, right after the constructor
table. The same script and startup file also linked the two other programs of this skill (the
run-time hooks test in `freestanding-and-runtime.md` and the USART example in
`peripherals-from-the-manual.md`) with no undefined symbol left.

## 4. Code and data in other memories

- **Functions in RAM** (flash being erased, or faster execution where flash has wait states): put
  them in a section such as `.ramfunc`, place it with `> RAM AT > FLASH` like `.data`, and copy it
  in the reset handler with the same loop. Mark the functions `[[gnu::noinline]]`: ARM GCC 16.2 at
  `-O2` inlined a small `[[gnu::section(".ramfunc")]]` function into its flash caller, so the code
  ran from flash after all, and check whether the part can execute from that RAM at all (on the
  STM32F40x, the CCM RAM is on the data bus only).
- **Tightly coupled memories** (ITCM and DTCM on Cortex-M7 parts) are separate `MEMORY` regions with
  the same mechanics.
- **Calls between flash and RAM** may be out of range of a branch instruction; GNU ld then inserts a
  stub ("Farcalls stubs insertion is fully supported for the ARM-EABI target only", ld manual, ARM
  section), visible in the map file.

## 5. Bootloader and application images

The core starts at the vector table at address 0; a second image needs its own table, and the Vector
Table Offset Register (VTOR, `0xE000ED08`) points the core at it. DUI 0553A 4.3.4: the table can be
relocated "in the range 0x00000080 to 0x3FFFFF80"; its alignment must be at least 32 words and, for
more than 16 interrupts, the table size rounded up to a power of two ("if you require 21 interrupts,
the alignment must be on a 64-word boundary"). Bits 6:0 of VTOR are reserved, so masking an address
with `& 0xFFFFFF80` hides a misaligned table instead of fixing it: align the application's base
instead.

```cpp
// C++20
// Bootloader side, Cortex-M3/M4/M7: hand over to an application image linked at image_base.
// Register addresses from CMSIS core_cm4.h: NVIC at 0xE000E100 (ICER at +0x080, ICPR at +0x180),
// SCB at 0xE000ED00 (VTOR at +0x008), SysTick at 0xE000E010 (CTRL at +0x000).
#include <cstddef>
#include <cstdint>

namespace {

volatile std::uint32_t& word_at(std::uintptr_t address) {
    return *reinterpret_cast<volatile std::uint32_t*>(address);
}

// The new stack pointer must be set and the branch taken with no compiler-generated stack
// access in between, so both happen in assembly. r0 and r1 hold the arguments (AAPCS).
[[gnu::naked]] void start_image(std::uint32_t /*initial_sp*/, std::uint32_t /*reset_vector*/) {
    asm volatile(
        "msr msp, r0\n\t"
        "bx r1\n\t");
}

}  // namespace

void jump_to_application(std::uintptr_t image_base) {
    const std::uint32_t initial_sp = word_at(image_base);
    const std::uint32_t reset_vector = word_at(image_base + 4);

    asm volatile("cpsid i" ::: "memory");      // nothing may interrupt the hand-over
    word_at(0xE000'E010) = 0;                  // SysTick off
    for (std::size_t i = 0; i < 8; ++i) {      // every NVIC interrupt disabled, none pending
        word_at(0xE000'E180 + 4 * i) = 0xFFFF'FFFF;
        word_at(0xE000'E280 + 4 * i) = 0xFFFF'FFFF;
    }
    word_at(0xE000'ED08) = image_base;         // VTOR: the application's vector table
    asm volatile("dsb 0xF\n\tisb 0xF" ::: "memory");
    // PRIMASK is still set: the application's startup must enable interrupts (cpsie i).
    start_image(initial_sp, reset_vector);
}
```

Compiled with ARM GCC 16.2 at `-O2` and `-O0`: the naked function is exactly `msr msp, r0` and `bx
r1` in both. Writing the stack pointer from C++ and then calling through a function pointer is the
version that breaks: compiled at `-O0`, a small helper that writes MSP with inline assembly ends
with `mov sp, r7` in its own epilogue, which puts the old stack pointer back, and the application
starts on the bootloader's stack.

The application side: link it at its own base (its `FLASH` region starts there), check that the base
meets the alignment above, enable interrupts in its startup (the bootloader handed over with PRIMASK
set), and re-initialise every peripheral rather than assume the reset state the bootloader may have
changed. Updates: write to a separate slot, verify a checksum or signature before switching, and
keep a path back to a working image; a power cut during an erase of the only image leaves nothing to
boot. Vendors also ship a ROM bootloader: on the STM32F405/407 it is "located in system memory",
selected by the boot pins, and reprograms flash over USART1, USART3, CAN2 or USB OTG FS (DFU)
(DS8626 3.13).

## 6. RISC-V in outline

The same steps with different mechanics:

- No hardware vector table load: execution starts at a reset address chosen by the implementation,
  and the entry code must set the stack pointer itself.
- The ELF psABI assumes "program startup code will load the value of the `__global_pointer$` symbol
  into register `gp`", and the linker may relax accesses within 2 KiB of it into `gp`-relative
  instructions. The set-up itself must not be relaxed, so it runs under `.option norelax`.
- Traps go to the address in `mtvec`; in Direct mode "all traps set `pc` to" its base, which must be
  4-byte aligned (privileged specification, `mtvec`). GCC's `interrupt` attribute (default
  `"machine"`) makes a function save what it uses and return with `mret`.

```cpp
// C++20
// RISC-V bare-metal entry: the global pointer and the stack before any C++ code runs.
// __global_pointer$ and __stack_top come from the linker script.
extern "C" [[noreturn]] void reset_handler();   // copies .data, zeroes .bss, runs constructors

extern "C" [[gnu::naked, gnu::section(".text.entry")]] void _start() {
    asm volatile(
        ".option push\n\t"
        ".option norelax\n\t"   // the gp set-up itself must not be relaxed into a gp-relative no-op
        "1: auipc gp, %pcrel_hi(__global_pointer$)\n\t"
        "addi gp, gp, %pcrel_lo(1b)\n\t"
        ".option pop\n\t"
        "lla sp, __stack_top\n\t"
        "lla t0, trap_entry\n\t"
        "csrw mtvec, t0\n\t"     // direct mode: trap_entry is 4-byte aligned, MODE bits 00
        "j reset_handler");
}

extern "C" [[gnu::interrupt("machine"), gnu::aligned(4)]] void trap_entry() {
    // Read mcause and dispatch; this sketch only returns.
}
```

Compiled with RISC-V GCC 16.2 (assembled to an object: undefined symbols `__global_pointer$`,
`__stack_top`, `reset_handler`) and Clang 23.1. `lla` (load local address) is used instead of `la`:
Clang 23.1, for the Linux-configured RISC-V target on Compiler Explorer, expanded `la` through the
GOT. The linker script must define `__global_pointer$` and `__stack_top`; the rest of the reset
handler is the Cortex-M one without the vector table, and with a different FPU step: while the `FS`
field of `mstatus` is Off, "any instruction that attempts to read or write the corresponding state
will cause an illegal-instruction exception" (privileged specification), so FS must not be Off
before floating-point code runs.

## Sources

- Arm: Cortex-M4 Devices Generic User Guide, DUI 0553A (documentation-service.arm.com); CMSIS 6.4.0
  documentation (arm-software.github.io/CMSIS_6, "Startup File") and
  `CMSIS/Core/Include/core_cm4.h`.
- GNU ld manual (sourceware.org/binutils/docs/ld): MEMORY, Output Section LMA, Input Section
  Wildcards, Input Section Keep, PHDRS, Options (`-Map`, `--cref`, `--print-memory-usage`,
  `--print-gc-sections`, `--orphan-handling`, `--gc-sections`, `--warn-rwx-segments`).
- ST: DS8626 Rev 12 (March 2026), sections 3.7, 3.12, 3.13 and the memory map; `stm32f407xx.h`
  (STMicroelectronics/cmsis-device-f4, v2.6.12).
- C++: N4950 [basic.start.main]; [expr.const] for what a constant expression may contain.
- RISC-V ELF psABI (riscv-non-isa/riscv-elf-psabi-doc): Global Pointer, Global-pointer relaxation;
  RISC-V privileged specification (riscv/riscv-isa-manual, `machine.adoc`, `mtvec`); RISC-V assembly
  manual (`lla`); GCC 16.2 manual, RISC-V Function Attributes.
- Compiler Explorer links and `readelf`/`nm` runs, 2026-11-30.
