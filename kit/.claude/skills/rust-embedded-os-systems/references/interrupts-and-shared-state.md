# Registers, interrupts and shared state on a microcontroller

How to touch hardware registers within the language rules, how to share data between the
main loop and interrupt handlers without data races, what each mechanism costs in
interrupt latency, and how to measure cycles on the target. Checked on 2026-11-30 against
the `core::ptr::read_volatile`/`write_volatile` and `core::sync::atomic` documentation of
Rust 1.100.0, docs.rs for cortex-m 0.7.10 (`NVIC`, `DWT`, `interrupt`), critical-section
1.2.0, portable-atomic 1.15.0, svd2rust 0.37.1, rp2040-hal 0.12.0 and riscv 0.16.1, the
cortex-m sources (`peripheral/mod.rs`, `dwt.rs`, `dcb.rs`) for register addresses, the
Embedonomicon's DMA chapter and the RTIC 2 book.

The three examples are complete. Each was compiled with rustc 1.100.0 on Compiler
Explorer for bare-metal targets (`thumbv6m-none-eabi`, `thumbv7em-none-eabihf`,
`thumbv8m.main-none-eabihf` or `riscv32imc-unknown-none-elf`, as stated next to it); the two
that are portable were also run with their tests on the Rust Playground (stable 1.100.0,
edition 2024), under Clippy and under Miri. The Cortex-M assembly one cannot run there.
On 2026-12-07 all three were built again for the same targets, and the two portable ones
re-ran their tests on stable 1.100.1 and under Miri with Stacked and with Tree Borrows.

## 1. Memory-mapped registers and `volatile`

From the `read_volatile` documentation (Rust 1.100):

- A volatile access is an *externally observable event*: it is not elided and not
  reordered by the compiler "across other externally observable events".
- For memory **outside every Rust allocation** (device registers), "any address value is
  possible, including 0 and `usize::MAX`", the pointer's provenance "is irrelevant, and it
  can be created with `without_provenance`", and "the access is allowed to trap". Rust 1.90
  allowed volatile access to non-Rust memory including address 0, and Rust 1.100 allowed
  such accesses to trap (release notes).
- A volatile access **is not atomic** and "cannot be used for inter-thread
  synchronization". Interrupt handlers count as other threads for this purpose.
- A volatile load larger than the hardware's natural width is split "in some unspecified
  way". A 64-bit volatile read on a 32-bit core is two reads, and nothing makes the pair
  consistent.
- Compiler ordering is not hardware ordering. On cores with write buffers or caches, a
  barrier instruction may also be needed (`cortex_m::asm::dmb`, `dsb`, `isb`); the
  reference manual of the core says when.

The usual tool is a peripheral access crate (PAC) generated from the vendor's SVD file by
**svd2rust** (0.37.1). Its API, from the svd2rust documentation:

- `let p = pac::Peripherals::take()` returns the peripheral singletons once (`Option`; the
  generated crate's `critical-section` feature implements it); later calls give `None`.
- Per register: `.read().field().bits()`, `.write(|w| w.field().bits(..))` (fields not
  written take their reset value), `.modify(|r, w| ...)` (read, change, write back) and
  `.reset()`. Writing raw bits to a field whose values the SVD does not enumerate is `unsafe`
  because the value might be reserved.
- `--atomics` generates set, clear and toggle operations on single bits "without
  read-modify-write sequences", backed by `portable-atomic`; the flag does not work "for
  RISCV chips without the atomic extension".

**`modify` is two bus accesses.** If an interrupt handler writes the same register between
the read and the write, its change is lost. Give each register a single owner, use the
peripheral's separate set and clear registers where the reference manual provides them, or
do the read-modify-write with interrupts masked.

HAL crates turn the singletons into typed drivers (pins as types, peripherals moved into
drivers), so that the compiler rejects two owners of one peripheral.

## 2. A typed register and the cycle counter

Built for `thumbv7em-none-eabihf` and `thumbv8m.main-none-eabihf` (and as a host library
whose tests ran under Miri, against simulated registers in a local array). The addresses
are the ones the cortex-m crate uses: DCB at `0xE000_EDF0` (DEMCR is its fourth word),
DWT at `0xE000_1000`; `TRCENA` is DEMCR bit 24, `CYCCNTENA` is DWT_CTRL bit 0, `NOCYCCNT`
bit 25. The cortex-m crate compiles CYCCNT out for Armv6-M ("Cortex-M0(+) does not have
these parts"). In an application, `cortex_m::peripheral::DWT::cycle_count()` with
`DCB::enable_trace()` and `DWT::enable_cycle_counter()` do the same; this version shows
what is underneath.

```rust
//! Memory-mapped registers behind a small typed wrapper, used for the Cortex-M cycle
//! counter (DWT CYCCNT): how many core clock cycles a piece of code takes. Register
//! addresses and bits are those the cortex-m crate (0.7) uses. CYCCNT exists on
//! ARMv7-M and ARMv8-M Mainline cores, not on ARMv6-M (Cortex-M0/M0+). The library is
//! no_std; its tests run on the host against simulated registers.
#![cfg_attr(not(test), no_std)]

use core::hint::black_box;

/// One 32-bit register. Every `read` and `write` is exactly one volatile access.
pub struct Reg(*mut u32);

impl Reg {
    /// # Safety
    ///
    /// `ptr` must point to a 32-bit register (or, in tests, an aligned `u32`) that
    /// stays valid for reads and writes while this value exists, and nothing else may
    /// treat that location as ordinary memory.
    pub const unsafe fn from_ptr(ptr: *mut u32) -> Self {
        Self(ptr)
    }

    /// # Safety
    ///
    /// As for [`Reg::from_ptr`], for the fixed hardware address `addr`.
    pub const unsafe fn at(addr: usize) -> Self {
        // Provenance is irrelevant for memory outside every Rust allocation.
        Self(core::ptr::without_provenance_mut(addr))
    }

    pub fn read(&self) -> u32 {
        // SAFETY: valid, aligned register by the constructor's contract.
        unsafe { self.0.read_volatile() }
    }

    pub fn write(&self, value: u32) {
        // SAFETY: valid, aligned register by the constructor's contract.
        unsafe { self.0.write_volatile(value) }
    }

    /// Read, change, write back. Two accesses: an interrupt that writes the same
    /// register in between loses its change unless the caller prevents it.
    pub fn modify(&self, f: impl FnOnce(u32) -> u32) {
        self.write(f(self.read()));
    }
}

const DEMCR: usize = 0xE000_EDFC; // Debug Exception and Monitor Control
const DWT_CTRL: usize = 0xE000_1000;
const DWT_CYCCNT: usize = 0xE000_1004;
const TRCENA: u32 = 1 << 24; // DEMCR: enable the DWT and ITM blocks
const NOCYCCNT: u32 = 1 << 25; // DWT_CTRL: set when there is no cycle counter
const CYCCNTENA: u32 = 1; // DWT_CTRL: run the cycle counter

pub struct CycleCounter {
    cyccnt: Reg,
}

impl CycleCounter {
    /// Enables the counter on the running core.
    ///
    /// # Safety
    ///
    /// Only on a Cortex-M core with a DWT, from one owner (no other code may write
    /// DEMCR or DWT_CTRL), with interrupts that touch them not yet enabled.
    pub unsafe fn take() -> Option<Self> {
        // SAFETY: fixed System Control Space addresses, by this function's contract.
        unsafe { Self::enable(Reg::at(DEMCR), Reg::at(DWT_CTRL), Reg::at(DWT_CYCCNT)) }
    }

    /// # Safety
    ///
    /// The three registers are DEMCR, DWT_CTRL and DWT_CYCCNT (or simulations of them)
    /// and this is their only owner.
    pub unsafe fn enable(demcr: Reg, ctrl: Reg, cyccnt: Reg) -> Option<Self> {
        demcr.modify(|v| v | TRCENA);
        if ctrl.read() & NOCYCCNT != 0 {
            return None;
        }
        cyccnt.write(0);
        ctrl.modify(|v| v | CYCCNTENA);
        Some(Self { cyccnt })
    }

    pub fn now(&self) -> u32 {
        self.cyccnt.read()
    }

    /// Runs `f` and returns its result with the cycles it took. The counter wraps
    /// every 2^32 cycles; wrapping subtraction is exact for shorter runs.
    pub fn measure<R>(&self, f: impl FnOnce() -> R) -> (R, u32) {
        let start = self.now();
        let result = black_box(f());
        let cycles = self.now().wrapping_sub(start);
        (result, cycles)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enables_and_measures_across_wraparound() {
        let mut regs = [0u32; 3]; // DEMCR, DWT_CTRL, DWT_CYCCNT
        let base = regs.as_mut_ptr();
        // SAFETY: the three locations are valid, aligned and outlive the counter.
        let counter = unsafe {
            CycleCounter::enable(
                Reg::from_ptr(base),
                Reg::from_ptr(base.add(1)),
                Reg::from_ptr(base.add(2)),
            )
        }
        .expect("simulated DWT has a cycle counter");
        // SAFETY: test-only pokes at the simulated registers.
        unsafe {
            assert_eq!(base.read() & TRCENA, TRCENA);
            assert_eq!(base.add(1).read() & CYCCNTENA, CYCCNTENA);
            base.add(2).write(u32::MAX - 15);
        }
        // The "work" advances the simulated counter by 0x30 cycles, across the wrap.
        // SAFETY: as above.
        let ((), cycles) = counter.measure(|| unsafe { base.add(2).write(0x20) });
        assert_eq!(cycles, 0x30);
    }

    #[test]
    fn reports_missing_counter() {
        let mut regs = [0, NOCYCCNT, 0];
        let base = regs.as_mut_ptr();
        // SAFETY: as in the test above.
        let counter = unsafe {
            CycleCounter::enable(
                Reg::from_ptr(base),
                Reg::from_ptr(base.add(1)),
                Reg::from_ptr(base.add(2)),
            )
        };
        assert!(counter.is_none());
    }
}
```

On a Cortex-M4, `measure` around a byte loop compiles to one `ldr` of CYCCNT before the loop
and one after it, as volatile accesses must. The compiler may still move pure computation
across them; keep the measured work behind `black_box` and read the disassembly. Measuring
the empty closure gives the overhead to subtract.

## 3. Interrupts and priorities

- On Cortex-M the NVIC decides which pending interrupt runs; a higher-urgency interrupt
  preempts a lower one. The cortex-m documentation: NVIC priority is stored in the high bits
  of a byte ("values like 1 and 2 map to the same priority") and "a lower value (e.g. 16)
  has higher priority (urgency) than a larger value (e.g. 32)". RTIC numbers priorities the
  other way round (a larger number is more urgent) and does the mapping.
- `NVIC::unmask` and `NVIC::set_priority` are `unsafe` in cortex-m 0.7: unmasking "can
  break mask-based critical sections", and changing a priority "can break priority-based
  critical sections".
- RTIC states the model plainly: hardware tasks (interrupt handlers) "are assumed to
  run-to-completion", and "a task with priority 2 will preempt a task with priority 1".
  Whatever a handler does, every task of its priority or lower waits for it. Keep it short:
  acknowledge, move data into a buffer, signal, return.

## 4. Sharing data between the main loop and interrupt handlers

| Data | Mechanism | Works on Armv6-M / RV32 without A | Cost |
|---|---|---|---|
| One word, one writer (a flag, the latest sample) | `AtomicU32`/`AtomicBool` `load` and `store` | yes | a load or store, plus barriers for `Acquire`/`Release` |
| A stream of values from one producer to one consumer | the ring of section 5 (load/store only) | yes | no masking at all; wait-free on both sides |
| A counter several contexts increment | `fetch_add` | no: use `portable-atomic` (below) | an atomic instruction where it exists, a critical section where it does not |
| Anything larger than a word, or several fields that must change together | a critical section: `critical_section::with` and `critical_section::Mutex<RefCell<T>>` | yes | every interrupt (or every one up to a ceiling) waits for the longest section |
| Resources in an RTIC application | `#[shared]` resources with `lock`, `#[local]` resources | yes (by source masking) | raises the priority ceiling only as far as needed (section 6 of `hal-rtic-embassy.md`) |

The rule behind the table: **the longest critical section anywhere in the program is added
to the worst-case latency of every interrupt it masks.** A single-core critical section is
not free just because it is short in the source; a `RefCell::borrow_mut` that panics inside
one, or a log call, makes it long.

### critical-section (1.2.0)

One API, one implementation per binary, chosen by the binary: `cortex-m`'s
`critical-section-single-core` feature and `riscv`'s `critical-section-single-hart`
disable interrupts on the one core; multicore chips need an implementation that also takes
a hardware spinlock, such as `rp2040-hal`'s `critical-section-impl` ("safe for multicore
use"); an RTOS supplies its scheduler lock; `std` tests use the `std` feature (in
dev-dependencies only). A library depends on `critical-section` and never enables an
implementation itself (its documentation). `cortex_m::interrupt::Mutex` is "only safe on
single-core systems".

What a single-core implementation does, written out for Cortex-M (built for
`thumbv6m-none-eabi` and `thumbv7em-none-eabihf`; it cannot run on the Playground). The
generated code is `mrs r0, primask`, `cpsid i`, the body, then `cpsie i` only if PRIMASK was
clear on entry: two instructions in, two out. Use the crate in real code.

```rust
//! What a single-core critical section is on Cortex-M: save PRIMASK, mask interrupts,
//! run the closure, unmask only if they were unmasked before. This is the mechanism
//! behind the critical-section crate's single-core implementations; use the crate in
//! real code. Builds for thumbv6m-none-eabi and thumbv7em-none-eabihf.
#![no_std]

use core::arch::asm;
use core::cell::RefCell;
use core::sync::atomic::{Ordering, compiler_fence};

/// Proof that interrupts are masked on this (only) core. Not constructible outside.
pub struct CriticalSection(());

/// Runs `f` with interrupts masked. Nested calls are fine: the inner one sees
/// PRIMASK already set and leaves it set.
#[inline]
pub fn irq_free<R>(f: impl FnOnce(&CriticalSection) -> R) -> R {
    let primask: u32;
    // SAFETY: reading PRIMASK and masking interrupts have no memory-safety effects;
    // no `nomem` option, so the compiler treats each asm block as touching memory and
    // keeps accesses to shared data inside.
    unsafe {
        asm!("mrs {}, PRIMASK", out(reg) primask, options(nostack, preserves_flags));
        asm!("cpsid i", options(nostack, preserves_flags));
    }
    compiler_fence(Ordering::SeqCst);
    let result = f(&CriticalSection(()));
    compiler_fence(Ordering::SeqCst);
    if primask & 1 == 0 {
        // SAFETY: interrupts were enabled on entry, so enabling them restores the state.
        unsafe { asm!("cpsie i", options(nostack, preserves_flags)) };
    }
    result
}

/// Data shared between thread mode and interrupt handlers on a single-core MCU.
pub struct IrqMutex<T>(RefCell<T>);

// SAFETY: the value is reached only through `borrow`, which needs a CriticalSection;
// on a single core, masked interrupts mean no other context runs meanwhile.
unsafe impl<T: Send> Sync for IrqMutex<T> {}

impl<T> IrqMutex<T> {
    pub const fn new(value: T) -> Self {
        Self(RefCell::new(value))
    }

    pub fn borrow<'cs>(&'cs self, _cs: &'cs CriticalSection) -> &'cs RefCell<T> {
        &self.0
    }
}

static TICKS: IrqMutex<u64> = IrqMutex::new(0);

/// Called from a timer interrupt handler (a #[interrupt] function in a real program).
#[unsafe(no_mangle)]
pub extern "C" fn on_timer_tick() {
    irq_free(|cs| *TICKS.borrow(cs).borrow_mut() += 1);
}

/// Called from the main loop: a 64-bit value cannot be read in one access on a
/// 32-bit core, so it is read with interrupts masked.
#[unsafe(no_mangle)]
pub extern "C" fn ticks() -> u64 {
    irq_free(|cs| *TICKS.borrow(cs).borrow())
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop();
    }
}
```

### portable-atomic (1.15.0)

Provides `fetch_add`, `swap`, `compare_exchange` and the rest "for targets where atomic CAS
is not available in the standard library (thumbv6m, pre-v6 Arm, RISC-V without
A-extension, MSP430, AVR, Xtensa, etc.)", in one of two ways the binary chooses:

- `unsafe-assume-single-core` (feature) or `--cfg portable_atomic_unsafe_assume_single_core`:
  masks interrupts around the operation; the documentation prefers it when the critical
  section would only disable interrupts anyway, because some operations then need no
  masking. It warns that enabling it "for multi-core systems is always unsound", and that
  it needs the privileged instructions that mask interrupts.
- `critical-section` feature: every operation goes through the critical-section crate;
  needed on multicore chips or unprivileged code.

`require-cas` turns a missing implementation into a build error with an explanation. A
library should not enable the `critical-section` feature itself.

## 5. A ring from an interrupt handler to the main loop

Single producer, single consumer, only atomic loads and stores: no masking, no
compare-and-swap. Built for `thumbv6m-none-eabi`, `thumbv7em-none-eabihf` and
`riscv32imc-unknown-none-elf` at `opt-level=s`; its tests (including two threads moving
200 000 values in order) passed on the Playground, under Clippy and under Miri. Compared
with the lock-free skill's SPSC queue (`.claude/skills/rust-lock-free-concurrency/references/queues.md`),
it drops what a microcontroller does not need (index caching for cross-core cache traffic,
cache-line padding) and keeps what it does: a `const fn new` so the ring can be a
`static`, and a power-of-two capacity so the index is masked, never divided.

```rust
//! A single-producer, single-consumer ring for handing values from an interrupt
//! handler to the main loop (or between two threads). It needs only atomic loads and
//! stores, never compare-and-swap, so it also builds for targets without CAS such as
//! thumbv6m-none-eabi (Cortex-M0/M0+) and riscv32imc-unknown-none-elf. The library is
//! no_std; its tests run on the host with std.
#![cfg_attr(not(test), no_std)]

use core::cell::UnsafeCell;
use core::mem::MaybeUninit;
use core::sync::atomic::{AtomicUsize, Ordering};

/// Capacity `N` must be a power of two: the index is masked, never divided, because
/// ARMv6-M has no divide instruction and `%` would become a library call.
pub struct Ring<T, const N: usize> {
    slots: [UnsafeCell<MaybeUninit<T>>; N],
    /// Count of values taken; written only by the consumer.
    head: AtomicUsize,
    /// Count of values stored; written only by the producer.
    tail: AtomicUsize,
}

// SAFETY: the producer and consumer handles each touch disjoint slots, and a slot
// changes hands only through the release store / acquire load of `tail` or `head`.
unsafe impl<T: Send, const N: usize> Sync for Ring<T, N> {}

impl<T, const N: usize> Ring<T, N> {
    /// A `const fn`, so that a ring can live in a `static` with no start-up code.
    pub const fn new() -> Self {
        const { assert!(N.is_power_of_two(), "capacity must be a power of two") };
        Self {
            slots: [const { UnsafeCell::new(MaybeUninit::uninit()) }; N],
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
        }
    }

    /// Splits the ring into its two ends. The borrow makes it impossible to have two
    /// producers or two consumers. To move an end into an interrupt handler the ring
    /// must be `'static` (a `StaticCell`, an RTIC local resource, or similar).
    pub fn split(&mut self) -> (Producer<'_, T, N>, Consumer<'_, T, N>) {
        (Producer { ring: self }, Consumer { ring: self })
    }
}

