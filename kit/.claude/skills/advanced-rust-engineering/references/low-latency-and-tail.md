# Domain 9 — Low Latency and Tail Discipline

Read this when the requirement is a deadline rather than throughput, and for any
question about p99/p999 behavior.

## The latency budget

Every latency-sensitive design starts by writing the budget down and decomposing it.
Without a decomposition, optimization is guesswork.

The numbers below are an invented example of the form, not measurements:

```
target: 50 µs p99, wire-in to wire-out

  NIC + kernel RX .............. 8 µs   (measured, not assumed)
  parse and validate ........... 4 µs   (allocation-free, SoA layout)
  book update .................. 6 µs   (cache-resident, no locks)
  strategy decision ............ 12 µs  (the only place we can spend)
  encode ....................... 3 µs   (fixed-size buffer, no format!)
  kernel TX + NIC .............. 9 µs
  ------------------------------------
  sum .......................... 42 µs
  headroom ..................... 8 µs   (16%: absorbs jitter, not a place to spend)
```

Rules that follow from having a budget: every component gets a number before it gets
code; the sum plus headroom must fit; and any change that moves a component's number is
a design change requiring re-measurement. Add the queueing delay from the section below
to the sum.

The stage numbers are budgets to design against, not percentiles to add up: percentiles
do not add. For stage times that are never negative, the end-to-end p99 is at least the
largest stage p99. It equals the sum of the stage p99s when the stages are slow on the
same requests, and it can be larger than that sum when they are slow on different ones:
with two independent stages, one of them is past its own p99 on almost 2% of requests,
and when those excursions are long, the total is past the sum of the two p99s on almost
2% of requests too. So keep the stage budgets summed below the target, and accept the
design only on the p99 measured end to end.

## What costs time on a hot path

The mechanisms, in the order a review should look for them. Each one names the tool
that shows it and the reference that covers the fix.

| Cost | Why it costs | How to see it | Fix lives in |
| --- | --- | --- | --- |
| Heap allocation | The allocator's fast path is work; its slow path can take a lock or ask the kernel for memory | An allocation-count test (below), `dhat` | `memory-and-allocation.md`, "Hidden allocations on a hot path" |
| System call | Kernel entry and exit, and the cache and TLB disturbance that follow | `strace -c -f`, `perf trace -s` | `schedulers-and-os.md` |
| Page fault | The kernel has to map a page before the access can finish | `perf stat -e page-faults` | Prefault and `mlockall`, below |
| Lock wait | A contended lock puts the thread to sleep; waking it needs the scheduler | Off-CPU stacks ending in `futex_wait` (`offcputime`, `perf sched`), `perf trace -s` (count and time of `futex`), `perf stat -e context-switches`; not `perf lock`, which reports kernel lock types only (perf-lock(1)) | `concurrency-and-memory-model.md`, "Locks" |
| Cache and TLB miss | The load waits for a slower cache level or for memory | `perf stat -d` (add a second `-d` for the TLB events) | `memory-and-allocation.md`, "Cache-conscious layout" |
| Branch misprediction | The pipeline is flushed and refilled | `perf stat -e branches,branch-misses` | `compiler-and-codegen.md`, "Hints" |
| Dynamic dispatch | An indirect call, and no inlining through it | `perf record` shows the callee as a separate frame; read the assembly | `traits-and-type-system.md`, "Dispatch" |
| False sharing | Two cores write the same cache line and take it from each other | `perf c2c record`, `perf c2c report` | `memory-and-allocation.md`, "Alignment and false sharing" |
| Copies | A large value moved or cloned per message | `perf record` shows `memcpy`/`memmove`; `size_of` of the hot types | Pass by reference; `bytes::Bytes` for shared payloads |

Figures that have a source. They give the order of magnitude of each mechanism on the
named hardware; they are not a budget for other hardware:

| Event | Figure | Source, hardware, year |
| --- | --- | --- |
| Load from the L1 data cache | 4 cycles at best (Skylake Client); 5 (Ice Lake Client) | Intel 64 and IA-32 Architectures Optimization Reference Manual, 248966-051US, October 2026, tables 2-16 and 2-9 |
| Load from L2 | 12 cycles (Skylake Client); 13 (Ice Lake Client) | Same tables |
| Load from L3 | 44 cycles (Skylake Client) | Table 2-16 |
| Load from main memory | 100 ns | Jeff Dean, "Numbers Everyone Should Know", LADIS 2009 keynote; order of magnitude for 2009 servers, no machine named |
| Branch misprediction | 15 to 20 clock cycles on Intel Haswell, Broadwell and Skylake; about 18 on AMD Zen 1 to 3; 15 to 18 on Zen 4; 15 to 25 on Zen 5 | Agner Fog, "The microarchitecture of Intel, AMD, and VIA CPUs", edition of 2026-05-23, sections 3.8 and 3.13. The Intel manual above says "about 20 cycles" (section 22.5.6.1) |
| Uncontended atomic read-modify-write (`lock add` on memory) | 18 clock cycles on Intel Skylake and Skylake-X; about 8 on AMD Zen 3 and Zen 4 | Agner Fog, "Instruction tables", edition of 2025-09-20 |
| One `PAUSE` (what `std::hint::spin_loop()` compiles to on x86-64 with rustc 1.100) | About 10 cycles before Skylake; up to 140 cycles on Skylake Client | Intel manual above, section 2.7.4 |
| Mutex lock and unlock, uncontended | 25 ns | Dean, 2009, as above |
| Round trip inside one datacenter | 500 µs | Dean, 2009, as above |
| System call, page fault, context switch | No citable figure that holds across kernels: the cost depends on the kernel version and its security mitigations | Measure on the target, below |

