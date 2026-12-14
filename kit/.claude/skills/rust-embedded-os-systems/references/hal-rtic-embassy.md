# embedded-hal drivers, RTIC and Embassy

How portable drivers are written and tested, which HAL crates exist for the common chip
families, and how to choose between a plain interrupt-driven loop, RTIC and Embassy when
deadlines matter. Checked on 2026-11-30 against docs.rs for embedded-hal 1.0.0,
embedded-hal-bus 0.3.0, embassy-executor 0.10.0 (and its changelog and feature list),
embassy-time 0.5.1, rtic 2.4.0 (feature list), the RTIC 2 book, the esp-rs book
("Toolchain Installation"), docs.rs for esp-hal 1.2.3, and crates.io for every version
and date. Liu and Layland's paper (Journal of the ACM 20(1), 1973) was checked through its
Crossref record.

The driver in section 2 was compiled and its tests run on the Rust Playground (stable
1.100.0, edition 2024), clean under Clippy and Miri, against a stand-in module that
reproduces embedded-hal 1.0.0's `i2c` signatures from docs.rs (the Playground does not
have embedded-hal); the same code was built for `thumbv6m-none-eabi` on Compiler Explorer.
The RTIC and Embassy skeletons use crates neither service has: they are **not compiled**,
and every item in them was checked against the documentation named. On 2026-12-07 the
driver ran again (tests, Clippy, Miri with Stacked and Tree Borrows, builds for
`thumbv6m-none-eabi` and `thumbv7em-none-eabihf`) and the versions below were re-checked.

## 1. embedded-hal 1.0

`embedded-hal` 1.0.0 (January 2024, MSRV 1.60) is the set of traits drivers are written
against. What is in it (its item list): `digital::{InputPin, OutputPin,
StatefulOutputPin}`, `delay::DelayNs`, `i2c::I2c` (7- and 10-bit addresses), `spi::{SpiBus,
SpiDevice}`, `pwm::SetDutyCycle`, each with an `ErrorType` and an `Error` trait whose
`kind()` maps a HAL's error to a common `ErrorKind`.

- **Blocking only.** `embedded-hal-async` 1.0.0 has the async versions, `embedded-hal-nb`
  1.0.0 the polling (`nb`) ones.
- **No serial or CAN traits**: a UART is a byte stream, modelled by `embedded-io` 0.7.1
  (`embedded-io-async` 0.7.0); CAN is `embedded-can`.
- **No ADC trait** in 1.0's item list: ADC access is HAL-specific.
- **Every method is fallible**, so that a driver works on any platform; a HAL may add
  infallible versions.
- **SPI: bus or device.** The `spi` module's guidance for driver authors: a device with a
  chip-select pin is driven through `SpiDevice`, whose `transaction` asserts and releases
  CS and keeps other devices off the bus for the whole transaction; `SpiBus` is for devices
  without CS and for bit-banging protocols, and cannot be shared. `embedded-hal-bus` 0.3.0
  provides the `SpiDevice` implementations: `ExclusiveDevice` (bus not shared),
  `RefCellDevice`, `CriticalSectionDevice`, `AtomicDevice`, and `MutexDevice` with `std`.
- `ErrorKind` enums are `#[non_exhaustive]`: a driver's `match` on them needs a wildcard arm.

## 2. A portable driver and a host test

The device is hypothetical (register 0x00, big-endian `i16`, 1/256 °C per unit). The
driver takes any `I2c`, does the conversion in integers (for cores without an FPU), and
maps "not acknowledged" to its own error so that the application can tell an absent device
from a bus fault. The test replaces the bus with a fake that implements only `transaction`
(the other `I2c` methods have default implementations that call it).

