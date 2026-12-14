# Linux scheduling classes, real-time policies and PREEMPT_RT

Which scheduler runs a thread, what each policy guarantees, what stops a real-time thread from hanging
the machine, and what a real-time kernel changes. Isolation of the CPU itself is in
`linux-cpu-isolation.md`; the rest of the thread's start-up sequence is in `thread-setup-cpp.md`.

Facts were checked on 2026-11-27 against sched(7), sched_setattr(2), sched_setscheduler(2) and the
POSIX pages (man-pages project, man7.org), the scheduler documents of Linux 7.3
(`Documentation/scheduler/`), `Documentation/core-api/real-time/` and the kernel sources named in the
text. The two programs were compiled without warnings with GCC 16.2 and Clang 23.1
(`-std=c++20 -Wall -Wextra -Wpedantic -Werror -pthread -O2`) and run on Compiler Explorer, whose
sandbox has no `CAP_SYS_NICE`: there the real-time requests are refused with `EPERM` and the programs
report it, which is the path every such program needs anyway. Shell commands are not executed here.

## 1. The classes, in the order the kernel picks from them

| Policy (constant) | Class | Priority | What it guarantees |
|---|---|---|---|
| `SCHED_DEADLINE` | deadline | none (`sched_priority` 0) | `runtime` of CPU in every `period`, checked by an admission test; runs before every other class |
| `SCHED_FIFO` | real-time | 1 (low) to 99 (high) | runs until it blocks, yields or a higher-priority thread is runnable; no time slice |
| `SCHED_RR` | real-time | 1 to 99 | as FIFO, plus round-robin among threads of the same priority after a quantum |
| `SCHED_OTHER` (`SCHED_NORMAL`), `SCHED_BATCH` | fair | 0; ordered by nice value -20 to 19 | a fair share of the CPU; no bound on when a woken thread runs |
| `SCHED_EXT` | sched_ext | 0 | whatever the loaded BPF scheduler implements; treated as `SCHED_NORMAL` when none is loaded (Linux 6.12 and later, `kernel-side-programming.md`) |
| `SCHED_IDLE` | fair | 0 | runs only when nothing else wants the CPU |

- A runnable real-time thread always preempts a fair-class thread immediately (sched(7)). That is the
  whole benefit, and the whole danger.
- The fair class was CFS until Linux 6.5. Linux 6.6 replaced it with **EEVDF** (earliest eligible
  virtual deadline first), and 6.12 completed the transition. Like CFS it shares CPU time by weight; it
  also gives each task a virtual deadline derived from its time slice, so a task with a shorter slice
  is picked sooner after it becomes eligible. The scheduler document says tasks can request a slice
  through `sched_setattr()`. EEVDF does not change the fact that the fair class gives no bound on
  wake-up latency: the kernel's real-time document states that the policy "does not guarantee
  immediate preemption when a new SCHED_OTHER task becomes runnable".
- POSIX requires at least 32 real-time priority levels; Linux has 99. Ask with
  `sched_get_priority_min` and `sched_get_priority_max` instead of hard-coding.
- On Linux the nice value is per thread, although POSIX describes it per process (sched(7)).

## 2. Permission

From sched(7) and capabilities(7):

- `CAP_SYS_NICE` allows any real-time policy and priority for the calling process and for others, and
  setting the affinity of other processes. A thread needs no capability to change its own affinity
  within the CPUs it is allowed.
- Without it, `RLIMIT_RTPRIO` (soft limit) is the highest real-time priority the thread may set; with
  a limit of 0 it can only lower or keep its priority. systemd units set it with `LimitRTPRIO=`,
  PAM sessions through `limits.conf`, Docker with `--ulimit rtprio=`.
- `SCHED_DEADLINE` always needs `CAP_SYS_NICE`.
- `RLIMIT_RTTIME` (microseconds) bounds how long a real-time thread may run without making a blocking
  system call; at the soft limit the process gets `SIGXCPU`. It is a cheap safety net for a thread
  that is supposed to block every cycle; do not set it for a thread that busy-polls by design.
