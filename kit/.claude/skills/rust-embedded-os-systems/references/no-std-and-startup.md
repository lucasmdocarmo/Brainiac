# `no_std` and start-up: from reset to `main`

What a Rust program has when there is no operating system, what runs before `main`, and
what each choice costs in flash, RAM and worst-case time. Checked on 2026-11-30 against the
Rust Reference ("Runtime", "Panic", "Linkage"), the rustc book (platform support and the
`arm-none-eabi`, `thumbv*` target pages), the `core` and `alloc` documentation for Rust
1.100.0, docs.rs for cortex-m-rt 0.7.7, riscv-rt 0.18.0, embedded-alloc 0.7.0 and rlsf
0.2.3, the flip-link README and the Cargo unstable reference. The compiler facts quoted
from `--print cfg` and the assembly come from rustc 1.100.0 on Compiler Explorer. The one
complete example was compiled for `thumbv6m-none-eabi`, `thumbv7em-none-eabihf` and
`riscv32imc-unknown-none-elf` there (again on 2026-12-07, with `--print cfg` re-run for
those targets and `riscv32imac`), and linted with Clippy on the Playground; the
application skeleton in section 5 uses crates neither service has and is marked "not
compiled".

Flashing, erasing and resetting a device are the user's actions; this file describes them.

## 1. Three layers: `core`, `alloc`, `std`

| Crate | Needs | Gives |
|---|---|---|
| `core` | nothing (no OS, no heap) | primitives, `Option`/`Result`, iterators, slices, `str`, `fmt`, `ptr`, `cell`, atomics *where the target has them* |
| `alloc` | a global allocator (`#[global_allocator]`), or, for `Vec<T, A>` and `Box<T, A>`, an `Allocator` value (stable since Rust 1.100) | `Box`, `Vec`, `String`, `Rc`, `Arc`, collections |
| `std` | an operating system | threads, files, sockets, time, the `std` panic and allocation machinery |

