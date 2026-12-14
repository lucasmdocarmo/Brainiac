# RTOS and hard real-time reasoning

When a microcontroller needs an RTOS, how FreeRTOS and Zephyr work in the parts that decide latency,
how to use them from C++ without a heap, ESP-IDF and Pigweed in outline, and how to show that
deadlines are met rather than hope so. Checked on 2026-11-30 against the FreeRTOS-Kernel V11.3.3
sources (headers, `tasks.c`, the heap implementations, the GCC Cortex-M4F port, the template
`FreeRTOSConfig.h` and `History.txt`), the Zephyr 4.5.0 documentation and Kconfig files, the ESP-IDF
v6.1.1 documentation, Pigweed's repository, and three papers: Liu and Layland (1973), Joseph and
Pandya (1986), Audsley, Burns, Richardson, Tindell and Wellings (1993). The FreeRTOS example was
compiled against the real V11.3.3 headers with ARM GCC 16.2.0 on Compiler Explorer (the kernel's
`.c` files were not compiled or linked); the response-time program was compiled and run on GCC 16.2,
Clang 23.1 and MSVC 19.51 and compiled for Cortex-M4.

## 1. Superloop, interrupts, or an RTOS

- **A main loop plus interrupt handlers** is enough when every activity is either short and
  triggered by an interrupt, or can wait for one pass of the loop. Its worst-case response is the
  longest pass of the loop plus the handlers that pre-empt it: easy to measure, easy to break by
  adding one slow step.
- **An RTOS** gives pre-emption between activities with different deadlines: a long computation at
  low priority no longer delays a short urgent one. It costs RAM for each task's stack, a tick
  interrupt (unless tickless), context switches, and a scheduler whose critical sections mask
  interrupts up to a priority.
- **The analysis is the same either way**: every activity's worst-case execution time and its period
  or minimum inter-arrival time, the priorities, the blocking, and the response-time check of
  section 6.

## 2. FreeRTOS V11.3.3

FreeRTOS-Kernel V11.3.3 (released 2026-10-30, MIT licence) on the GCC Cortex-M4F port.

