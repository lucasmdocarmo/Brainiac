# Measuring and reviewing async and network hot paths

How to count the system calls and wake-ups a path makes, how to record latency so that the
tail is real, and the checklist for reviewing async and network code. Checked on 2026-11-27
against `strace(1)`, `perf-trace(1)`, `perf-stat(1)`, `perf-list(1)`, `vdso(7)`, and docs.rs
for hdrhistogram 7.6.0 and tokio 1.54.1. The histogram example was built and run on the Rust
Playground (stable 1.100.0, and 1.100.1 on 2026-12-07 with the same output) and is clean
under Clippy. **The shell commands were not executed
here**: their options were checked against the manual pages, and the user runs them, on a
host where they are allowed to trace.

## 1. System calls and context switches

The target for a hot path is: no system call that is not the I/O itself, and no sleep. What
to look for, and what each finding means:

| System call seen on the hot thread | Usual cause in a Rust service | Remedy |
|---|---|---|
| `futex` | A contended `Mutex`, a channel that parks, `Condvar`, a runtime worker parking and being unparked | Shorter critical sections; a spinning or lock-free hand-off (`.claude/skills/rust-lock-free-concurrency/SKILL.md`); fewer cross-thread wake-ups |
| `epoll_wait` between every pair of reads | One event handled per wake-up | Drain until `WouldBlock`; batch |
| `recvfrom` or `read`, once per message | No batching | `recvmmsg`; larger reads into a buffer and framing from it; io_uring multishot |
| `write` or `sendto`, several per message | The message is written in pieces | One buffer, `write_vectored`, a flushed `BufWriter` |
| `mmap`, `munmap`, `brk`, `madvise` | The allocator getting or returning memory: allocation on the path | Preallocate (`.claude/skills/rust-memory-allocators/references/preallocation.md`) |
| `clock_gettime` as a real system call | A clock that the vDSO does not serve on this machine | Check the clock source; normally `Instant::now()` goes through the vDSO and does not enter the kernel (`vdso(7)` lists `clock_gettime` for x86-64 and AArch64) |
| `write` to descriptor 1 or 2, or to a log file | Logging on the hot thread | Hand log records to another thread through a bounded queue |
| `sched_yield`, `nanosleep` | `yield_now`, `thread::sleep`, a back-off that sleeps | Decide: spin on a dedicated core, or block properly |

Commands (the user runs them; all need permission to trace the process):

```bash
# Counts and time per system call for a running process and all its threads.
# strace stops the process at every call: "A traced process runs more slowly than a
# non-traced one". Use it for counts, never for timing.
strace -c -f -p <pid>

# The same summary with wall-clock time per call instead of system time.
strace -c -w -f -p <pid>

# Summary of system calls by thread, with minimum, maximum and average times,
# collected through perf events instead of ptrace: far less intrusive.
perf trace -s -p <pid>

# Context switches, migrations to another CPU and page faults of a process.
# Runs until interrupted.
perf stat -e context-switches,cpu-migrations,page-faults -p <pid>
```

Reading the result as a rate: divide each count by the number of messages handled in the same
interval. "1.02 `recvfrom` and 0.01 `futex` per message" is a statement about the design;
"40 000 system calls" is not. Record the baseline in the repository next to the benchmark, so
that a review can see a change.

Per-thread detail matters: the summary by thread from `perf trace -s` shows whether the
`futex` calls are on the hot thread or on a helper. Stack traces for a given call
(`perf trace --call-graph dwarf -e futex -p <pid>`, or
`perf record -g -e syscalls:sys_enter_futex -p <pid>`)
show who made it; both need frame pointers or debug information in the build.

In an async service the same questions have runtime-level answers too: park and unpark
counts, forced yields, poll-time and scheduling-delay histograms
(`references/tokio-runtime.md`, section 9).

## 2. Latency as a distribution

- **Report percentiles and the maximum, not the mean**: p50, p99, p99.9, p99.99 and max, with
  the number of samples. A percentile needs enough samples behind it: p99.99 from 10 000
  samples is one observation.
- **Measure at the rate of production**, with production-shaped bursts. Latency at a tenth
  of the rate says little about queueing.
- **Decide where the clock is read** and say so: kernel receive stamp to send call, NIC
  stamp to NIC stamp, or inside the process only (`references/sockets.md`, section 7).
