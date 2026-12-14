# Log: cpp-embedded-baremetal (new skill)

Written on 2026-11-30 (task C9 of round 3). Files: `kit/.claude/skills/cpp-embedded-baremetal/`
`SKILL.md`, `NOTICE.md` and seven files under `references/`:

| File | Content |
|---|---|
| `references/freestanding-and-runtime.md` | freestanding C++ in C++23 and the C++26 draft; libstdc++ 16.2 under `-ffreestanding` per header; switches; the run-time hooks with a compiled support file; the self-calling `memset`; newlib, newlib-nano, picolibc; heap-free library use; ETL, Pigweed |
| `references/startup-and-linker-scripts.md` | Cortex-M reset; startup file and linker script linked and inspected; code in RAM; bootloader hand-over and VTOR; RISC-V entry |
| `references/registers-and-interrupts.md` | `volatile`, the C++20/C++23 deprecations with compiler behaviour; register template and bit-fields with assembly; barriers (AN321); Cortex-M exception model; interrupt latency and its measurement; atomics on ARMv6-M and ARMv7-M; interrupt-to-main queue; critical sections and sleep |
| `references/peripherals-from-the-manual.md` | vendor documents; initialisation order; worked STM32F405/407 USART2 example; timers, SPI, I2C, ADC, DMA; caches; low power; HALs |
| `references/rtos-and-real-time.md` | FreeRTOS V11.3.3 with an example compiled against its headers; Zephyr 4.5.0; ESP-IDF v6.1.1; Pigweed; WCET, utilisation bound, response-time analysis as a compile-time program |
| `references/debug-test-and-emulation.md` | probes, OpenOCD 0.12.0, GDB; UART, semihosting, RTT, ITM; HardFault recorder; UBSan trap mode on the target; QEMU system and user mode; host tests through a register template |
| `references/size-and-determinism.md` | measuring size; switches and source changes with measurements; stack bounds; sources of timing variation |

## 1. Sources fetched, per file

All on 2026-11-30. Large PDFs were fetched with the web-fetch tool, which saved them, and read with
`pdftotext`; files over its 10 MB limit could not be read.

- **freestanding-and-runtime.md**: cppreference `cpp/freestanding`, `algorithm/stable_sort`,
  `utility/functional/function_ref`; N4950 [compliance] and [basic.start.main]
  (timsong-cpp.github.io); eel.is current draft [compliance]; GCC 16.2 manual pages Standards, C
  Dialect Options, Link Options, C++ Dialect Options, Code Gen Options, `__atomic` Builtins,
  Developer Options (`-print-multi-lib`); Clang command-line reference (`-fc++-static-destructors`);
  Itanium C++ ABI (itanium-cxx-abi.github.io, sections 2.8, 3.2.6, 3.2.7, 3.3.3, 3.3.6); Arm
  CPPABI32 2026Q3 (github.com/ARM-software/abi-aa); newlib release list (sourceware.org/pub/newlib:
  4.6.0 of 2026-01-23), `newlib/README`, `libgloss/arm/elf-nano.specs`,
  `libgloss/libnosys/nosys.specs`, `libgloss/arm/elf-rdimon.specs`, `newlib/libc/sys/arm/syscalls.c`
  (sourceware git); picolibc README, licence file and release 1.8.12 (2026-08-01); Zephyr v4.5.0
  `lib/libc/Kconfig`; ETL README and licence, release 20.49.0 (2026-09-08); Pigweed README, LICENSE
  and C++ style guide (pigweed.googlesource.com).