impl<T, const N: usize> Default for Ring<T, N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T, const N: usize> Drop for Ring<T, N> {
    fn drop(&mut self) {
        let (mut index, tail) = (*self.head.get_mut(), *self.tail.get_mut());
        // The counters wrap around, so walk with wrapping steps, not a range.
        while index != tail {
            // SAFETY: slots from head up to tail hold initialised values that no one
            // else can reach any more (`&mut self`).
            unsafe { self.slots[index & (N - 1)].get_mut().assume_init_drop() };
            index = index.wrapping_add(1);
        }
    }
}

pub struct Producer<'a, T, const N: usize> {
    ring: &'a Ring<T, N>,
}

impl<T, const N: usize> Producer<'_, T, N> {
    /// Stores `value`, or gives it back when the ring is full. Wait-free.
    pub fn push(&mut self, value: T) -> Result<(), T> {
        let tail = self.ring.tail.load(Ordering::Relaxed);
        let head = self.ring.head.load(Ordering::Acquire);
        if tail.wrapping_sub(head) == N {
            return Err(value);
        }
        // SAFETY: the slot is outside head..tail, so the consumer does not read it,
        // and only this (unique) producer writes slots.
        unsafe { (*self.ring.slots[tail & (N - 1)].get()).write(value) };
        self.ring
            .tail
            .store(tail.wrapping_add(1), Ordering::Release);
        Ok(())
    }
}

