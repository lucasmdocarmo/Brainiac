---
name: cpp-embedded-baremetal
description: Bare-metal and embedded C++ on microcontrollers (Cortex-M first, RISC-V in outline) - what freestanding C++ guarantees in C++23 and the C++26 draft and what GCC's libstdc++ actually offers under -ffreestanding, the switches (-ffreestanding, -nostdlib, -nostartfiles, -fno-exceptions, -fno-rtti, -fno-threadsafe-statics, -fuse-cxa-atexit) and the run-time hooks a program must then supply (__cxa_pure_virtual, __aeabi_atexit/__cxa_atexit, __dso_handle, operator delete, memcpy/memset that do not call themselves), newlib, newlib-nano and picolibc, heap-free library use and ETL; reset, vector table, .data copy, .bss zeroing, constructors, FPU enable, a complete Cortex-M startup file and GNU ld linker script linked and inspected, LMA/VMA, KEEP, PHDRS, stack placement, bootloader hand-over and VTOR; MMIO within the language rules (volatile semantics, the C++20 deprecations and what C++23 restored, zero-overhead register templates, bit-fields against masks), barriers, the Cortex-M interrupt model, interrupt latency figures and how to measure them (DWT cycle counter, histograms), data shared with interrupt handlers (atomics on ARMv6-M against ARMv7-M, critical sections, sleeping without losing a wake-up); writing drivers from the datasheet, reference manual and errata with a worked STM32F407 USART example, DMA and caches, low power; FreeRTOS (priorities, ISR priority rules, static allocation, heap schemes), Zephyr, ESP-IDF and Pigweed, worst-case execution time and response-time analysis; OpenOCD, GDB, semihosting, RTT, fault analysis, QEMU machines for Cortex-M and RISC-V, host tests for driver logic; code size, stack bounds and sources of timing variation. Use when writing, reviewing or debugging firmware or other code without an operating system, porting C++ to a microcontroller, writing startup code, linker scripts or drivers, sharing data with interrupt handlers, choosing or configuring an RTOS, or proving that deadlines and memory budgets are met.
---

# Bare-metal and embedded C++

On a microcontroller the program is the whole system: it sets up its own memory, owns every
interrupt, and has no operating system to absorb a mistake. This skill's position: C++ is a good
language for that, on four conditions. The run-time support the program needs is known and supplied
on purpose; every register access, interrupt and shared variable follows rules the compiler
understands; memory and time are budgeted and measured, not assumed; and the vendor's documents, not
examples, define what the hardware does.

Every statement was checked on 2026-11-30 against primary sources: cppreference and the C++ working
drafts (N4861, N4950 and the current C++26 draft), the GCC 16.2 manual, the Clang command-line
reference, the GNU ld, GDB and OpenOCD manuals, the Itanium and Arm C++ ABIs, Arm's Cortex-M4
generic user guide, memory-barrier application note and CMSIS 6.4.0, ST's STM32F405/407 datasheet,
errata sheet, CMSIS header and HAL/LL sources, the FreeRTOS-Kernel V11.3.3 sources, the Zephyr 4.5.0
and ESP-IDF v6.1.1 documentation, the QEMU documentation, newlib, picolibc, ETL and Pigweed, the
RISC-V psABI and privileged specification, and three scheduling papers; each reference file lists
its sources. Eighteen C++ examples are published. Those for Arm were compiled on Compiler Explorer
with ARM GCC 16.2.0 for a bare-metal target, and the startup file, linker script and run-time
support file were linked with three test programs into complete Cortex-M4 images. The portable ones
were also compiled with GCC 16.2, Clang 23.1 and MSVC 19.51, and those with `main` were run there
and under ASan and UBSan; the RISC-V ones were compiled with RISC-V GCC 16.2 and Clang 23.1. Nothing
ran on a microcontroller or an emulator: every shell command, probe operation and QEMU invocation is
marked "not executed here". ST's reference manual RM0090 could not be fetched (over the fetch tool's
size limit); the STM32 example rests on ST's header, drivers, datasheet and errata instead, and says
so.