- A crate marked `#![no_std]` links `core` only; `extern crate alloc;` adds `alloc`.
- On a target whose row in the platform-support table carries `*` ("only supports
  `no_std` development"), `std` does not exist: any dependency that needs it fails to build.
  Depend on such crates with `default-features = false` and enable only `no_std` features.
- Atomics in `core` follow the hardware. rustc 1.100.0 prints, with `--print cfg`:

| Target | `target_has_atomic` | Consequence |
|---|---|---|
| `thumbv6m-none-eabi` (Cortex-M0, M0+, M1) | none | `AtomicU32::load`/`store` exist; `fetch_add`, `swap`, `compare_exchange` do not (error E0599) |
| `riscv32imc-unknown-none-elf` (no A extension) | none | same as above |
| `thumbv7em-none-eabihf`, `riscv32imac-unknown-none-elf` | 8, 16, 32, ptr | full compare-and-swap |
| `x86_64-unknown-linux-gnu` | 8, 16, 32, 64, ptr | for comparison |

  The `core::sync::atomic` documentation says the same for Armv6-M. Where read-modify-write
  is needed on such a target, `portable-atomic` provides it with a critical section
  (`interrupts-and-shared-state.md` section 4).

### A `no_std` library that is tested on the host

```toml
# Cargo.toml of a library used by firmware and by host tools
[features]
default = []
alloc = []          # opt-in: only code behind this feature may use alloc
```

- `#![cfg_attr(not(test), no_std)]` at the top of `lib.rs`: the library is `no_std` for
  every user, and its unit tests build with `std` on the development machine, where they
  can use threads, `Vec` and Miri. The ring buffer and the cycle counter in
  `interrupts-and-shared-state.md` are written this way and were run under Miri.
- Gate `alloc` code with `#[cfg(feature = "alloc")]` and `extern crate alloc;` so that the
  core of the library works with fixed buffers.
- Check that it really builds for the target without hardware:
  `cargo build --target thumbv6m-none-eabi` (the user adds the target with `rustup target
  add`). A build for the weakest target in the product line catches missing atomics and
  `std`-only dependencies.

## 2. Targets

From the platform-support page and the per-target pages of the rustc book for 1.100. All
are `no_std` only (`*`); all of the following are Tier 2 (built and shipped by the Rust
project, not tested on hardware).

| Target | Cores (per the target page) | Notes |
|---|---|---|
| `thumbv6m-none-eabi` | Cortex-M0, M0+, M1 | Armv6-M: loads and stores only for atomics; no divide instruction (see section 7) |
| `thumbv7m-none-eabi` | Cortex-M3 | |
| `thumbv7em-none-eabi` / `-eabihf` | Cortex-M4, M4F, M7, M7F | `eabihf` passes floats in FPU registers and requires an FPU |
| `thumbv8m.base-none-eabi` | Cortex-M23 | |
| `thumbv8m.main-none-eabi` / `-eabihf` | Cortex-M33, M35P, M55, M85 | |
| `riscv32imc-unknown-none-elf` | e.g. ESP32-C2, ESP32-C3 (per the esp-rs book) | no atomic instructions |
| `riscv32imac-unknown-none-elf` | e.g. ESP32-C6, ESP32-H2 (per the esp-rs book) | |
| `riscv32imafc-unknown-none-elf`, `riscv64gc-unknown-none-elf`, `riscv64imac-unknown-none-elf` | | |
| `aarch64-unknown-none`, `x86_64-unknown-none` | bare 64-bit Arm and x86-64 | kernels, hypervisors, firmware |
| `thumbv7r-none-eabi(hf)`, `thumbv8r-none-eabihf`, `thumbv7a-none-eabi(hf)` | Cortex-R and Cortex-A in Thumb mode | promoted to Tier 2 in Rust 1.98 |

- Tier 3 targets have no prebuilt `core`; they need nightly `-Zbuild-std=core`. Examples:
  `avr-none` (the page says it requires `-Zbuild-std=core` and `-Ctarget-cpu=...`; the old
  name `avr-unknown-gnu-atmega328` is not in the 1.100 list) and the Xtensa targets
  `xtensa-esp32-none-elf`, `xtensa-esp32s2-none-elf`, `xtensa-esp32s3-none-elf`, for which
  the esp-rs project ships a forked compiler through `espup` (section 6 of
  `hal-rtic-embassy.md`).
- `-C target-cpu=cortex-m4` (or `cortex-m33`, `cortex-m55`, ...) enables every optional
  feature of that core model. The `arm-none-eabi` page warns that a given chip may lack some
  of them and shows turning them off with `-C target-feature=-...`; read the disassembly
  after changing either option.
- There is no linker script in these targets. The default linker is the `lld` shipped with
  Rust; the runtime crate (section 5) provides the script.

## 3. Panics

Rules from the Reference:

- Exactly one `#[panic_handler]` function in the whole dependency graph, with the signature
  `fn(&PanicInfo) -> !`. A `no_std` binary must supply one (usually by linking a crate that
  defines it).
- The panic *strategy* is chosen with `-C panic` (`panic` in a Cargo profile). rustc 1.100.0
  reports `panic="abort"` as the default for `thumbv6m-none-eabi`,
  `thumbv7em-none-eabihf` and `riscv32imc-unknown-none-elf`, against `panic="unwind"` for
  `x86_64-unknown-linux-gnu`. With abort the optimiser may assume no unwinding, which the
  Reference notes can make code smaller and faster.

What the handler receives: `PanicInfo::location()` (file, line, column) and, since Rust
1.81, `PanicInfo::message()`, which implements `Display`. `PanicInfo` is the `no_std` type;
`std`'s hook receives the different `PanicHookInfo`.

```rust
//! A bare-metal panic handler that keeps the cause for later: the source line of the
//! panic goes into an atomic the debugger, a watchdog-reset path or a log task can
//! read, and the core then waits in a loop. It uses only atomic loads and stores, so
//! it builds for thumbv6m-none-eabi too.
#![no_std]

use core::fmt::Write;
use core::panic::PanicInfo;
use core::sync::atomic::{AtomicU32, Ordering};

/// 0 means "no panic recorded".
pub static PANIC_LINE: AtomicU32 = AtomicU32::new(0);

/// Room for the start of the message, filled without allocating.
pub struct Message {
    bytes: [u8; 64],
    len: usize,
}

impl Write for Message {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for &b in s.as_bytes() {
            if self.len == self.bytes.len() {
                break; // truncated, never an error: the handler must not fail
            }
            self.bytes[self.len] = b;
            self.len += 1;
        }
        Ok(())
    }
}

#[panic_handler]
fn on_panic(info: &PanicInfo) -> ! {
    if let Some(location) = info.location() {
        PANIC_LINE.store(location.line(), Ordering::Relaxed);
    }
    // `message()` (Rust 1.81) is formatted only when written. Writing it links in
    // core::fmt code; compare `cargo size` with and without before keeping it.
    let mut text = Message {
        bytes: [0; 64],
        len: 0,
    };
    // Cannot fail: `Message::write_str` truncates and always returns Ok.
    let _ = write!(text, "{}", info.message());
    core::hint::black_box(&text);
    loop {
        core::hint::spin_loop();
    }
}
```

Ready-made handlers (crates.io, 2026-11-30): `panic-halt` 1.0.0 (loops), `panic-probe`
1.0.0 (prints through defmt, for use with probe-rs), `panic-semihosting` 0.7.0 (prints
through the debugger; development only: the defmt book recommends semihosting for QEMU, not
for real hardware),
`panic-reset` 0.1.1 (resets; its last release is from 2022), `esp-backtrace` 0.20.0 for
Espressif chips. Choose one per binary.

For a product, decide what a panic means before shipping: record the cause where it
can be read after a reset (flash, or an `.uninit` RAM section: cortex-m-rt does not
initialise it, and whether RAM keeps its contents depends on the chip and the kind of
reset), then reset with `cortex_m::peripheral::SCB::sys_reset()` (cortex-m 0.7.10) or let
the watchdog do it. A handler that loops forever leaves the device dead in the field.

What panics cost even when they never happen: every bounds check, `unwrap` and `expect`
keeps a call to the panic path and, if the handler formats the message, `core::fmt`. On
nightly, Cargo's unstable `panic = "immediate-abort"` profile setting (with
`cargo-features = ["panic-immediate-abort"]`) passes `-Cpanic=immediate-abort` and drops
the formatting machinery; it is not available on stable 1.100.