- A grant by file capability (`setcap cap_sys_nice+ep <binary>`) or by the service manager is a
  decision for the machine's owner. Running the whole service as root to get one capability is not
  needed.

## 3. Setting the policy from C++

`std::thread` and `std::jthread` have no scheduling interface; the native handle is a `pthread_t` on
Linux. Three cases: change a running thread, create a thread that starts with the policy, and
`SCHED_DEADLINE`, which only the `sched_setattr` system call can set.

```cpp
// C++20
// Linux with glibc: real-time policy for an existing thread, for a thread created with
// explicit attributes, and SCHED_DEADLINE through the sched_setattr system call.
#include <pthread.h>
#include <sched.h>
#include <sys/resource.h>
#include <sys/syscall.h>
#include <unistd.h>

#include <cerrno>
#include <cstdint>
#include <cstdio>
#include <cstring>

// 1. Change the policy of a running thread. Returns the error number (0 on success).
[[nodiscard]] int set_fifo(pthread_t thread, int priority) {
    sched_param param{};
    param.sched_priority = priority;
    return pthread_setschedparam(thread, SCHED_FIFO, &param);
}

// 2. Create a thread that starts under SCHED_FIFO. Without PTHREAD_EXPLICIT_SCHED the policy
//    and priority stored in the attribute object are ignored and the creator's are inherited.
[[nodiscard]] int create_fifo_thread(pthread_t& thread, int priority, void* (*entry)(void*), void* arg) {
    pthread_attr_t attr;
    if (const int error = pthread_attr_init(&attr); error != 0) {
        return error;
    }
    sched_param param{};
    param.sched_priority = priority;
    int error = pthread_attr_setinheritsched(&attr, PTHREAD_EXPLICIT_SCHED);
    if (error == 0) { error = pthread_attr_setschedpolicy(&attr, SCHED_FIFO); }
    if (error == 0) { error = pthread_attr_setschedparam(&attr, &param); }
    if (error == 0) { error = pthread_create(&thread, &attr, entry, arg); }   // EPERM without privilege
    if (const int destroyed = pthread_attr_destroy(&attr); error == 0) {
        error = destroyed;                    // report the first failure, not the last
    }
    return error;
}

// 3. SCHED_DEADLINE. The layout is the kernel's struct sched_attr (sched_setattr(2)); a local
//    type is used so that the example does not depend on the C library declaring it.
struct DeadlineAttr {
    std::uint32_t size = sizeof(DeadlineAttr);
    std::uint32_t sched_policy = 6;          // SCHED_DEADLINE
    std::uint64_t sched_flags = 0;
    std::int32_t sched_nice = 0;
    std::uint32_t sched_priority = 0;        // must be 0 for SCHED_DEADLINE
    std::uint64_t sched_runtime = 0;         // nanoseconds
    std::uint64_t sched_deadline = 0;        // nanoseconds
    std::uint64_t sched_period = 0;          // nanoseconds
    std::uint32_t sched_util_min = 0;
    std::uint32_t sched_util_max = 0;
};

// The calling thread asks for `runtime_ns` of CPU in every `period_ns`. The kernel runs an
// admission test and refuses with EBUSY if the reservation does not fit.
[[nodiscard]] int set_deadline(std::uint64_t runtime_ns, std::uint64_t deadline_ns, std::uint64_t period_ns) {
    DeadlineAttr attr;
    attr.sched_runtime = runtime_ns;
    attr.sched_deadline = deadline_ns;
    attr.sched_period = period_ns;
    return syscall(SYS_sched_setattr, 0, &attr, 0U) == 0 ? 0 : errno;   // pid 0 = calling thread
}

void* realtime_entry(void*) {
    int policy = 0;
    sched_param param{};
    if (pthread_getschedparam(pthread_self(), &policy, &param) == 0) {
        std::printf("new thread: policy %d priority %d\n", policy, param.sched_priority);
    }
    return nullptr;
}

int main() {
    std::printf("SCHED_FIFO priorities: %d to %d\n",
                sched_get_priority_min(SCHED_FIFO), sched_get_priority_max(SCHED_FIFO));

    // What this process is allowed to ask for without CAP_SYS_NICE.
    if (rlimit limit{}; getrlimit(RLIMIT_RTPRIO, &limit) == 0) {
        std::printf("RLIMIT_RTPRIO soft limit: %llu\n", static_cast<unsigned long long>(limit.rlim_cur));
    }

    if (const int error = set_fifo(pthread_self(), 80); error != 0) {
        // EPERM: no CAP_SYS_NICE and the priority is above RLIMIT_RTPRIO. A program must decide
        // here whether to stop or to continue without real-time scheduling, and say which.
        std::printf("SCHED_FIFO refused: %s\n", std::strerror(error));
    } else {
        std::puts("running under SCHED_FIFO 80");
        // Back to the default policy before doing anything that is not time-critical.
        const sched_param normal{};
        if (const int reset = pthread_setschedparam(pthread_self(), SCHED_OTHER, &normal); reset != 0) {
            std::printf("returning to SCHED_OTHER failed: %s\n", std::strerror(reset));
        }
    }

    pthread_t thread{};
    if (const int error = create_fifo_thread(thread, 50, realtime_entry, nullptr); error != 0) {
        std::printf("real-time thread not created: %s\n", std::strerror(error));
    } else if (const int joined = pthread_join(thread, nullptr); joined != 0) {
        std::printf("pthread_join failed: %s\n", std::strerror(joined));
    }

    // 200 microseconds of runtime in every millisecond.
    if (const int error = set_deadline(200'000, 1'000'000, 1'000'000); error != 0) {
        std::printf("SCHED_DEADLINE refused: %s\n", std::strerror(error));
    } else {
        std::puts("running under SCHED_DEADLINE 200us/1ms");
    }
    return 0;
}
```

