# Domain 6 — Event-Driven and Real-Time Systems

Linux interfaces. Boot parameters, IRQ affinity, real-time priorities and memory locking limits are
machine configuration: they need privileges and are applied by the user or an administrator, not
as a side effect of a build or test. No latency figure is quoted
here without a source; measure on the target (`rtla timerlat`, HdrHistogram).

## Kernel I/O interfaces

- `io_uring`: submission ring (SQ) and completion ring (CQ) in shared memory;
  `io_uring_prep_recv` / `io_uring_prep_send` / `io_uring_prep_read`;
  `IORING_SETUP_SQPOLL` gives a kernel-side polling thread, so submission needs
  no system call while that thread is awake (after `sq_thread_idle` it sets
  `IORING_SQ_NEED_WAKEUP` and the application must call `io_uring_enter`);
  registered buffers (`io_uring_register_buffers`) are mapped into the kernel
  and locked in memory once (charged to `RLIMIT_MEMLOCK`) instead of on every
  request, and are used with the fixed opcodes (`IORING_OP_READ_FIXED`,
  `IORING_OP_WRITE_FIXED`); registered files let the kernel keep a long-term
  reference instead of taking one per operation.
- `epoll`: `EPOLLET` (edge-triggered, one notification per state change),
  `EPOLLONESHOT` (auto-disarm after delivery), `EPOLLEXCLUSIVE` (prevent
  thundering herd on accept); `epoll_wait` with timeout = 0 for busy-polling.
- Reactor pattern: a single thread dispatches events to handlers; no
  thread-safety required in handlers; a handler must not block.
- Proactor pattern: the OS performs the async I/O and notifies completion with
  the result already in the buffer; `io_uring` is the native Linux proactor.

## LMAX Disruptor pattern

- Ring buffer of pre-allocated entries; a sequence number per slot; no locks on
  the critical path; consumers track their own sequence; a single producer
  claims a slot by advancing a plain counter, multiple producers by CAS on the
  sequence counter.
- Single-writer principle: one thread writes a field — no synchronization needed
  for that field even in a concurrent system.
- Memory layout: all entries on contiguous memory; consumers stride through cache
  predictably; false sharing is avoided by padding the sequence counters (the
  Java `Sequence` class has padding fields on both sides of its value) and by
  not letting independently written state share a cache line.
- Wait strategies: `BusySpinWaitStrategy` (spins, a full core),
  `YieldingWaitStrategy` (spins 100 times, then yields),
  `BlockingWaitStrategy` (the default; lock and condition variable, lowest CPU
  use, slowest wake-up).

## Real-time scheduling on Linux

- `SCHED_FIFO`: fixed priority, no time slicing, runs until it blocks, yields or
  is preempted by a higher-priority thread; requires `CAP_SYS_NICE` or a
  non-zero `RLIMIT_RTPRIO`. The defaults are `sched_rt_runtime_us` = 950000 of
  `sched_rt_period_us` = 1000000. Up to Linux 6.11 they throttled real-time
  tasks to leave 5% of each second to the rest; from 6.12 a per-CPU "fair
  server" (50 ms in every 1000 ms, `kernel/sched/deadline.c`) runs waiting
  normal tasks, and on a kernel without `CONFIG_RT_GROUP_SCHED` the value no
  longer throttles: it "only serves for admission control of deadline tasks"
  (`Documentation/scheduler/sched-rt-group.rst`, wording since 6.14). A
  spinning real-time thread therefore gives way to normal tasks waiting on its
  CPU; on an isolated CPU with nothing else runnable there is none.
- `SCHED_RR`: round-robin with a time quantum within a priority level.
- `SCHED_DEADLINE`: EDF with `runtime`, `deadline`, `period` parameters
  (runtime ≤ deadline ≤ period); an admission test rejects a task set that
  cannot be scheduled, and a task that overruns its runtime is throttled, so
  an admitted task gets `runtime` of CPU in every `period`.
- CPU isolation: `isolcpus=3,4` kernel boot parameter removes CPUs from the
  general scheduler balancing (fixed until reboot; cpusets do the same at run
  time); `nohz_full=3,4` stops the tick on those CPUs whenever possible (kernel
  built with `CONFIG_NO_HZ_FULL`); `rcu_nocbs=3,4` moves RCU callbacks off them.
- IRQ affinity: `/proc/irq/N/smp_affinity_list` (a CPU list; `smp_affinity` is
  the same as a bitmask) — move NIC interrupts off the isolated real-time
  core. Where `irqbalance` runs, put those IRQs on its banned list
  (`--banirq`); it leaves banned IRQs to manual settings.
- Priority inversion: a high-priority thread blocks on a mutex held by a
  low-priority thread; use a `PTHREAD_PRIO_INHERIT` mutex protocol to propagate
  priority to the holder.
- `mlockall(MCL_CURRENT | MCL_FUTURE)`: locks all pages, prevents page faults;
  call before entering the real-time loop, and pre-fault the memory you will
  touch; verify with `grep VmLck /proc/<pid>/status` (locked memory is `VmLck`;
  `VmPin` is a different counter). Ways to pre-fault: `mmap` with `MAP_POPULATE`
  populates the page tables of a mapping (best effort: the call does not fail
  when it cannot); `madvise(MADV_POPULATE_WRITE)` (Linux 5.14) faults a range
  in writable; writing one byte per page works everywhere. `MCL_ONFAULT`
  (Linux 4.4) locks pages only as they are faulted in, so it does not pre-fault.
  Count what is left with `perf stat -e minor-faults,major-faults` over the
  steady state: the target is zero.

## Busy-wait and hybrid-wait patterns

- Pure busy-wait: the thread spins checking the condition; lowest latency
  (the reaction time is one loop iteration plus the transfer of the cache line that changed); 100% CPU core consumed; acceptable for a dedicated
  isolated core.
- Hybrid wait: spin for N iterations, then `sched_yield()` or `usleep(0)` or
  `pthread_cond_timedwait` with a short timeout; trades latency for CPU
  efficiency.
- `_mm_pause()` in spin loops: on x86 it reduces power and avoids the
  memory-order-violation penalty the processor otherwise pays when the loop
  exits; `asm volatile("yield" ::: "memory")` on ARM.

## PREEMPT_RT

- `CONFIG_PREEMPT_RT`: replaces `spinlock_t` and similar locks with preemptible,
  priority-inheriting rtmutex-based locks and forces threaded interrupt
  handlers, making almost all kernel code preemptible. In the mainline kernel
  since Linux 6.12 (November 2024); before that an out-of-tree patch set.
- Use when you need bounded scheduling latency in kernel paths; measure what it
  achieves on your hardware with the kernel's own tools: `rtla timerlat`
  ("measures the IRQ and thread timer latency"), `rtla osnoise` for
  interference from the kernel, and the `hwlat` tracer for firmware
  interrupts (SMIs), which no kernel setting removes.
- Without RT, a standard kernel can delay a runnable high-priority thread for
  as long as interrupt handlers and non-preemptible lock-holding code run.
