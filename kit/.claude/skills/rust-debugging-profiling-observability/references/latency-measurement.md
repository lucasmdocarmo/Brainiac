# Measuring latency: clocks, HDR histograms, coordinated omission, open-loop load

The tail is the requirement on a low-latency path, and the tail is what careless
measurement hides. This file covers the clocks a Rust program can read and what each costs,
the `hdrhistogram` crate, a complete recorder that a hot thread can use without allocating or
blocking, and an open-loop load generator that shows coordinated omission next to its
correction.

Checked on 2026-11-30 against the `std::time::Instant` documentation, docs.rs and the source
of `hdrhistogram` 7.6.0 (`Histogram`, `sync`), docs.rs for `quanta` 0.13.0, the Intel
instruction reference for `RDTSC`, `RDTSCP` and `CPUID` (felixcloutier.com mirror of the
SDM), and the k6 documentation ("Open and closed models"). The three Rust programs were
built and run on the Rust Playground (stable 1.100.0, release mode, Linux, x86-64, four CPUs)
and are clean under Clippy; numbers printed below are from that shared machine and say
nothing about yours. The allocator part of the recorder ran clean under Miri on its own (the
whole program is too slow for the Playground's Miri time limit).

## 1. Where the clock is read

Decide and write down the two points between which latency is measured:

| From | To | Measures | Needs |
|---|---|---|---|
| The **scheduled** send time of the request | The response | What a user of the system waits, including queueing behind earlier work | An open-loop generator (section 5) |
| The actual send time | The response | Service time plus queueing, minus the time the client itself was held up | Only valid when the client never waits for the system |
| Entry of a function | Its exit, in-process | That function on this thread | `Instant` or a TSC read on the same thread |
| NIC receive timestamp | NIC transmit timestamp | Wire to wire | Hardware timestamps (`.claude/skills/rust-async-io-networking/references/sockets.md`) |

The first row is the one a latency budget is about. The others are components of it.

## 2. Clocks

### `std::time::Instant`

- **Monotonic, not steady.** The documentation guarantees that an `Instant` is never less
  than one measured earlier (barring platform bugs); ticks need not be of equal length, and
  whether suspend counts is unspecified.
- **What it reads** (the documentation's table, which it says may change): `clock_gettime`
  with `CLOCK_MONOTONIC` on Unix, `CLOCK_UPTIME_RAW` on Darwin, `QueryPerformanceCounter` on
  Windows. On Linux `clock_gettime` is normally served by the vDSO without entering the
  kernel (vdso(7)), when the kernel's clock source allows it.
- **Going backwards** is turned into zero: `elapsed`, `duration_since` and `-` saturate
  instead of panicking (older Rust versions panicked, and the documentation warns that future
  ones may again in some cases). `checked_duration_since` returns `None` instead, which is
  how to detect a broken clock rather than record a zero.
- **Cost**: the documentation says nothing; measure it. On the Playground machine one
  `Instant::now()` cost 24 ns on average (example in section 2.3). Two reads per operation on
  a path with a budget of a few hundred nanoseconds is a visible share: time batches, or
  sample one operation in N.
- `SystemTime` is wall-clock time; it can jump in both directions when the clock is set.
  Never subtract two `SystemTime`s to measure a duration.

### `quanta` 0.13.0

A clock that reads the TSC on x86-64 (or the system counter on AArch64) when CPUID reports a
constant or invariant TSC, and falls back to the OS clock otherwise. From its documentation:

- the first `Clock` calibrates the counter against the OS clock, blocking for at most 200 ms
  (usually 10 to 20 ms), and stores the result globally;
- `Clock::now` takes a measurement; `Clock::recent` reads a value refreshed by an upkeep
  thread, documented as 4 to 10 times faster than `now` at the cost of accuracy: usable for
  timestamps of log records, not for a latency sample;
- `Clock::mock` gives a controllable clock for tests;
- caveats it lists: behaviour under CPU hot-plug is undefined, raw values may "time warp",
  measurements may drift from the reference clock, and time across system suspend is not
  tracked.

### The time-stamp counter by hand

When the measurement must be as cheap and as ordered as possible on x86-64, read the TSC
directly. Two preconditions make it a clock: the counter exists and is invariant (constant
rate in every power state: CPUID.80000007H:EDX bit 8), and its rate is known (calibrated
against the OS clock). The type below cannot exist unless both hold.

```rust
//! A TSC clock for x86-64 that exists only when its preconditions hold: the
//! counter is present and invariant, and it is calibrated against the OS clock.

#[cfg(target_arch = "x86_64")]
mod tsc {
    use std::arch::x86_64::{__cpuid, _mm_lfence, _rdtsc};
    use std::time::{Duration, Instant};

    /// Proof that RDTSC exists and runs at a constant rate, plus its rate.
    #[derive(Debug, Clone, Copy)]
    pub struct TscClock {
        ticks_per_second: u64,
    }

    impl TscClock {
        /// `None` unless CPUID.01H:EDX[4] (RDTSC supported) and CPUID.80000007H:EDX[8]
        /// (invariant TSC: constant rate in every ACPI P-, C- and T-state) are set.
        #[must_use]
        pub fn new(calibration: Duration) -> Option<Self> {
            let has_tsc = (__cpuid(1).edx >> 4) & 1 == 1;
            let highest_extended = __cpuid(0x8000_0000).eax;
            let invariant =
                highest_extended >= 0x8000_0007 && (__cpuid(0x8000_0007).edx >> 8) & 1 == 1;
            if !(has_tsc && invariant) {
                return None;
            }
            let mut clock = Self {
                ticks_per_second: 1,
            };
            let (t0, i0) = (clock.ticks(), Instant::now());
            while i0.elapsed() < calibration {
                std::hint::spin_loop();
            }
            let (t1, i1) = (clock.ticks(), Instant::now());
            let nanos = i1.duration_since(i0).as_nanos().max(1);
            clock.ticks_per_second =
                u64::try_from(u128::from(t1.wrapping_sub(t0)) * 1_000_000_000 / nanos).ok()?;
            // A counter that did not advance is not a clock.
            (clock.ticks_per_second > 0).then_some(clock)
        }

        /// LFENCE; RDTSC; LFENCE. The first fence makes the read wait for earlier
        /// instructions; the second keeps later ones from starting before it.
        #[inline]
        #[must_use]
        pub fn ticks(&self) -> u64 {
            // SAFETY: a `TscClock` exists only after `new` saw CPUID report RDTSC;
            // LFENCE is part of SSE2, which every x86-64 processor has.
            unsafe {
                _mm_lfence();
                let t = _rdtsc();
                _mm_lfence();
                t
            }
        }

        #[must_use]
        pub fn ticks_per_second(&self) -> u64 {
            self.ticks_per_second
        }

        /// Converts a tick difference to nanoseconds with integer arithmetic.
        #[must_use]
        pub fn nanos(&self, ticks: u64) -> u64 {
            u64::try_from(u128::from(ticks) * 1_000_000_000 / u128::from(self.ticks_per_second))
                .unwrap_or(u64::MAX)
        }
    }
}

#[cfg(target_arch = "x86_64")]
fn main() {
    use std::hint::black_box;
    use std::time::{Duration, Instant};

    let Some(clock) = tsc::TscClock::new(Duration::from_millis(20)) else {
        println!("no invariant TSC reported here: use Instant");
        return;
    };
    println!("TSC: {} ticks per second", clock.ticks_per_second());

    // What one reading costs on this machine: an average over many back-to-back calls.
    const CALLS: u32 = 1_000_000;
    let start = Instant::now();
    for _ in 0..CALLS {
        black_box(Instant::now());
    }
    let instant_cost = start.elapsed() / CALLS;
    let start = Instant::now();
    for _ in 0..CALLS {
        black_box(clock.ticks());
    }
    let tsc_cost = start.elapsed() / CALLS;
    println!("per call here: Instant::now {instant_cost:?}, fenced RDTSC {tsc_cost:?}");

    // Timing an operation with the TSC.
    let t0 = clock.ticks();
    let mut x = 1_u64;
    for i in 0..10_000_u64 {
        x = black_box(x.wrapping_mul(31).wrapping_add(i));
    }
    let t1 = clock.ticks();
    println!(
        "10 000 multiply-adds: {} ns",
        clock.nanos(t1.wrapping_sub(t0))
    );
}

#[cfg(not(target_arch = "x86_64"))]
fn main() {
    println!("this example reads the x86-64 time-stamp counter");
}
```

One run on the Playground:

```text
TSC: 2601195986 ticks per second
per call here: Instant::now 24ns, fenced RDTSC 23ns
10 000 multiply-adds: 8136 ns
```

What the example shows and what it leaves to you:

- **In Rust 1.100 `__cpuid` is a safe function; `_rdtsc` and `_mm_lfence` still need
  `unsafe`** (the compiler warned about the needless `unsafe` around `__cpuid` and not about
  the others). The `// SAFETY:` comment rests on the type: a `TscClock` value is the proof.
  Miri cannot run this program: it stops at the inline assembly inside `__cpuid`. Code that
  uses such a clock takes it as a parameter, so its tests can pass `Instant`-based timing.
- **The fences cost about as much as the vDSO clock saved here**: 23 ns against 24 ns on this
  machine. The Intel reference documents the ordering they buy: `RDTSC` is not serialising,
  so without the first `LFENCE` it may read the counter before earlier instructions finish,
  and without the second, later instructions may start before the read. `RDTSCP` waits for
  earlier instructions (not for earlier stores) and also returns `IA32_TSC_AUX`; it needs its
  own CPUID check (80000001H:EDX bit 27). Unfenced `RDTSC` is cheaper and lets the measured
  code leak across the boundary. Measure on the target before choosing.
- **Invariant is not synchronised.** Invariance means a constant rate; whether the counters
  of different sockets agree depends on the platform. Compare TSC values from the same core
  (a pinned thread), or verify synchronisation on the target.
- **Virtual machines** may not report an invariant TSC, or may trap the instruction; the
  constructor returns `None` and the program falls back to `Instant`.
- **Calibrate once**, at start-up, for longer than 20 ms if the conversion matters for a
  report; use the raw tick difference on the hot path and convert off it.

## 3. The `hdrhistogram` crate

`hdrhistogram` 7.6.0 (2026-07-18, MIT or Apache-2.0, minimum Rust 1.88) is the Rust port of
HdrHistogram: fixed relative precision over a large range, constant memory, recording in
constant time.

| Item | What it does | Hot-path note |
|---|---|---|
| `Histogram::<u64>::new_with_bounds(low, high, sigfig)` | Fixed range and significant digits | Allocates its counts once; a histogram from `new(sigfig)` resizes on demand, which allocates |
| `record(v)` | Counts `v`; `Err` above the highest trackable value when resizing is off | |
| `saturating_record(v)` | Clamps to the range instead of failing | Use it: the slowest sample is the one that must not be lost |
| `record_correct(v, interval)` | Records `v` and, for a value above `interval`, the samples a stalled closed-loop client did not send | Correction at recording time |
| `clone_correct(interval)` | A corrected copy of a finished histogram | The documentation: the two correction methods are mutually exclusive, use one per data set |
| `add(&other)`, `subtract(&other)` | Merge or remove another histogram's counts | Merge per-thread histograms off the hot path |
| `value_at_quantile(q)`, `max()`, `min()`, `len()`, `mean()`, `stdev()` | Read-out | `max` is undefined on an empty histogram: check `len()` or `is_empty()` first |
| `reset()` / `clear()` | Clear counts; `reset` also clears statistics | |
| `iter_quantiles(ticks)`, `iter_recorded()` | Full distribution | For plotting percentile curves |

`hdrhistogram::sync` offers a `SyncHistogram` with one `Recorder` per writer thread. The
source documents that recording is wait-free and scalable except during a phase shift
started by `refresh`: then each recorder's next write merges its samples into a shared
histogram and sends it on an unbounded, lock-free channel, on the writer's thread. An idle
recorder holds up `refresh` until it times out or calls `idle()`. If the hot thread must
never do that work, hand whole histograms to another thread instead, as below.

## 4. A recorder for a hot thread

The hot thread records into a histogram it owns. At each interval it swaps that histogram
for an empty one returned by a reporter thread, which merges, prints or exports, resets, and
sends the histogram back. Only `POOL` histograms ever exist and each channel holds `POOL`, so
a send can never find a channel full.

```rust
//! A latency recorder for a hot thread: record into a local HDR histogram, hand
//! full intervals to a reporter thread, get empty histograms back. After start-up
//! the hot thread neither allocates nor blocks; a counting allocator checks that.

use hdrhistogram::Histogram;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

// --- allocation counting, per thread (test scaffolding, not part of the recorder) ---
thread_local! {
    static ALLOCATIONS: Cell<u64> = const { Cell::new(0) };
}

struct CountingAllocator;

// SAFETY: every method forwards to `System` unchanged; the counter is a
// const-initialised thread-local without a destructor, so it never allocates.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.with(|n| n.set(n.get() + 1));
        // SAFETY: the caller upholds `GlobalAlloc::alloc`'s contract.
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` came from `alloc` above with the same `layout`.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

fn allocations_on_this_thread() -> u64 {
    ALLOCATIONS.with(Cell::get)
}

// --- the recorder ---

/// Number of histograms in circulation. Each channel can hold all of them, so a
/// send never finds a channel full.
const POOL: usize = 4;

/// Loop iterations of the demonstration.
const ITERATIONS: u32 = 400_000;

fn new_histogram() -> Histogram<u64> {
    // 1 ns to 10 s, 3 significant digits. Fixed bounds: recording never resizes.
    Histogram::new_with_bounds(1, 10_000_000_000, 3).expect("bounds are valid")
}

pub struct LatencyRecorder {
    current: Histogram<u64>,
    empty: Receiver<Histogram<u64>>,
    full: SyncSender<Histogram<u64>>,
    interval: Duration,
    next_rotation: Instant,
    /// Rotations skipped because no empty histogram was back yet.
    pub late_rotations: u64,
}

impl LatencyRecorder {
    /// Records one latency in nanoseconds. A value above the bound is clamped, not lost.
    pub fn record(&mut self, nanos: u64) {
        self.current.saturating_record(nanos);
    }

    /// Call once per loop iteration with a timestamp the loop already has.
    pub fn maybe_rotate(&mut self, now: Instant) {
        if now < self.next_rotation {
            return;
        }
        self.next_rotation = now + self.interval;
        match self.empty.try_recv() {
            Ok(empty) => {
                let filled = std::mem::replace(&mut self.current, empty);
                // Cannot be `Full` (see `POOL`); `Disconnected` means the reporter is
                // gone, and the interval is dropped with it.
                let _ignored = self.full.try_send(filled);
            }
            // The reporter is behind: keep recording into the current histogram, so
            // the next report covers a longer interval but loses nothing.
            Err(TryRecvError::Empty | TryRecvError::Disconnected) => self.late_rotations += 1,
        }
    }

    /// Hands over the last, partial interval. Off the hot path: it may block.
    pub fn finish(self) -> u64 {
        // `Err` only if the reporter is gone; the last interval is then dropped with it.
        let _ignored = self.full.send(self.current);
        self.late_rotations
    }
}

/// Starts the reporter thread and returns the hot thread's recorder.
pub fn start_reporting(
    interval: Duration,
) -> (LatencyRecorder, thread::JoinHandle<Histogram<u64>>) {
    let (empty_tx, empty_rx) = sync_channel(POOL);
    let (full_tx, full_rx) = sync_channel::<Histogram<u64>>(POOL);
    for _ in 1..POOL {
        empty_tx.send(new_histogram()).expect("receiver is alive");
    }
    let reporter = thread::spawn(move || {
        let mut total = new_histogram();
        for mut interval in full_rx {
            if !interval.is_empty() {
                println!(
                    "interval n={:<6} p50={:<6} p99={:<6} p99.9={:<7} max={} ns",
                    interval.len(),
                    interval.value_at_quantile(0.50),
                    interval.value_at_quantile(0.99),
                    interval.value_at_quantile(0.999),
                    interval.max(),
                );
            }
            total.add(&interval).expect("same bounds");
            interval.reset();
            // The hot thread may have finished; then the histogram is simply dropped.
            let _ignored = empty_tx.send(interval);
        }
        total
    });
    let recorder = LatencyRecorder {
        current: new_histogram(),
        empty: empty_rx,
        full: full_tx,
        interval,
        next_rotation: Instant::now() + interval,
        late_rotations: 0,
    };
    (recorder, reporter)
}

fn main() {
    let (mut recorder, reporter) = start_reporting(Duration::from_millis(20));

    let hot = thread::spawn(move || {
        let mut state = 1_u64;
        let mut allocations_after_warm_up = None;
        for i in 0..ITERATIONS {
            if i == 1_000 {
                allocations_after_warm_up = Some(allocations_on_this_thread());
            }
            let start = Instant::now();
            for _ in 0..50 {
                state = std::hint::black_box(
                    state
                        .wrapping_mul(6_364_136_223_846_793_005)
                        .wrapping_add(1),
                );
            }
            let end = Instant::now();
            let nanos = u64::try_from(end.duration_since(start).as_nanos()).unwrap_or(u64::MAX);
            recorder.record(nanos);
            recorder.maybe_rotate(end);
        }
        let steady = allocations_on_this_thread() - allocations_after_warm_up.unwrap_or(0);
        (steady, recorder.finish())
    });

    let (steady_allocations, late) = hot.join().expect("hot thread finished");
    let total = reporter.join().expect("reporter finished");
    println!(
        "total n={} p50={} p99.99={} max={} ns; late rotations={late}",
        total.len(),
        total.value_at_quantile(0.50),
        total.value_at_quantile(0.9999),
        total.max()
    );
    assert_eq!(total.len(), u64::from(ITERATIONS));
    assert_eq!(steady_allocations, 0, "the hot loop allocated");
}
```

One run on the Playground:

```text
interval n=190279 p50=70     p99=70     p99.9=80      max=73663 ns
interval n=192545 p50=70     p99=70     p99.9=70      max=17279 ns
interval n=17176  p50=70     p99=70     p99.9=70      max=16311 ns
total n=400000 p50=70 p99.99=250 max=73663 ns; late rotations=0
```

Design points:

- **The hot thread neither allocates nor blocks after start-up**: `record` writes into
  preallocated counts; `try_recv` and `try_send` on bounded std channels did not allocate in
  this run with Rust 1.100 (the counting allocator asserts it). That is a measured property
  of this standard library, not a documented promise: keep the assertion in a test.
- **A late reporter costs precision, not data**: if no empty histogram is back, the current
  one keeps recording and the next report covers a longer interval.
- **Per-interval histograms** show when the tail happened (the first interval's 73 µs
  maximum above came from the machine, not from the 50 multiply-adds). A single histogram
  over a whole run only says that it happened.
- **Merge, never average.** The percentiles of a merged histogram are correct; an average of
  per-interval or per-thread p99 values is not a percentile of anything.
- **The timestamps are part of the measurement**: two `Instant::now()` calls per sample at
  about 24 ns each on this machine (section 2), around a 70 ns operation.

## 5. Coordinated omission and an open-loop generator

A client that sends a request and waits for its reply before sending the next one stops
sending while the system stalls. The stall then costs one slow sample instead of one per
request that should have been sent during it. k6's documentation calls this coordinated
omission and attributes it to its closed-model executors; its arrival-rate executors use an
open model, where requests arrive independently of completions.

The program below measures one service three ways: a closed-loop client, the same samples
corrected with `clone_correct`, and an open-loop generator that sends on a fixed schedule and
measures from the scheduled time. One request out of 4000 stalls the service for 50 ms.

```rust
//! The same service measured twice: by a client that waits for each reply
//! (closed loop) and by a generator that sends on a fixed schedule (open loop).
//! One request stalls the service for 50 ms.
#![forbid(unsafe_code)]

use hdrhistogram::Histogram;
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const REQUESTS: u32 = 4_000;
/// One request every 100 microseconds: 10 000 per second.
const PERIOD: Duration = Duration::from_micros(100);
const SERVICE_TIME: Duration = Duration::from_micros(20);
const STALLED_REQUEST: u32 = 1_000;
const STALL: Duration = Duration::from_millis(50);
/// Queue in front of the service. Larger than the backlog one stall creates.
const QUEUE: usize = 2_048;

fn new_histogram() -> Histogram<u64> {
    Histogram::new_with_bounds(1, 60_000_000_000, 3).expect("bounds are valid")
}

fn nanos(d: Duration) -> u64 {
    u64::try_from(d.as_nanos()).unwrap_or(u64::MAX)
}

/// Waits without sleeping: a sleep adds the scheduler's wake-up delay.
fn spin_until(deadline: Instant) {
    while Instant::now() < deadline {
        std::hint::spin_loop();
    }
}

/// The system under test: one worker with a fixed service time and one long stall.
/// It replies with the request id and the time it finished.
fn start_service() -> (SyncSender<u32>, Receiver<(u32, Instant)>, JoinHandle<()>) {
    let (request_tx, request_rx) = sync_channel::<u32>(QUEUE);
    let (reply_tx, reply_rx) = sync_channel::<(u32, Instant)>(QUEUE);
    let worker = thread::spawn(move || {
        for id in request_rx {
            let busy = if id == STALLED_REQUEST {
                STALL
            } else {
                SERVICE_TIME
            };
            spin_until(Instant::now() + busy);
            if reply_tx.send((id, Instant::now())).is_err() {
                break;
            }
        }
    });
    (request_tx, reply_rx, worker)
}

/// A client that sends, waits for the reply, then waits for its next slot.
/// Latency is measured from the moment it actually sent.
fn closed_loop() -> Histogram<u64> {
    let (requests, replies, worker) = start_service();
    let mut latency = new_histogram();
    let start = Instant::now();
    for id in 0..REQUESTS {
        let sent = Instant::now();
        requests.send(id).expect("service is running");
        let (_, done) = replies.recv().expect("service replies");
        latency.saturating_record(nanos(done.duration_since(sent)));
        spin_until(start + PERIOD * (id + 1));
    }
    drop(requests);
    worker.join().expect("service thread finished");
    latency
}

/// A generator that sends each request at its scheduled time whatever the
/// replies do, and measures each request from that scheduled time.
fn open_loop() -> (Histogram<u64>, u32) {
    let (requests, replies, worker) = start_service();
    let start = Instant::now() + Duration::from_millis(1);
    let collector = thread::spawn(move || {
        let mut latency = new_histogram();
        for (id, done) in replies {
            let due = start + PERIOD * id;
            latency.saturating_record(nanos(done.saturating_duration_since(due)));
        }
        latency
    });
    let mut rejected = 0;
    for id in 0..REQUESTS {
        spin_until(start + PERIOD * id);
        // Never wait for the system under test: a full queue is a failed request.
        match requests.try_send(id) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => rejected += 1,
            Err(TrySendError::Disconnected(_)) => break,
        }
    }
    drop(requests);
    worker.join().expect("service thread finished");
    (collector.join().expect("collector finished"), rejected)
}

fn report(label: &str, h: &Histogram<u64>) {
    let us = |q: f64| h.value_at_quantile(q) / 1_000;
    println!(
        "{label:<22} n={:<5} p50={:>6} p90={:>6} p99={:>6} p99.9={:>6} max={:>6} us",
        h.len(),
        us(0.50),
        us(0.90),
        us(0.99),
        us(0.999),
        h.max() / 1_000
    );
}

fn main() {
    let closed = closed_loop();
    let corrected = closed.clone_correct(nanos(PERIOD));
    let (open, rejected) = open_loop();

    report("closed loop", &closed);
    report("closed, corrected", &corrected);
    report("open loop", &open);
    println!("open loop: {rejected} requests rejected by a full queue");

    // The closed loop sees the stall once; the open loop sees every request
    // that was scheduled while the service was stalled.
    assert!(closed.value_at_quantile(0.99) < 5_000_000);
    assert!(open.value_at_quantile(0.99) > 10_000_000);
}
```

One run on the Playground:

```text
closed loop            n=4000  p50=    23 p90=    26 p99=    45 p99.9=   324 max= 50003 us
closed, corrected      n=4516  p50=    23 p90=  4907 p99= 45514 p99.9= 49610 max= 50003 us
open loop              n=4000  p50=    34 p90= 18202 p99= 46858 p99.9= 49709 max= 50036 us
open loop: 0 requests rejected by a full queue
```

Reading it:

- **The closed loop reports a p99 of 45 µs** for a service that kept about 500 requests
  waiting for up to 50 ms. Only the maximum betrays the stall.
- **The correction recovers the tail but not the shape.** It adds the samples the client
  should have sent during the stall (4516 samples instead of 4000), but it cannot know that
  after the stall the backlog drains at the service rate while new requests keep arriving.
  The open loop's p90 of 18 ms against the corrected 4.9 ms is that drain. `record_correct`
  and `clone_correct` are estimates for data you cannot re-collect; for new measurements,
  generate load open-loop.
- **Rules for a generator**: send on a schedule fixed in advance; never wait for the system
  (a full queue is a failed request, counted and reported, not a reason to wait); measure
  from the scheduled time, so that a generator that falls behind still reports the delay;
  give the generator its own core and check that it kept up.
- **Rate matters more than duration.** Measure at the production rate, with its bursts:
  queueing grows sharply near saturation, so a test at a tenth of the rate shows a different
  system (`.claude/skills/advanced-rust-engineering/references/low-latency-and-tail.md`,
  "Queueing").
- **Off-the-shelf generators**: k6's arrival-rate executors (open model), `wrk2` with a fixed
  rate, `oha` with a rate and `--latency-correction` (as the baseline file
  `.claude/skills/advanced-rust-engineering/references/performance-tuning.md` records).
  Check how a tool measures before trusting its percentiles.

## 6. Reporting a latency result

- p50, p90, p99, p99.9, p99.99 and the maximum, with the number of samples. A percentile
  needs samples beyond it: p99.99 of 10 000 samples is a single value.
- The rate, the burst pattern, the duration, the warm-up that was excluded.
- Where the clock was read (section 1) and which clock.
- The machine: CPU model, core isolation and pinning, frequency settings, kernel, the build
  profile and Rust version.
- Per-interval histograms or a percentile-over-time plot when the question is "when", and a
  soak run (hours, not minutes) when the question includes drift: a tail that grows with
  uptime points at fragmentation, unbounded queues or growing data structures, which a short
  test never reaches.

## Sources

- doc.rust-lang.org: `std::time::Instant` (monotonicity, platform table, saturating
  methods); man7.org vdso(7).
- docs.rs: hdrhistogram 7.6.0 (`Histogram` method list and the `clone_correct` note), its
  source `src/sync/mod.rs` (`Recorder`, `SyncHistogram`); quanta 0.13.0 crate documentation.
- Intel SDM instruction reference, as mirrored at felixcloutier.com/x86: `RDTSC`, `RDTSCP`,
  `CPUID` (leaf 01H EDX bit 4, leaf 80000001H EDX bit 27, leaf 80000007H EDX bit 8);
  Intel community answers on invariant TSC and cross-socket synchronisation.
- Grafana k6 documentation, "Open and closed models".
- crates.io API for versions, dates, licences and minimum Rust versions.