- **startup-and-linker-scripts.md**: Arm Cortex-M4 Devices Generic User Guide DUI 0553A
  (documentation-service.arm.com, PDF: 2.1.1, 2.1.3, 2.3.4, 2.3.5, 2.3.7, 4.3.4, 4.6.6); CMSIS 6.4.0
  documentation "Startup File" and `core_cm4.h`, `core_cm7.h` (github.com/ARM-software/CMSIS_6, tag
  v6.4.0); GNU ld manual (sourceware.org/binutils/docs/ld: Output Section LMA, Input Section
  Wildcards, Options, ARM); ST DS8626 Rev 12 (PDF from st.com: memory map, 3.12, 3.13) and
  `stm32f407xx.h` (github.com/STMicroelectronics/cmsis-device-f4, v2.6.12); N4950
  [basic.start.main]; RISC-V ELF psABI (`riscv-elf.adoc`), privileged specification
  (`src/priv/machine.adoc`: `mtvec`, reset, `mstatus.FS`), RISC-V assembly manual (`lla`); GCC 16.2
  RISC-V Function Attributes; Arm AN321 4.11 for VTOR.
- **registers-and-interrupts.md**: cppreference `language/cv`; N4861 and N4950 [expr.ass] and
  [depr.volatile.type]; eel.is [depr.volatile.type]; P2327R1 (open-std.org, PDF); GCC 16.2 Code Gen
  Options (`-fstrict-volatile-bitfields`, full text), ARM Attributes (`interrupt`), RISC-V
  Attributes; DUI 0553A (2.2.4, 2.3, 2.5, 4.2, 4.3, 4.6.6); Arm Application Note 321 "ARM Cortex-M
  Programming Guide to Memory Barrier Instructions", DAI 0321A, 2012 (PDF: 3.3, 4.6, 4.9, 4.11);
  CMSIS 6.4.0 `core_cm4.h`, `core_cm0plus.h`, `core_cm7.h`, `cmsis_gcc.h`, `m-profile/cmsis_gcc_m.h`
  and the NVIC documentation page; J. Yiu, "A Beginner's Guide on Interrupt Latency - and Interrupt
  Latency of the Arm Cortex-M processors", Arm Community blog, 2016-04-01; DS8626 3.2; ES0182 Rev 19
  (PDF) 2.2.13; FreeRTOS-Kernel V11.3.3 `portable/GCC/ARM_CM4F/port.c`.
- **peripherals-from-the-manual.md**: DS8626 Rev 12 (3.2, 3.7, 3.12, 3.13, 3.19, memory map, Table
  52, alternate-function table); ES0182 Rev 19 2.2.13; `stm32f407xx.h`; stm32f4xx-hal-driver v1.8.6
  (`stm32f4xx_ll_usart.h/.c`, `stm32f4xx_ll_gpio.h`, `stm32f4xx_ll_tim.h`,
  `stm32f4xx_hal_gpio_ex.h`, `stm32f4xx_hal_rcc.h`, `stm32f4xx_hal_pwr.c`, LICENSE); STM32CubeF4
  README (v1.29.0); DUI 0553A 2.5; AN321; CMSIS `armv7m_cachel1.h`. **RM0090 was not read**: both it
  and the reference manuals tried for other STM32F4/F0 parts (RM0383, RM0360) exceed the fetch
  tool's 10 MB limit. Every number in the example comes from ST's header, LL/HAL sources, datasheet
  and errata; the file says so in its first paragraph.
- **rtos-and-real-time.md**: FreeRTOS-Kernel V11.3.3 (raw.githubusercontent.com, tag V11.3.3:
  `include/*.h`, `tasks.c`, `portable/MemMang/heap_1.c`..`heap_5.c`, GCC ARM_CM4F and ARM_CM33
  ports, `examples/template_configuration/FreeRTOSConfig.h`, `History.txt`, `LICENSE.md`); release
  date from the GitHub release page (2026-10-30). Zephyr: docs.zephyrproject.org "C++ Language
  Support", "Building, Flashing and Debugging", native_sim board page; `lib/cpp/Kconfig` and
  `lib/libc/Kconfig` at v4.5.0; release v4.5.0 (2026-10-28) and SDK v1.0.1. ESP-IDF v6.1.1 "C++
  Support" and "FreeRTOS Overview". Liu and Layland 1973 (bibliographic record from MIT's JACM
  bibliography; the PDF copies of the paper found had no extractable text, so the bound and its
  values were taken from a Harvey Mudd College lecture (cs156, 2000) that states the theorem with
  0.828427 for two tasks and ln 2 as the limit, recomputed here, and its
  sufficient-but-not-necessary nature from Audsley et al.), Joseph and Pandya 1986 (bibliographic
  record), Audsley et al. 1993 (University of York report text, read in full for equations (1), (5),
  (6), Tables 1 and 2; journal details from the IET record).
