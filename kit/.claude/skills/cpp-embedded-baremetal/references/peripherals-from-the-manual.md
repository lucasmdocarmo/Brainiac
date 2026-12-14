# Peripherals from the manual

How to write a driver from the vendor's documents rather than from an example found somewhere, a
worked STM32F405/407 example checked against ST's documents, and the points about DMA, caches, low
power and timers that decide whether a driver is correct and how much latency it adds. Checked on
2026-11-30 against ST's STM32F405xx/407xx datasheet DS8626 Rev 12 (March 2026), errata sheet ES0182
Rev 19 (July 2026), the CMSIS device header `stm32f407xx.h` (STMicroelectronics/cmsis-device-f4,
v2.6.12) and the STM32F4 HAL and LL driver sources (STMicroelectronics/stm32f4xx-hal-driver,
v1.8.6), plus Arm's Cortex-M4 generic user guide and CMSIS 6.4.0. The reference manual RM0090 itself
was not read: the file is larger than the 10 MB limit of the fetch tool available. Every address,
offset, bit position and encoding in the example comes from ST's header and drivers, which ST
generates from the same register descriptions; the order of operations follows the LL driver's
documented preconditions. Read the RM's chapters on RCC, GPIO and USART before changing the example.
The example was compiled and linked with ARM GCC 16.2.0 on Compiler Explorer; it was not run on
hardware.

## 1. The documents and what each one is for

| Document | What it gives the driver | In the example |
|---|---|---|
| **Datasheet** (per part number) | pin assignments and the alternate-function table, the memory map, maximum clock frequencies, electrical and timing limits, wake-up times | DS8626: HSI at reset, APB limits, PA2 = USART2_TX on AF7, flash aliased at 0 |
| **Reference manual** (per family) | every register: address offset, reset value, access type of each bit, the functional description and the initialisation sequences | RM0090 (not read here: see above) |
| **Programming manual or the core's generic user guide** | the processor: exceptions, NVIC, SysTick, MPU, FPU, barriers | Arm DUI 0553A |
| **Errata sheet** (per part and silicon revision) | what the silicon does differently from the manuals, with workarounds | ES0182 2.2.13 (clock-enable delay) |
| **Vendor header and SVD file** | the register map as code | `stm32f407xx.h` |

Reading order for a new peripheral: the memory map and bus (which bus clock gates it and limits it);
the clock tree (where the peripheral's clock comes from and what frequency it has after the code's
clock set-up); the GPIO chapter and the datasheet's alternate-function table for its pins; the
peripheral's functional description, then its registers; the interrupt and DMA request mapping; the
errata for that peripheral and the part's silicon revision.

For every register the driver touches, note the reset value (the starting point of any
read-modify-write), the access type of each field (read-only, write-only, read/write, cleared by
writing 1 or by reading), fields that may only be changed while the peripheral is disabled, and side
effects of reads (a data register read can clear a flag or pop a FIFO).

## 2. The order of initialisation

1. **The peripheral's clock**, and on the STM32F40x a barrier before the first access: "A delay may
   be observed between an RCC peripheral clock enable and the effective peripheral enabling"; the
   erratum gives three workarounds: a `DSB`, "n" NOPs (2 for AHB peripherals, 1 + the AHB/APB
   prescaler for APB ones), or a dummy read of the register just after enabling the clock (ES0182
   2.2.13). ST's HAL clock-enable macros use the read-back; the example uses the `DSB`.
2. **The pins**: mode, output type, speed, pull, alternate function.
3. **The peripheral, while disabled**: ST's LL drivers note that "some bits in USART configuration
   registers can only be written when the USART is disabled (USART_CR1_UE bit =0)".
4. **Enable** the peripheral.
5. **Interrupts and DMA last**: the peripheral's interrupt enables, the NVIC priority, then the NVIC
   enable. A handler that runs before the driver's state exists reads garbage.

## 3. Worked example: USART2 transmit on an STM32F405/407

