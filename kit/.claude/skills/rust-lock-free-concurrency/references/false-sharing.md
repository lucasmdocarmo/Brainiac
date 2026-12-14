# False sharing

Two threads write different variables that happen to lie on the same cache line. Each write
takes the line away from the other core, so both threads slow down although they share no
data. Nothing is incorrect and no lock is involved, which is why it is found with a profiler
and not by reading the code. Checked on 2026-11-27 against the crossbeam-utils 0.8.23
documentation and the `perf-c2c(1)` manual page.

## Where it appears

- The two counters of a queue (`head` written by the consumer, `tail` by the producer).
- An array of per-thread counters or statistics, eight bytes each, indexed by thread.
- A lock or reference count next to the data it guards, when other threads only read the
  data.
- A "stop" flag stored next to a counter that a worker increments in its loop: every
  increment invalidates the line for the threads that only poll the flag.
- Adjacent small heap allocations made at start-up for different threads.

True sharing is different: several threads write the same variable (one `fetch_add` counter,
the enqueue position of an MPMC queue, an `Arc` count). Padding does not help there. The fix
is to stop sharing: per-thread or per-core instances that are summed on read, or a design
that passes ownership.

## Padding

`#[repr(align(N))]` on a wrapper type gives the wrapped value an alignment of `N`, and Rust
rounds a type's size up to its alignment, so the value gets `N` bytes to itself.

`crossbeam_utils::CachePadded<T>` (0.8.23) is that wrapper with the alignment chosen per
target. Its documentation gives the table:

| Target architecture | Alignment `N` (bytes) |
|---|---|
| x86-64, aarch64, powerpc64 | 128 |
| arm, mips, mips64, sparc, hexagon | 32 |
| m68k | 16 |
| s390x | 256 |
| all others | 64 |

The documentation calls `N` "a reasonable guess" that is not guaranteed to match the machine,
and gives the reason for 128 on x86-64: Intel's spatial prefetcher pulls in pairs of 64-byte
lines. The size of `CachePadded<T>` is the smallest multiple of `N` that holds `T`. Since
0.8.22 it is `repr(C)`, with the value at the start.

The real line size of the target is readable on Linux from sysfs (documented in the kernel's
`sysfs-devices-system-cpu` ABI file):
`cat /sys/devices/system/cpu/cpu0/cache/index0/coherency_line_size`.

```rust
//! Per-thread counters with and without cache-line padding, and a timing harness.
//! Rust 1.100, edition 2024. Cargo.toml: crossbeam-utils = "0.8"
#![forbid(unsafe_code)]

use crossbeam_utils::CachePadded;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Hand-written padding, for a crate that does not want the dependency. 64 is the line
/// size of the machine this was written for; `CachePadded` uses 128 on x86-64 and AArch64.
#[repr(align(64))]
#[derive(Default)]
struct Line64<T>(T);

const _: () =
    assert!(align_of::<Line64<AtomicU64>>() == 64 && size_of::<Line64<AtomicU64>>() == 64);
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
const _: () = assert!(
    align_of::<CachePadded<AtomicU64>>() == 128 && size_of::<CachePadded<AtomicU64>>() == 128
);

/// Runs one thread per counter; each thread increments only its own counter.
fn hammer<C: Sync>(
    counters: &[C],
    get: impl Fn(&C) -> &AtomicU64 + Sync,
    increments: u64,
) -> Duration {
    let start = Instant::now();
    std::thread::scope(|scope| {
        for counter in counters {
            let get = &get;
            scope.spawn(move || {
                let counter = get(counter);
                for _ in 0..increments {
                    counter.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
    });
    start.elapsed()
}

fn main() {
    const THREADS: usize = 4;
    const INCREMENTS: u64 = 200_000;

    // Adjacent atomics: eight bytes each, so all four share one 64-byte line.
    let packed: [AtomicU64; THREADS] = Default::default();
    let padded64: [Line64<AtomicU64>; THREADS] = Default::default();
    let padded128: [CachePadded<AtomicU64>; THREADS] = Default::default();

    let t_packed = hammer(&packed, |c| c, INCREMENTS);
    let t_64 = hammer(&padded64, |c| &c.0, INCREMENTS);
    let t_128 = hammer(&padded128, |c| c, INCREMENTS);

    for counter in &packed {
        assert_eq!(counter.load(Ordering::Relaxed), INCREMENTS);
    }
    // The figures mean something only on the target machine, in a release build, with the
    // threads pinned to separate physical cores. Here they only show the harness works.
    println!("packed {t_packed:?}, align(64) {t_64:?}, CachePadded {t_128:?}");
}
```