```rust
//! A platform-agnostic driver on embedded-hal 1.0's I2c trait, with a host test that
//! replaces the bus. The device is hypothetical: register 0x00 holds the temperature
//! as a big-endian i16 in units of 1/256 degree Celsius.
#![cfg_attr(not(test), no_std)]

use embedded_hal::i2c::{Error, ErrorKind, I2c};

const TEMPERATURE: u8 = 0x00;

/// The driver owns its bus handle; for a shared bus, pass an embedded-hal-bus device.
pub struct Thermometer<I> {
    bus: I,
    address: u8,
}

#[derive(Debug, PartialEq)]
pub enum ReadError<E> {
    /// The device did not answer: absent, unpowered or busy.
    NotPresent,
    Bus(E),
}

impl<I: I2c> Thermometer<I> {
    pub fn new(bus: I, address: u8) -> Self {
        Self { bus, address }
    }

    /// Temperature in thousandths of a degree Celsius; integer arithmetic only, for
    /// cores without a floating-point unit.
    ///
    /// # Errors
    ///
    /// [`ReadError::NotPresent`] when the address is not acknowledged, and
    /// [`ReadError::Bus`] with the HAL's error for every other bus failure.
    pub fn read_millidegrees(&mut self) -> Result<i32, ReadError<I::Error>> {
        let mut raw = [0u8; 2];
        // One transaction: write the register pointer, repeated start, read 2 bytes.
        self.bus
            .write_read(self.address, &[TEMPERATURE], &mut raw)
            .map_err(|error| match error.kind() {
                ErrorKind::NoAcknowledge(_) => ReadError::NotPresent,
                _ => ReadError::Bus(error),
            })?;
        Ok(i32::from(i16::from_be_bytes(raw)) * 1000 / 256)
    }

    /// Gives the bus back, for example to put the peripheral to sleep.
    pub fn release(self) -> I {
        self.bus
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use embedded_hal::i2c::{ErrorType, NoAcknowledgeSource, Operation};

    #[derive(Debug, PartialEq)]
    struct FakeError(ErrorKind);

    impl Error for FakeError {
        fn kind(&self) -> ErrorKind {
            self.0
        }
    }

    /// Answers reads with fixed bytes and records what was written.
    struct FakeBus {
        reply: [u8; 2],
        present: bool,
        written: Vec<(u8, Vec<u8>)>,
    }

    impl ErrorType for FakeBus {
        type Error = FakeError;
    }

    impl I2c for FakeBus {
        fn transaction(
            &mut self,
            address: u8,
            operations: &mut [Operation<'_>],
        ) -> Result<(), Self::Error> {
            if !self.present {
                return Err(FakeError(ErrorKind::NoAcknowledge(
                    NoAcknowledgeSource::Address,
                )));
            }
            for operation in operations {
                match operation {
                    Operation::Write(bytes) => self.written.push((address, bytes.to_vec())),
                    Operation::Read(buffer) => buffer.copy_from_slice(&self.reply),
                }
            }
            Ok(())
        }
    }

    #[test]
    fn converts_and_addresses_the_register() {
        // 0x1980 = 6528 / 256 = 25.5 degrees.
        let bus = FakeBus {
            reply: [0x19, 0x80],
            present: true,
            written: Vec::new(),
        };
        let mut sensor = Thermometer::new(bus, 0x48);
        assert_eq!(sensor.read_millidegrees(), Ok(25_500));
        assert_eq!(sensor.release().written, vec![(0x48, vec![TEMPERATURE])]);
    }

    #[test]
    fn negative_values_and_missing_device() {
        let bus = FakeBus {
            reply: [0xFF, 0x00],
            present: true,
            written: Vec::new(),
        };
        assert_eq!(Thermometer::new(bus, 0x48).read_millidegrees(), Ok(-1000));
        let bus = FakeBus {
            reply: [0, 0],
            present: false,
            written: Vec::new(),
        };
        assert_eq!(
            Thermometer::new(bus, 0x48).read_millidegrees(),
            Err(ReadError::NotPresent)
        );
    }
}
```

Testing drivers this way needs no hardware and runs in CI with Miri. The `embedded-hal-mock`
crate offers ready-made expectation-based mocks; its latest release, 0.11.1 (June 2024),
was the newest on 2026-11-30.

## 3. HAL crates

Versions and dates from crates.io on 2026-11-30.

| Family | Blocking HAL | Async HAL (Embassy) | Notes |
|---|---|---|---|
| STM32F4 | `stm32f4xx-hal` 0.23.0 (2025-09) | `embassy-stm32` 0.6.0 (2026-03), all STM32 families, over `stm32-metapac` 21.0.0 | `stm32h7xx-hal`'s latest is 0.16.0 (2024-03) |
| nRF52 | `nrf52840-hal` 0.19.0 (2025-10) | `embassy-nrf` 0.11.0 (2026-06) | |
| RP2040 / RP235x | `rp2040-hal` 0.12.0, `rp235x-hal` 0.4.0 (2026-02) | `embassy-rp` 0.10.0 (2026-03) | the RP2040 has two cores: use `critical-section-impl` (section 4 of `interrupts-and-shared-state.md`) |
| ESP32 family | `esp-hal` 1.2.3 (2026-11-26, MSRV 1.95), blocking and async APIs | the same crate | bare metal; `esp-idf-hal` 0.48.0 / `esp-idf-svc` 0.54.2 run on Espressif's ESP-IDF with `std` |
| SAMD | `atsamd-hal` 0.23.4 (2026-08) | | |