At reset the part runs from its 16 MHz internal RC oscillator (HSI: "On reset the 16 MHz internal RC
oscillator is selected as the default CPU clock", DS8626 3.12); the low-speed APB domain (APB1,
where USART2 is) allows at most 42 MHz. Running AHB and APB1 undivided from HSI keeps the example
free of PLL and flash wait-state settings, which depend on voltage range and frequency and belong in
the RM's tables.

```cpp
// C++20
// STM32F405/407: send text on USART2 TX (pin PA2) at 115200 baud, 8N1, polling, running from
// the 16 MHz HSI oscillator the part selects at reset. Linked with startup.cpp and cortex-m4.ld.
// Addresses, offsets and bit positions: ST's stm32f407xx.h; PA2 = USART2_TX on AF7: DS8626;
// BRR formula: ST's LL driver (stm32f4xx_ll_usart.h); clock-enable delay: errata ES0182 2.2.13.
#include <cstddef>
#include <cstdint>

namespace mmio {

template <std::uintptr_t Address>
struct Register {
    static volatile std::uint32_t& word() {
        return *reinterpret_cast<volatile std::uint32_t*>(Address);
    }
    static std::uint32_t read() { return word(); }
    static void write(std::uint32_t value) { word() = value; }
    static void modify(std::uint32_t clear_mask, std::uint32_t set_bits) {
        word() = (word() & ~clear_mask) | set_bits;
    }
};

inline void data_synchronization_barrier() { asm volatile("dsb 0xF" ::: "memory"); }

}  // namespace mmio

namespace stm32f407 {

constexpr std::uintptr_t rcc = 0x4002'3800;
constexpr std::uintptr_t gpioa = 0x4002'0000;
constexpr std::uintptr_t usart2 = 0x4000'4400;

using RccCfgr = mmio::Register<rcc + 0x08>;
using RccAhb1enr = mmio::Register<rcc + 0x30>;
using RccApb1enr = mmio::Register<rcc + 0x40>;
using GpioaModer = mmio::Register<gpioa + 0x00>;
using GpioaAfrl = mmio::Register<gpioa + 0x20>;   // AFR[0]: pins 0..7, four bits each
using Usart2Sr = mmio::Register<usart2 + 0x00>;
using Usart2Dr = mmio::Register<usart2 + 0x04>;
using Usart2Brr = mmio::Register<usart2 + 0x08>;
using Usart2Cr1 = mmio::Register<usart2 + 0x0C>;
using Usart2Cr2 = mmio::Register<usart2 + 0x10>;

constexpr std::uint32_t cfgr_sw_mask = 0x3u << 0;         // system clock switch: 00 = HSI
constexpr std::uint32_t cfgr_hpre_mask = 0xFu << 4;       // AHB prescaler: 0 = not divided
constexpr std::uint32_t cfgr_ppre1_mask = 0x7u << 10;     // APB1 prescaler: 0 = not divided
constexpr std::uint32_t ahb1enr_gpioaen = 1u << 0;
constexpr std::uint32_t apb1enr_usart2en = 1u << 17;
constexpr std::uint32_t sr_txe = 1u << 7;                 // transmit data register empty
constexpr std::uint32_t sr_tc = 1u << 6;                  // transmission complete
constexpr std::uint32_t cr1_ue = 1u << 13;
constexpr std::uint32_t cr1_te = 1u << 3;

constexpr std::uint32_t hsi_hz = 16'000'000;              // DS8626: selected at reset
constexpr std::uint32_t apb1_max_hz = 42'000'000;         // DS8626: low-speed APB domain

// BRR for 16x oversampling, as ST's LL macro computes it: mantissa and 4-bit fraction of
// pclk / (16 * baud), the fraction rounded to nearest.
constexpr std::uint32_t usart_brr(std::uint32_t pclk_hz, std::uint32_t baud) {
    const std::uint64_t div_x100 = std::uint64_t{pclk_hz} * 25 / (4 * std::uint64_t{baud});
    const std::uint64_t mantissa = div_x100 / 100;
    const std::uint64_t fraction = ((div_x100 - mantissa * 100) * 16 + 50) / 100;
    return static_cast<std::uint32_t>((mantissa << 4) + (fraction & 0xF0) + (fraction & 0x0F));
}
static_assert(usart_brr(16'000'000, 115'200) == 139);   // 16 MHz / 139 = 115108 baud, -0.08 %

}  // namespace stm32f407

namespace {

using namespace stm32f407;

void clocks_from_hsi() {
    // Run AHB and APB1 undivided from the 16 MHz HSI: 16 MHz is within the APB1 limit.
    static_assert(hsi_hz <= apb1_max_hz);
    RccCfgr::modify(cfgr_sw_mask | cfgr_hpre_mask | cfgr_ppre1_mask, 0);
}

void usart2_tx_init(std::uint32_t pclk1_hz, std::uint32_t baud) {
    // 1. Clocks for the GPIO port and the USART, then a DSB (one of the errata's workarounds)
    //    before the first access to a peripheral whose clock was just enabled.
    RccAhb1enr::modify(0, ahb1enr_gpioaen);
    RccApb1enr::modify(0, apb1enr_usart2en);
    mmio::data_synchronization_barrier();
    // 2. Pin PA2: alternate-function mode (MODER2 = 0b10), function 7 (AFRL bits 11:8).
    GpioaModer::modify(0x3u << 4, 0x2u << 4);
    GpioaAfrl::modify(0xFu << 8, 0x7u << 8);
    // 3. USART while disabled (UE = 0): frame format, baud rate, then enable with the
    //    transmitter on. CR1 = 0 and CR2 = 0 mean 8 data bits, no parity, 16x oversampling and
    //    1 stop bit (ST's LL encodes each of these settings as 0).
    Usart2Cr1::write(0);
    Usart2Cr2::write(0);
    Usart2Brr::write(usart_brr(pclk1_hz, baud));
    Usart2Cr1::write(cr1_ue | cr1_te);
}

void usart2_write(const char* text, std::size_t length) {
    for (std::size_t i = 0; i < length; ++i) {
        while ((Usart2Sr::read() & sr_txe) == 0) {
            // A busy wait: 87 us per character at 115200 baud. A real driver uses an
            // interrupt or DMA and lets the core do other work.
        }
        Usart2Dr::write(static_cast<std::uint8_t>(text[i]));
    }
    while ((Usart2Sr::read() & sr_tc) == 0) {
        // Wait until the last stop bit has left the pin before, say, disabling the USART.
    }
}

}  // namespace

[[noreturn]] void firmware_main() {
    clocks_from_hsi();
    usart2_tx_init(hsi_hz, 115'200);
    constexpr char greeting[] = "hello from USART2\r\n";
    for (;;) {
        usart2_write(greeting, sizeof greeting - 1);
    }
}
```

