# Code size, stack size and determinism

Where flash and RAM go, how to measure them, the switches and source changes that reduce them, how
to bound stack use, and what makes execution time vary on a microcontroller. Checked on 2026-11-30
against the GCC 16.2 manual (Developer Options, Warning Options, Optimize Options as summarised in
`.claude/skills/cpp-compilers-codegen/references/optimization-flags.md`), the GNU ld manual,
newlib's README and spec files, ST's DS8626 and Arm's documentation. Sizes quoted were measured on
Compiler Explorer with ARM GCC 16.2.0 for Cortex-M4 on the programs of this skill; they describe
those programs, not a rule.

## 1. Measure first

| Question | Tool (GNU binutils names; `arm-none-eabi-` prefix for the cross tools) |
|---|---|
| flash and RAM per region, at every link | `-Wl,--print-memory-usage` ("one line per region") |
| sizes of `.text`, `.data`, `.bss` | `size firmware.elf`; `size -A` per section |
| the largest functions and objects | `nm -S --size-sort -C firmware.elf` |
| which object and library member every section came from, and why it was pulled in | the map file: `-Wl,-Map=firmware.map` (with `--cref` for a cross-reference table) |
| what `--gc-sections` removed | `-Wl,--print-gc-sections` |
| a size diff between two builds | `bloaty new.elf -- old.elf` (`.claude/skills/cpp-compilers-codegen/references/binaries-and-linking.md`) |
| stack per function | `-fstack-usage` (section 4) |

Track the per-region numbers in CI and explain every jump: a new `printf` with floating point, a new
template instantiation, a lost `KEEP`, a library function that pulled in `malloc`.

## 2. Switches

- **Optimisation level**: `-Os` and `-Oz` optimise for size (`-Oz` "aggressively", and GCC has it as
  well as Clang). For the USART example of this skill (`peripherals-from-the-manual.md`) the linked
  image was 564 bytes of flash at `-O2`, `-Os` and `-Oz` alike, 944 bytes at `-Og` and 1624 bytes at
  `-O0`: on small, register-heavy code the levels converge, while debug builds grow by a factor.
  Both the size and the speed of each level are measurements for the project's own code.
- **Sections and garbage collection**: `-ffunction-sections -fdata-sections` at compile time and
  `-Wl,--gc-sections` at link time drop what nothing reachable references. The same USART image was
  624 bytes without them (unreferenced functions such as `memcpy` and `memset` stayed). The vector
  table and constructor tables must be in `KEEP` (`startup-and-linker-scripts.md`).
- **LTO** (`-flto`) lets the compiler inline and remove across translation units; all objects must
  come from the same compiler version, and archives need `gcc-ar` (details and caveats:
  `.claude/skills/cpp-compilers-codegen/references/lto-pgo-bolt.md`). Code that only the linker
  script or the vector table references must still be reachable for LTO, which is what `used` and
  `KEEP` are for.
- **The C library variant**: `--specs=nano.specs` (newlib-nano); its formatted I/O leaves
  floating-point conversion out unless `-u _printf_float` is given (newlib README). picolibc is the
  other small choice (`freestanding-and-runtime.md`, section 6).
- **No exceptions and no RTTI** remove the unwinder, the personality routine, unwind tables and type
  information (`freestanding-and-runtime.md`, section 3); measure the saving on the project rather
  than assume it.
- **`-fno-threadsafe-statics`** removes guard calls around function-local statics; only for code
  where no interrupt handler or second thread can reach the initialisation.

## 3. Source changes

- **Avoid the expensive library parts**: iostreams and locales, `printf` with floating point when
  integers would do, `std::function` where a template parameter or `std::function_ref` (C++26 draft)
  fits, anything that allocates.
- **Templates cost code per instantiation** unless the compiler folds identical bodies (GCC's
  `-fipa-icf` at `-O2`, a linker's `--icf` where it has one, which GNU ld does not:
  `.claude/skills/cpp-compilers-codegen/references/lto-pgo-bolt.md`). The usual
  remedy, moving the type- or size-independent code into a non-template base, is a trade, not a
  rule: a ring buffer template instantiated for four capacities (24, 40, 100 and 200 bytes) compiled
  to 318 bytes of code at `-Os` with everything inlined; the same with push and pop moved into a
  non-template base over a `std::span` compiled to 380 bytes, because those functions are small and
  the base needed a constructor run from `.init_array` (Compiler Explorer, ARM GCC 16.2, `-Os
  -fno-exceptions -fno-rtti`, sum of the defined functions). Factor out large bodies, and check with
  `nm --size-sort` that it paid.
- **Inlining**: `[[gnu::always_inline]]` on a function with many callers multiplies its size; keep
  it for small accessors and measured hot paths.