- esp-hal now covers every ESP32 device (its documentation, built per chip). The older
  chip-specific `esp32c3-hal` crate's last release is 0.15.1 (March 2024).
- A PAC generated by svd2rust sits under each HAL; a HAL that does not cover a peripheral
  leaves you at the PAC (`interrupts-and-shared-state.md` section 1).

## 4. Choosing the execution model

| Model | Scheduling | Good for | Watch |
|---|---|---|---|
| Interrupt handlers plus a main loop (`cortex-m-rt` alone) | hardware priorities; the loop polls flags and rings | a few deadlines, small code, everything visible | the main loop's worst-case pass is the latency of whatever it serves |
| **RTIC 2** (2.4.0) | hardware tasks bound to interrupts, async software tasks run by dispatcher interrupts; Stack Resource Policy | hard deadlines with shared resources: race-free and deadlock-free by construction, analysable | single core; resources and priorities are declared statically |
| **Embassy** (`embassy-executor` 0.10.0) | async tasks on cooperative executors; several executors at different interrupt priorities for preemption | many concurrent I/O activities (radio, USB, sensors) written as sequential code | inside one executor, a task that does not `.await` delays every other task there |
| An RTOS with threads (from Rust or C) | preemptive threads | existing RTOS products, certified stacks | stacks per thread, priority inversion, the RTOS's own latency figures |

### Priority assignment and analysis

For periodic tasks whose deadlines equal their periods, Liu and Layland (1973) showed that
giving shorter periods higher priority (rate-monotonic assignment) is optimal among fixed
priority assignments. With RTIC's static priorities and Stack Resource Policy, the RTIC
book notes the model has a "theoretical underpinning amenable to static analysis (e.g.,
for task response times and overall schedulability)" and bounds priority inversion to a
single named critical section. The inputs to any such analysis are measured worst-case
execution times on the target (`interrupts-and-shared-state.md` section 7), not averages.

## 5. RTIC 2

From the RTIC 2 book:

- The app is "a declarative and executable system model for single-core applications":
  `#[init]` returns the `#[shared]` and `#[local]` resources; `#[idle]` is the lowest
  priority; hardware tasks are bound to interrupts (`#[task(binds = UART0)]`) and run to
  completion; software tasks are `async fn`s, spawned with `task::spawn()`, dispatched by
  free interrupts listed in `dispatchers = [...]` (one per software priority level).
- Priorities: "higher value = more important"; tasks preempt by priority.
- A shared resource is reached with `cx.shared.x.lock(|x| ...)`, which raises the system
  ceiling to the resource's ceiling. On Cortex-M with BASEPRI this is "two machine
  instructions on enter and one on exit"; on Armv6-M and Armv8-M Baseline (no BASEPRI) RTIC
  uses source masking instead, and tasks bound to exception handlers cannot share resources
  there. `#[lock_free]` skips the lock for a resource whose tasks all run at one priority; on
  resources shared across priorities it is a compile-time error.