Linked with `startup.cpp` and `cortex-m4.ld` (`startup-and-linker-scripts.md`) and `-ffreestanding
-fno-exceptions -fno-rtti -nostartfiles -nostdlib` (ARM GCC 16.2, `-O2`, Cortex-M4 hard float): 564
bytes of flash including the vector table, no undefined symbols. `dsb 0xF` assembles to `dsb sy`.

Where each number comes from:

| Item | Value | Source |
|---|---|---|
| RCC, GPIOA, USART2 base addresses | `0x40023800`, `0x40020000`, `0x40004400` | `stm32f407xx.h`: `RCC_BASE`, `GPIOA_BASE`, `USART2_BASE` |
| register offsets | CFGR 0x08, AHB1ENR 0x30, APB1ENR 0x40; MODER 0x00, AFR[0] 0x20; SR 0x00, DR 0x04, BRR 0x08, CR1 0x0C, CR2 0x10 | the `RCC_TypeDef`, `GPIO_TypeDef`, `USART_TypeDef` layouts in `stm32f407xx.h` |
| bit positions | GPIOAEN 0, USART2EN 17, UE 13, TE 3, TXE 7, TC 6, MODER2 at bit 4, AFSEL2 at bit 8, SW 1:0, HPRE 7:4, PPRE1 12:10 | `*_Pos` definitions in `stm32f407xx.h` |
| encodings | MODER `0b10` = alternate function (`LL_GPIO_MODE_ALTERNATE`); HSI = SW `00`, "not divided" = 0 for HPRE and PPRE1; 8 data bits, no parity, 1 stop bit, 16x oversampling all encoded as 0 | `stm32f4xx_ll_gpio.h`, `stm32f407xx.h` (`RCC_CFGR_SW_HSI`, `RCC_CFGR_HPRE_DIV1`, `RCC_CFGR_PPRE1_DIV1`), `stm32f4xx_ll_usart.h` |
| PA2 = USART2_TX | alternate function 7 | DS8626 alternate-function table; `GPIO_AF7_USART2` in `stm32f4xx_hal_gpio_ex.h` |
| BRR | 139 for 115200 baud from 16 MHz | the `__LL_USART_DIV_SAMPLING16` macro, reproduced as a `constexpr` function and checked by `static_assert` |