How to measure them on the target machine:

- **A single operation** (an atomic, a lock, an allocation, a call): a criterion or
  divan benchmark with `std::hint::black_box`, on a pinned and otherwise idle core
  (`performance-tuning.md` has the template).
- **Cycles and misses per operation**: `perf stat -e cycles,instructions,branches,branch-misses`
  and `perf stat -d` over a benchmark binary that runs the operation a known number of
  times; divide.
- **Instruction counts that do not depend on machine load**: `gungraun` (the successor
  of `iai-callgrind`), which runs the benchmark under Valgrind's Callgrind.
- **System calls**: `perf trace -s` gives calls and time per syscall for the real
  process; `strace -c` gives counts but slows the process down.
- **The whole path**: the latency histogram in the next section.

## Where tail latency comes from

A checklist of sources. How large each one is depends on the machine and the kernel:
the last column is how to find out.

| Source | Mitigation | How to see it |
| --- | --- | --- |
| cgroup CPU throttling (a stop of up to the rest of the quota period, 100 ms by default) | Size threads to quota; raise or remove the quota | `nr_throttled` and `throttled_usec` in the cgroup's `cpu.stat` |
| Allocator slow path | Preallocate, arenas, pooling; compare allocators under the real load | Allocation-count test; latency histogram with and without the allocation |
| Page faults (first touch, THP compaction, swap) | Prefault, `mlockall`, explicit hugepages, THP off | `perf stat -e page-faults` |
| Batch work on the hot thread (metric flush, log rotation) | Move off the hot thread; rate-limit; preallocate buffers | `perf record` on the hot thread during a spike |
| Lock convoy / contention | Shard, shrink critical sections, never lock across I/O | Off-CPU stacks ending in `futex_wait`; `perf stat -e context-switches`; a counting wrapper that names the lock (`.claude/skills/rust-lock-free-concurrency/references/locks.md`) |
| Scheduler preemption and migration | Pin threads, isolate cores, raise priority | `perf sched latency`; `perf stat -e context-switches,cpu-migrations` |
| Interrupt handling on the hot core | IRQ affinity away from hot cores | `/proc/interrupts`, read twice and compared |
| Queueing at high utilization (grows without bound near ρ=1) | Capacity headroom; shed load | Queue-wait time recorded separately from service time |
| TCP behavior (Nagle, delayed ACK, retransmit) | `TCP_NODELAY`; `TCP_QUICKACK` (not permanent: tcp(7) says it has to be set again) | A packet capture on the path |
| Log/telemetry on the hot path | Sample; ring buffer; format off-thread | `perf record`; the allocation-count test |

Note what is *not* on the list: the language. Rust has no GC pause; the tail comes from
the allocator, the kernel, and queueing. Directing effort there rather than at
micro-optimizing the compute is what separates a p999 fix from a mean-latency fix.

## Measuring the tail

An average hides the tail, and so does a percentile that is too low: with fan-out, a
request that touches 100 backends meets at least one response slower than their p99
in 63% of cases (1 − 0.99^100).
Report p50, p99, p99.9, p99.99 and the maximum, with the number of samples. A
percentile needs samples beyond it to mean anything: p99.99 of 10,000 samples is one
value, so collect at least ten times as many as the percentile implies.

Two rules decide whether the numbers can be trusted:

- **Measure from the intended start time.** A loop that starts its clock when it gets
  round to sending the next request stops measuring during a stall, so one stall is
  counted once instead of once per request that should have been in flight
  (coordinated omission, `performance-tuning.md`). Either drive the load on a fixed
  schedule and time from the scheduled instant, as below, or record with
  hdrhistogram's `record_correct(value, interval)`, which fills in the missing samples.
- **Record into a histogram with fixed memory**, not into a `Vec` to sort later:
  recording must not allocate or the measurement disturbs the path it measures.