**Scheduling.** Fixed-priority pre-emptive when `configUSE_PREEMPTION` is 1. Task priorities run
from 0 to `configMAX_PRIORITIES - 1` and "zero is the lowest priority" (template
`FreeRTOSConfig.h`): the opposite direction to Cortex-M interrupt priorities, where a lower number
is more urgent. With `configUSE_TIME_SLICING` 1 the scheduler switches "between Ready state tasks of
equal priority on every tick interrupt". `configTICK_RATE_HZ` sets the tick; with
`configUSE_TICKLESS_IDLE` 1 the tick stops while the system is idle ("Not all FreeRTOS ports support
tickless mode"). V11.0.0 (December 2023) was the first release with symmetric multiprocessing in the
mainline kernel.

**Time.** `vTaskDelay(n)` unblocks n ticks after the call, so it "does not ... provide a good method
of controlling the frequency of a periodic task"; `xTaskDelayUntil` "specifies the absolute (exact)
time at which it wishes to unblock" and is the call for periodic tasks. Every tick-based wait has a
resolution of one tick period: a task that must run at an exact instant is better woken by a
hardware timer interrupt that notifies it.

**Communication.** "Items are queued by copy, not by reference" (`queue.h`). Direct-to-task
notifications are, in the kernel's words, "light weight and faster" replacements for binary and
counting semaphores; since V10.4.0 each task has an array of them (the `...Indexed` functions). From
an interrupt handler use only the `...FromISR` functions, passing a `BaseType_t` that the call sets
when a higher-priority task was woken, then `portYIELD_FROM_ISR` with it.

**Mutexes and priority inversion.** Binary and counting semaphores do "not use a priority
inheritance mechanism"; `xSemaphoreCreateMutex()` does: a low-priority task holding a mutex that a
higher-priority task waits for is raised to the waiter's priority until it gives the mutex back.
"Mutex type semaphores cannot be used from within interrupt service routines."

**Interrupt priorities on Cortex-M** (the port's `vPortValidateInterruptPriority`, which
`configASSERT` turns on):

- `configMAX_SYSCALL_INTERRUPT_PRIORITY` "sets the interrupt priority above which FreeRTOS API calls
  must not be made. Interrupts above this priority are never disabled, so never delayed by RTOS
  activity."
- A handler that calls a `FromISR` function must have a priority "equal to or numerically *higher*
  than" that value. Handlers "must not be left at their default priority of zero as that is the
  highest possible priority ... and therefore also guaranteed to be invalid".
- "All bits must be defined to be pre-emption priority bits" (no sub-priority bits): with CMSIS,
  `NVIC_SetPriorityGrouping(0)` before the scheduler starts.
- The port makes PendSV and SysTick the lowest-priority exceptions and enables lazy saving of the
  FPU registers.

The latency consequence: interrupts above `configMAX_SYSCALL_INTERRUPT_PRIORITY` see no added
latency from the kernel and cannot use it; those at or below it are delayed by every kernel critical
section. Put the most latency-critical handlers above it and hand their results to tasks through
memory the handler owns (`registers-and-interrupts.md`, section 6).

**Memory without a heap.** With `configSUPPORT_STATIC_ALLOCATION` 1 the `...Static` functions take
memory from the application; with `configSUPPORT_DYNAMIC_ALLOCATION` 0 (it defaults to 1) the heap
functions are not built at all, and the application must supply the idle task's memory through
`vApplicationGetIdleTaskMemory` (and the timer task's, when timers are used). Stack depths are "the
number of variables the stack can hold - not the number of bytes".

```cpp
// C++20
// FreeRTOS from C++ with no heap: a task and a queue in statically allocated memory, fed by an
// interrupt handler. Compiled against the FreeRTOS-Kernel V11.3.3 headers (GCC Cortex-M4F port)
// with configSUPPORT_STATIC_ALLOCATION 1 and configSUPPORT_DYNAMIC_ALLOCATION 0.
#include <array>
#include <cstdint>

#include "FreeRTOS.h"
#include "queue.h"
#include "task.h"

namespace {

struct Sample {
    TickType_t timestamp;
    std::uint16_t value;
};

constexpr UBaseType_t sample_queue_length = 16;
StaticQueue_t sample_queue_control;
std::array<std::uint8_t, sample_queue_length * sizeof(Sample)> sample_queue_storage;
QueueHandle_t sample_queue = nullptr;

constexpr configSTACK_DEPTH_TYPE consumer_stack_words = 256;   // StackType_t units, not bytes
StaticTask_t consumer_control;
std::array<StackType_t, consumer_stack_words> consumer_stack;

StaticTask_t idle_control;
std::array<StackType_t, configMINIMAL_STACK_SIZE> idle_stack;

volatile std::uint32_t adc_data_register;   // stands in for the ADC's data register
std::uint32_t dropped_samples = 0;          // written only by the interrupt handler
std::uint32_t processed_samples = 0;

void consumer_task(void* /*parameters*/) {
    for (;;) {
        Sample sample;
        // Blocks without using the CPU until a sample arrives.
        if (xQueueReceive(sample_queue, &sample, portMAX_DELAY) == pdPASS) {
            processed_samples = processed_samples + 1;
        }
    }
}

}  // namespace

// Required with configSUPPORT_STATIC_ALLOCATION 1: the idle task's memory.
extern "C" void vApplicationGetIdleTaskMemory(StaticTask_t** task_control,
                                              StackType_t** stack,
                                              configSTACK_DEPTH_TYPE* stack_words) {
    *task_control = &idle_control;
    *stack = idle_stack.data();
    *stack_words = static_cast<configSTACK_DEPTH_TYPE>(idle_stack.size());
}

// Required with configCHECK_FOR_STACK_OVERFLOW > 0.
extern "C" void vApplicationStackOverflowHook(TaskHandle_t /*task*/, char* /*task_name*/) {
    taskDISABLE_INTERRUPTS();
    for (;;) {
    }
}

// The handler's NVIC priority must be numerically at or above configMAX_SYSCALL_INTERRUPT_PRIORITY
// (logically at or below it) for a FromISR call to be allowed.
extern "C" void ADC_IRQHandler() {
    BaseType_t higher_priority_task_woken = pdFALSE;
    const Sample sample{xTaskGetTickCountFromISR(), static_cast<std::uint16_t>(adc_data_register)};
    if (xQueueSendFromISR(sample_queue, &sample, &higher_priority_task_woken) != pdPASS) {
        dropped_samples = dropped_samples + 1;   // the queue was full: never block in a handler
    }
    portYIELD_FROM_ISR(higher_priority_task_woken);   // switch on exit if a higher task woke
}

[[noreturn]] void firmware_main() {
    sample_queue = xQueueCreateStatic(sample_queue_length, sizeof(Sample),
                                      sample_queue_storage.data(), &sample_queue_control);
    const TaskHandle_t consumer = xTaskCreateStatic(consumer_task, "consumer", consumer_stack_words,
                                                    nullptr, tskIDLE_PRIORITY + 2,
                                                    consumer_stack.data(), &consumer_control);
    if (sample_queue != nullptr && consumer != nullptr) {   // both return NULL on bad arguments
        vTaskStartScheduler();   // does not return once the scheduler runs
    }
    taskDISABLE_INTERRUPTS();   // start-up failed, or the scheduler could not start: stop here
    for (;;) {
    }
}
```

Compiled with ARM GCC 16.2 (`-std=c++20 -O2 -Wall -Wextra -Wpedantic -Werror -mcpu=cortex-m4 -mthumb
-mfloat-abi=hard -mfpu=fpv4-sp-d16 -fno-exceptions -fno-rtti`) against the V11.3.3 headers, the
Cortex-M4F `portmacro.h` and a configuration with static allocation only, 16 MHz, a 1 kHz tick,
eight priorities, 4 priority bits, `configKERNEL_INTERRUPT_PRIORITY` at the lowest priority and
`configMAX_SYSCALL_INTERRUPT_PRIORITY` at 5 (shifted into the top bits), stack overflow checking
method 2. The only undefined symbols are kernel functions (`xTaskCreateStatic`,
`xQueueGenericCreateStatic`, `xQueueGenericSendFromISR`, `xQueueReceive`,
`xTaskGetTickCountFromISR`, `vTaskStartScheduler`). `portYIELD_FROM_ISR` compiled to a store of
`0x10000000` to `0xE000ED04` (pending PendSV in the Interrupt Control and State Register) followed
by `dsb` and `isb`.

**Heap schemes**, from the header comments of `portable/MemMang/heap_*.c`:

| File | Frees | What its comment says |
|---|---|---|
| `heap_1.c` | no | "does NOT allow allocated memory to be freed again" |
| `heap_2.c` | yes | frees blocks "but does not combine adjacent free blocks into a single larger block (and so will fragment memory)"; free list ordered by block size |
| `heap_3.c` | yes | "relies on the compilers own malloc() and free() implementations", made safe against other tasks by suspending the scheduler around them |
| `heap_4.c` | yes | "combines (coalescences) adjacent memory blocks as they are freed" |
| `heap_5.c` | yes | as `heap_4`, "across multiple non-contiguous blocks"; `vPortDefineHeapRegions()` "must be called before pvPortMalloc()", with an array of `HeapRegion_t` (declared in `portable.h`) that "must appear in address order from low address to high address" and ends with `{ NULL, 0 }` |

None has a time bound that does not depend on the heap's history except `heap_1`. For deterministic
firmware: allocate everything at start-up (`heap_1`, or static allocation only), never in the steady
state.

**Stack overflow checking** (`configCHECK_FOR_STACK_OVERFLOW`, checked "at the time of a context
switch"): 1 checks the stack pointer, "fast but somewhat ineffective"; 2 checks a pattern at the end
of the stack, "slower, but will catch most (but not all) stack overflows". Neither stops an overflow
from corrupting memory before the check; an MPU guard region does. `uxTaskGetStackHighWaterMark`
reports the smallest free space seen, in stack words.

Errors in the skill pack this skill was checked against: it presents indexed task notifications as a
V11 addition (V10.4.0, September 2020, per `History.txt`); it calls `xTaskCreateSecure`, which does
not exist in V11.3.3 (on Armv8-M ports, a task that calls secure functions calls
`portALLOCATE_SECURE_CONTEXT()`); it includes a `heap_5.h`, which does not exist; and its `heap_5`
example lists the regions from high address to low, which the implementation forbids.

## 3. Zephyr 4.5.0

Zephyr is configured at build time by **Kconfig** (feature options, `prj.conf` fragments) and
**devicetree** (the hardware: nodes for peripherals and their properties, overlays per board), and
managed with **west**: `west build -b <board>` (with `-p` for a pristine build, and CMake options
after `--`), `west flash`, `west debug`, `west debugserver` (Zephyr documentation, "Building,
Flashing and Debugging"). The `native_sim` board compiles the application "together with the Zephyr
kernel, and libraries, creating a normal Linux executable": the cheapest place to run its tests.

C++ in Zephyr 4.5.0 (documentation "C++ Language Support" and `lib/cpp/Kconfig` at v4.5.0):

| Option | Meaning |
|---|---|
| `CONFIG_CPP` | C++ support; `.cpp` and `.cxx` files are compiled as C++ |
| `CONFIG_STD_CPP98` ... `CONFIG_STD_CPP26` | the language standard; the default is `STD_CPP11` |
| `CONFIG_MINIMAL_LIBCPP`, `CONFIG_GLIBCXX_LIBCPP`, `CONFIG_LIBCXX_LIBCPP`, `CONFIG_ARCMWDT_LIBCPP`, `CONFIG_EXTERNAL_LIBCPP` | the C++ library: Zephyr's minimal one ("does not implement any STL classes or functions") or the toolchain's |
| `CONFIG_REQUIRES_FULL_LIBCPP` | set by subsystems that need a full library |
| `CONFIG_CPP_EXCEPTIONS`, `CONFIG_CPP_RTTI` | exceptions and RTTI: boolean options without a default, so off unless selected; not available with the minimal library, and exceptions not with newlib-nano |

The documentation's limits: "Do not use C++ for kernel, driver, or system initialization code";
static constructors run "after driver initialization and before `main()`"; static destructors are
not supported, nor OS-specific library classes such as `std::thread` and `std::mutex`. The default C
library is picolibc where the toolchain supports it.

## 4. ESP-IDF v6.1.1 in outline

ESP-IDF compiles C++ for chip targets with "C++26 language standard with GNU extensions
(`-std=gnu++26`)", has exceptions off by default (`CONFIG_COMPILER_CXX_EXCEPTIONS`) and RTTI off by
default (`CONFIG_COMPILER_CXX_RTTI`), implements `std::thread` on pthreads, which "wrap FreeRTOS
tasks", and warns that vtables are in flash and "inaccessible when the flash cache is disabled", so
virtual calls do not belong in interrupt handlers that must run while flash is busy. Its default
kernel is "ESP-IDF FreeRTOS", based on "Vanilla FreeRTOS v10.5.1" with changes for two cores;
`app_main` runs in a task of priority 1.

## 5. Pigweed in outline

Pigweed's modules provide RTOS-independent building blocks with backends for FreeRTOS, Zephyr and
the host (`pw_sync`, `pw_thread`), tokenised logging (`pw_tokenizer`, `pw_log`), RPC (`pw_rpc`), and
unit testing that runs on the target and on the host (`pw_unit_test`); see
`freestanding-and-runtime.md`, section 7.

## 6. Showing that deadlines are met

**Worst-case execution time (WCET).** A measured maximum is a lower bound on the WCET. Measure each
task and handler on the target, under the worst conditions the product can meet (all interrupt
sources active, DMA running, caches cold where the core has them), over long runs, and add a margin
the project can justify. Static WCET analysis needs a model of the exact processor and memory
system.

**Utilisation bound.** Liu and Layland (1973, J. ACM 20(1):46-61) showed, for independent periodic
tasks with deadlines equal to their periods and fixed priorities assigned by rate (shorter period,
higher priority), that the task set is schedulable if the total utilisation is at most `n * (2^(1/n)
- 1)`: about 0.828 for two tasks, 0.780 for three, tending to `ln 2` (about 0.693). The bound is
sufficient, not necessary, and its assumptions (no blocking, no jitter, deadlines equal to periods)
rarely all hold on a microcontroller.

**Response-time analysis.** Joseph and Pandya (1986) gave the exact test for fixed priorities;
Audsley, Burns, Richardson, Tindell and Wellings (1993, Software Engineering Journal 8(5):284-292)
extended it with blocking `B` (from lower-priority tasks holding shared resources; with a
priority-ceiling protocol, the longest such critical section) and release jitter `J`. Their
equations (5) and (6): iterate `r = C_i + B_i + sum over higher-priority j of ceil((r + J_j) / T_j)
* C_j` to a fixed point; the worst time from arrival to completion is `J_i + r`; the task is
schedulable if that is at most its deadline. The compiler can run it, with the paper's own tables as
tests:

```cpp
// C++20
// Response-time analysis for fixed-priority pre-emptive scheduling, evaluated by the compiler.
// Equations (5) and (6) of Audsley, Burns, Richardson, Tindell and Wellings (1993):
//   r(n+1) = C_i + B_i + sum over higher-priority j of ceil((r(n) + J_j) / T_j) * C_j
//   worst case from arrival to completion = J_i + r
#include <array>
#include <cstddef>
#include <cstdint>
#include <optional>

struct Task {
    std::uint32_t wcet;       // C: worst-case execution time
    std::uint32_t period;     // T: period or minimum inter-arrival time
    std::uint32_t deadline;   // D: relative deadline, from arrival
    std::uint32_t blocking;   // B: longest blocking by lower-priority tasks (shared resources)
    std::uint32_t jitter;     // J: worst-case delay from arrival to release
};

// Tasks are listed in priority order, highest first. Returns the worst-case time from arrival
// to completion of task i, or nothing when it can exceed the deadline.
template <std::size_t N>
constexpr std::optional<std::uint32_t> worst_case_response(const std::array<Task, N>& tasks,
                                                           std::size_t i) {
    const Task& task = tasks[i];
    std::uint32_t response = task.wcet + task.blocking;
    for (;;) {
        std::uint32_t next = task.wcet + task.blocking;
        for (std::size_t j = 0; j < i; ++j) {
            const Task& higher = tasks[j];
            const std::uint32_t releases = (response + higher.jitter + higher.period - 1) / higher.period;
            next += releases * higher.wcet;
        }
        if (task.jitter + next > task.deadline) {
            return std::nullopt;   // the iteration only grows: the deadline is missed
        }
        if (next == response) {
            return task.jitter + response;
        }
        response = next;
    }
}

// Table 1 of the paper: three tasks without blocking or jitter.
constexpr std::array<Task, 3> table1{{{1, 50, 4, 0, 0}, {2, 9, 6, 0, 0}, {5, 20, 12, 0, 0}}};
static_assert(worst_case_response(table1, 2) == 8u);

// The same with task 1 taking two ticks longer: task 2 now hits task 3 twice.
constexpr std::array<Task, 3> table1_slower{{{3, 50, 4, 0, 0}, {2, 9, 6, 0, 0}, {5, 20, 12, 0, 0}}};
static_assert(worst_case_response(table1_slower, 2) == 12u);

// Table 2: release jitter on the higher-priority task makes the lower one miss its deadline,
// although the analysis without jitter gives 9 <= 10.
constexpr std::array<Task, 2> table2_no_jitter{{{3, 12, 8, 0, 0}, {6, 20, 10, 0, 0}}};
constexpr std::array<Task, 2> table2{{{3, 12, 8, 0, 4}, {6, 20, 10, 0, 0}}};
static_assert(worst_case_response(table2_no_jitter, 1) == 9u);
static_assert(!worst_case_response(table2, 1).has_value());

int main() { return worst_case_response(table1, 0) == 1u ? 0 : 1; }
```

Compiled and run on GCC 16.2, Clang 23.1 (x86-64) and under ASan and UBSan, compiled with MSVC 19.51
and for Cortex-M4; every `static_assert` holds, so the expected values are checked at compile time.
The second table shows why measurement alone is not enough: the response time of the lower-priority
task is 9 ticks without jitter and its deadline is 10, but 4 ticks of jitter on the other task make
it miss.

How the pieces of a microcontroller system map onto the analysis:

- **Interrupt handlers** are the highest-priority "tasks", in their own NVIC priority order; their
  `C` is the handler's WCET including entry and exit, their `T` the minimum time between interrupts
  of that source (which may have to be enforced in hardware or in the handler).
- **Kernel and driver critical sections** that mask interrupts are blocking terms for every handler
  they mask; the longest one counts.
- **Shared resources**: the paper takes `B` from a priority-ceiling protocol (after Sha et al.): the
  longest critical section of a lower-priority task on a resource with a ceiling at or above the
  task. FreeRTOS mutexes use priority inheritance instead; without a ceiling protocol, sum the
  critical sections of every lower-priority task on every mutex the task may wait for, unless the
  design shows that fewer can occur.
- **Release jitter** comes from tick-based timing (up to one tick), from a task released by a
  message whose arrival varies, and from the polling period of anything that is polled.
- **Priority assignment**: rate-monotonic (shorter period first) for deadlines equal to periods (Liu
  and Layland); for deadlines at most equal to periods, deadline-monotonic assignment (shorter
  deadline first), which Leung and Whitehead showed to be optimal (as cited by Audsley et al.).

**Keep the evidence**: the task table (C, T, D, B, J and priority per task and handler), how each C
was obtained, the response-time results, and the measured latency histograms with their maxima
(`registers-and-interrupts.md`, section 5). Re-run them after every change of compiler, flags, clock
configuration or interrupt priority.

## Sources

- FreeRTOS-Kernel V11.3.3 (github.com/FreeRTOS/FreeRTOS-Kernel, tag V11.3.3): `include/task.h`,
  `include/queue.h`, `include/semphr.h`, `include/portable.h`, `tasks.c`,
  `portable/MemMang/heap_1.c` to `heap_5.c`, `portable/GCC/ARM_CM4F/port.c` and `portmacro.h`,
  `portable/GCC/ARM_CM33/non_secure/portmacrocommon.h`,
  `examples/template_configuration/FreeRTOSConfig.h`, `History.txt`, `LICENSE.md`.
- Zephyr 4.5.0: docs.zephyrproject.org ("C++ Language Support"; "Building, Flashing and Debugging");
  `lib/cpp/Kconfig` and `lib/libc/Kconfig` at tag v4.5.0.
- ESP-IDF v6.1.1 documentation: "C++ Support", "FreeRTOS Overview".
- Pigweed: README, licence and C++ style guide (pigweed.googlesource.com).
- C. L. Liu and J. W. Layland, "Scheduling algorithms for multiprogramming in a hard-real-time
  environment", J. ACM 20(1):46-61, January 1973 (MIT JACM bibliography entry; the bound and its
  values as stated in Harvey Mudd College's CS156 lecture notes, 2000, because the copies of the
  paper found had no extractable text).
- M. Joseph and P. Pandya, "Finding Response Times in a Real-Time System", The Computer Journal
  29(5):390-395, 1986.
- N. Audsley, A. Burns, M. Richardson, K. Tindell, A. J. Wellings, "Applying new scheduling theory
  to static priority pre-emptive scheduling", Software Engineering Journal 8(5):284-292, 1993 (text
  read from the University of York report version).
- Compiler Explorer runs, 2026-11-30.
