# Platforms: POSIX, Linux and Win32, and the portability layers over them

Which of the operating-system services used for low latency are standard, which are Linux only, what
the Windows counterparts are, and what Abseil and Boost.System do and do not abstract. An outline: the
depth of this skill is Linux, which is where its kernel tuning applies.

Checked on 2026-11-27 against the man-pages project (the STANDARDS section of each page), Microsoft
Learn (Win32 API reference), the Boost.System documentation for Boost 1.92, and Abseil's guides and
headers at release 20260817.0. Both programs were compiled without warnings and run: the Windows
program with MSVC 19.51 (`/std:c++20 /W4 /WX /permissive- /EHsc /O2`), the portable program with
GCC 16.2, Clang 23.1 and MSVC 19.51. macOS was not verified in this round and is left out apart from
what POSIX itself says.

## 1. What is standard and what is not

| Service | POSIX | Linux only | Windows counterpart |
|---|---|---|---|
| Threads, mutexes, condition variables | `pthread_*`; C++ wraps them in `<thread>`, `<mutex>` | | Win32 threads and synchronization objects; the same C++ headers |
| Scheduling policy and priority | `sched_setscheduler`, `pthread_setschedparam` with `SCHED_FIFO`, `SCHED_RR`, `SCHED_OTHER` (optional parts of POSIX) | `SCHED_DEADLINE`, `SCHED_BATCH`, `SCHED_IDLE`, `SCHED_EXT`, `sched_setattr` | priority class of the process and priority level of the thread: 32 levels, 0 to 31; `SetPriorityClass`, `SetThreadPriority` |
| Priority inheritance on a mutex | `PTHREAD_PRIO_INHERIT` (optional) | | not examined for this skill |
| CPU affinity | none | `sched_setaffinity`, `pthread_setaffinity_np` (the `_np` suffix means non-portable) | `SetThreadAffinityMask` (one processor group), `SetThreadGroupAffinity`, CPU Sets |
| Memory locking | `mlock`, `mlockall` | `MCL_ONFAULT`, `mlock2` | `VirtualLock` after raising the working-set minimum |
| Huge or large pages | none | hugetlbfs, `MAP_HUGETLB`, transparent huge pages | `VirtualAlloc` with `MEM_LARGE_PAGES` and the `SeLockMemoryPrivilege` privilege |
| Monotonic clock | `clock_gettime(CLOCK_MONOTONIC)`; `std::chrono::steady_clock` | `CLOCK_MONOTONIC_RAW`, `CLOCK_MONOTONIC_COARSE`, `CLOCK_BOOTTIME` | `QueryPerformanceCounter`; `std::chrono::steady_clock` |
| Sleep until an absolute time | `clock_nanosleep` with `TIMER_ABSTIME` | | waitable timer with an absolute due time |
| Timers, events and signals as descriptors | none | `timerfd`, `eventfd`, `signalfd`, `epoll` | waitable timers, event objects, I/O completion ports |
| NUMA placement | none | `mbind`, `set_mempolicy`, libnuma | `VirtualAllocExNuma` and the NUMA topology functions |
| Resource groups | none | cgroups, namespaces | job objects (not examined here) |

Consequences for C++ code:

- The C++ standard library covers threads, locks, atomics and clocks, and nothing else in this table.
  Affinity, priority, memory locking and timers are platform code. Keep that code behind one small
  interface per service and in one place, so that the rest of the program compiles everywhere and the
  platform parts can be reviewed by someone who knows the platform.
- Feature-test at compile time with the platform macros (`_WIN32`, `__linux__`) and at run time with
  the call's result. A service that is missing at run time (no privilege, not built into the kernel)
  is the same case as a platform that lacks it: the program reports it and applies its documented
  fallback.

## 2. Windows in outline

