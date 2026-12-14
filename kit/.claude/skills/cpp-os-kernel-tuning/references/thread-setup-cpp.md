# Thread and process set-up in C++: affinity, memory, timers, privileges, cgroups

The in-process half of operating-system tuning: what a latency-critical program does at start-up so
that its steady state asks the kernel for nothing. Each section is a complete program. The scheduling
policy itself (`SCHED_FIFO`, `SCHED_DEADLINE`, priority-inheritance mutexes) is in
`linux-scheduling-and-realtime.md`.

All five programs were compiled without warnings with GCC 16.2 and Clang 23.1
(`-std=c++20 -Wall -Wextra -Wpedantic -Werror -pthread -O2`) and run on Compiler Explorer (Linux 7.0,
no privileges, two CPUs) on 2026-11-27; the output quoted after each is from those runs. Calls that
need a privilege fail there with `EPERM` or a missing file, and every program handles that, because a
production program must too. System-call behaviour was checked against the man-pages project
(man7.org) and the kernel documentation named at the end.

## 1. The start-up sequence

Order matters, because later steps depend on earlier ones:

1. **Check what the process may do** (capabilities, resource limits, cgroup limits) and decide: stop,
   or run degraded and report it. Section 5.
2. **Block signals** in the main thread before creating any thread, if signals are to be read from a
   descriptor. Section 4.
3. **Create the non-critical threads** (logging, management, timers) while the main thread still has
   default scheduling and a wide affinity mask: they inherit both.