- **Pin, isolate, warm up.** State the machine, the core layout, whether the cores were
  isolated, the build profile and the Rust version next to every number.
- **Record into an HDR histogram**: fixed memory, fixed relative precision across a huge
  range, cheap to record.

### Coordinated omission

A load generator that sends a request, waits for the reply and then sends the next one slows
down whenever the service is slow. During a stall it sends nothing, so the stall contributes
one slow sample where it should have contributed hundreds. The percentiles then describe the
service on its good days only.

```rust
//! Recording latency in an HDR histogram, and what coordinated omission does to
//! the percentiles of a load generator that waits for each reply.
#![forbid(unsafe_code)]

use hdrhistogram::Histogram;

/// Requests are planned every 1000 microseconds.
const INTERVAL_MICROS: u64 = 1_000;

fn percentiles(label: &str, histogram: &Histogram<u64>) {
    println!(
        "{label:<10} n={:<5} p50={:<7} p99={:<7} p99.9={:<7} max={}",
        histogram.len(),
        histogram.value_at_quantile(0.50),
        histogram.value_at_quantile(0.99),
        histogram.value_at_quantile(0.999),
        histogram.max(),
    );
}

fn main() {
    // 1 microsecond to 60 seconds, three significant digits. With fixed bounds the
    // histogram never resizes: `record` does not allocate.
    let mut naive = Histogram::<u64>::new_with_bounds(1, 60_000_000, 3).expect("valid bounds");
    let mut corrected = naive.clone();

    // What a closed-loop generator sees: 1000 replies in 100 microseconds, then the
    // service stalls for half a second, then 1000 fast replies again. During the
    // stall the generator was waiting, so it sent nothing: about 500 planned
    // requests were never issued, and none of them appears as a slow sample.
    let service_times = (0..1_000)
        .map(|_| 100_u64)
        .chain([500_000])
        .chain((0..1_000).map(|_| 100));
    for micros in service_times {
        naive.record(micros).expect("inside the bounds");
        // Adds the samples the stalled generator did not send: for a value above
        // the interval, also value - interval, value - 2 * interval, and so on.
        corrected
            .record_correct(micros, INTERVAL_MICROS)
            .expect("inside the bounds");
    }

    percentiles("as seen", &naive);
    percentiles("corrected", &corrected);

    // One slow sample in 2001 is invisible at p99.9 ...
    assert!(naive.value_at_quantile(0.999) < 1_000);
    // ... while a fifth of the planned requests in that period were late.
    assert!(corrected.value_at_quantile(0.99) > 400_000);
    assert_eq!(naive.max(), corrected.max());
}
```
```text
as seen    n=2001  p50=100     p99=100     p99.9=100     max=500223
corrected  n=2500  p50=100     p99=475135  p99.9=498175  max=500223
```

The same half-second stall: invisible at p99.9 in the first row, and a fifth of the planned
requests in the second.

- **The best fix is in the generator**: send on a fixed schedule whatever the replies do, and
  measure each request from its *scheduled* send time. The busy-poll measurement in
  `references/thread-per-core-and-io-uring.md` does this.
- **`record_correct(value, interval)`** repairs a closed-loop measurement after the fact by
  adding the samples that were not sent. It needs the intended interval, and it is an
  estimate. `clone_correct` applies the same correction to a finished histogram; hdrhistogram
  documents that only one of the two is to be used on a data set.
- **`hdrhistogram` 7.6.0** (minimum Rust 1.88): `Histogram::<u64>::new_with_bounds(low,
  high, sigfig)` fixes the size, so recording does not allocate; `record` returns an error
  for a value outside the bounds and `saturating_record` clamps it; a histogram created with
  `new` resizes itself, which allocates. One histogram per thread, merged with `add` when
  reporting; do not share one behind a lock on the hot path.

### A benchmark is not a latency test

Criterion-style microbenchmarks answer "how long does this function take, on average, in a
loop with warm caches". They are the right tool for comparing two decoders. They say nothing
about tails, about cold caches after an idle period, or about the system around the function.
A latency test drives the assembled path at a fixed rate and records every sample.

## 3. Review checklist: async

For each item, the finding is a place in the code and the measurement that would confirm it.

