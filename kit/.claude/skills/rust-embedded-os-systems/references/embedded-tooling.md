# Embedded tooling: probes, logging, emulation and tests

The tools around a firmware build: flashing and debugging through a probe, logging that
costs little on the device, emulating a board for tests, running tests on the target, and
measuring size and stack. Checked on 2026-11-30 against the probe-rs documentation
(installation, the `probe-rs` tool page, the debugger and performance-profiling pages), the
defmt book (introduction, setup, filtering, timestamps), docs.rs for defmt-rtt 1.3.1 and
embedded-test 0.7.3, the QEMU documentation (Stellaris, MPS2/MPS3 and STM32 boards, the
RISC-V `virt` board, `-semihosting-config` and `-icount` in the invocation reference, the
TCG page), the Embedded Rust Book's QEMU chapter, the cargo-binutils README and crates.io.
Every version below was re-checked on crates.io on 2026-12-07 and is still current.

**Nothing here was executed**: there is no probe, board or QEMU on the machine used to
write this. Installing tools, connecting probes, flashing, erasing and resetting devices
are the user's actions. The `.cargo/config.toml` lines are configuration the user adds.

## 1. probe-rs

`probe-rs-tools` 0.32.0 (2026-07-22, MSRV 1.89) installs three binaries: `probe-rs`,
`cargo-flash` and `cargo-embed` (installation page; the standalone `cargo-flash` and
`cargo-embed` crates stopped at 1.0.1 in 2024). The user installs it with the project's
installer script or `cargo install probe-rs-tools --locked`.

- **`probe-rs run --chip <name>`** as the Cargo runner: `cargo run` then flashes, starts the
  program and prints RTT and defmt output in the terminal.

  ```toml
  # .cargo/config.toml
  [target.thumbv7em-none-eabihf]
  runner = "probe-rs run --chip <your chip name>"
  ```

- **`probe-rs attach`**: like `run` "except that it does not issue a reset and does not
  flash the target", to look at a running device without changing its state.
- **Debugging**: probe-rs implements a GDB server and a Debug Adapter Protocol server (the
  VS Code extension uses the latter).
- **`probe-rs profile`**: statistical profiling by halting the core repeatedly to record the
  call stack (`naive-dwarf` or `naive-frame-pointer` unwinding). Its documentation warns
  that each sample halts the CPU, so "high sampling rates can cause a lot of overhead",
  worst for code that talks to the outside world, and that the error of a count n is about
  √n (5 samples: about 45 %; 100 samples: 10 %). Use it to find where time goes, not to
  measure a deadline.
- **`probe-rs serve`** (remote access) is behind the `remote` feature and not in the
  default distribution.

## 2. defmt: logging for microcontrollers

defmt 1.2.0 ("deferred formatting"): the device sends an index into a table of format
strings built at compile time plus the raw argument bytes; the host formats them using the
ELF file. Formatting cost and string storage move off the device. From the defmt book:

- **Set-up**: link with `-C link-arg=-Tdefmt.x` (in addition to `-Tlink.x`), and link
  exactly one `#[global_logger]`: `defmt-rtt` 1.3.1 (RTT through the debug probe),
  `defmt-itm` 0.4.0 (ITM stimulus port 0), or `defmt-semihosting` 0.4.0 ("meant for testing
  on a virtual device (e.g. on QEMU) ... Not recommend on real hardware").
- **Levels are a build-time filter.** "By default, only ERROR level messages are emitted";
  `DEFMT_LOG` (for example `DEFMT_LOG=info,app::noisy=off`) selects levels per crate and
  module at build time, so a disabled call is not in the binary. `defmt::println!` is never
  filtered.
- **Timestamps**: `defmt::timestamp!` may be used once in the crate graph and is not sent
  unless defined. For a 64-bit timestamp from a 32-bit hardware counter, the book gives the
  overflow-interrupt method and the read "high, low, high, retry if the high words differ".
- `#[derive(defmt::Format)]` replaces `Debug` for types to log.

What a log call costs on the device (defmt-rtt 1.3.1 documentation):

- The write into the RTT buffer is done inside a **critical section** (it uses the
  `critical-section` crate), so every log call adds its duration to the worst-case latency
  of the interrupts it masks. The `drop-on-contention` feature avoids the critical section
  on single-execution-context Cortex-M bare metal by dropping colliding frames; its
  documentation says it is not correct under an RTOS.
- **probe-rs puts RTT into blocking mode** "to avoid losing data". If the probe disconnects
  while the program runs, the buffer fills and "writing will eventually halt the program
  execution"; `defmt::flush` can block forever too. `disable-blocking-mode` drops data
  instead. Decide which you want in a field build; a deadline loop that logs must not depend
  on a probe being attached.
- The RTT buffer is 1024 bytes by default; `DEFMT_RTT_BUFFER_SIZE` changes it (a power of 2
  is recommended).

On a hot interrupt path, log nothing; count events in atomics and log the counts from the
idle loop or a low-priority task.

## 3. Semihosting

Semihosting lets the target call the debugger or emulator for I/O (print, exit, read the
command line). Crates: `cortex-m-semihosting` 0.6.0, `riscv-semihosting` 0.2.1, and the
multi-architecture `semihosting` 0.1.26. It is for tests and emulation (section 4); the
defmt book advises against it on real hardware. QEMU's own documentation warns that
semihosting "allows guest direct access to the host filesystem, so should only be used with
a trusted guest OS".

## 4. QEMU as a test board

Machines from the QEMU documentation:

| Machine (`-machine`) | Core |
|---|---|
| `lm3s6965evb`, `lm3s811evb` (Stellaris) | Cortex-M3 |
| `mps2-an385` | Cortex-M3 |
| `mps2-an386` | Cortex-M4 |
| `mps2-an500` | Cortex-M7 |
| `mps2-an505` | Cortex-M33 |
| `stm32vldiscovery`, `netduino2`, `netduinoplus2`, `olimex-stm32-h405` | STM32 boards with Cortex-M3 or M4F; the QEMU page lists ADC, EXTI, USART, SPI, SYSCFG and timers as supported and the GPIO, DMA and I2C controllers among the missing devices |
| `virt` (`qemu-system-riscv32` / `qemu-system-riscv64`) | generic RISC-V board |

The Embedded Rust Book's runner for a Cortex-M3 example:

```toml
# .cargo/config.toml
[target.thumbv7m-none-eabi]
runner = "qemu-system-arm -cpu cortex-m3 -machine lm3s6965evb -nographic -semihosting-config enable=on,target=native -kernel"
```

- The memory map in `memory.x` must match the emulated board, not your chip.
- **Use QEMU for function, never for timing.** QEMU translates the target's instructions
  to host code; its clocks follow the host, or, with `-icount`, an instruction count whose
  virtual clock speed "can in general differ from the host clock" (invocation reference).
  Neither is the target's pipeline, flash wait states or interrupt latency.
- Peripherals are those of the emulated board; drivers for your chip's peripherals are
  tested on the host (section 2 of `hal-rtic-embassy.md`) or on hardware.

QEMU's user-mode emulation for Linux binaries of other architectures is in
`.claude/skills/rust-compiler-codegen-build/references/cross-compilation.md`.

## 5. Tests at three levels

| Level | Where | Tools |
|---|---|---|
| Logic: parsers, filters, state machines, drivers against fake buses | the development machine, with `std`, in CI | `#![cfg_attr(not(test), no_std)]`, `cargo test`, Miri, property tests, `embedded-hal-mock` |
| Start-up, interrupts, the runtime | QEMU | a runner as in section 4, semihosting exit codes |
| Peripherals, timing | the device | `embedded-test` 0.7.3 with `probe-rs run`, or `defmt-test` 0.5.1 |

`embedded-test` (its documentation): reads the test list from the ELF, flashes all tests at
once, then for each test resets the device, selects the test through semihosting
(`SYS_GET_CMDLINE`), waits for `SYS_EXIT`, and reports in a libtest-compatible format, so
editors can run single tests on hardware.

## 6. Size and stack

- `cargo size --release -- -A -x`, `cargo nm --release -- --print-size --size-sort`,
  `cargo objdump --release -- --disassemble --no-show-raw-insn` (cargo-binutils 0.4.0; it
  needs the `llvm-tools` component, which the user installs with rustup).
- Stack: `flip-link` 0.1.12 turns an overflow into a fault instead of silent corruption;
  cortex-m-rt's `paint-stack` feature plus a debugger read gives the high-water mark of the
  runs you made (`no-std-and-startup.md` section 5). Neither proves the worst case; test the
  deepest call paths and every interrupt nesting level.

## 7. Checklist

- The runner, chip name and memory map are in the repo's `.cargo/config.toml` and
  `memory.x`, so every developer flashes the same thing the same way.
- Field builds: RTT mode chosen on purpose (blocking or dropping), log level fixed at build
  time, no semihosting.
- Logic is tested on the host in CI; start-up on QEMU; timing only on the device.
- `cargo size` output is recorded per release; a jump is investigated before shipping.