pub struct Consumer<'a, T, const N: usize> {
    ring: &'a Ring<T, N>,
}

impl<T, const N: usize> Consumer<'_, T, N> {
    /// Takes the oldest value, if any. Wait-free.
    pub fn pop(&mut self) -> Option<T> {
        let head = self.ring.head.load(Ordering::Relaxed);
        let tail = self.ring.tail.load(Ordering::Acquire);
        if head == tail {
            return None;
        }
        // SAFETY: the acquire load of `tail` makes the producer's write of this slot
        // visible, and the producer does not touch it again until `head` moves past.
        let value = unsafe { (*self.ring.slots[head & (N - 1)].get()).assume_init_read() };
        self.ring
            .head
            .store(head.wrapping_add(1), Ordering::Release);
        Some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_and_empty() {
        let mut ring = Ring::<u32, 4>::new();
        let (mut tx, mut rx) = ring.split();
        assert_eq!(rx.pop(), None);
        for v in 0..4 {
            assert_eq!(tx.push(v), Ok(()));
        }
        assert_eq!(tx.push(9), Err(9));
        assert_eq!(rx.pop(), Some(0));
        assert_eq!(tx.push(4), Ok(()));
        assert_eq!(
            (1..=4).map(|_| rx.pop()).collect::<Vec<_>>(),
            [1, 2, 3, 4].map(Some)
        );
    }

    #[test]
    fn drops_what_is_left() {
        let mut ring = Ring::<String, 2>::new();
        let (mut tx, _rx) = ring.split();
        tx.push("left behind".to_owned()).unwrap();
    }

    #[test]
    fn two_threads_keep_order() {
        let count: u32 = if cfg!(miri) { 200 } else { 200_000 };
        let mut ring = Ring::<u32, 8>::new();
        let (mut tx, mut rx) = ring.split();
        std::thread::scope(|s| {
            s.spawn(move || {
                for v in 0..count {
                    let mut item = v;
                    while let Err(back) = tx.push(item) {
                        item = back;
                        std::hint::spin_loop();
                    }
                }
            });
            let mut expected = 0;
            while expected < count {
                if let Some(v) = rx.pop() {
                    assert_eq!(v, expected);
                    expected += 1;
                }
            }
        });
    }
}
```

What the compiler made of `pop` (rustc 1.100.0, `opt-level=s`): on `thumbv6m-none-eabi` and
`thumbv7em-none-eabihf`, two `ldr`, a `dmb sy` for the `Acquire` load, the slot load, a
`dmb sy` for the `Release` store, one `str`; on `riscv32imc` the barriers are `fence r, rw`
and `fence rw, w`. heapless 0.9.4's `spsc::Queue` is the maintained crate version of the
same idea; its module "requires atomic load and store instructions" and falls back to
portable-atomic where they are missing.

To hand one end to an interrupt handler, the ring must be `'static`: a `StaticCell`, an
RTIC `#[local]` resource (`local = [ring: Ring<u32, 64> = Ring::new()]`), or a
framework's equivalent. Split it during initialisation, before the interrupt is unmasked.