Points the code relies on:

- `pthread_*` functions return the error number; they do not set `errno`. `syscall` returns -1 and
  sets `errno`.
- A thread created with default attributes inherits the creator's policy and priority
  (`PTHREAD_INHERIT_SCHED` is the default). If the main thread is real-time when it creates helpers,
  the helpers are real-time too. Create the non-critical threads first, or set
  `PTHREAD_EXPLICIT_SCHED` on every attribute object.
- A child of `fork` inherits the policy unless the reset-on-fork flag is set (`SCHED_RESET_ON_FORK`
  ORed into the policy for `sched_setscheduler`, `SCHED_FLAG_RESET_ON_FORK` for `sched_setattr`).
- The numeric value of `SCHED_DEADLINE` is 6 and of `SCHED_EXT` 7 (`include/uapi/linux/sched.h`).
- From the command line the user can do the same with `chrt` (util-linux): `chrt -f 80 <command>`,
  `chrt -p <pid>` to read, and for deadline scheduling
  `chrt -d --sched-runtime 200000 --sched-deadline 1000000 --sched-period 1000000 -p 0 <pid>`
  (nanoseconds). `chrt -e` selects `SCHED_EXT`.

## 4. What keeps a spinning real-time thread from hanging the machine

sched(7) says it directly: a non-blocking infinite loop in a `SCHED_FIFO`, `SCHED_RR` or
`SCHED_DEADLINE` thread can block every other thread from the CPU forever. Before Linux 2.6.25 the only
escape was a shell at a higher real-time priority. The kernel now has two mechanisms, and which one
applies depends on the kernel version:

| Kernel | Mechanism | Detail |
|---|---|---|
| 2.6.25 and later | `kernel.sched_rt_runtime_us` out of `kernel.sched_rt_period_us` | Defaults 950000 and 1000000: real-time tasks may use 0.95 s of every second, "0.05s to be used by SCHED_OTHER" (`scheduler/sched-rt-group.rst`). -1 for the runtime removes the limit |
| 6.12 and later | the **fair server**: a deadline-class reservation per CPU that runs fair-class tasks when real-time tasks would otherwise starve them | Defaults in `kernel/sched/deadline.c`: 50 ms of runtime in a 1000 ms period, per CPU. Tunable per CPU through debugfs: `/sys/kernel/debug/sched/fair_server/cpu<N>/runtime` and `period` (present in the sources of 6.12 and later) |

Since the 6.14 documentation, the text for `sched_rt_runtime_us` reads: without
`CONFIG_RT_GROUP_SCHED` it "only serves for admission control of deadline tasks", and its ratio to the
period must leave room for the fair server. So on a current kernel:

- A real-time thread that spins is interrupted for up to the fair server's runtime per period **when a
  fair-class task is waiting on that CPU**. On an isolated CPU with nothing else runnable there is
  nothing to serve.
- The cure for those interruptions is not to remove the protection; it is to leave no fair-class task
  on the CPU (isolation, section 2 of `linux-cpu-isolation.md`) and to keep per-CPU kernel work from
  being queued there.
- Setting `sched_rt_runtime_us` to -1, or a fair server runtime of 0, removes the safety net for the
  whole machine. On a machine that has an isolated CPU per real-time thread it is seldom needed; where
  it is done, a watchdog outside the machine should be able to reset it.

A `sched_ext` server with the same defaults exists next to the fair server on kernels built with
`CONFIG_SCHED_CLASS_EXT` (`ext_server` in the same debugfs directory, Linux 7.3 sources).

## 5. `SCHED_DEADLINE`

From `Documentation/scheduler/sched-deadline.rst`:

- Three parameters in nanoseconds with runtime <= deadline <= period. The task receives `runtime` of
  CPU time in every `period`, available within `deadline` of the period's start. Scheduling is
  earliest-deadline-first with a constant bandwidth server: a task that uses up its runtime is
  throttled until the next period, so it cannot take time from the others.
- `sched_setattr` runs an admission test on the total utilisation; `EBUSY` means the reservation does
  not fit. The test uses the real-time limit of section 4 as the available bandwidth.
- A deadline task cannot `fork`. Its affinity cannot be narrower than the root domain it was created
  in, so `sched_setaffinity` on it fails and `sched_setattr` returns `EPERM` for a thread whose mask
  does not cover all CPUs of its domain. To confine deadline tasks to some CPUs, make those CPUs a
  cpuset partition (`cpuset.cpus.partition` = `root`) and start the tasks inside it.
- `sched_yield()` from a deadline task gives up the rest of the current runtime until the next period:
  that is the documented way to say "done for this cycle".
- `SCHED_FLAG_DL_OVERRUN` asks for a `SIGXCPU` on overrun; `SCHED_FLAG_RECLAIM` lets the task use
  bandwidth other deadline tasks leave unused.

Use it for work that is periodic by nature (a control loop, a media pipeline stage) when several such
tasks share CPUs. For one busy-polling thread on its own isolated CPU it adds nothing: there is no
competitor to be protected from.

## 6. Priority inversion

A high-priority thread waits for a mutex held by a low-priority thread, and a medium-priority thread
keeps the holder off the CPU: the high-priority thread is delayed by work that has nothing to do with
it. POSIX defines three mutex protocols (`pthread_mutexattr_setprotocol`): `PTHREAD_PRIO_NONE` (the
default: ownership does not affect priority), `PTHREAD_PRIO_INHERIT` (the owner runs at the highest
priority of the threads blocked on the mutex) and `PTHREAD_PRIO_PROTECT` (the owner runs at the mutex's
priority ceiling). `std::mutex` offers no way to choose; a small wrapper does:

```cpp
// C++20
// POSIX: a mutex with the priority-inheritance protocol, usable with std::scoped_lock.
// While a higher-priority thread waits for it, the holder runs at that thread's priority, so
// a middle-priority thread cannot keep the holder off the CPU (unbounded priority inversion).
#include <pthread.h>

#include <cstdio>
#include <mutex>
#include <system_error>
#include <thread>

class PriorityInheritanceMutex {
public:
    PriorityInheritanceMutex() {
        pthread_mutexattr_t attr;
        check(pthread_mutexattr_init(&attr));
        const int protocol = pthread_mutexattr_setprotocol(&attr, PTHREAD_PRIO_INHERIT);
        const int init = protocol == 0 ? pthread_mutex_init(&mutex_, &attr) : protocol;
        const int destroyed = pthread_mutexattr_destroy(&attr);
        check(init);
        check(destroyed);
    }
    PriorityInheritanceMutex(const PriorityInheritanceMutex&) = delete;
    PriorityInheritanceMutex& operator=(const PriorityInheritanceMutex&) = delete;
    // For this initialised mutex, destroying can report only that it is still locked (EBUSY), which
    // destroying a mutex already forbids; a destructor cannot report it, so it is discarded.
    ~PriorityInheritanceMutex() { static_cast<void>(pthread_mutex_destroy(&mutex_)); }

    void lock() { check(pthread_mutex_lock(&mutex_)); }
    // unlock() must not throw, and it is called only by the owner (a Lockable requirement), for
    // which unlocking cannot fail: the result is deliberately discarded.
    void unlock() { static_cast<void>(pthread_mutex_unlock(&mutex_)); }
    [[nodiscard]] bool try_lock() { return pthread_mutex_trylock(&mutex_) == 0; }

private:
    static void check(int error) {
        if (error != 0) {
            throw std::system_error(error, std::generic_category());
        }
    }
    pthread_mutex_t mutex_;
};

int main() {
    PriorityInheritanceMutex mutex;
    long counter = 0;
    {
        std::jthread first([&] {
            for (int i = 0; i < 100'000; ++i) {
                const std::scoped_lock lock(mutex);
                ++counter;
            }
        });
        std::jthread second([&] {
            for (int i = 0; i < 100'000; ++i) {
                const std::scoped_lock lock(mutex);
                ++counter;
            }
        });
    }
    std::printf("counter %ld\n", counter);
    return counter == 200'000 ? 0 : 1;
}
```

- The wrapper meets the standard's Lockable requirements, so `std::scoped_lock`, `std::unique_lock`
  and `std::condition_variable_any` work with it (`std::condition_variable` needs `std::mutex`).
- Priority inheritance bounds the delay; it does not remove it. The real-time thread still waits for
  the critical section. A hot path shares nothing that needs a lock: see
  `.claude/skills/cpp-lock-free-concurrency/references/mutexes-and-contention.md` and `queues.md` in
  the same folder.
- glibc's allocator, the logging library and anything else with an internal lock are places where a
  real-time thread can block behind a thread of any priority. This is one more reason the steady state
  does not allocate or log (`.claude/skills/cpp-memory-allocators/SKILL.md`).

## 7. Preemption models and PREEMPT_RT

What the kernel itself allows to be preempted decides how long a woken real-time thread can be kept
waiting by kernel code on its CPU.

- `preempt=` (kernels built with `CONFIG_PREEMPT_DYNAMIC`) selects at boot: `none` and `voluntary`
  (kernel code is preempted only at explicit points), `full` (any section not explicitly protected),
  and `lazy` (Linux 6.13 and later: similar to full, but the running task gets up to one tick to
  yield by itself before preemption is forced). Text of each mode: kernel-parameters.txt.
- **PREEMPT_RT** (`CONFIG_PREEMPT_RT`, "Fully Preemptible Kernel (Real-Time)") was merged into the
  mainline kernel in Linux 6.12, released 2024-11-17, after twenty years as an out-of-tree patch set.
  From `Documentation/core-api/real-time/theory.rst`: it replaces `spinlock_t` and similar locks with
  sleeping locks built on rtmutex, which have priority inheritance and disable migration instead of
  preemption; it forces interrupt handlers into threads. The kernel becomes preemptible except for a
  few paths (entry code, the scheduler, low-level interrupt handling).