```cpp
// C++20
// Windows: the counterparts of affinity, priority, memory locking, a monotonic clock and a
// periodic high-resolution timer. On other systems this file builds a main that says so.
#if defined(_WIN32)
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>

#include <cstdio>
#include <vector>

int main() {
    const HANDLE thread = GetCurrentThread();

    // Affinity: a bit mask of processors inside the thread's processor group (at most 64).
    DWORD_PTR process_mask = 0;
    DWORD_PTR system_mask = 0;
    if (GetProcessAffinityMask(GetCurrentProcess(), &process_mask, &system_mask) && process_mask != 0) {
        const DWORD_PTR lowest = process_mask & (~process_mask + 1);     // lowest allowed processor
        const DWORD_PTR previous = SetThreadAffinityMask(thread, lowest);
        std::printf("affinity: %s, now on processor %lu\n", previous != 0 ? "set" : "refused",
                    GetCurrentProcessorNumber());
    }

    // Priority: the thread level inside the process priority class. TIME_CRITICAL gives base
    // priority 15 in every class except REALTIME_PRIORITY_CLASS, where it gives 31.
    if (!SetThreadPriority(thread, THREAD_PRIORITY_TIME_CRITICAL)) {
        std::printf("SetThreadPriority failed: %lu\n", GetLastError());
    }

    // Locking: VirtualLock is limited by the working-set minimum, so that is raised first.
    constexpr SIZE_T bytes = 1 << 20;
    std::vector<unsigned char> buffer(bytes, 0);
    SIZE_T minimum = 0;
    SIZE_T maximum = 0;
    if (GetProcessWorkingSetSize(GetCurrentProcess(), &minimum, &maximum) &&
        SetProcessWorkingSetSize(GetCurrentProcess(), minimum + 2 * bytes, maximum + 2 * bytes) &&
        VirtualLock(buffer.data(), buffer.size())) {
        std::puts("1 MiB locked into the working set");
    } else {
        std::printf("locking failed: %lu\n", GetLastError());
    }

    // Clock: QueryPerformanceCounter is the monotonic high-resolution source. Both calls are
    // documented never to fail on Windows XP and later, so their results are not checked.
    LARGE_INTEGER frequency{};
    LARGE_INTEGER start{};
    static_cast<void>(QueryPerformanceFrequency(&frequency));
    static_cast<void>(QueryPerformanceCounter(&start));

    // Periodic timer with the high-resolution flag (Windows 10 version 1803 and later). The
    // due time is in 100 ns units, negative for a relative time; the period is in milliseconds.
    const HANDLE timer = CreateWaitableTimerExW(nullptr, nullptr, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                                                TIMER_ALL_ACCESS);
    if (timer != nullptr) {
        LARGE_INTEGER due{};
        due.QuadPart = -10'000;                                          // first expiry in 1 ms
        if (SetWaitableTimer(timer, &due, 1, nullptr, nullptr, FALSE)) {
            for (int tick = 0; tick < 100; ++tick) {
                if (WaitForSingleObject(timer, INFINITE) != WAIT_OBJECT_0) {
                    std::printf("wait failed: %lu\n", GetLastError());
                    break;
                }
            }
        } else {
            std::printf("SetWaitableTimer failed: %lu\n", GetLastError());
        }
        if (!CloseHandle(timer)) {
            std::printf("CloseHandle failed: %lu\n", GetLastError());
        }
    } else {
        std::printf("high-resolution timer not available: %lu\n", GetLastError());
    }

    LARGE_INTEGER end{};
    static_cast<void>(QueryPerformanceCounter(&end));
    const double elapsed_ms = static_cast<double>(end.QuadPart - start.QuadPart) * 1000.0 /
                              static_cast<double>(frequency.QuadPart);
    std::printf("100 timer periods of 1 ms took %.2f ms\n", elapsed_ms);
    return 0;
}
#else
#include <cstdio>

int main() {
    std::puts("Windows-only example; see the Linux examples in this file");
    return 0;
}
#endif
```

Output of one run on Compiler Explorer's Windows machine: `affinity: set, now on processor 0`,
`1 MiB locked into the working set`, `100 timer periods of 1 ms took 132.62 ms`; a second run on
2026-11-30 took 106.89 ms. The last number is the lesson: a periodic waitable timer takes its period
in whole milliseconds, and on a shared machine the wake-ups were late by 0.07 to 0.33 ms on average,
varying from run to run. Measure on the target.