**Who touches the hardware.** Connecting a probe, flashing, erasing, changing option bytes or
read-out protection, and powering a board are the user's actions on the user's hardware. Propose
them with the command and what it will change; never run them from a build, a test or a script.

## Reference files

| File | Read it for |
|---|---|
| `references/freestanding-and-runtime.md` | freestanding versus hosted in C++23 and the C++26 draft; what libstdc++ 16.2 offers under `-ffreestanding` (measured per header); the switches; every symbol the compiler expects (memory functions, libgcc helpers, `operator delete` for virtual destructors, `__cxa_pure_virtual` referenced weakly by GCC, guard functions, `__aeabi_atexit`, `__dso_handle`, `__atomic_*` calls) with a compiled run-time support file; the `memset` that calls itself; newlib, newlib-nano, picolibc; which library parts allocate; ETL and Pigweed |
| `references/startup-and-linker-scripts.md` | reset on a Cortex-M; a complete startup file (constant-initialised vector table, FPU enable, `.data` copy, `.bss` zeroing, constructors) and linker script (regions, LMA/VMA, `KEEP`, `SORT_BY_INIT_PRIORITY`, `PHDRS` against the RWX warning, stack as a section), linked, with the `readelf`/`nm` evidence; code in RAM; bootloader hand-over and VTOR alignment; RISC-V entry (`gp`, `mtvec`) |
| `references/registers-and-interrupts.md` | `volatile` semantics; the C++20 deprecations, what C++23 restored and what GCC 16.2 and Clang 23.1 warn about; a zero-overhead register template with the assembly; bit-fields against masks; barriers (Arm AN321's rules); the Cortex-M exception model and priorities; interrupt latency figures and how to measure them (DWT cycle counter, a constant-time histogram); atomics on ARMv6-M against ARMv7-M; an interrupt-to-main-loop queue; critical sections and sleeping without losing a wake-up |
| `references/peripherals-from-the-manual.md` | the vendor's documents and what each is for; the order of initialisation; a worked STM32F405/407 USART2 driver with the source of every number; the cost of polling; timers, SPI, I2C, ADC, DMA in outline; DMA reachability, ordering and Cortex-M7 cache maintenance; Stop against Standby; vendor HALs |
| `references/rtos-and-real-time.md` | superloop or RTOS; FreeRTOS V11.3.3 (priorities, time, queues and notifications, priority-inheritance mutexes, Cortex-M interrupt priority rules, static allocation with a compiled example against the real headers, heap schemes, stack checks); Zephyr 4.5.0 and its C++ options; ESP-IDF and Pigweed in outline; WCET, the Liu and Layland bound, response-time analysis with blocking and jitter as a compile-time program |
| `references/debug-test-and-emulation.md` | probes and OpenOCD 0.12.0; GDB through OpenOCD, hardware breakpoints; UART, semihosting, RTT and ITM compared; a HardFault recorder; UBSan in trap mode on the target; QEMU machines for Cortex-M and RISC-V and what they do not model; driver logic tested on the host through a register template |
| `references/size-and-determinism.md` | measuring flash and RAM; optimisation levels, section garbage collection, LTO, C library variants; template size measured; stack bounds from `-fstack-usage` and `-Wstack-usage` plus interrupt nesting; the sources of timing variation and what to do about each |

## 1. What costs time on a microcontroller

| Cost | Where it comes from | See it with | File |
|---|---|---|---|
| interrupt latency | hardware entry (12 cycles on Cortex-M3/M4 at zero wait states, Arm), higher-priority handlers, masked sections, flash wait states | GPIO edge on a scope, timer capture, DWT histogram, maximum over long runs | `registers-and-interrupts.md` 5 |
| masking | every PRIMASK critical section and every RTOS critical section below `configMAX_SYSCALL_INTERRUPT_PRIORITY` delays interrupts | longest masked section; response-time analysis | `registers-and-interrupts.md` 6, `rtos-and-real-time.md` 2 |
| polling | a driver that waits for a status bit: 87 µs per character at 115200 baud | profile; code review | `peripherals-from-the-manual.md` 3 |
| library calls the compiler inserts | `memcpy`/`memset`, libgcc helpers, `__atomic_*` calls for non-lock-free atomics | `nm -u` on the objects; assembly | `freestanding-and-runtime.md` 3 |
| allocation and exceptions | heap time depends on history; throwing walks unwind tables | link without `operator new`; no throwing on deadline paths | `freestanding-and-runtime.md` 7 |
| flash, caches, bus contention | wait states, cache misses (Cortex-M7), DMA on the same bus | DWT distributions with cold caches and DMA active | `size-and-determinism.md` 5 |
| debug builds | `-O0`: the register template becomes calls; the USART image grew from 564 to 1624 bytes | build and time what ships | `registers-and-interrupts.md` 2 |
| semihosting | each call stops the core for the debugger | never outside the bench | `debug-test-and-emulation.md` 3 |

Report times as a distribution with its maximum, measured under the worst load. An observed maximum
is a lower bound on the worst case; the analysis of `rtos-and-real-time.md` section 6 is what shows
the deadline holds.

## 2. Decide in this order

1. **Know the part and the toolchain**: the datasheet, reference manual, errata for the silicon
   revision, the core's user guide; `-mcpu`, `-mthumb`, the float ABI, the C library and its variant
   (`-print-multi-lib`).
2. **Fix the language mode and the run-time**: exceptions and RTTI on or off, the C library, which
   hooks the program provides (`freestanding-and-runtime.md`). Decide where allocation is allowed
   (start-up only, or nowhere).
3. **Lay out memory**: linker script, startup file, stack sizes with margins, where DMA buffers and
   fast code live (`startup-and-linker-scripts.md`).
4. **Write drivers from the manual**, thin register code under testable logic
   (`peripherals-from-the-manual.md`, `debug-test-and-emulation.md` 6).
5. **Assign interrupt priorities and decide the concurrency model**: handlers and a main loop, or an
   RTOS; what each handler shares and how (`registers-and-interrupts.md` 6,
   `rtos-and-real-time.md`).
6. **Budget and prove**: WCET measurements, response-time analysis, flash, RAM and stack budgets
   (`rtos-and-real-time.md` 6, `size-and-determinism.md`).
7. **Test at three levels**: logic on the host with sanitizers, the image under QEMU in CI, timing
   and peripherals on the hardware.

## 3. Rules

### Language, run-time and libraries

- Build application firmware in the toolchain's normal mode with a small C library (newlib-nano,
  picolibc); keep `-ffreestanding` for code that must not depend on any C library. Libraries such as
  ETL do not build with `-ffreestanding` on GCC 16.2.