- Forced-threaded interrupt handlers run as `SCHED_FIFO` threads with priority 50 by default. The
  priority of an application thread relative to 50 therefore decides whether device interrupts can
  preempt it. A thread above 50 that never blocks starves the interrupt threads of its CPU; a thread
  below 50 is preempted by them. Choose deliberately, and move the interrupts away rather than
  outranking them.
- The option needs architecture support (`ARCH_SUPPORTS_RT`); in the 7.3 sources x86, arm64, arm,
  riscv and loongarch select it. Whether a running kernel is a real-time one is visible in the version
  string: `uname -v` contains `PREEMPT_RT` (set by `init/Makefile`).
- `vm.compact_unevictable_allowed` defaults to 0 on PREEMPT_RT so that compaction does not move locked
  pages and cause faults (sysctl document).

What PREEMPT_RT is for and what it is not for:

- It bounds the time kernel code can delay a runnable high-priority thread. It suits threads that
  **sleep and are woken** (a timer, an interrupt, a futex) and must run within a bound: control loops,
  audio, industrial I/O.
- It does not make anything faster. Sleeping locks and threaded interrupts cost throughput, and the
  real-time document warns that workloads must be tested over long periods.
- A thread that never sleeps (busy polling on an isolated `nohz_full` CPU, I/O through kernel bypass)
  hardly meets the kernel at all, so it gains little from PREEMPT_RT. Decide by measuring wake-up
  latency with `rtla timerlat` or `cyclictest` on both kernels (`verifying-isolation.md`).

## 8. Rules

1. Real-time priority only for threads that are designed for it: bounded work per cycle, or a
   dedicated isolated CPU. State in the code why the priority is what it is.
2. One real-time thread per isolated CPU; never more runnable real-time threads than CPUs given to
   them. A spinlock held by a preempted real-time thread stalls every other thread that spins on it.
3. Check every call and decide what failure means: refuse to start, or run degraded and say so
   loudly. A latency-critical service that silently runs under the fair class is a production incident
   that looks like a performance regression.
4. Leave the kernel's protection in place unless the measurement shows it firing on an isolated CPU,
   and then remove its cause first.
5. Keep interrupt threads, RCU threads and the watchdog able to run somewhere: a real-time thread that
   occupies a CPU forever must not be the only place a piece of kernel work can execute.
6. Prove it with numbers: wake-up latency percentiles up to the maximum over hours, not a mean over
   seconds.

## Sources

man-pages (man7.org, fetched 2026-11-27): sched(7), sched_setattr(2), sched_setscheduler(2),
sched_setaffinity(2), sched_get_priority_max(2), getrlimit(2), capabilities(7),
pthread_attr_setinheritsched(3), pthread_setschedparam(3), pthread_mutexattr_getprotocol(3p), chrt(1)
(util-linux). Linux 7.3: `Documentation/scheduler/sched-eevdf.rst`, `sched-rt-group.rst` (and the same
file at v6.12 to v6.18, to date the admission-control sentence), `sched-deadline.rst`, `sched-ext.rst`,
`Documentation/core-api/real-time/theory.rst`, `differences.rst`, `hardware.rst`,
`Documentation/admin-guide/kernel-parameters.txt` (`preempt=`, also at v6.12 and v6.13),
`Documentation/admin-guide/sysctl/vm.rst`, `kernel/sched/deadline.c` (`sched_init_dl_servers`),
`kernel/sched/debug.c` (at v6.11, v6.12 and v7.3), `kernel/Kconfig.preempt`, `init/Makefile`,
`include/uapi/linux/sched.h`, `arch/*/Kconfig`. Release notes: kernelnewbies.org pages for Linux 6.6
and 6.12.