What differs from Linux, from the Win32 documentation:

- **Affinity and more than 64 processors.** A processor group holds up to 64 logical processors and an
  affinity mask refers to one group. Since Windows 11 and Windows Server 2022, a process and its
  threads span all groups by default; before that a process started in one group.
  `SetThreadGroupAffinity` selects a group and mask. **CPU Sets** are the newer interface: a soft
  affinity that co-operates with power management, with a process default and a per-thread selection
  (`SetProcessDefaultCpuSets`, `SetThreadSelectedCpuSets`); some editions can reserve CPU sets for
  one application.
- **Priority.** Priority levels run from 0 to 31. The thread's level comes from the process's
  priority class and the thread's relative priority. `REALTIME_PRIORITY_CLASS` gives levels 16 to 31;
  the documentation warns that it "interrupts system threads that manage mouse input, keyboard input,
  and background disk flushing" and should almost never be used. For audio-style periodic work the
  Multimedia Class Scheduler Service (`AvSetMmThreadCharacteristics`) raises priority in a managed
  way.
- **Clock.** `QueryPerformanceCounter` is the monotonic high-resolution source and is what
  `std::chrono::steady_clock` uses in Microsoft's library. `GetSystemTimePreciseAsFileTime` gives
  wall-clock time with the highest available precision.
- **Timer resolution.** `Sleep` and ordinary waits are tied to the system clock tick. `timeBeginPeriod`
  requests a finer tick; since Windows 10 version 2004 the request no longer changes the global
  resolution for other processes, and since Windows 11 it may not be honoured for a process whose
  windows are not visible. `CREATE_WAITABLE_TIMER_HIGH_RESOLUTION` (Windows 10 version 1803) creates a
  timer for cases where delays of a few milliseconds are unacceptable.
- **Memory.** `VirtualLock` keeps pages in the working set, limited by the working-set minimum, which
  `SetProcessWorkingSetSize` raises first. Large pages need the `SeLockMemoryPrivilege` privilege
  enabled in the token, a size that is a multiple of `GetLargePageMinimum()`, and are always resident
  ("nonpageable").
- **Kernel extensions.** Drivers are built with the Windows Driver Kit. The eBPF for Windows project
  runs eBPF programs on Windows through its own hooks; it is a separate project from the Linux
  implementation, and a program for one does not automatically run on the other.

Nothing in the Linux tuning files of this skill applies to Windows: there is no counterpart to
`isolcpus`, `nohz_full` or cpuset partitions in the documentation consulted, and isolation there is
approached through affinity, CPU Sets and interrupt policy tools, which this skill does not cover.

## 3. One interface, two implementations, errors as values