- The compiler rejects an `.await` while a resource is locked (SRP's LIFO rule).
- Backends are Cargo features of `rtic` 2.4.0: `thumbv6-backend`, `thumbv7-backend`,
  `thumbv8base-backend`, `thumbv8main-backend`, and the RISC-V backends
  `riscv-esp32c3-backend`, `riscv-esp32c6-backend`, `riscv-clint-backend`,
  `riscv-mecall-backend`. Time comes from `rtic-monotonics` 3.1.0; channels and other async
  primitives from `rtic-sync` 1.6.1.

A skeleton (**not compiled**; `pac` stands for the chip's PAC crate, and `TIM2`/`SPI1`
for its interrupt names):

```rust
// Not compiled: rtic 2.4.0 and a PAC are not on the compile services.
#![no_std]
#![no_main]

use panic_halt as _;

#[rtic::app(device = pac, dispatchers = [SPI1])]
mod app {
    #[shared]
    struct Shared {
        samples: u32,
    }

    #[local]
    struct Local {}

    #[init]
    fn init(_cx: init::Context) -> (Shared, Local) {
        // Configure clocks and the timer here.
        report::spawn().expect("report is spawned once, from init");
        (Shared { samples: 0 }, Local {})
    }

    // Hardware task: highest priority, runs to completion, shares `samples`.
    #[task(binds = TIM2, priority = 2, shared = [samples])]
    fn on_timer(mut cx: on_timer::Context) {
        // Acknowledge the timer interrupt flag here, then:
        cx.shared.samples.lock(|n| *n += 1);
    }

    // Software task at priority 1; its lock masks TIM2 only for the duration of the closure.
    #[task(priority = 1, shared = [samples])]
    async fn report(mut cx: report::Context) {
        let _count = cx.shared.samples.lock(|n| *n);
    }

    #[idle]
    fn idle(_cx: idle::Context) -> ! {
        loop {
            cortex_m::asm::wfi();
        }
    }
}
```

## 6. Embassy

From `embassy-executor` 0.10.0's documentation:

- "No alloc, no heap needed. Tasks are statically allocated": each task gets its own
  static sized at compile time; "if tasks don't fit in RAM, this is detected at compile time
  by the linker". `#[embassy_executor::task(pool_size = N)]` allows N instances (default 1).
- The thread-mode executor sleeps with WFE/SEV (Cortex-M) or WFI when idle, polls only woken
  tasks, and is fair: no task is polled twice before every other ready task got a turn.
- **Preemption needs several executors**: `InterruptExecutor` runs tasks from an interrupt
  handler, so tasks there preempt thread-mode tasks; several interrupt executors at
  different priorities are possible (Cortex-M only). Optional schedulers:
  `scheduler-priority`, `scheduler-deadline` (both "add some overhead").
- Platform features in 0.10.0 are named `platform-cortex-m`, `platform-cortex-ar`,
  `platform-riscv32`, `platform-avr`, `platform-std`, `platform-wasm`, `platform-spin`, plus
  `executor-thread` and `executor-interrupt`. Older material (and the Embassy book's FAQ)
  says `arch-cortex-m`.
- Since 0.10.0, calling a task function returns the error ("return error when creating the
  `SpawnToken`, not when spawning"): `spawner.spawn(task().expect(...))`.

`embassy-time` 0.5.2 (2026-12-07; 0.5.1 before it): 64-bit tick counts with a default tick
rate of 1 MHz; the time driver comes from the HAL. `Ticker` "will tick at uniform intervals,
even if blocking work is performed between ticks", unlike a loop of `Timer::after`, which
drifts by the work's duration; use `Ticker` for periodic work. `embassy-sync` 0.9.0
(2026-12-07) has channels, signals and mutexes without allocation.

A skeleton (**not compiled**; the HAL initialisation and its time-driver feature are
chip-specific):

```rust
// Not compiled: embassy-executor 0.10.0 and a HAL are not on the compile services.
#![no_std]
#![no_main]

use embassy_executor::Spawner;
use embassy_time::{Duration, Ticker};
use panic_halt as _;

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    // let p = <hal>::init(Default::default());  // chip-specific
    spawner.spawn(sample().expect("sample is spawned once"));
}

#[embassy_executor::task]
async fn sample() {
    // A fixed 1 ms schedule that does not drift with the work's duration.
    let mut ticker = Ticker::every(Duration::from_millis(1));
    loop {
        // Read the sensor, push into a channel: no blocking calls here.
        ticker.next().await;
    }
}
```

Every `.await` is a place where the task's state is stored in its static future; a large
local kept across an `.await` costs RAM in that static
(`.claude/skills/rust-async-io-networking/references/async-internals.md` explains future
sizes).

## 7. Espressif chips

From the esp-rs book ("Toolchain Installation"):

- RISC-V chips use the standard toolchain: `riscv32imc-unknown-none-elf` for ESP32-C2 and
  ESP32-C3, `riscv32imac-unknown-none-elf` for ESP32-C6 and ESP32-H2 ("currently Tier 2").
- Xtensa chips (ESP32, ESP32-S2, ESP32-S3) "use a fork of the Rust compiler for now";
  `espup` (0.19.0) installs it with an LLVM fork and the GCC linker. Installing toolchains is
  the user's step.
- Tools: `espflash` 4.7.0 (flashing and monitor), `esp-generate` 2.0.0 (project template),
  `esp-backtrace` 0.20.0 (panic handler), `esp-rtos` 0.4.0 ("a task scheduler for Espressif
  devices"). esp-hal 1.2.3, espflash, esp-backtrace and esp-rtos declare Rust 1.95 as their
  minimum.

## 8. Review checklist

- Drivers depend on embedded-hal traits, own their bus handle (or an `SpiDevice`), and are
  tested on the host with a fake or a mock.
- Error kinds are mapped, not stringified; non-exhaustive enums have a wildcard arm.
- The execution model is chosen for the deadlines: what preempts what is written down with
  each task's priority, period and measured worst case.
- In Embassy, nothing long runs between `.await`s on an executor that also serves a
  deadline; urgent work runs on an interrupt executor or in an interrupt handler.
- In RTIC, locks are held only for the copy, never across slow work.
- Periodic work uses an absolute schedule (`Ticker`, RTIC monotonics), not "sleep after work".