The skill pack this skill was checked against computes BRR as `pclk / (16 * baud)`; that is the
divider USARTDIV, not the register value, which holds USARTDIV in fixed point with four fraction
bits (ST's macro: `(mantissa << 4) + fraction`). With 16x oversampling the register value is close
to `pclk / baud`.

**The hot-path cost of this driver.** Each character takes 87 µs at 115200 baud (10 bits per
character), and `usart2_write` spins for all of it. Nothing time-critical can call it. The
alternatives, from simplest: an interrupt on "transmit data register empty" that takes the next byte
from a queue (the queue in `registers-and-interrupts.md`, in the other direction); DMA from a
buffer, with an interrupt only at the end. On the receive side, an interrupt per byte at 115200 baud
is one interrupt every 87 µs, a load that DMA with a half-transfer interrupt removes.

## 4. Other peripherals: what to look up

- **GPIO**: mode, output type (push-pull or open drain), speed, pull-up or pull-down, alternate
  function; a set/reset register (`BSRR` on STM32) for changes that cannot race an interrupt
  handler. The reset state of debug pins (SWD) and boot pins is in the datasheet's pin table.
- **Timers and PWM**: the counter clock is the timer clock divided by `PSC + 1`, the period is `ARR
  + 1` counts, so the output frequency is `f_timer / ((PSC + 1) * (ARR + 1))` (ST's
  `__LL_TIM_CALC_PSC` and `__LL_TIM_CALC_ARR`). The timer clock is not always the bus clock: DS8626
  Table 52 gives `f_TIMxCLK = 84 MHz` for APB1 timers with APB1 at 42 MHz when the APB1 prescaler is
  not 1, and 42 MHz when it is 1. Compare and capture registers are often preloaded and take effect
  at the next update event; the RM says which.
- **SPI and I2C**: clock polarity and phase per the device on the other end; the I2C address is 7
  bits, shifted left with the read/write bit (check which form the device's datasheet prints); how
  to recover a bus a device holds low. A blocking transfer in a driver is as long as the bytes on
  the wire: make it interrupt- or DMA-driven where latency matters.
- **ADC and DAC**: the sampling time against the source impedance (datasheet), the reference
  voltage, calibration if the family has one (the STM32F4 ADC has no calibration bits in
  `stm32f407xx.h`; other STM32 families have them), triggering from a timer for constant sample
  spacing instead of from software.
- **DMA**: which stream and channel serve which request (RM mapping table), the transfer sizes on
  both sides, circular mode with half- and full-transfer interrupts for double buffering, and where
  the buffers may live (section 5).

## 5. DMA, memories and caches

- **Reachability**: not every RAM is on every bus master's path. DS8626's bus-matrix figure shows
  the STM32F40x CCM data RAM attached to the core only, so DMA buffers go in SRAM1 or SRAM2
  (`startup-and-linker-scripts.md`, the `.ccmram` section).
- **Ordering**: the CPU's writes to a transmit buffer must be complete before the write that starts
  the transfer. On a core without a data cache,
  `std::atomic_thread_fence(std::memory_order_release)` before the start write (it emits `dmb ish`),
  or a `DSB`, does that.
- **Caches (Cortex-M7)**: a DMA engine does not see the data cache. Before a transmit DMA, clean the
  buffer's lines (`SCB_CleanDCache_by_Addr`); after a receive DMA, invalidate them
  (`SCB_InvalidateDCache_by_Addr`). The Cortex-M7 "cache line size is fixed to 32 bytes" (CMSIS
  `armv7m_cachel1.h`), and both functions work on whole 32-byte lines from a "32 byte aligned
  address": a receive buffer that shares a line with other data loses that data's recent writes when
  the line is invalidated. Align DMA buffers to 32 bytes and round their size up to a multiple of
  32, or place them in a region the MPU marks non-cacheable.

## 6. Low power

- The Cortex-M sleep modes are "sleep" and "deep sleep", selected by `SLEEPDEEP` in the System
  Control Register; `WFI` sleeps until an interrupt, `WFE` until an event, and `SLEEPONEXIT` sleeps
  again as soon as the last handler returns (DUI 0553A 2.5). Put a `DSB` before `WFI` (Arm AN321)
  and use the masked-check pattern of `registers-and-interrupts.md` so that a wake-up is not lost.
- What deep sleep means is the vendor's: on the STM32F40x, `SLEEPDEEP` with the PWR `PDDS` bit clear
  enters Stop mode, with `PDDS` set Standby (ST's `HAL_PWR_EnterSTOPMode` clears `PDDS`,
  `HAL_PWR_EnterSTANDBYMode` sets it). DS8626 3.19: Stop keeps "the contents of SRAM and registers"
  with the PLL and the oscillators disabled; in Standby "the SRAM and register contents are lost
  except for registers in the backup domain and the backup SRAM", so the code after `WFI` never
  runs. The skill pack this skill was checked against sets `PDDS` in a function meant to enter Stop,
  which enters Standby.
- After Stop mode the clock configuration must be restored before peripherals that depend on it are
  used; the datasheet gives the wake-up times, which are part of the latency of the first interrupt
  after sleep.
- The STM32F40x has `DBG_SLEEP`, `DBG_STOP` and `DBG_STANDBY` bits in `DBGMCU_CR` (`stm32f407xx.h`)
  for debugging through low-power modes; what they keep running is in the RM. Measure current with
  the debug probe disconnected and those bits clear.

## 7. Vendor HALs

ST's STM32Cube packages contain "the STM32 HAL-LL drivers, an abstraction layer offering a set of
APIs ensuring maximized portability across the STM32 portfolio" (STM32CubeF4 README; the F4 HAL
driver repository is at release v1.8.6, BSD-3-Clause). The LL ("low layer") functions are inline
register accesses; the HAL functions add state, timeouts and callbacks. Using them is a trade: less
code to write and review, against code paths whose timing and interrupt use must be read before they
go on a hot path. Either way, the register-level knowledge above is what debugging needs.

## Sources

- ST: DS8626 Rev 12 (3.2, 3.7, 3.12, 3.13, 3.19, the memory map, Table 52, the alternate-function
  table); ES0182 Rev 19 (2.2.13); `stm32f407xx.h` (cmsis-device-f4 v2.6.12); `stm32f4xx_ll_usart.h`,
  `stm32f4xx_ll_usart.c`, `stm32f4xx_ll_gpio.h`, `stm32f4xx_ll_tim.h`, `stm32f4xx_hal_gpio_ex.h`,
  `stm32f4xx_hal_rcc.h`, `stm32f4xx_hal_pwr.c` (stm32f4xx-hal-driver v1.8.6); STM32CubeF4 README
  (v1.29.0).
- Arm: DUI 0553A (2.5); Application Note 321 (DAI 0321A); CMSIS 6.4.0 `armv7m_cachel1.h`.
- Compiler Explorer link of the example, ARM GCC 16.2.0, 2026-11-30.