```rust
// edition 2024, stable; Cargo.toml: hdrhistogram = "7"
use hdrhistogram::Histogram;
use std::time::{Duration, Instant};

/// Runs `operation` at a fixed rate and returns the latency histogram in nanoseconds.
///
/// Latency is measured from the time each call was due, not from the time it started,
/// so a stall is charged to every call that had to wait behind it.
fn measure(
    count: u64,
    period: Duration,
    mut operation: impl FnMut(),
) -> Result<Histogram<u64>, Box<dyn std::error::Error>> {
    // 1 ns to 10 s at 3 significant digits: fixed memory, no allocation while recording.
    let mut latency = Histogram::<u64>::new_with_bounds(1, 10_000_000_000, 3)?;
    let start = Instant::now();
    for i in 0..count {
        let due = start + period.saturating_mul(u32::try_from(i)?);
        // Busy-wait: sleeping would add the scheduler's wake-up delay to every sample.
        while Instant::now() < due {
            std::hint::spin_loop();
        }
        operation();
        let nanos = u64::try_from(due.elapsed().as_nanos())?;
        // A value above the upper bound is clamped instead of lost: the tail is the point.
        latency.saturating_record(nanos);
    }
    Ok(latency)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut sink = 0_u64;
    let latency = measure(20_000, Duration::from_micros(50), || {
        sink = std::hint::black_box(sink.wrapping_mul(31).wrapping_add(7));
    })?;
    for (name, quantile) in [
        ("p50", 0.50),
        ("p99", 0.99),
        ("p99.9", 0.999),
        ("p99.99", 0.9999),
    ] {
        println!("{name:>7} {:>9} ns", latency.value_at_quantile(quantile));
    }
    println!(
        "    max {:>9} ns   ({} samples)",
        latency.max(),
        latency.len()
    );
    Ok(())
}
```

Built, run, linted and checked with rustfmt on Rust 1.100.1 with hdrhistogram 7.6.0. On
the shared Playground machine one release-mode run (Rust 1.100.0) printed a p50 of 50 ns,
a p99 of 74 ns and a p99.9 of 584,191 ns: four orders of magnitude between the median
and the tail, from the machine and not from the operation. That is the jitter test of the last section, and
the reason a mean says nothing here. The `Instant::now()` calls are part of what is
measured; `performance-tuning.md` covers their cost.

## Queueing: why 80% utilization is not 80% fine

For M/M/1 (Poisson arrivals, exponential service times, one server), mean time waiting
in the queue is ρ/(1−ρ) service times. Doubling load from 40% to 80% does not
double queue delay — it multiplies it by six.

```
 ρ = utilization        wait multiple of service time
 0.50 ......... 1.0
 0.70 ......... 2.3
 0.80 ......... 4.0
 0.90 ......... 9.0
 0.95 ......... 19.0
 0.99 ......... 99.0
```

Three operational consequences: capacity planning targets a utilization, not a
throughput; service times more variable than exponential make it worse than this table
(for M/G/1 the Pollaczek–Khinchine formula multiplies the wait by (1+C²)/2, where C is
the coefficient of variation of the service time; C = 1 gives the table); and shedding load is a latency
control, not just an availability control.

## Allocation-free hot paths

The target on a deadline path is zero allocations per operation in steady state. The
techniques, in the order to apply them:

1. Preallocate every buffer at startup, sized from a measured distribution.
2. Reuse buffers across operations (`clear()` keeps capacity).
3. `ArrayVec`/`SmallVec` for bounded collections.
4. Arena per request or per batch, reset at the boundary.
5. Object pools for expensive-to-construct items, with a hard cap so a burst cannot
   grow the pool without bound.
6. Assert it: a test that counts allocations and fails at anything above zero.

```rust
// Installed only in the test binary (or behind a Cargo feature that only tests enable), so
// the shipped binary keeps its normal allocator.
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

// Relaxed is enough: the count is read after the measured code has finished.
pub static ALLOCS: AtomicUsize = AtomicUsize::new(0);

pub struct Counting;

// SAFETY: both methods forward their arguments unchanged to `System`, which upholds
// the `GlobalAlloc` contract; the counter does not touch the allocation.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: the caller upholds `alloc`'s contract for `layout`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` and `layout` come from a matching `alloc` through this wrapper.
        unsafe { System.dealloc(ptr, layout) }
    }
}
```

Install it with `#[global_allocator] static A: Counting = Counting;` in the test binary.
`realloc` and `alloc_zeroed` are not overridden, so `GlobalAlloc`'s default versions
route through `alloc` and are counted too. The test then reads the counter before and
after the hot function and asserts the delta is zero; the counter is process-wide, so
run that test alone (other test threads allocate). This catches the regression a
benchmark on a noisy CI runner can miss.

## Cache-conscious layout for deadlines