4. **Configure the allocator** to keep memory (`mallopt`, or the replacement allocator's settings), then
   **lock memory** with `mlockall`. Section 3.
5. In each critical thread, first **pin** it (section 2), then allocate and **pre-fault** everything
   it will use, so that first-touch NUMA placement puts the pages on the thread's node, then set its
   **scheduling policy** last, when nothing slow is left to do.
6. **Warm up**: run the hot path on representative data before going live, so that code pages,
   branch predictors, caches and lazily-bound symbols are ready
   (`.claude/skills/cpp-compilers-codegen/references/binaries-and-linking.md` covers `-fno-plt` and
   `-Wl,-z,now` for the last one).
7. **Verify** with counters, not hope: zero page faults, zero involuntary context switches
   (`verifying-isolation.md`).

## 2. Affinity

```cpp
// C++20
// Linux with glibc: affinity for the calling thread and for a std::jthread.
// g++ and clang++ define _GNU_SOURCE for C++, which the CPU_* macros and sched_getcpu need.
#include <pthread.h>
#include <sched.h>

#include <cerrno>
#include <cstdio>
#include <cstring>
#include <system_error>
#include <thread>
#include <vector>

// The CPUs this thread may run on. The mask is already narrowed by cpusets, taskset and the
// container runtime, so it is the only correct source for "which CPUs can I pin to".
[[nodiscard]] std::vector<int> allowed_cpus() {
    std::vector<int> cpus;
    cpu_set_t set;
    CPU_ZERO(&set);
    if (sched_getaffinity(0, sizeof(set), &set) != 0) {   // 0 = the calling thread
        return cpus;                                      // EINVAL on machines with more than
    }                                                     // CPU_SETSIZE (1024) CPUs: see the text
    for (int cpu = 0; cpu < CPU_SETSIZE; ++cpu) {
        if (CPU_ISSET(cpu, &set)) {
            cpus.push_back(cpu);
        }
    }
    return cpus;
}

// Pins one thread to one CPU. pthread functions return the error number; they do not set errno.
[[nodiscard]] std::error_code pin_thread(pthread_t thread, int cpu) {
    if (cpu < 0 || cpu >= CPU_SETSIZE) {
        return std::make_error_code(std::errc::invalid_argument);
    }
    cpu_set_t set;
    CPU_ZERO(&set);
    CPU_SET(cpu, &set);
    const int error = pthread_setaffinity_np(thread, sizeof(set), &set);
    return {error, std::generic_category()};
}

int main() {
    const std::vector<int> cpus = allowed_cpus();
    if (cpus.empty()) {
        std::puts("could not read the affinity mask");
        return 0;
    }
    std::printf("allowed CPUs: %zu, first %d, last %d\n", cpus.size(), cpus.front(), cpus.back());

    // Pin the calling thread to the last allowed CPU, then check where it runs.
    const int target = cpus.back();
    if (const std::error_code error = pin_thread(pthread_self(), target)) {
        std::printf("pinning failed: %s\n", error.message().c_str());
        return 0;
    }
    std::printf("asked for CPU %d, running on CPU %d\n", target, sched_getcpu());

    // A thread created now inherits the creator's mask. Pin a worker somewhere else before it
    // does any work: the worker pins itself first, so nothing it allocates or touches is placed
    // from the wrong CPU (first-touch NUMA policy).
    const int worker_cpu = cpus.front();
    std::jthread worker([worker_cpu] {
        if (const std::error_code error = pin_thread(pthread_self(), worker_cpu)) {
            std::printf("worker: pinning failed: %s\n", error.message().c_str());
            return;
        }
        std::printf("worker asked for CPU %d, running on CPU %d\n", worker_cpu, sched_getcpu());
    });
    worker.join();

    // A mask with no allowed, online CPU in it (here an empty one) is refused with EINVAL.
    cpu_set_t none;
    CPU_ZERO(&none);
    const int error = pthread_setaffinity_np(pthread_self(), sizeof(none), &none);
    std::printf("empty mask: %s\n", std::strerror(error));
    return 0;
}
```

Output on Compiler Explorer: `allowed CPUs: 2, first 0, last 1`, then each thread running on the CPU it
asked for, and `empty mask: Invalid argument`.

- The affinity mask is per thread. `sched_setaffinity(0, ...)` and `pthread_setaffinity_np` act on one
  thread; a thread created later inherits its creator's mask, and `fork` and `execve` preserve it
  (sched_setaffinity(2)).
- A mask with no CPU that is both online and permitted to the thread by its cpuset is refused with
  `EINVAL`. Always start from the allowed set: in a container or a Slurm step, CPU numbers the host
  has may not be yours.
- `cpu_set_t` holds `CPU_SETSIZE` (1024) CPUs. On larger machines `sched_getaffinity` with it fails
  with `EINVAL`; use `CPU_ALLOC`, `CPU_ALLOC_SIZE` and the `_S` macros with a size taken from
  `/sys/devices/system/cpu/possible`.
- Pinning sets where a thread may run. It does not keep other threads off that CPU and it does not
  change priority; those are isolation (`linux-cpu-isolation.md`) and policy. A pinned thread on a
  shared CPU is preempted like any other.
- `sched_getcpu()` goes through the vDSO on x86-64 and other architectures (getcpu(2)), so reading the
  current CPU costs no system call; the answer can be stale by the time it is used unless the thread is
  pinned to one CPU.
- Which CPU to choose (physical cores, SMT siblings, NUMA node of the memory and the NIC) is in
  `.claude/skills/cpp-computer-architecture/references/thread-placement.md`.
- `std::jthread` gives no access to creation attributes, so the worker pins itself as its first
  action. To pin before the thread runs at all, create it with `pthread_create` and
  `pthread_attr_setaffinity_np`.

## 3. Memory: lock, pre-fault, prove

A page fault on the hot path is a trap into the kernel that may allocate, zero, read from disk or wait
for reclaim. The fix has three parts and a proof.

```cpp
// C++20
// Linux with glibc: lock memory, pre-fault the stack and the heap, then prove with the
// kernel's own counters that the steady state takes no page fault.
#include <malloc.h>
#include <sys/mman.h>
#include <sys/resource.h>
#include <unistd.h>

#include <cerrno>
#include <cstddef>
#include <cstdio>
#include <cstring>
#include <vector>

struct Faults {
    long minor = 0;
    long major = 0;
};

// Page faults taken by the calling thread so far (getrusage(2), RUSAGE_THREAD is Linux-specific).
[[nodiscard]] Faults thread_faults() {
    rusage usage{};
    getrusage(RUSAGE_THREAD, &usage);
    return {usage.ru_minflt, usage.ru_majflt};
}

// Touches `bytes` of stack below the current frame so that those pages exist before the
// time-critical code needs them. noinline and the volatile writes keep the compiler from
// removing the array.
[[gnu::noinline]] void prefault_stack(std::size_t bytes) {
    const std::size_t page = static_cast<std::size_t>(sysconf(_SC_PAGESIZE));
    volatile char* const region = static_cast<volatile char*>(__builtin_alloca(bytes));
    for (std::size_t offset = 0; offset < bytes; offset += page) {
        region[offset] = 0;
    }
    region[bytes - 1] = 0;
}

int main() {
    // 1. Keep freed memory inside the process: no trimming of the heap top and no separate
    //    mmap per large block, so later malloc calls reuse pages that are already resident.
    //    mallopt returns 1 on success and 0 on error.
    const bool no_trim = mallopt(M_TRIM_THRESHOLD, -1) == 1;
    const bool no_mmap = mallopt(M_MMAP_MAX, 0) == 1;
    if (!no_trim || !no_mmap) {
        std::puts("mallopt refused a setting: freed memory may be returned to the system");
    }

    // 2. Lock everything mapped now and everything mapped later. Needs CAP_IPC_LOCK or an
    //    RLIMIT_MEMLOCK that covers the whole address space.
    if (rlimit limit{}; getrlimit(RLIMIT_MEMLOCK, &limit) == 0) {
        std::printf("RLIMIT_MEMLOCK soft limit: %llu bytes\n", static_cast<unsigned long long>(limit.rlim_cur));
    }
    if (mlockall(MCL_CURRENT | MCL_FUTURE) != 0) {
        // ENOMEM: over the limit; EPERM: no privilege and a limit of 0. The program goes on
        // unlocked here because it is a demonstration; a real-time service should stop.
        std::printf("mlockall failed: %s\n", std::strerror(errno));
    } else {
        std::puts("mlockall succeeded");
    }

    // 3. Pre-fault. With MCL_FUTURE a successful mapping is populated by the kernel, but the
    //    explicit touch also works when locking was refused, and it costs nothing afterwards.
    constexpr std::size_t stack_bytes = 256 * 1024;
    constexpr std::size_t heap_bytes = 8 * 1024 * 1024;
    prefault_stack(stack_bytes);
    std::vector<unsigned char> buffer(heap_bytes, 0);        // value-initialisation writes every byte

    // 4. Steady state: use only memory that was touched above.
    const Faults before = thread_faults();
    unsigned long checksum = 0;
    for (int round = 0; round < 100; ++round) {
        for (std::size_t index = 0; index < buffer.size(); index += 4096) {
            buffer[index] = static_cast<unsigned char>(round);
            checksum += buffer[index];
        }
        prefault_stack(stack_bytes);                         // same stack depth as before
    }
    const Faults after = thread_faults();
    std::printf("checksum %lu, minor faults %ld, major faults %ld in the steady state\n",
                checksum, after.minor - before.minor, after.major - before.major);
    return 0;
}
```

Output on Compiler Explorer: `mlockall succeeded` (its `RLIMIT_MEMLOCK` was 1019240448 bytes in one
run and 1996161024 in another: the sandbox machines differ) and
`minor faults 0, major faults 0 in the steady state`. Built with AddressSanitizer, whose allocator
replaces glibc's, the same program printed `mallopt refused a setting`: the settings are specific to
glibc's allocator, which is why their result is checked.

- `mlockall(MCL_CURRENT | MCL_FUTURE)` locks every page mapped now and later: heap growth, new
  mappings, thread stacks. With `MCL_FUTURE`, a later `mmap`, `brk` or stack growth fails if it would
  exceed the limit, so size `RLIMIT_MEMLOCK` for the whole process or grant `CAP_IPC_LOCK` (mlock(2)).
  `MCL_ONFAULT` (Linux 4.4) locks pages only as they are faulted in: less memory, but it no longer
  pre-faults anything.
- Locks are not inherited by a child of `fork` and are dropped by `execve`.
- The mlock(2) manual page describes the stack technique used here: call a function with a large
  automatic array and write to it, before the time-critical section. Thread stacks are a separate
  matter: a new thread's stack is mapped at creation, with the size of the `RLIMIT_STACK` soft limit
  at program start unless that is unlimited (pthread_create(3); 8 MiB in the run above), and with
  `MCL_FUTURE` all of it is locked and populated. For many threads set a smaller size with
  `pthread_attr_setstacksize`; `std::thread` cannot, so such threads are created with `pthread_create`.
- Heap: `M_TRIM_THRESHOLD` -1 and `M_MMAP_MAX` 0 make glibc keep freed memory in the heap and serve
  large requests from it instead of from separate mappings (mallopt(3)), so memory touched once stays
  resident. Other allocators have their own settings
  (`.claude/skills/cpp-memory-allocators/references/replacement-allocators.md`).
- `madvise(MADV_POPULATE_WRITE)` (Linux 5.14) pre-faults a range writable and reports errors, unlike
  `MAP_POPULATE`, which is best effort. Writing one byte per page works on every kernel.
- The proof is `getrusage(RUSAGE_THREAD)` before and after the steady state, or
  `perf stat -e minor-faults,major-faults -t <tid>` from outside. A count that is not zero names a
  defect: memory that was not pre-faulted, a file mapping, copy-on-write after `fork`, automatic NUMA
  balancing or transparent huge page work (`power-memory-firmware.md`).
- Huge pages, NUMA binding and the full sequence for critical memory:
  `.claude/skills/cpp-memory-allocators/references/os-memory.md`.

## 4. Timers and wake-ups without signal handlers: `timerfd`, `eventfd`, `signalfd`

Three kernel objects turn timers, cross-thread notifications and signals into readable file
descriptors, so one `epoll` loop handles all of them and no code runs in signal context.

```cpp
// C++20
// Linux: one epoll loop that waits on a periodic timer (timerfd), a wake-up from another
// thread (eventfd) and termination signals (signalfd). No signal handler runs anywhere.
#include <pthread.h>
#include <signal.h>
#include <sys/epoll.h>
#include <sys/eventfd.h>
#include <sys/signalfd.h>
#include <sys/timerfd.h>
#include <unistd.h>

#include <cerrno>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <thread>
#include <utility>

// Owns one file descriptor.
class Fd {
public:
    Fd() = default;
    explicit Fd(int fd) : fd_(fd) {}
    Fd(const Fd&) = delete;
    Fd& operator=(const Fd&) = delete;
    Fd(Fd&& other) noexcept : fd_(std::exchange(other.fd_, -1)) {}
    Fd& operator=(Fd&& other) noexcept {
        if (this != &other) {
            reset();
            fd_ = std::exchange(other.fd_, -1);
        }
        return *this;
    }
    ~Fd() { reset(); }

    [[nodiscard]] int get() const { return fd_; }
    [[nodiscard]] bool valid() const { return fd_ >= 0; }

private:
    void reset() {
        // close(2) releases the descriptor even when it reports an error and must not be retried;
        // the failure is reported, not dropped.
        if (fd_ >= 0 && close(fd_) != 0) {
            std::perror("close");
        }
        fd_ = -1;
    }
    int fd_ = -1;
};

[[nodiscard]] bool watch(const Fd& epoll, const Fd& fd) {
    epoll_event event{};
    event.events = EPOLLIN;
    event.data.fd = fd.get();
    return epoll_ctl(epoll.get(), EPOLL_CTL_ADD, fd.get(), &event) == 0;
}

int main() {
    // Block the signals in this thread before any other thread exists: threads created later
    // inherit the mask, so the signals stay pending until the signalfd is read.
    sigset_t signals;
    sigemptyset(&signals);
    sigaddset(&signals, SIGTERM);
    sigaddset(&signals, SIGINT);
    if (const int error = pthread_sigmask(SIG_BLOCK, &signals, nullptr); error != 0) {
        std::printf("pthread_sigmask: %s\n", std::strerror(error));
        return 1;
    }

    const Fd epoll(epoll_create1(EPOLL_CLOEXEC));
    const Fd timer(timerfd_create(CLOCK_MONOTONIC, TFD_NONBLOCK | TFD_CLOEXEC));
    const Fd wake(eventfd(0, EFD_NONBLOCK | EFD_CLOEXEC));
    const Fd signal_fd(signalfd(-1, &signals, SFD_NONBLOCK | SFD_CLOEXEC));
    if (!epoll.valid() || !timer.valid() || !wake.valid() || !signal_fd.valid()) {
        std::printf("setup failed: %s\n", std::strerror(errno));
        return 1;
    }

    // First expiry after 10 ms, then every 10 ms. A zero it_value would disarm the timer.
    itimerspec period{};
    period.it_value.tv_nsec = 10'000'000;
    period.it_interval.tv_nsec = 10'000'000;
    if (timerfd_settime(timer.get(), 0, &period, nullptr) != 0 ||
        !watch(epoll, timer) || !watch(epoll, wake) || !watch(epoll, signal_fd)) {
        std::printf("arming failed: %s\n", std::strerror(errno));
        return 1;
    }

    // Another thread posts three wake-ups, then asks the process to stop.
    std::jthread producer([&wake] {
        for (int message = 0; message < 3; ++message) {
            const std::uint64_t one = 1;
            // Adds 1 to the counter; a write is one system call, so it is not for a hot path.
            if (write(wake.get(), &one, sizeof(one)) != sizeof(one)) {
                return;
            }
            timespec pause{0, 15'000'000};
            static_cast<void>(nanosleep(&pause, nullptr));  // an early return only shortens the pause
        }
        if (kill(getpid(), SIGTERM) != 0) {
            std::perror("kill");                // the loop would then wait for an outside signal
        }
    });

    std::uint64_t ticks = 0;
    std::uint64_t missed = 0;
    std::uint64_t wakeups = 0;
    bool running = true;
    while (running) {
        epoll_event events[8];
        const int ready = epoll_wait(epoll.get(), events, 8, -1);
        if (ready < 0) {
            if (errno == EINTR) {
                continue;
            }
            break;
        }
        for (int index = 0; index < ready; ++index) {
            const int fd = events[index].data.fd;
            if (fd == timer.get()) {
                std::uint64_t expirations = 0;      // expirations since the last read
                if (read(fd, &expirations, sizeof(expirations)) == sizeof(expirations)) {
                    ++ticks;
                    missed += expirations - 1;      // more than 1: the loop was late
                }
            } else if (fd == wake.get()) {
                std::uint64_t posted = 0;           // the counter value; the read resets it to 0
                if (read(fd, &posted, sizeof(posted)) == sizeof(posted)) {
                    wakeups += posted;
                }
            } else if (fd == signal_fd.get()) {
                signalfd_siginfo info{};
                if (read(fd, &info, sizeof(info)) == sizeof(info)) {
                    std::printf("signal %u from pid %u: stopping\n", info.ssi_signo, info.ssi_pid);
                    running = false;
                }
            }
        }
    }
    std::printf("timer ticks %llu (missed %llu), wake-ups %llu\n", static_cast<unsigned long long>(ticks),
                static_cast<unsigned long long>(missed), static_cast<unsigned long long>(wakeups));
    return 0;
}
```

Output on Compiler Explorer: `signal 15 from pid 2: stopping` and `timer ticks 4 (missed 0), wake-ups 3`.

| Object | Read returns | Details that matter |
|---|---|---|
| `timerfd` | a 64-bit count of expirations since the last read | A count above 1 means the loop missed periods: record it. `TFD_TIMER_ABSTIME` arms an absolute time. Use `CLOCK_MONOTONIC`; `CLOCK_REALTIME` jumps when the clock is set |
| `eventfd` | the 64-bit counter, which is then reset to 0 (with `EFD_SEMAPHORE`: 1, and the counter is decremented) | A write adds to the counter and wakes the reader. Several posts before a read are merged into one wake-up |
| `signalfd` | one `signalfd_siginfo` per pending signal | The signals must be blocked first, in every thread, or the default action still happens. `SIGKILL` and `SIGSTOP` cannot be received this way |

Where these belong on a low-latency system:

- Each wait and each read is a system call, and a wake-up from `epoll_wait` includes a scheduler
  wake-up and possibly an idle-state exit. That is fine for the control plane: timers, shutdown,
  configuration changes, a housekeeping thread.
- The hot thread does not block in `epoll_wait`. It spins on its queue or its NIC and, if it must
  notice control events, checks a flag or polls with a zero timeout every N iterations. A writer that
  wants to wake a busy-polling thread does not need `eventfd` at all: the thread is already looking.
- For a periodic thread with a deadline, `clock_nanosleep` with `TIMER_ABSTIME` on the thread itself
  has one wake-up path less than `timerfd` plus `epoll`; the measured loop is in
  `verifying-isolation.md`.
- I/O event loops (`epoll` modes, `io_uring`) are covered in
  `.claude/skills/cpp-low-latency-networking/references/event-loops-epoll-io-uring.md`.

## 5. Privileges and limits

```cpp
// C++20
// Linux: what is this process allowed to do? Effective capabilities (capget), the resource
// limits that stand in for them, and a PM QoS request that keeps CPUs out of deep idle states.
#include <fcntl.h>
#include <linux/capability.h>
#include <sys/resource.h>
#include <sys/syscall.h>
#include <unistd.h>

#include <cerrno>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <utility>

// True if the calling thread has `capability` in its effective set.
[[nodiscard]] bool has_capability(int capability) {
    __user_cap_header_struct header{};
    header.version = _LINUX_CAPABILITY_VERSION_3;       // 64-bit sets in two 32-bit words
    header.pid = 0;                                     // the calling thread
    __user_cap_data_struct data[_LINUX_CAPABILITY_U32S_3] = {};
    if (syscall(SYS_capget, &header, data) != 0) {
        return false;
    }
    const auto word = static_cast<unsigned>(capability) / 32U;
    const auto bit = static_cast<unsigned>(capability) % 32U;
    return (data[word].effective & (1U << bit)) != 0;
}

void print_limit(const char* name, int resource) {
    rlimit limit{};
    if (getrlimit(resource, &limit) != 0) {
        return;
    }
    if (limit.rlim_cur == RLIM_INFINITY) {
        std::printf("%-16s unlimited\n", name);
    } else {
        std::printf("%-16s %llu\n", name, static_cast<unsigned long long>(limit.rlim_cur));
    }
}

// Holds a CPU latency QoS request for as long as the object lives. The kernel keeps the request
// only while the file is open, and drops it when the process exits, however it exits.
class CpuLatencyRequest {
public:
    explicit CpuLatencyRequest(std::int32_t max_exit_latency_us)
        : fd_(open("/dev/cpu_dma_latency", O_WRONLY | O_CLOEXEC)) {
        if (fd_ >= 0 &&
            write(fd_, &max_exit_latency_us, sizeof(max_exit_latency_us)) != sizeof(max_exit_latency_us)) {
            const int write_error = errno;      // reported by the caller through active() and errno
            release();
            errno = write_error;
        }
    }
    CpuLatencyRequest(const CpuLatencyRequest&) = delete;
    CpuLatencyRequest& operator=(const CpuLatencyRequest&) = delete;
    CpuLatencyRequest(CpuLatencyRequest&& other) noexcept : fd_(std::exchange(other.fd_, -1)) {}
    CpuLatencyRequest& operator=(CpuLatencyRequest&&) = delete;
    ~CpuLatencyRequest() { release(); }
    [[nodiscard]] bool active() const { return fd_ >= 0; }

private:
    // Closing the file ends the request. close(2) releases the descriptor even when it reports an
    // error; the failure is reported, not dropped.
    void release() {
        if (fd_ >= 0 && close(fd_) != 0) {
            std::perror("close /dev/cpu_dma_latency");
        }
        fd_ = -1;
    }

    int fd_;
};

int main() {
    std::printf("CAP_SYS_NICE  (real-time policies, any affinity): %s\n", has_capability(CAP_SYS_NICE) ? "yes" : "no");
    std::printf("CAP_IPC_LOCK  (lock memory beyond the limit):     %s\n", has_capability(CAP_IPC_LOCK) ? "yes" : "no");
    std::printf("CAP_NET_ADMIN (network administration):         %s\n", has_capability(CAP_NET_ADMIN) ? "yes" : "no");
    std::printf("CAP_PERFMON   (perf_event_open):                 %s\n", has_capability(CAP_PERFMON) ? "yes" : "no");
    std::printf("CAP_BPF       (privileged BPF operations):       %s\n", has_capability(CAP_BPF) ? "yes" : "no");

    print_limit("RLIMIT_RTPRIO", RLIMIT_RTPRIO);       // highest real-time priority without CAP_SYS_NICE
    print_limit("RLIMIT_MEMLOCK", RLIMIT_MEMLOCK);     // bytes that may be locked without CAP_IPC_LOCK
    print_limit("RLIMIT_RTTIME", RLIMIT_RTTIME);       // microseconds of real-time CPU without blocking
    print_limit("RLIMIT_STACK", RLIMIT_STACK);

    // Ask for idle states whose exit latency is 0: in practice, polling idle. The device node is
    // normally writable by root only.
    const CpuLatencyRequest request(0);
    if (request.active()) {
        std::puts("CPU latency QoS request of 0 us is active until this process ends");
    } else {
        std::printf("/dev/cpu_dma_latency: %s\n", std::strerror(errno));
    }
    return 0;
}
```

Output on Compiler Explorer: every capability `no`, `RLIMIT_RTPRIO 0`, `RLIMIT_MEMLOCK` about 1 or
2 GB depending on the sandbox machine, `RLIMIT_RTTIME unlimited`, `RLIMIT_STACK 8388608`, and
`/dev/cpu_dma_latency: No such file or directory`.

| Need | Capability (capabilities(7)) | Without the capability |
|---|---|---|
| Real-time policy, raising priority, affinity of other processes | `CAP_SYS_NICE` | `RLIMIT_RTPRIO` above 0 allows real-time priorities up to the limit for the process's own threads |
| Locking memory | `CAP_IPC_LOCK` | `RLIMIT_MEMLOCK` bytes may be locked |
| `perf_event_open`, BPF operations with performance implications | `CAP_PERFMON` (Linux 5.8) | `kernel.perf_event_paranoid` (default 2) limits what unprivileged users may measure |
| Privileged BPF operations | `CAP_BPF` (Linux 5.8) | not available |
| Network administration (NIC settings, some socket options) | `CAP_NET_ADMIN` | not available |
| `/dev/cpu_dma_latency` | none: file permissions of the device node | usually root only |

- Grant the narrowest thing. A service manager can give one capability and one limit to one service
  (systemd: `AmbientCapabilities=`, `LimitRTPRIO=`, `LimitMEMLOCK=`, `CPUAffinity=`); a container
  runtime can add one capability (`virtualization-and-containers.md`). None of that is done by the
  program or by a build.
- Capabilities are per thread. The check above reads the calling thread's effective set through the
  raw `capget` system call; libcap is the usual library when more than a check is needed.
- The latency QoS request in the example is the per-process way to keep CPUs out of deep idle states
  (`power-memory-firmware.md`, section 1). It is machine-wide in effect while the process runs: every
  CPU is affected, so it is a deployment decision, visible in the code.

## 6. cgroup v2 from user space

A process in a container or under a service manager lives in a cgroup that can stop it (CPU quota),
reclaim from it (memory) or confine it (cpuset), whatever the code does. Reading its own limits at
start-up, and its throttling counters while running, turns a mysterious tail into a logged fact.

```cpp
// C++20
// Linux, cgroup v2: find the cgroup this process is in and read the limits and the
// throttling counters that explain latency inside a container.
#include <filesystem>
#include <fstream>
#include <iostream>
#include <optional>
#include <sstream>
#include <string>
#include <string_view>

namespace fs = std::filesystem;

// The cgroup v2 entry of /proc/self/cgroup is the line "0::<path>". A v1-only or hybrid
// system has other lines ("<id>:<controllers>:<path>") and may have no "0::" line.
[[nodiscard]] std::optional<fs::path> own_cgroup_directory() {
    std::ifstream file("/proc/self/cgroup");
    for (std::string line; std::getline(file, line);) {
        constexpr std::string_view prefix = "0::";
        if (line.starts_with(prefix)) {
            // Inside a cgroup namespace (the usual container set-up) the path is "/" and the
            // files are directly under the mount point. A path that starts with "/.." means the
            // process sits in a cgroup outside the root of its cgroup namespace
            // (cgroup_namespaces(7)): its files cannot be reached from here.
            const fs::path relative = fs::path(line.substr(prefix.size())).relative_path();
            if (!relative.empty() && *relative.begin() == "..") {
                return std::nullopt;
            }
            return fs::path("/sys/fs/cgroup") / relative;
        }
    }
    return std::nullopt;
}

[[nodiscard]] std::optional<std::string> read_file(const fs::path& path) {
    std::ifstream file(path);
    if (!file) {
        return std::nullopt;                 // controller not enabled for this cgroup, or v1
    }
    std::ostringstream text;
    text << file.rdbuf();
    return text.str();
}

// Value of one key in a flat-keyed file such as cpu.stat ("key value" per line).
[[nodiscard]] std::optional<unsigned long long> flat_value(const std::string& text, std::string_view key) {
    std::istringstream lines(text);
    std::string name;
    unsigned long long value = 0;
    while (lines >> name >> value) {
        if (name == key) {
            return value;
        }
    }
    return std::nullopt;
}

int main() {
    const std::optional<fs::path> directory = own_cgroup_directory();
    if (!directory) {
        std::cout << "no reachable cgroup v2 directory for this process\n";
        return 0;
    }
    std::cout << "cgroup directory: " << directory->string() << '\n';

    for (const char* name : {"cpu.max", "cpu.weight", "cpuset.cpus.effective", "cpuset.mems.effective",
                             "memory.max", "memory.high", "memory.swap.max", "memory.current"}) {
        const std::optional<std::string> text = read_file(*directory / name);
        std::cout << name << ": " << (text ? *text : std::string("not available\n"));
    }

    // cpu.stat: nr_throttled and throttled_usec count the periods in which the quota of cpu.max
    // ran out and the time the group then spent stopped. Read it twice and subtract.
    if (const std::optional<std::string> stat = read_file(*directory / "cpu.stat")) {
        const auto periods = flat_value(*stat, "nr_periods");
        const auto throttled = flat_value(*stat, "nr_throttled");
        const auto stopped = flat_value(*stat, "throttled_usec");
        if (periods && throttled && stopped) {
            std::cout << "periods " << *periods << ", throttled in " << *throttled << ", stopped for "
                      << *stopped << " us in total\n";
        } else {
            std::cout << "cpu.stat has no throttling counters: the cpu controller is not enabled here\n";
        }
    }

    // memory.events: "high" counts reclaim forced by memory.high, "max" hits of memory.max,
    // "oom_kill" processes killed in this cgroup.
    if (const std::optional<std::string> events = read_file(*directory / "memory.events")) {
        std::cout << "memory.events:\n" << *events;
    }
    return 0;
}
```

On Compiler Explorer the sandbox places the process in a cgroup outside its own cgroup namespace
(`/proc/self/cgroup` reads `0::/../../...`), so the program prints
`no reachable cgroup v2 directory for this process`; the file reading was therefore not exercised
there. In an ordinary container the path is `/` and the files are directly under `/sys/fs/cgroup`.

What the files mean (`Documentation/admin-guide/cgroup-v2.rst`):

| File | Meaning | Latency consequence |
|---|---|---|
| `cpu.max` | `$MAX $PERIOD` in microseconds, default `max 100000`: the group may run `$MAX` in each period | When the quota is used up, **every thread of the group is stopped until the next period**. Applies to fair-class threads |
| `cpu.stat` | `nr_periods`, `nr_throttled`, `throttled_usec` (and `nr_bursts`, `burst_usec`) when the cpu controller is enabled | `nr_throttled` rising is the proof of quota stalls |
| `cpu.max.burst` | default 0: unused quota that may be carried over | smooths bursts, does not remove the limit |
| `cpu.weight` | 1 to 10000, default 100: share under contention | no stall by itself |
| `cpuset.cpus.effective`, `cpuset.mems.effective` | CPUs and memory nodes the group may really use | the allowed affinity mask comes from here |
| `memory.max` | hard limit; at the limit the OOM killer runs in the group | a kill, not a slowdown |
| `memory.high` | above it the group's processes are throttled and put under heavy reclaim | allocation-time stalls; `memory.events` `high` counts them |
| `memory.min` | memory that is never reclaimed from the group | protects the page cache and anonymous memory of a critical service |
| `memory.swap.max` | 0 forbids swap for the group | |
| `cpu.pressure`, `memory.pressure`, `io.pressure` | pressure stall information: the share of time tasks were delayed for lack of the resource | one number to alert on |

- Limits are hierarchical: a parent's `cpu.max` or `memory.max` also applies. A complete check walks
  up to the root of the visible hierarchy.
- Writing these files is administration (root, or a delegated subtree owned by the service manager).
  A process may move its own threads between cgroups of a threaded subtree it has write access to
  (`cgroup.threads`; cpu, cpuset, perf_event and pids are the threaded controllers), which is how a
  supervisor puts only the critical threads into an isolated cpuset partition.
- The cgroup v2 cpu controller manages fair-class tasks. On kernels built with
  `CONFIG_RT_GROUP_SCHED` it can be enabled only when all real-time processes are in the root cgroup;
  the document describes the limitation. Do not expect `cpu.max` to bound a `SCHED_FIFO` thread.
- cgroup v1 used different names (`cpu.cfs_quota_us`, `cpu.cfs_period_us`,
  `memory.limit_in_bytes`); the kernel documentation calls the v1 cpuset interface deprecated. Check
  which hierarchy is mounted before reading: on a v1-only or hybrid system there may be no `0::` line.

## Sources

man-pages (man7.org, fetched 2026-11-27): sched_setaffinity(2), pthread_setaffinity_np(3),
CPU_SET(3), getcpu(2), mlock(2), mallopt(3), madvise(2), mmap(2), getrusage(2), getrlimit(2),
timerfd_create(2), eventfd(2), signalfd(2), epoll_wait(2), pthread_sigmask(3), clock_nanosleep(2),
capabilities(7), cgroups(7), cgroup_namespaces(7), pthread_create(3), pthread_attr_setstacksize(3), pthread_attr_setaffinity_np(3),
vdso(7). Linux 7.3:
`Documentation/admin-guide/cgroup-v2.rst`, `Documentation/power/pm_qos_interface.rst`,
`Documentation/admin-guide/sysctl/kernel.rst` (`perf_event_paranoid`),
`Documentation/scheduler/sched-deadline.rst` (cgroup v1 cpuset marked deprecated),
`Documentation/admin-guide/cputopology.rst`, `Documentation/accounting/psi.rst`,
`include/uapi/linux/capability.h`. systemd.exec(5) for the directive names.