- **Constant data in flash**: `constexpr` and `constinit` tables are in `.rodata` or initialised
  `.data` with no constructor; a `const` object with a dynamic initialiser lives in RAM and runs
  code at start-up.
- **Strings and assertions**: assertion messages and file names are flash; a tokenised logging
  scheme (`pw_tokenizer`) or an assertion that records only an address keeps them off the target.

## 4. Stack

**Static information from the compiler** (GCC 16.2 manual):

- `-fstack-usage` writes a `.su` file per translation unit with each function's stack use and a
  qualifier: `static` (a fixed frame), `dynamic` (the function also adjusts the stack inside its
  body), `bounded` (with `dynamic`: those adjustments have a compile-time bound, and the number is
  an upper bound).
- `-fcallgraph-info=su` writes the call graph with stack use on it (VCG format); the longest path
  from each entry point (reset handler, each task, each interrupt handler) is its stack need.
- `-Wstack-usage=N` warns "if the stack usage of a function might exceed" N bytes, a computation the
  manual calls "conservative"; `-Wframe-larger-than=N` warns when the frame exceeds N, computed in a
  way that is "approximate and not conservative". Use the first as the gate. ARM GCC 16.2 on a
  function with a 256-byte local array, `-O2`: "stack usage is 264 bytes [-Wstack-usage=]" and "the
  frame size of 256 bytes is larger than 128 bytes [-Wframe-larger-than=]".

**What the static numbers do not include**: calls through function pointers and virtual functions
(the graph cannot follow them), recursion, `alloca`, and on Cortex-M **every interrupt that can
pre-empt** the code: each nesting level adds the hardware frame (eight words, more with the FPU
state) plus the handler's own use, on the main stack. The worst case is the deepest task or
main-loop path plus the deepest chain of nested handlers, one per priority level.

**At run time**: fill the stack with a pattern at start-up and later find how much of it is still
intact (the high-water mark); FreeRTOS does this per task (`uxTaskGetStackHighWaterMark`,
`rtos-and-real-time.md`). Run the worst-case scenario before reading it. Detection of an overflow as
it happens needs hardware: an MPU guard region below each stack, or the stack-limit registers of
ARMv8-M.

## 5. Determinism: what makes execution time vary

| Source | Effect | What to do |
|---|---|---|
| dynamic allocation | time depends on the heap's history; can fail | allocate at start-up only; fixed-capacity containers (ETL, `std::inplace_vector`); `heap_1` or static allocation in FreeRTOS |
| exceptions | throwing walks unwind tables: long and variable | no throwing on a path with a deadline (`.claude/skills/advanced-cpp-engineering/references/cpp-hot-path-semantics.md`) |
| flash wait states | each fetch can wait; accelerators and caches hide most of it, not all | handlers and loops with tight deadlines in RAM or TCM; measure with and without |
| caches (Cortex-M7) | hits and misses differ by many cycles | place critical code and data in TCM; measure with cold caches |
| interrupts | any code can be pre-empted | account for them in the response-time analysis (`rtos-and-real-time.md`, section 6) |
| critical sections | delay every masked interrupt | keep them short; BASEPRI instead of PRIMASK |
| DMA and other bus masters | contention for the bus matrix | analyse which masters share which buses (DS8626's bus matrix figure for STM32F40x) |
| clock changes and low-power modes | wake-up and PLL lock times | keep them out of the timed path; datasheet wake-up times |
| data-dependent code paths | the WCET is the longest path, not the typical one | test with inputs that take the longest path; prefer constant-time algorithms where the bound matters |
| debug builds | `-O0` code is larger and slower | time the build that ships; debug at `-Og` |

The proof is a distribution of measured times with its maximum, taken under the worst conditions,
next to the static analysis of `rtos-and-real-time.md`.

## Sources

- GCC 16.2 manual: Developer Options (`-fstack-usage`, `-fcallgraph-info`), Warning Options
  (`-Wstack-usage`, `-Wframe-larger-than`), C++ Dialect Options (`-fno-threadsafe-statics`);
  `optimization-flags.md` and `lto-pgo-bolt.md` of `cpp-compilers-codegen` for `-Os`, `-Oz`, LTO,
  ICF.
- GNU ld manual: Options (`--print-memory-usage`, `-Map`, `--cref`, `--print-gc-sections`,
  `--gc-sections`).
- newlib `README` (nano formatted I/O) and `libgloss/arm/elf-nano.specs`.
- Arm DUI 0553A (exception frame); CMSIS 6.4.0 (`__set_MSPLIM`).
- Compiler Explorer measurements with ARM GCC 16.2.0, 2026-11-30.