```cpp
// C++20
// One interface over two operating systems, with the error carried as a value whose category
// says which API produced it. The Boost.System and Abseil parts are compiled when their
// headers are present.
#include <cerrno>
#include <cstdio>
#include <system_error>
#include <thread>

#if defined(_WIN32)
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#else
#include <pthread.h>
#include <sched.h>
#endif

#if __has_include(<boost/system/error_code.hpp>)
#include <boost/system/error_code.hpp>
#define HAVE_BOOST_SYSTEM 1
#endif

#if __has_include(<absl/synchronization/mutex.h>)
#include <absl/synchronization/mutex.h>
#include <absl/time/clock.h>
#include <absl/time/time.h>
#define HAVE_ABSEIL 1
#endif

// The system category holds errno values on POSIX and GetLastError values on Windows; the
// generic category holds the portable errno subset on both.
[[nodiscard]] std::error_code pin_current_thread(unsigned cpu) {
#if defined(_WIN32)
    if (cpu >= 64) {                 // one processor group: see the text for more than 64
        return std::make_error_code(std::errc::invalid_argument);
    }
    if (SetThreadAffinityMask(GetCurrentThread(), DWORD_PTR{1} << cpu) == 0) {
        return {static_cast<int>(GetLastError()), std::system_category()};
    }
    return {};
#else
    if (cpu >= static_cast<unsigned>(CPU_SETSIZE)) {
        return std::make_error_code(std::errc::invalid_argument);
    }
    cpu_set_t set;
    CPU_ZERO(&set);
    CPU_SET(cpu, &set);
    // pthread functions return the error number instead of setting errno.
    return {pthread_setaffinity_np(pthread_self(), sizeof(set), &set), std::system_category()};
#endif
}

int main() {
    if (const std::error_code error = pin_current_thread(0)) {
        std::printf("pin failed: %s\n", error.message().c_str());
    } else {
        std::puts("pinned to CPU 0");
    }

    // A caller tests the portable condition and does not need to know which system produced
    // the code: on Linux this is EINVAL, on Windows ERROR_INVALID_PARAMETER.
    const std::error_code refused = pin_current_thread(63);
    const std::error_code impossible = pin_current_thread(100'000);
    if (refused) {
        std::printf("CPU 63: %s (invalid argument: %s)\n", refused.message().c_str(),
                    refused == std::errc::invalid_argument ? "yes" : "no");
    } else {
        std::puts("CPU 63: pinned");
    }
    std::printf("CPU 100000 is an invalid argument: %s\n",
                impossible == std::errc::invalid_argument ? "yes" : "no");

#if defined(HAVE_BOOST_SYSTEM)
    // boost::system::error_code has the same model, converts to and from std::error_code, and
    // can also record where the error was created.
    namespace sys = boost::system;
    const sys::error_code from_boost(EPERM, sys::system_category());
    const std::error_code as_standard = from_boost;
    const sys::error_code back = as_standard;
    std::printf("Boost.System: %s; as std::error_code it is operation_not_permitted: %s; "
                "converted back it still is: %s\n",
                from_boost.message().c_str(),
                as_standard == std::errc::operation_not_permitted ? "yes" : "no",
                back == sys::errc::operation_not_permitted ? "yes" : "no");
#endif

#if defined(HAVE_ABSEIL)
    // absl::Now() reads the wall clock into an absl::Time; absl::Duration is a span of time.
    // absl::Mutex can wait for a condition without a condition variable or a loop.
    const absl::Time start = absl::Now();
    absl::Mutex mutex;
    bool ready = false;
    std::thread worker([&] {
        absl::SleepFor(absl::Milliseconds(5));
        const absl::MutexLock lock(mutex);
        ready = true;
    });
    mutex.lock();
    const bool seen = mutex.AwaitWithTimeout(absl::Condition(&ready), absl::Seconds(2));
    mutex.unlock();
    worker.join();
    std::printf("Abseil: worker signalled: %s, at least 5 ms passed: %s\n", seen ? "yes" : "no",
                absl::Now() - start >= absl::Milliseconds(5) ? "yes" : "no");
#endif
    return 0;
}
```

Output on Linux (GCC 16.2 and Clang 23.1, Boost 1.92, Abseil 20260107.1): `pinned to CPU 0`,
`CPU 63: Invalid argument (invalid argument: yes)` (the sandbox has two CPUs),
`CPU 100000 is an invalid argument: yes`, and the Boost and Abseil lines. On MSVC 19.51, where
Compiler Explorer has neither library, the first three lines: `pinned to CPU 0`,
`CPU 63: The parameter is incorrect. (invalid argument: yes)`, `CPU 100000 is an invalid argument: yes`. With Abseil 20260817.0 the program compiles on GCC and Clang;
Compiler Explorer could not link that Abseil build, so it was run with 20260107.1.

- The same failure is `EINVAL` on Linux and `ERROR_INVALID_PARAMETER` on Windows; both compared equal
  to `std::errc::invalid_argument` in the runs above, because each library's system category maps its
  values to the generic conditions. Code above the platform layer tests conditions, never raw numbers.