## 4. Memory: static first, a heap only with a reason

- **Static allocation** removes allocation failure and allocation time from the analysis.
  `heapless` 0.9.4 provides fixed-capacity `Vec`, `String`, `Deque`, `IndexMap`, SPSC and
  MPMC queues and memory pools; "operations like `heapless::Vec.push` are truly constant
  time" and full capacity is a `Result`, not a panic (its documentation). heapless declares
  no MSRV policy: a patch release may need the newest stable compiler.
- **`&'static mut` at initialisation without `static mut`**: `static_cell` 2.1.1
  (`StaticCell::init` hands out the reference once) or a framework's own resources (RTIC's
  `#[local]`, `hal-rtic-embassy.md`). In edition 2024, a reference to a `static mut` is a
  deny-by-default lint (`static_mut_refs`, compiled check: "creating a mutable reference to
  mutable static"); `&raw mut STATIC` gives a raw pointer without it. Examples written for
  edition 2021, including heapless's own `spsc` documentation (`unsafe { &mut Q }`), stop
  compiling when copied into a 2024 crate.
- **A heap**, when allocation is truly needed (for instance a protocol stack): one
  `#[global_allocator]` per binary (the Reference allows a single one in the crate graph).

| Crate (version) | Algorithm | Timing | Notes |
|---|---|---|---|
| `embedded-alloc` 0.7.0, `LlffHeap` | linked-list first fit (`linked_list_allocator`) | grows with the free list | initialise once before first use: `unsafe { embedded_alloc::init!(HEAP, 1024) }`, or `HEAP.init(addr, size)`; needs a `critical-section` implementation |
| `embedded-alloc` 0.7.0, `TlsfHeap` | two-level segregated fit (`rlsf`) | `rlsf` documents allocation and deallocation as "guaranteed to complete in constant time" | the choice for code that must bound allocation time |
| `talc` 5.2.0 | | | MIT licence |
| `linked_list_allocator` 0.10.6 | first fit | | used by `LlffHeap` |

- Out of memory in a `no_std` binary: `handle_alloc_error` calls `panic!` (the `alloc`
  documentation), so the panic handler decides what happens.
- Since Rust 1.100 the `Allocator` trait is stable: a `Vec<T, A>` can take its memory from a
  local arena with no global allocator involved. Writing such an allocator soundly is in
  `.claude/skills/rust-memory-allocators/references/allocator-traits.md`.

## 5. Start-up on Cortex-M with `cortex-m-rt`

`cortex-m-rt` 0.7.7 (with `cortex-m` 0.7.10; both need Rust 1.85) is the start-up code
almost every Cortex-M Rust program uses. From its documentation:

- **Vector table** in the `.vector_table` section at the start of `FLASH`: initial stack
  pointer, `Reset`, 14 core exceptions, then the device interrupts. With the `device`
  feature, the device part is left to the peripheral access crate (PAC), whose `rt`
  feature provides `__INTERRUPTS` and a `device.x` script of `PROVIDE(Irq = DefaultHandler)`
  lines; without it, 32 (Armv6-M), 240 (Armv7-M, Armv8-M Baseline) or 480 (Armv8-M
  Mainline) entries all point at `DefaultHandler`.
- **`Reset`** zeroes `.bss`, copies `.data` from flash, enables the FPU on `eabihf` targets
  and calls the function marked `#[entry]` (exported as `main`). `#[entry]` turns that
  function's `static mut` items into safe `&'static mut` references.
- `#[exception]` overrides a core exception handler (default: an infinite loop);
  `HardFault` receives the exception frame. Device interrupts use the PAC's `#[interrupt]`.
- `#[pre_init]` is deprecated: running Rust code before RAM is initialised is not defined
  behaviour; write it in assembly if needed.
- **`memory.x`** (yours) declares at least `FLASH` and `RAM`; `.text`/`.rodata` go to
  `FLASH`, `.bss`, `.data` and the heap to `RAM`. Optional symbols: `_stack_start` (default:
  end of `RAM`, 8-byte aligned), `_stack_end`, `_stext` (move code past a device's flash
  configuration words). `link.x` (the crate's) includes it; link with `-C
  link-arg=-Tlink.x`.
- Features: `set-sp` and `set-vtor` (for bootloaders or debuggers that leave SP or VTOR
  wrong), `set-msplim`, `zero-init-ram`, `paint-stack` (fills the stack with `0xCCCC_CCCC`
  to measure the high-water mark), `skip-data-copy` (a bootloader already did it).
- **`.uninit`**: statics placed there are not zeroed. The documentation's reason is start-up
  time: zeroing large buffers "can considerably reduce initialization time on devices that
  operate at low frequencies". Use `MaybeUninit` for them.
- Extra RAM regions (core-coupled RAM, for example) are declared in `memory.x` with their
  own `SECTIONS`; cortex-m-rt does not initialise them.

An application skeleton (**not compiled**: Compiler Explorer and the Playground have no
`cortex-m-rt`; every item was checked against docs.rs for the versions named). Running it
on hardware, and installing the target and probe-rs, are the user's steps.

```toml
# Cargo.toml (excerpt)
[dependencies]
cortex-m = { version = "0.7.10", features = ["critical-section-single-core"] }
cortex-m-rt = "0.7.7"
panic-halt = "1.0.0"

[profile.release]
opt-level = "s"     # measure "s" against "z" and 3 with `cargo size`
lto = "fat"
codegen-units = 1
debug = true        # symbols for the debugger and defmt; see section 7
```

```toml
# .cargo/config.toml
[build]
target = "thumbv7em-none-eabihf"

[target.thumbv7em-none-eabihf]
rustflags = ["-C", "link-arg=-Tlink.x"]
runner = "probe-rs run --chip <your chip name>"   # the user's probe and chip
```

```text
/* memory.x: the numbers come from the device's reference manual */
MEMORY
{
  FLASH : ORIGIN = 0x08000000, LENGTH = 512K
  RAM   : ORIGIN = 0x20000000, LENGTH = 128K
}
```

```rust
// src/main.rs, not compiled here (crates not available on the compile services).
#![no_std]
#![no_main]

use cortex_m_rt::entry;
use panic_halt as _;

#[entry]
fn main() -> ! {
    // Take the peripherals once, configure clocks, then never return.
    let _core = cortex_m::Peripherals::take();
    loop {
        cortex_m::asm::wfi(); // sleep until an interrupt
    }
}
```

### Stack overflow is not caught by default

With the default layout the stack grows down towards `.bss` and `.data`; overflowing it
overwrites statics silently. `flip-link` 0.1.12 (a linker wrapper, set as `linker =
"flip-link"`) places the stack below the statics so that an overflow runs into the bottom of
RAM and faults instead (its README). Measure the real high-water mark with `paint-stack`
and a debugger, or a call-graph tool; on Armv8-M, `set-msplim` uses the stack limit
register.

### RISC-V: `riscv-rt`

`riscv-rt` 0.18.0 (with `riscv` 0.16.1, Rust 1.81) plays the same role. Its `memory.x`
maps regions through aliases: `REGION_ALIAS("REGION_TEXT", FLASH)` and likewise
`REGION_RODATA`, `REGION_DATA`, `REGION_BSS`, `REGION_HEAP`, `REGION_STACK`, with
`_heap_size`, `_hart_stack_size` and `_max_hart_id` as optional symbols; `single-hart`
drops the multi-hart start-up hook. The `riscv` crate's `critical-section-single-hart`
feature supplies the critical section.

## 6. Edition 2024 at the bare-metal boundary

Compiled checks with rustc 1.100.0, edition 2024:

- `#[no_mangle]`, `#[link_section]` and `#[export_name]` are *unsafe attributes*: write
  `#[unsafe(no_mangle)]`, `#[unsafe(link_section = ".uninit")]`. The plain form is an error
  ("unsafe attribute used without unsafe").
- A reference to a `static mut` is denied by default (section 4). Use atomics, a
  critical-section mutex, `StaticCell`, or `&raw mut` with a `// SAFETY:` comment.
- `extern` blocks are written `unsafe extern "C" { ... }`.

## 7. Code size and determinism

- **Measure size** with `cargo size --release -- -A -x` (cargo-binutils 0.4.0, which needs
  the `llvm-tools` component): it lists `.vector_table`, `.text`, `.rodata`, `.data`, `.bss`.
  `debug = true` adds only `.debug_*` sections to the ELF; compare the loadable sections with
  and without it to see that for your build. Large items: `cargo nm --release -- --print-size
  --size-sort`, and `cargo bloat` (`.claude/skills/rust-compiler-codegen-build/references/binary-size-and-linking.md`).
- **Arithmetic the core does not have becomes a library call.** The `arm-none-eabi` page:
  floating point without an FPU is "lowered to library calls (like `__aeabi_dadd`)", and
  integer division "is also emulated in software on some targets". Compiled with rustc
  1.100.0 at `opt-level=s`: `i % 10` on `thumbv6m-none-eabi` is a call to
  `__aeabi_uidivmod`; on `thumbv7em-none-eabihf` the same line is a multiply by a
  reciprocal (`umull`), and a variable divisor is one `udiv`. A ring index masked with a
  power of two (`i & (N - 1)`) is one `ands` on both. On an Armv6-M interrupt path, use
  power-of-two sizes and integer formats.
- **Flash wait states and caches**: code fetched from flash is slower than code in RAM on
  many parts, and the difference depends on the chip's flash accelerator or cache. Some HALs
  can place hot code in RAM; esp-hal 1.2, for instance, has the stable configuration options
  `ESP_HAL_CONFIG_PLACE_SWITCH_TABLES_IN_RAM` (default on) and
  `ESP_HAL_CONFIG_PLACE_ANON_IN_RAM`. Measure the handler with the cycle counter before and
  after (`interrupts-and-shared-state.md` section 6).
- **Start-up time** grows with `.data` and `.bss`; `.uninit` buffers skip the zeroing.

## 8. Mistakes this file prevents

- A dependency that pulls `std` through a default feature: the target build fails, or a
  host-only test passes and the firmware does not build.
- `fetch_add` or `compare_exchange` in a library meant for Cortex-M0 or RV32IMC.
- Two panic handlers or two global allocators in one binary (link error), or none.
- A panic handler that loops forever in a fielded product.
- A heap whose allocation time nobody bounded, on a path with a deadline.
- `static mut` buffers handed out with `&mut` in edition 2024 code.
- Large zero-initialised buffers that make every boot slower than it needs to be.