Compute the working set and compare it to the L1 and L2 data-cache sizes of the target
CPU (`lscpu` prints them). A hot loop whose working set does not fit is likely
memory-bound; confirm with cache-miss counters, and then the fix is layout, not
instruction-level tuning. See the AoS/SoA diagram in
`memory-and-allocation.md`.

Prefetching is a real but narrow tool: when the access pattern is known several
iterations ahead (walking an index list), a software prefetch a few iterations ahead
can hide the miss. On x86-64 it is `core::arch::x86_64::_mm_prefetch`; it is
microarchitecture-sensitive, and must be measured — an unhelpful prefetch pollutes the
cache and costs.

## Busy-poll versus park

| | Busy-poll | Park/wake |
| --- | --- | --- |
| Wake latency | No syscall and no scheduler on the wake path | A wake-up syscall plus the scheduler; measure on the target |
| CPU cost | One core, always | Proportional to work |
| Power/thermal | High; can lower turbo for neighbors | Low |
| Fairness | Starves colocated work | Cooperative |

The pragmatic middle is a **hybrid**: spin for a bounded number of iterations (tuned to
the measured inter-arrival distribution), then park. `std::hint::spin_loop()` inside
the spin emits the processor's spin-wait hint, which std documents as
letting the CPU save power or switch hyper-threads. State the spin bound and how it was
chosen; std's own advice is to end a spin loop after a finite number of iterations with
a blocking call.

Tune the bound in time, not in iterations. On x86-64 the hint is the `PAUSE`
instruction (checked in the assembly from rustc 1.100), and Intel's optimization
manual gives its latency as about 10 cycles on microarchitectures before Skylake and
up to 140 cycles on Skylake Client (section 2.7.4): the same iteration count waits
more than ten times longer on the newer CPU. A spin loop bounded by a deadline read
from `Instant` does not have that problem.

The kernel has the same trade-off for sockets: `SO_BUSY_POLL` (Linux 3.11 or later)
sets the time in microseconds that a blocking receive polls the device before it
sleeps; raising it needs `CAP_NET_ADMIN`, and it works only with network drivers that
support it (socket(7)).

## Hedged requests

For a distributed read where p999 is dominated by one slow replica: issue the request,
and if it has not answered by roughly p95, issue a second to a different replica and
take the first response. Only requests slower than the threshold are duplicated (about
5% of them when the threshold is p95, by definition), and the p999 gain has to be
measured. Requires idempotent reads and a cancellation
path for the loser. Do not hedge writes without idempotency keys.

## Jitter elimination checklist

Apply in this order on a dedicated host. Steps 2 to 4 change kernel boot parameters and
machine-wide settings: they are the operator's to apply, not something to run from a
repository.

1. Size threads to the actual CPU allowance; verify `nr_throttled` in the cgroup's
   `cpu.stat` is not increasing.
2. Pin hot threads; isolate their cores (`isolcpus`, `nohz_full`) and move IRQs away.
   `nohz_full` also moves the RCU callbacks of those CPUs to kernel threads, as
   `rcu_nocbs` does (kernel-parameters documentation). `irqbalance` leaves isolated
   and `nohz_full` CPUs alone by default; `IRQBALANCE_BANNED_CPULIST` names others
   (irqbalance(1)). `/proc/irq/<n>/smp_affinity_list` sets one interrupt by hand.
3. Disable frequency scaling and deep C-states for those cores (the `performance`
   value of `scaling_governor`; `idle=poll` if the power budget allows: the kernel
   documentation says it makes the CPUs use a lot more power).
4. Preallocate and prefault memory; `mlockall`; explicit hugepages; THP off
   (`never`, or `madvise`, in `/sys/kernel/mm/transparent_hugepage/enabled`).
5. Move logging, metrics, and any batch work to non-hot cores with bounded queues.
6. Confirm with an idle-loop jitter test: run the measurement loop of "Measuring the
   tail" with an empty operation on the isolated core for a minute; the outliers in
   that histogram are remaining interference to hunt down before optimizing
   application code.

## Hot-path review checklist

For a change that touches a latency-critical path, answer each line with a
measurement or a reason:

1. Allocations per operation in steady state: zero, proved by the counting test?
2. System calls per operation: none on the path, or batched? No logging call, no
   blocking lock, no clock read that is not accounted for?
3. Every lock on the path: held for how long, and can its holder be descheduled?
4. Shared atomics and counters: on separate cache lines from each other and from
   read-mostly data?
5. Any `dyn` call, `Box<dyn ...>` or `Arc::clone` inside the loop?
6. Is the data the loop reads contiguous, and does the working set fit the cache level
   the budget assumes?
7. Does the error path stay out of line (`#[cold]`), and does it avoid allocating
   until an error actually happens?
8. Is the result a histogram up to p99.99 and the maximum, taken with an open-loop
   load, on the hardware and under the cgroup limits it will run with?