**Blocking and long polls**

- A blocking call inside a task: `std::fs`, `std::net`, `std::thread::sleep`, a synchronous
  client, `Mutex::lock` on a lock that is held for long, `block_on` inside a task.
- A loop that computes without awaiting a Tokio resource (parsing a large payload, sorting,
  compression, serialisation of a large response).
- `spawn_blocking` used for CPU work without a bound on concurrency; `block_in_place` on a
  path that may run on a current-thread runtime.

**Queues**

- An unbounded channel, `VecDeque` or `Vec` that grows with load.
- A bounded queue whose "full" branch is missing: what does the producer do?
- A spawn per message or per small item with no limit on tasks in flight.
- Missing deadline on an outbound call; a retry loop without a bound or a back-off.

**Cancellation**

- `read_exact`, `write_all`, `Mutex::lock().await`, `Semaphore::acquire()` or a hand-written
  multi-step future as a `select!` branch or under `timeout`.
- State changed before an `.await` and completed after it, with no guard that restores it on
  drop.
- A dropped `JoinHandle` taken for a cancelled task (it detaches), or an aborted task assumed
  to have run its clean-up.

**Locks and sharing**

- A `std` or `parking_lot` guard alive across an `.await` (Clippy `await_holding_lock`).
- A `tokio::sync::Mutex` around I/O: it is a hidden unbounded queue of waiters.
- `Arc<Mutex<HashMap>>` touched by every request: one lock for the whole service.
- `Arc` clones per message on the hot path: each is a contended atomic when tasks run on
  several cores.

**Allocation and size**

- `Box<dyn Future>`, `#[async_trait]`, `Box::pin` or `Arc::new` per message.
- `format!`, `to_string`, `to_vec`, `collect` on the path; buffers created per call instead
  of owned by the connection.
- Large futures: arrays or large structs alive across an `.await`; futures passed by value
  through several generic layers.

**Runtime configuration**

- Worker count, blocking-pool limit and channel capacities left to defaults that depend on
  the machine.
- Hot work and slow work on the same runtime with no isolation.
- No runtime metrics exported; no way to see scheduling delay in production.
- Shutdown that waits without limit, or that drops in-flight work without counting it.

## 4. Review checklist: network

**Sockets**

- `TCP_NODELAY` not set on a request or order connection; a message written in several
  `write` calls.
- Option results not checked or not read back; buffer sizes assumed.
- A blocking socket used from async code, or a non-blocking socket whose `WouldBlock` is
  treated as an error.
- Edge-triggered readiness without draining to `WouldBlock`.
- `SO_REUSEPORT` set after `bind`; a multicast socket bound to `0.0.0.0` with
  `IP_MULTICAST_ALL` left on; a join without an interface.

**Parsing**

- An index, slice or allocation sized by a value from the wire without a check.
- A pointer cast from bytes to a struct; native-endian reads; `#[repr(packed)]` field
  references.
- `unwrap`, `expect` or arithmetic that can overflow on data from a peer.
- A parser that cannot say "incomplete", or that grows its buffer without a maximum.
- UTF-8 validation and `String` creation for fields that are compared as bytes.

**Feeds**

- No sequence check before decoding; a gap that is detected and not surfaced as state.
- Unbounded buffering behind a hole; no time budget for the other feed.
- Drop counters (`SO_RXQ_OVFL`, duplicates, malformed) not exported.
- Processing on the receive thread that can fall behind the feed, with no bounded hand-off.

**Evidence**

- System calls per message: measured, recorded, and unchanged by the diff?
- Latency: a distribution at the production rate from a generator that does not wait for
  replies, with the machine and build described?
- `unsafe` around system calls: a `// SAFETY:` comment per block, and a test that runs the
  real call (Miri does not model most socket options)?
- The failure paths exercised: a peer that stops reading, a peer that sends garbage, a
  half-open connection, a full queue?

## Sources

- man7.org: `strace(1)`, `perf-trace(1)`, `perf-stat(1)`, `perf-list(1)`, `vdso(7)`.
- docs.rs: hdrhistogram 7.6.0 (crate page, `Histogram`), tokio 1.54.1
  (`runtime::RuntimeMetrics`), tokio-metrics 0.5.2.
- Clippy lint list: `await_holding_lock`.