## 6. DMA

A DMA transfer is a writer the compiler cannot see. From the Embedonomicon's DMA chapter:

- The buffer must outlive the transfer: take it as `&'static mut [u8]` (or owned, by value)
  and keep it inside the transfer object until completion. A borrowed buffer is not enough,
  because `mem::forget` on the transfer object is safe and would leave the DMA writing into
  memory the program has reused.
- `compiler_fence(Ordering::Release)` before the volatile write that starts the transfer,
  and `compiler_fence(Ordering::Acquire)` after the volatile read that sees it finished, so
  that the compiler does not move buffer accesses across them.
- "In the case of Cortex-M7 cores you'll need memory barriers (DMB/DSB) if you are using the
  data cache (DCache), unless you manually invalidate the buffer used by the DMA."

HALs encode these rules in their transfer types; check that the one you use takes the
buffer by value or `'static`.

## 7. Measuring time on the target

| What | How |
|---|---|
| Cycles of a function or handler body (Cortex-M3, M4, M7, M33 and up) | DWT CYCCNT (section 2). Report the distribution over many runs, and the maximum |
| Cycles on RISC-V | the `mcycle` CSR: `riscv::register::mcycle::read()` or `read64()` (riscv 0.16.1, machine mode) |
| Interrupt latency, end to end | set a GPIO at the first instruction of the handler, compare with the triggering signal on a logic analyser or oscilloscope |
| Jitter of a periodic task | the same GPIO method, or CYCCNT at each activation with the expected period subtracted |
| Worst-case stack | cortex-m-rt's `paint-stack` and a debugger read of the painted region (`no-std-and-startup.md`) |

Cycle counts on the target are what matter; QEMU's timing comes from the host or from an
instruction count (`embedded-tooling.md` section 4), never from the target's pipeline.
Measure with the production clock tree, flash wait states and optimisation level, and with
the other interrupts running.

## 8. Review checklist

- Every register has one owner; every `modify` on a register an interrupt also writes is
  inside a critical section or replaced by set/clear registers.
- No `static mut` reached through references; shared data is an atomic, a critical-section
  mutex, a ring, or a framework resource.
- No `fetch_add`/CAS in code that must build for Armv6-M or RV32IMC without portable-atomic.
- Every critical section is short and bounded; nothing in it can panic, log or wait.
- DMA buffers are `'static` or owned by the transfer; fences around start and completion;
  cache maintenance on cores with a data cache.
- Interrupt handlers acknowledge the source, move data, signal and return.
- Cycle counts for each handler, measured on the target, are recorded with the build.