- With `-nostdlib`, supply exactly the hooks the link asks for, and define `__cxa_pure_virtual` even
  though GCC 16.2's weak reference lets the link succeed without it.
- Compile files that define `memcpy`, `memset`, `memmove` or `memcmp` with `-ffreestanding` or
  `-fno-tree-loop-distribute-patterns`; read their assembly.
- No `operator new` definition in a heap-free image: a use becomes a link error naming the caller.
  Define `operator delete` (virtual destructors need it).
- With `-fno-exceptions`, never call a library function that reports failure only by throwing
  (`.claude/rules/cpp/error-handling.md`); check before `value()` and `at()`.
- `constinit` or `constexpr` for every global that can be constant: no constructor at start-up, no
  initialisation-order problem, data in flash where it is constant.
- Do not call `main` from C++ startup code: call a function with another name.

### Startup and memory map

- The vector table is constant data checked at compile time (`constinit`, a `static_assert` on its
  size), placed by `KEEP` at the address the core reads at reset.
- Enable the FPU before any code that may use it; copy `.data`, zero `.bss`, run `.preinit_array`
  and `.init_array`, then call the application.
- Give `.data` a load address with `> RAM AT > FLASH`, never a fixed `AT(...)` computed from
  `.text`.
- Make the stack a section so the linker checks the RAM budget; detect overflow with the MPU or
  ARMv8-M stack limits.
- Name program headers (`PHDRS`) instead of silencing the RWX-segment warning.
- A second image is linked at its own base, its vector table aligned to the table size rounded up to
  a power of two (at least 32 words); the hand-over sets MSP and branches in assembly.