- **debug-test-and-emulation.md**: OpenOCD user's guide (openocd.org/doc/html: Running, Server
  Configuration, General Commands, Flash Commands, Architecture and Core Commands) and
  `doc/openocd.texi` at tag v0.12.0 (RTT syntax, RTOS Support, `program`); `tcl/` files at v0.12.0;
  OpenOCD release list (openocd.org, sourceforge, GitHub: 0.12.0 of 2023-01-14 is the latest); GDB
  manual (Set Breaks, Connecting, Target Commands, Remote Configuration); Arm semihosting
  specification (`semihosting/semihosting.rst`); DUI 0553A (3.12.1, fault status registers,
  IMPRECISERR); CMSIS `core_cm4.h` (`SCB_Type`, SHCSR bits, `__NVIC_SystemReset`); QEMU
  documentation (Arm board list, MPS2/MPS3, STM32, RISC-V `virt` and firmware, generic loader,
  invocation options, user-mode emulation) and download.qemu.org (11.1.3); Raspberry Pi debugprobe
  release 2.3.1; DS8626 debug features.
- **size-and-determinism.md**: GCC 16.2 Developer Options (`-fstack-usage`, `-fcallgraph-info`),
  Warning Options (`-Wstack-usage`, `-Wframe-larger-than`, full text), Common Function Attributes
  (`optimize`), Function Specific Option Pragmas; GNU ld Options; newlib README; existing kit files
  `cpp-compilers-codegen/references/optimization-flags.md` and `lto-pgo-bolt.md` (read, not edited,
  for consistency on `-Os`, `-Oz`, LTO and ICF).
- **SKILL.md, NOTICE.md**: the above; the master guideline items 3, 10 and 20; the books and the
  skill pack listed in sections 5 and 6.

## 2. What was compiled, where, with what result

Compiler Explorer API, 2026-11-30. Compilers: ARM GCC 16.2.0 `armug1620` (target `arm-unknown-eabi`,
configured `--with-newlib --disable-multilib --with-float=soft --enable-__cxa_atexit
--disable-libatomic`; one library variant, `-print-multi-lib` prints `.;`), RISC-V GCC 16.2
`rv32-gcc1620` and RISC-V Clang 23.1 `rv32-clang2310` (Linux-configured; used with their default
`rv32gc`/`ilp32d` because the sysroot has no `ilp32` headers), x86-64 GCC 16.2 `g162`, Clang 23.1
`clang2310`, MSVC 19.51 `vcpp_v19_51_VS18_6_x64`. Tools on Compiler Explorer: `readelf`, `nm`.

Eighteen C++ blocks and one linker script are published. The final pass extracted every block from
the published files (`references/*.md`) and compiled it again; the extracted blocks are
byte-identical to the files compiled during writing. 55 checks, all passed:

| Block | Checks |
|---|---|
| run-time support file | ARM GCC (`-ffreestanding`), GCC and Clang `-m32` (language check) |
| ETL example | GCC and Clang run; GCC ASan+UBSan run; ARM GCC (ETL 20.49.0 from Compiler Explorer's library list) |
| startup file | ARM GCC (hard float); GCC and Clang `-m32` |
| startup + linker script + `app.cpp` | **linked** with ARM GCC (`-nostartfiles -nostdlib`, `--gc-sections`); `nm -u` empty; `readelf -SlW`, `readelf -x .isr_vector`, `nm -n` read |
| bootloader hand-over | ARM GCC `-O2` and `-O0` |
| RISC-V entry | RISC-V GCC (assembled to an object), RISC-V Clang |
| register template | ARM GCC `-O2` and `-Og`; GCC, Clang, MSVC |
| bit-fields against masks | ARM GCC; GCC, Clang, MSVC |
| RISC-V interrupt handler | RISC-V GCC and Clang |
| DWT cycle counter | ARM GCC |
| cycle histogram | GCC and Clang run, ASan+UBSan run, MSVC; ARM GCC Cortex-M4 and Cortex-M0+ |
| interrupt-to-main queue | GCC and Clang run, ASan+UBSan run, MSVC; ARM GCC Cortex-M4 and Cortex-M0+ |
| critical section and sleep | ARM GCC Cortex-M4 and Cortex-M0+ |
| USART2 example | **linked** with the startup file, run-time support file and linker script; `nm -u` empty |
| FreeRTOS example | ARM GCC against the FreeRTOS-Kernel V11.3.3 headers, the GCC ARM_CM4F `portmacro.h` and a minimal `FreeRTOSConfig.h` (static allocation only) |
| response-time analysis | GCC and Clang run, ASan+UBSan run, MSVC; ARM GCC |
| HardFault recorder | ARM GCC `-O2` and `-O0` |
| host-testable UART driver | GCC and Clang run, ASan+UBSan run on both, MSVC; ARM GCC |

Flags: GCC/Clang `-std=c++20 -Wall -Wextra -Wpedantic -Werror` (Arm: `-mcpu=cortex-m4` or
`cortex-m0plus`, `-mthumb`, `-fno-exceptions -fno-rtti`, `-O2` unless stated); sanitizer runs `-O1
-g -fsanitize=address,undefined -fno-sanitize-recover=all`; MSVC `/std:c++20 /W4 /WX /permissive-
/EHsc /O2`. Success: exit code 0 and no warning or error text; runs exit 0.

Other measurements quoted in the skill, all from these runs: the undefined-symbol lists per flag
set; `__cxa_pure_virtual` weak on GCC 16.2 (Arm, RISC-V and x86-64) and strong on Clang 23.1;
`__aeabi_atexit` (GCC) against `__cxa_atexit` (Clang); the self-calling `memset`; the libstdc++ 16.2
freestanding header survey (22 headers); the `volatile` warning matrix (GCC and Clang, C++20, C++23,
C++26); atomics code and lock-free macros on Cortex-M0+, M3 and M4; the ETL failure under
`-ffreestanding`; flash sizes of the USART image per optimisation level and without `--gc-sections`;
the template size experiment; UBSan trap mode on Cortex-M4; `-Wstack-usage` and
`-Wframe-larger-than` messages; the inlined `.ramfunc` function; `__ARM_FP` per float ABI.

## 3. What could not be compiled or run, and why

- **Nothing ran on a microcontroller or under an emulator**: no board, probe or QEMU binary was
  available, and Compiler Explorer does not execute 32-bit Arm, RISC-V or bare-metal builds (it runs
  x86-64 and AArch64 Linux programs; corrected in the final revision below). Every shell command, OpenOCD and
  GDB session and QEMU invocation is marked "not executed here".
- **Clang for a bare-metal Arm target** could compile only header-free code: Compiler Explorer's
  Clang 23.1 has no C++ library for `thumbv7em-none-eabi` (`__config_site` not found). The language
  of the Arm-only files was checked with Clang 23.1 for 32-bit x86 (`-m32`) instead, where pointers
  are 4 bytes like on the target; their code generation was checked with GCC only.
- **The FreeRTOS kernel's `.c` files** were not compiled or linked; the example was compiled against
  the headers, so its calls and types are checked, not the kernel.
- **The linker script** was linked with GNU ld only (the one in the Compiler Explorer GCC
  toolchain), not with lld.
- **ST's reference manual RM0090** was not read (size limit, section 1).

## 4. Left unconfirmed

Nothing is stated as fact without a source. The skill names one document it could not read (RM0090)
and builds the STM32 example on ST's other documents. No other "unconfirmed" or "not checked" mark
remains.

## 5. Errors found in the skill pack

`low-level-dev-skills` (MIT, chessMan), folders listed in `NOTICE.md`. Each claim carried into the
skill was rewritten and checked; these were wrong or misleading:

| Skill pack file | Claim | What the sources say |
|---|---|---|
| `baremetal/peripherals-from-datasheet` | `while (RCC->CR & RCC_CR_PLLRDY == 0)` waits for the PLL | `==` binds tighter than `&`: the condition is `RCC->CR & 0`, always false, so the loop never waits |
| `baremetal/low-power-embedded` | `enter_stop_mode` sets `PWR_CR_PDDS` ("deep sleep = Stop") | `PDDS` set selects Standby: ST's `HAL_PWR_EnterSTOPMode` clears it, `HAL_PWR_EnterSTANDBYMode` sets it; in Standby SRAM and registers are lost (DS8626 3.19), so the code after `WFI` never runs |
| `baremetal/interrupts-and-exceptions-baremetal` | HardFault handler in inline assembly without `naked` | without `naked`, a prologue can move SP before it is read; the skill's handler is `naked` and was compiled at `-O0` and `-O2` |
| `baremetal/interrupts-and-exceptions-baremetal` | lower number = higher urgency "on most Cortex-M implementations" | it is the architecture's rule: "a lower priority value indicating a higher priority" (DUI 0553A 2.3.5; CMSIS) |
| `baremetal/baremetal-startup` | `SCB->VTOR = base & 0xFFFFFF80U` | masking hides a misaligned table; the table must be aligned to its size rounded up to a power of two, at least 32 words (DUI 0553A 4.3.4) |
| `baremetal/baremetal-startup` | RISC-V `_start` sets `sp` and clears `.bss`, then calls `main` | it never loads `gp`, which the psABI assumes startup code does before relaxed accesses, and never copies `.data` |
| `baremetal/adc-dac-baremetal` | run the `ADC_CR2_RSTCAL`/`CAL` calibration "on F1/F4 families" | the STM32F4 ADC has no calibration bits (`stm32f407xx.h` defines none); the delay loop `for (volatile int i ...; i++)` uses `++` on a volatile object, deprecated since C++20 |
| `baremetal/uart-serial-baremetal` | "BRR = pclk / (16 * baud)" | that is USARTDIV; the register holds it in fixed point with four fraction bits, `(mantissa << 4) + fraction` (ST's `__LL_USART_DIV_SAMPLING16`), close to `pclk / baud` with 16x oversampling |
| `baremetal/bootloaders-embedded` | jump: `__set_MSP(sp)` in C, then call the reset vector through a function pointer | at `-O0`, the C++ equivalent's MSP-writing helper restores the old SP in its epilogue (`mov sp, r7`); the hand-over belongs in assembly (compiled) |
| `baremetal/stm32-baremetal` | `(void)RCC->AHB1ENR;` "required on STM32" | ES0182 2.2.13 (STM32F40x/41x) gives three workarounds, a `DSB`, a number of NOPs or a dummy read of the register (corrected in the final revision below); the read-back is one of them, not a requirement, and ST's HAL uses it; the erratum is per family |
| `baremetal/mmio-and-bit-manipulation` | "Unaligned `uint32_t` access may fault on ARMv7-M+" | Cortex-M4 supports unaligned `LDR`, `STR`, `LDRH`, `STRH`; `LDM`, `STM`, `LDRD`, `STRD` always fault when unaligned, and others when `UNALIGN_TRP` is set (DUI 0553A) |
| `embedded/freertos` | indexed task notifications presented as a v11 addition | added in V10.4.0, September 2020 (`History.txt`) |
| `embedded/freertos` | `xTaskCreateSecure(...)` | no such function in V11.3.3; Armv8-M ports use `portALLOCATE_SECURE_CONTEXT()` |
| `embedded/freertos` | `#include "heap_5.h"` | no such header; `HeapRegion_t` and `vPortDefineHeapRegions` are in `portable.h` |
| `embedded/freertos` | `heap_5` regions `{0x20000000, ...}` then `{0x10000000, ...}` | regions "must appear in address order from low address to high address" (`heap_5.c`) |
| `embedded/openocd-jtag` | software breakpoints do not work in flash, "use hardware breakpoints instead" | GDB picks hardware breakpoints itself from the target's memory map: `set breakpoint auto-hw on` is the default |
| `embedded/zephyr` | SDK path `zephyr-sdk-0.17.0` | the current Zephyr SDK release is v1.0.1 (2026-03-25) |
| `qemu/resource-optimization-lowend` | `#pragma GCC optimize` for hot files in production | the pragma applies the `optimize` attribute, which "should be used for debugging purposes only. It is not suitable in production code" (GCC 16.2 manual) |

Checked and found consistent with the primary sources: the QEMU STM32 machine list and missing
peripherals (`qemu/qemu-embedded-simulation`), the FreeRTOS interrupt-priority rule and heap scheme
summaries, the linker-script mechanics (`> RAM AT > FLASH`, `LOADADDR`, `KEEP`, `NOLOAD`), the DMA
stream for USART2 RX, the CMSIS cache maintenance functions. Claims not carried over because they
could not be confirmed: hardware breakpoint and watchpoint counts "4-8" and "2-4", SWD speed limits
and topology, `west espressif monitor` as a general serial monitor, the native_sim `--stop-at`
option, and the stack "headroom > 20 words" rule of thumb.

## 6. Errors found in the books

| Book | Statement | Correction |
|---|---|---|
| C++ Mastering Pointers (Alheraki, 2025), chapter 1 | accesses hardware memory through a plain `int*` (`*ptr = 42` at address `0x1000`) | without `volatile` the compiler may remove, merge or reorder the access (cppreference `cv`; AN321: "peripheral registers must be declared with the volatile keyword") |
| Expert C++ (Packt, 2023), chapter 4 | describes `volatile` as stopping the compiler from caching values and changing the order of assignments, in general terms | volatile accesses are ordered only against other visible side effects in the same thread; ordinary accesses can move across them, and they give no inter-thread ordering or atomicity (cppreference `cv`) |
| Expert C++, chapter 1 | "The compiler augments the generated code with the call of `__libc_start_main`" | the call comes from the startup files the compiler driver links (the files `-nostartfiles` leaves out, GCC manual), not from code generated for the program |
| C++ Low-Level Internals and Common Pitfalls | virtual dispatch during construction "prevents calling pure virtual functions" | calling a pure virtual function through dispatch during construction is undefined behaviour ([class.abstract]); with the Itanium ABI it reaches `__cxa_pure_virtual` (3.2.6) |
| C++ Low-Level Internals and Common Pitfalls | null pointer dereference: "Segfault" | on an STM32F40x booting from flash, address 0 is an alias of flash holding the vector table (DS8626 memory map): a read through a null pointer returns data and does not fault |

## 7. Notes for the coordinator

- `kit/.claude/skills/cpp-standards/references/cpp20.md` marks as "unconfirmed" which compound
  operators P2327R1's reversal covers. Settled here: P2327R1 proposed only `|=`, `&=` and `^=`, but
  the C++23 text (N4950 [expr.ass]/5 and the [depr.volatile.type] example `brachiosaur += neck; //
  OK`) deprecates an assignment to a volatile object only when its value is used, for every compound
  operator; GCC 16.2 and Clang 23.1 do not warn on compound assignment statements in C++20, C++23 or
  C++26 mode. The C++20 text (N4861) deprecated every compound assignment to a volatile object. The
  owner of `cpp-standards` may want to update that row.
- `kit/.claude/skills/cpp-compilers-codegen/references/binaries-and-linking.md` says complete
  bare-metal linker scripts are "another skill's subject"; that skill now exists
  (`references/startup-and-linker-scripts.md` here) if a pointer is wanted.
- New third-party material: none copied. `NOTICE.md` lists the books and the skill pack, as the
  other round-3 skills do; whether `THIRD-PARTY-NOTICES.md` needs an entry is the coordinator's
  decision (nothing from the MIT skill pack is reproduced).
- `bash eng/check-kit.sh` passed with this skill in place.

## Final revision (2026-11-30)

A second, independent pass over `SKILL.md`, `NOTICE.md` and the seven reference files, read start
to end, with extra weight on register and reference-manual facts and the `volatile` rules.

### Changes

| File and place | Was | Is now | Source |
|---|---|---|---|
| `peripherals-from-the-manual.md`, section 2 | the STM32F40x clock-enable erratum's workaround "is a `DSB`, or 'n' NOPs ...; ST's HAL clock-enable macros read the register back instead" | the erratum gives three workarounds: a `DSB`, n NOPs, or a dummy read of the register just after enabling the clock; ST's HAL uses the read-back, the example the `DSB` (comment in the example adjusted to match) | ES0182 Rev 19 (July 2026), 2.2.13 "Delay after an RCC peripheral clock enabling", Workaround (PDF fetched from st.com and read with `pdftotext`) |
| `registers-and-interrupts.md`, section 4 table and text | `DSB` "(or the stated number of cycles)"; "prescribe a `DSB` or a number of cycles" | `DSB`, the stated number of NOPs, or a dummy read of the RCC register | the same |
| this log, section 5, row `baremetal/stm32-baremetal` | "ES0182 2.2.13 ... prescribes a `DSB` or a number of NOPs" | the skill pack's "required on STM32" overstates one of three workarounds; the dummy read itself is one of them (see the corrected row) | the same |
| `freestanding-and-runtime.md`, ETL example | `(void)record(...)`: a "buffer full" result discarded | `record` is `[[nodiscard]]`; refusals are counted and checked (38 of 70) | `.claude/rules/error-handling.md`, `.claude/rules/coding-style.md` |
| `rtos-and-real-time.md`, FreeRTOS example | the handle returned by `xTaskCreateStatic` was ignored, and `xQueueCreateStatic`'s was never checked | both are checked (each returns NULL on bad arguments, `task.h`/`queue.h`); on failure, or if `vTaskStartScheduler` returns, interrupts are disabled and the core parks | FreeRTOS-Kernel V11.3.3 `task.h` (`xTaskCreateStatic`), `queue.h` (`xQueueCreateStatic`) |
| `debug-test-and-emulation.md`, section 2 | "The number of comparators is small and fixed per core: the DWT reports its count ..., which is how many data watchpoints exist" (breakpoints and watchpoints mixed) | breakpoints use the Flash Patch and Breakpoint unit (FPB), data watchpoints the DWT (`DWT_CTRL.NUMCOMP`); the part's documentation gives both numbers | Microchip SAM Cortex-M4 data sheets, "Debug and Trace Support" (FPB breakpoint comparators, DWT watchpoint comparators); CMSIS `core_cm4.h` (`DWT_CTRL_NUMCOMP`) |
| `size-and-determinism.md`, section 3 | "a linker's `--icf` where it has one: `cpp-compilers-codegen`" | "... where it has one, which GNU ld does not: `.claude/skills/cpp-compilers-codegen/references/lto-pgo-bolt.md`" | `FACTS.md` (GNU ld rejects `--icf`); `REVISE.md` item 6 (skills by path) |
| this log, section 3 | "Compiler Explorer executes only x86-64 programs" | Compiler Explorer executes x86-64 programs (GCC, Clang and MSVC) and AArch64 Linux programs (`arm64g1620` ran a test program today); it does not execute 32-bit Arm (`armg1620`: "No execution available for arm32-linux-cpu"), RISC-V or bare-metal (`arm-unknown-eabi`) builds, so nothing here could run on Compiler Explorer either | execution test on Compiler Explorer, 2026-11-30 |

### Re-verified and found correct (no change)

- ST: DS8626 Rev 12 (March 2026): HSI selected at reset, APB1 at most 42 MHz, the ART accelerator
  sentence, Stop keeps SRAM and registers, Standby loses them except the backup domain, the ROM
  bootloader's USART1, USART3, CAN2 and USB OTG FS (DFU) interfaces; ES0182 Rev 19 (July 2026) and
  the section number 2.2.13; the register map of the USART example (RCC `0x40023800`, CFGR 0x08,
  AHB1ENR 0x30, APB1ENR 0x40; GPIOA `0x40020000`, MODER 0x00, AFR[0] 0x20; USART2 `0x40004400`, SR,
  DR, BRR, CR1, CR2; GPIOAEN 0, USART2EN 17, UE 13, TE 3, TXE 7, TC 6) and the BRR value 139 for
  115200 baud from 16 MHz, recomputed from `__LL_USART_DIV_SAMPLING16`.
- The `volatile` table of `registers-and-interrupts.md` agrees with `FACTS.md` (compound
  assignment as a statement not deprecated in C++23 and in C++20 mode on both compilers; `++`/`--`
  still deprecated), and with N4950 [expr.ass]/5 and the draft's [depr.volatile.type] example.
  Re-measured today on GCC 16.2 and Clang 23.1 with `-Wall -Wextra` in C++20, C++23 and C++26
  modes: `++reg` and `x = (reg = v)` warn on both, `reg |= m;` and `reg += n;` as statements warn
  on neither, `x = (reg |= m)` warns on GCC only.
- Cortex-M facts: VTOR range and alignment (DUI 0553A 4.3.4), the AIRCR reset sequence, the
  HardFault frame and fault registers, NVIC ICER/ICPR and SysTick addresses, DWT and DEMCR
  addresses and bits, the 12 / 12 / 15 / 16-cycle latency figures with their conditions.
- Versions and dates: newlib 4.6.0 (2026-01-23, sourceware listing), picolibc 1.8.12 (1 August),
  ETL 20.49.0 (8 September), FreeRTOS-Kernel V11.3.3 (30 October), Zephyr 4.5.0 (28 October),
  ESP-IDF v6.1.1 C++ page (`-std=gnu++26`, exceptions and RTTI off by default, vtables in flash).
- The C++26 draft's freestanding header table (eel.is [compliance]) matches the list in
  `freestanding-and-runtime.md`.

### Compiled and run

The 18 published blocks and the linker script, extracted again from the finished files, through
the skill's own verification script (`c9-embedded/verify.sh`, copied to `final-rev-4/emb/` with
MSVC switched from compile-only to execution for the four portable programs): 55 checks, 0
failures. That covers the ARM GCC 16.2 builds (Cortex-M4 and Cortex-M0+), the three linked
Cortex-M4 images with `nm -u` empty, the FreeRTOS example against the V11.3.3 headers, the RISC-V
GCC and Clang builds, the ETL example with ETL 20.49.0, and the host programs on GCC and Clang
(run, and under ASan and UBSan) and on MSVC 19.51 (run).

### Left open

Nothing is marked unconfirmed. RM0090 is still not read (over the fetch limit); the example's
numbers rest on ST's header, drivers, datasheet and errata, as the file says.