Built and run on the Playground with crossbeam-utils 0.8.23; Clippy clean; no `unsafe`. On
the Playground's shared machine, in a debug build, one run printed 10.7 ms for the packed
array against 3.7 ms and 3.3 ms for the padded ones. That is one unpinned run on unknown
hardware: it shows the harness works and the direction of the effect, and it is not a figure
to quote. Run it on the target, in release mode, pinned, several times.

Rules:

- **Pad what different threads write**, and only that. Padding is paid in cache footprint:
  four 128-byte counters occupy eight lines where four packed ones occupy one, and data that
  is read together should stay together.
- **Group by writer, not by type.** Fields written by the same thread belong on the same
  line; put the padding between groups. A struct with `consumer_side` and `producer_side`
  sub-structs, each `CachePadded`, says this in the type.
- **Read-mostly data needs no padding from other read-mostly data.** Shared lines are fine
  while nobody writes them. Keep written fields away from them.
- **Per-thread data in an array**: pad each element, or better, give each thread its own
  allocation made on that thread (which also places it on that thread's NUMA node).
- **`repr(align)` on an element makes the whole array that much larger.** Check with
  `size_of` assertions, as the example does.
- **Do not hard-code 64 as "the" cache line.** It is the common size on x86-64 and many Arm
  cores; the table above exists because it is not universal.

## Seeing it: `perf c2c`

`perf c2c` samples memory loads and stores with their data addresses and reports the cache
lines on which a load hit a line that another core had modified (HITM). The user runs it; it
needs a CPU and kernel with the sampling support the manual page lists (Intel load-latency
and precise-store events; AMD IBS, where the manual notes Zen 3 is not supported; Arm SPE;
PowerPC), and usually root or a lowered `perf_event_paranoid`.

```text
# not executed here
perf c2c record -g -- ./target/release/my-service --bench
perf c2c report --stdio
perf c2c report --stdio --double-cl     # treat two adjacent lines as one (adjacent-line prefetch)
```

Build with debug information in the release profile (`debug = "line-tables-only"` or more)
so that the report can name source lines.

Reading the report, from the manual page:

- The first table lists the most contended cache lines, sorted by HITM count. `Rmt` and `Lcl`
  HITM are hits on a line modified on another NUMA node or on the same node; remote ones cost
  more. On Arm64 the default display is "peer" snooping instead of HITM.
- The second table breaks each line down by offset within the line, with the symbol and
  source line of each access and the CPUs involved. **Two different offsets written from
  different CPUs is false sharing. One offset written from several CPUs is true sharing.**
- A line with many loads and stores and no HITM is not a problem.

Other signs, less specific: a multi-threaded benchmark that gets slower per thread as threads
are added although the threads share no data; `perf stat -e cache-misses` rising with the
thread count; a function whose time is dominated by one load or one increment in
`perf annotate`.

After the fix, record again. The lines should be gone from the first table, and the latency
histogram or the benchmark should show the gain. If the profile changed and the latency did
not, the padding is cost without benefit: remove it.

## Crates that already pad

The sources of `crossbeam-queue` 0.3.14 (`ArrayQueue`) and of `rtrb` (main branch, read on
2026-11-27) declare their `head` and `tail` fields as `CachePadded`. That is an implementation
detail, not a documented guarantee, but it means these queues need no padding around them.
Padding is something to add to your own shared structs.