### Registers

- Registers are `volatile`; each access in the source is one bus access. `volatile` gives no
  atomicity and no ordering of other data.
- Write `reg |= mask;` as a statement; never use the value of an assignment to a volatile object; no
  `++`/`--` on volatile objects (deprecated in C++20 and C++23).
- One read-modify-write per register; never read-modify-write a register with write-1-to-clear bits
  or read side effects; use set/reset registers where they exist.
- Masks and shifts from the vendor's definitions, not bit-fields, for registers.
- A barrier where Arm or the vendor requires one: MPU and FPU changes (`DSB`, `ISB`), before `WFI`
  (`DSB`), after a clock enable on STM32F40x (`DSB`, errata).

### Interrupts and shared data

- Cortex-M handlers are plain `extern "C"` functions; RISC-V handlers need `[[gnu::interrupt]]`.
  Handlers do the minimum and hand work on.
- Share data with handlers through single-word atomic loads and stores, or inside a critical
  section. Read-modify-write on shared data only on cores where it is lock-free (ARMv7-M and later),
  and only from one side.
- 64-bit shared values are read and written inside a critical section on 32-bit cores.
- Critical sections save and restore PRIMASK (they nest) and last a few instructions; use BASEPRI to
  keep the most urgent interrupts live.
- Check a wake-up condition and sleep with interrupts masked, so no wake-up is lost.

### Peripherals

- Clock, pins, configuration while disabled, enable, then interrupts and DMA, in that order.
- Every number in a driver traces to the datasheet, reference manual, errata or the vendor header.
- No polling on a path with a deadline: interrupts with a queue, or DMA.
- DMA buffers in memory the DMA can reach; on Cortex-M7 clean before transmit and invalidate after
  receive, with 32-byte-aligned buffers sized in whole cache lines.

### RTOS and timing

- FreeRTOS: priority 0 is the lowest task priority, the opposite of the NVIC. Handlers that call
  `FromISR` functions sit at or below `configMAX_SYSCALL_INTERRUPT_PRIORITY` (numerically at or
  above it), never at the default 0; all priority bits are pre-emption bits.
- Static allocation (`configSUPPORT_STATIC_ALLOCATION`), and no allocation after start-up.
- Mutexes for resources shared between tasks (priority inheritance), notifications or queues from
  handlers; never block in a handler.
- `xTaskDelayUntil` for periodic tasks; hardware timers where one tick of jitter is too much.
- Keep a task table (C, T, D, B, J, priority) and its response-time results with the release.

### Size and determinism

- `--print-memory-usage` on every link and the per-region numbers in CI; explain every jump.
- `-ffunction-sections -fdata-sections -Wl,--gc-sections`; `KEEP` what only the hardware references.
- `-Wstack-usage=N` as a gate, plus the deepest interrupt nesting in the stack budget.
- Measure template and inlining choices with `nm --size-sort`; factoring code out of templates is
  not automatically smaller.

### Debug and test

- Logic on the host with sanitizers; registers behind a template parameter so a fake can stand in.
- A fake changes state as the hardware does; a wait on a status that never changes is undefined
  behaviour, not a test.
- HardFault handlers are `naked`, record the stacked frame and the fault registers, and reset.
- QEMU proves start-up and logic; timing and peripherals are proven on the target.

## 4. Common mistakes

- Calling `main` from a C++ reset handler, or a C++ vector table that is not constant-initialised.
- Forgetting the FPU enable on a Cortex-M4F built for hard float: the first floating-point
  instruction faults.
- A `memset` implementation compiled into a call to itself.
- Masking a VTOR value with `& 0xFFFFFF80` instead of aligning the table.
- Read-modify-write of a register that an interrupt handler also writes, or that has
  write-1-to-clear bits.
- `volatile` used as if it were atomic; `++` on a volatile counter shared with a handler.
- `fetch_add` on shared data on Cortex-M0/M0+, which calls a library function that may not exist.
- A semihosting `printf` left in a build that runs without a debugger.
- Setting `PDDS` to enter Stop on an STM32F40x (that is Standby); a USART BRR computed as `pclk /
  (16 * baud)`.