- `std::system_category()` means "a value from this operating system's API": `errno` values on POSIX,
  `GetLastError()` values on Windows. Storing an `errno` value under the system category on Windows
  is a bug that produces a wrong message; use the generic category for `errno`-style values that
  did not come from the Windows API (Boost.System's documentation makes the same point).

### Boost.System

What it is, from its documentation: `error_code`, `error_category`, `error_condition` and
`system_error`, the design that became `<system_error>` in C++11, plus `result<T, E>`, a type that
holds either a value or an error. It is header-only since Boost 1.69. `boost::system::error_code`
converts to and from `std::error_code`, and since Boost 1.80 a code converted to the standard type
and back is restored where possible. An `error_code` can carry a source location for diagnostics.

What it is not: it wraps no operating-system service. It does not set affinity, priorities or timers.
It is the vocabulary for reporting that such a call failed, and it is what Boost.Asio and other Boost
libraries use for that. In a code base that already uses `<system_error>` or C++23 `std::expected`,
there is no reason to add it; in one that uses Boost libraries it is already there.

### Abseil

What it is, from its guides and source tree: a collection of C++ libraries (base, containers, hashing,
strings, time, synchronization, status, flags, logging, random, numeric and others). For this skill's
subject two parts matter:

- `absl::Time`, `absl::Duration`, `absl::Now()` and `absl::SleepFor` (`absl/time`): time points and
  durations with defined arithmetic and time-zone conversion. `absl::Now()` reads the system (wall)
  clock, so it is for timestamps, not for measuring intervals on a hot path.
- `absl::Mutex` (`absl/synchronization`): a mutex with reader and writer modes and conditional
  critical sections (`Await`, `LockWhen`, `AwaitWithTimeout`), plus `CondVar`, `Notification` and
  `BlockingCounter`. In release 20260817.0 the member functions `Lock()` and `Unlock()` and the
  `MutexLock` constructor taking a pointer are marked deprecated in favour of `lock()`, `unlock()` and
  a constructor taking a reference; code built with warnings as errors must use the new names. The
  example above does.

What it is not: Abseil's public directories contain no interface for thread affinity, scheduling
policy, memory locking, huge pages or timers as descriptors. It does not replace the platform layer of
section 1. Its compatibility policy is "live at head" with periodic long-term-support snapshots, each
to be treated as a new major version, and its supported compilers and platforms follow Google's
Foundational C++ Support Policy; check that list before adopting it on an old toolchain.

## 4. Rules

1. Keep platform calls in a thin layer with a narrow interface: `pin_current_thread`,
   `set_realtime_priority`, `lock_memory`, `monotonic_now`, a periodic timer. Test each implementation
   on its platform.
2. Return errors as values with the right category, and let callers compare against conditions.
3. Do not emulate a missing service silently. If the platform has no priority inheritance, no affinity
   or no memory locking, the function reports "not supported" and the application decides.
4. A portability library is a dependency like any other: it is added because the code base needs what
   it provides, through the repo's package manager, not to avoid writing ten lines of platform code.

## Sources

man-pages (STANDARDS sections): sched_setaffinity(2), pthread_setaffinity_np(3), sched(7), mlock(2),
clock_nanosleep(2), timerfd_create(2), eventfd(2), signalfd(2), pthread_mutexattr_getprotocol(3p).
Microsoft Learn (fetched 2026-11-27): SetThreadAffinityMask, SetThreadGroupAffinity, Processor Groups,
CPU Sets, SetThreadSelectedCpuSets, Scheduling Priorities, SetThreadPriority, Acquiring
high-resolution time stamps, GetSystemTimePreciseAsFileTime, CreateWaitableTimerExW, SetWaitableTimer,
timeBeginPeriod, Sleep, Large-Page Support, VirtualLock, SetProcessWorkingSetSizeEx, Multimedia Class
Scheduler Service, NUMA Support, Download the Windows Driver Kit, `steady_clock` structure (C++
standard library reference). eBPF for Windows README (project
repository). Boost.System documentation, Boost 1.92 (boost.org). Abseil: abseil.io guides (time,
synchronization, compatibility, platforms), `absl/synchronization/mutex.h` and `absl/time/clock.h` at
release 20260817.0.