- A FreeRTOS handler calling `FromISR` functions at NVIC priority 0; `heap_5` regions out of address
  order.
- A HardFault handler without `naked`, reading a stack pointer the prologue has moved.
- Trusting timing measured under QEMU, at `-O0`, or with caches warm.

## 5. Review checklist

- [ ] Toolchain, `-mcpu`, float ABI, C library variant and language mode stated; `nm -u` on the
      image shows no unintended dependency.
- [ ] Startup: vector table constant and sized for the device; FPU enabled when used; `.data`,
      `.bss`, constructors; `KEEP` on tables; stack as a section; map file reviewed.
- [ ] Every register address, bit and sequence traced to the vendor's documents; errata for the
      silicon revision checked.
- [ ] Every variable shared with a handler: atomic word access or critical section; no
      read-modify-write from both sides; 64-bit values protected.
- [ ] Interrupt priorities documented; FreeRTOS rule respected; critical sections short and counted
      in the analysis.
- [ ] No allocation, no throwing, no polling, no semihosting on paths with deadlines.
- [ ] WCET measurements, response-time results, flash/RAM/stack budgets current for this build.
- [ ] Host tests for the logic; image tested under QEMU or on hardware; timing measured on hardware.

## 6. Trade-offs to state

| Choice | Gains | Costs |
|---|---|---|
| `-fno-exceptions -fno-rtti` | no unwinder, no type information, smaller images | errors by return value only; some libraries unusable |
| `-ffreestanding` | no dependency on a C library | a smaller libstdc++ subset; third-party libraries may not build |
| static allocation only | bounded time and memory, failures at link time | sizes fixed in advance; less flexibility |
| RTOS | pre-emption between deadlines | RAM per task, tick and context-switch time, masked sections |
| code in RAM or TCM | no flash wait states | RAM, start-up copy time |
| register templates | names and types at no run-time cost when optimised | calls at `-O0`; more template code to read |
| `-Os`/`-Oz` | smaller code | sometimes slower; measure |
| QEMU in CI | start-up and logic tested without hardware | no timing, partial peripherals |

## 7. Tools and versions named

Compilers: GCC 16.2 (`arm-none-eabi`/`arm-unknown-eabi`, RISC-V), Clang/LLVM 23.1. Libraries: newlib
4.6.0 and newlib-nano, picolibc 1.8.12, ETL 20.49.0, Pigweed, CMSIS 6.4.0, ST cmsis-device-f4 2.6.12
and stm32f4xx-hal-driver 1.8.6. RTOS: FreeRTOS-Kernel V11.3.3, Zephyr 4.5.0 (SDK 1.0.1), ESP-IDF
v6.1.1. Debug and emulation: OpenOCD 0.12.0, GDB, QEMU 11.1.3, debugprobe 2.3.1, binutils
(`readelf`, `nm`, `size`, `objdump`, `addr2line`), bloaty.

## Related skills

- `.claude/skills/cpp-compilers-codegen/SKILL.md`: flags, LTO, linking and ELF in general
  (`references/binaries-and-linking.md`), cross compilation
  (`references/templates-modules-cross.md`).
- `.claude/skills/cpp-build-tooling/SKILL.md`: CMake toolchain files and presets for cross builds
  (`references/presets.md`).
- `.claude/skills/cpp-computer-architecture/SKILL.md`: reading assembly and calling conventions.
- `.claude/skills/cpp-lock-free-concurrency/SKILL.md`: the queues and memory orders behind section 6
  of `registers-and-interrupts.md`.
- `.claude/skills/cpp-memory-allocators/SKILL.md`: pools and proving no allocation.
- `.claude/skills/cpp-debugging/SKILL.md`: GDB in depth, sanitizers, fault triage.
- `.claude/skills/cpp-testing/SKILL.md`: host test frameworks and CTest.
- `.claude/skills/cpp-standards/SKILL.md`: which standard has which feature.
- `.claude/skills/cpp-os-kernel-tuning/SKILL.md`: the Linux side, when the target runs an operating
  system.
