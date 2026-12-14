# Hot-Path Review Playbook

What to look for when reviewing code or a design that has a latency target, in the order that finds
the expensive problems first. Each item names the mechanism, the command that shows it, and the
file in this skill that covers it. It is a route through the skill, not a second copy of it.

Facts in this file were checked on 2026-11-26 against cppreference, the Linux man pages, the Clang
documentation and each library's own repository. The C++ example was compiled on GCC 16.2, Clang
23.1 and MSVC 19.51 and run on GCC and Clang. The HdrHistogram calls are a sketch checked against
the library's header: Compiler Explorer does not offer that library.

## Contents

1. The seven costs
2. Allocations that hide
3. Leak or fragmentation
4. Contention and sharing
5. Copies at boundaries: zero-copy
6. Measuring the tail
7. Placement: thread, memory, device
8. The slow path

---

## 1. The seven costs

A hot path is slow because of one of these. Name which before reading further.

| Cost | Why it costs | How to see it | Where |
|---|---|---|---|
| Allocation | the general allocator's slow paths and locks; a later page fault | allocation counts per operation: heaptrack, a counting allocator in a test | §2; `memory-and-cache.md` §6-7 |
| System call | entry and exit, then the kernel's work | `strace -c`, `perf trace`, `perf stat -e raw_syscalls:sys_enter` | `os-and-kernel-tuning.md` §9 |
| Page fault | the kernel maps the page; a major fault waits for I/O | `perf stat -e page-faults,major-faults` | `os-and-kernel-tuning.md` §6 |
| Lock and futex wait | the thread sleeps and must be woken and rescheduled | off-CPU profile, `perf trace -s -e futex`, `perf sched latency` (`perf lock` sees kernel locks only) | `profiling-methodology.md` §5 |
| Cache and TLB miss | a dependent load waits for memory; a TLB miss walks the page table | `perf stat -d -d`, `perf mem` | `computer-architecture.md` §4-5 |
| Branch misprediction | the pipeline is flushed and refilled | `perf stat -e branches,branch-misses` | `computer-architecture.md` §2 |
| Indirect call, false sharing, copy | an unpredictable target; a cache line bouncing between cores; bytes moved twice | `perf annotate`, `perf c2c`, bytes per operation | `cpp-hot-path-semantics.md`, §4, §5 |

Sizes of these costs on real cores, with their sources, are in `computer-architecture.md` §11.

## 2. Allocations that hide

None of these looks like `new` at the call site:

- **`std::string` longer than the small-string buffer.** The standard does not require a
  small-string buffer; the three mainstream libraries have one. An empty `std::string` reports a
  capacity of 15 with libstdc++ (GCC 16.2) and 22 with libc++ (Clang 23.1), measured on Compiler
  Explorer; print `std::string{}.capacity()` on your own toolchain. A longer string allocates.
- **`std::vector` growth.** `push_back` past the capacity allocates a larger block and moves
  every element. `reserve` when the size is known.
- **`std::function` holding more than a function pointer.** Only a function pointer or a
  `std::reference_wrapper` target is guaranteed to be stored inside the object without dynamic
  allocation; a larger callable may be allocated (cppreference). Pass a template parameter or a
  `std::reference_wrapper` on a hot path.
- **`std::shared_ptr`.** `std::shared_ptr<T>(new T)` performs at least two allocations (object
  and control block); `std::make_shared` typically performs one. Every copy then updates a shared
  reference count.
- **Rust:** `Box::new`, `Vec` and `String` growth, `format!`, `to_string`, `collect` into a new
  container.

The test: count allocations per operation in a benchmark or a test build (heaptrack, a counting
global allocator, `dhat` for Rust) and make zero the assertion. Reading the code is not a test.

## 3. Leak or fragmentation

When memory grows over hours, decide which of three things is happening before changing code:

| Observation | Meaning | Tool |
|---|---|---|
| Live heap grows without bound | a leak: objects still reachable or lost | LeakSanitizer (`-fsanitize=address`, or stand-alone `-fsanitize=leak`), heaptrack, Valgrind Memcheck |
| Live heap is flat, resident memory grows | the allocator holds or fragments freed memory | the allocator's own statistics (jemalloc heap profiling, `malloc_stats`), Valgrind Massif |
| Both flat, but the tail degrades | reclaim, compaction or page faults, not allocation | `/proc/vmstat`, `os-and-kernel-tuning.md` §11 |

Ownership bugs to check in review: a cycle of `std::shared_ptr` (break it with `std::weak_ptr`;
`Arc` cycles with `Weak` in Rust), a custom deleter that does not match the allocation, and memory
allocated on one side of an FFI boundary and freed on the other with a different allocator.

A soak test under steady load with the heap profiler attached separates the three rows; a short
benchmark cannot.

## 4. Contention and sharing

| Symptom | Likely cause | Confirm with | Where |
|---|---|---|---|
| Throughput stops rising, or falls, as threads are added | lock held too long, or a shared cache line | off-CPU profile; `perf c2c report` | `lock-free-and-memory-model.md` §1; `memory-and-cache.md` §4 |
| HITM events on a line with unrelated fields | false sharing | `perf c2c report` names the line and the offsets | `memory-and-cache.md` §4 |
| Passes on x86-64, fails on AArch64 | an ordering weaker than the algorithm needs | ThreadSanitizer; `loom` for Rust; read every `relaxed` | `lock-free-and-memory-model.md` §2-3, §10 |
| Rare corruption after a pop and a free | ABA, or reclamation without hazard pointers or epochs | a model checker or a stress test under TSan | `lock-free-and-memory-model.md` §7 |
| A high-priority thread waits behind a low-priority one | priority inversion on a mutex | `perf sched`; a mutex with the POSIX `PTHREAD_PRIO_INHERIT` protocol, or no lock on that path | `os-and-kernel-tuning.md` §3 |
| Spinning threads starve each other | more spinning threads than cores reserved for them | `perf sched latency`; bound the spin, then block | `lock-free-and-memory-model.md` §9 |

Rules that hold in review: a lock is never held across I/O or a call into unknown code; locks are
taken in one documented order; every atomic states its ordering and the reason.

## 5. Copies at boundaries: zero-copy

The cheapest byte is the one that is not moved. Inside a process, pass views (`std::span`,
`std::string_view`, C++20 and C++17; `&[u8]` and `&str` in Rust) and decode in place. The view
must not outlive the buffer, and a `std::string_view` is not NUL-terminated.

```cpp
// C++20
#include <bit>
#include <cstddef>
#include <cstdint>
#include <cstring>
#include <optional>
#include <span>
#include <type_traits>

// Fixed-size header as it is on the wire: little-endian fields, no padding.
struct WireHeader {
    std::uint32_t sequence{0};
    std::uint16_t payload_length{0};
    std::uint16_t type{0};
};
static_assert(std::is_trivially_copyable_v<WireHeader>);
static_assert(sizeof(WireHeader) == 8);
static_assert(std::endian::native == std::endian::little, "add byte swaps for a big-endian host");

struct Message {
    WireHeader header;
    std::span<const std::byte> payload;   // a view into the receive buffer: not a copy, not an owner
};

// Decodes the message at the front of `buffer`. Returns nothing when the buffer is shorter than
// the header or than the length the header announces: lengths from the wire are never trusted.
[[nodiscard]] std::optional<Message> decode(std::span<const std::byte> buffer) {
    if (buffer.size() < sizeof(WireHeader)) {
        return std::nullopt;
    }
    WireHeader header;
    // memcpy is the defined way to read an object out of raw bytes; a reinterpret_cast of the
    // buffer pointer would break the aliasing and alignment rules.
    std::memcpy(&header, buffer.data(), sizeof header);
    const std::span<const std::byte> rest = buffer.subspan(sizeof header);
    if (rest.size() < header.payload_length) {
        return std::nullopt;
    }
    return Message{header, rest.first(header.payload_length)};
}
```

GCC 16.2 and Clang 23.1 at `-O2` compile the `memcpy` above to one 8-byte load (checked in the
generated code), so the defined form costs nothing over the cast. `std::bit_cast` (C++20) does the
same for a value you already hold.

Across the kernel boundary (Linux; man pages sendfile(2), splice(2), mmap(2), and the kernel's
`MSG_ZEROCOPY` document):

| Mechanism | What it avoids | Limit |
|---|---|---|
| `writev` / `readv` | gathering several buffers into one before the call | still one copy into the kernel |
| `sendfile` | the round trip through user space when sending a file | the source must be a file that supports mmap-like access |
| `splice` | copying between kernel and user space; one end must be a pipe | pipe-based plumbing |
| `mmap` of a file | the copy into a user buffer | page faults on first touch: pre-fault on a hot path |
| `MSG_ZEROCOPY` | the copy of the send buffer | the kernel documents it as generally effective only for writes above about 10 KB; completion notifications must be read |

For messages, formats that are read in place avoid a decode step altogether: FlatBuffers, Cap'n
Proto, and Simple Binary Encoding (the FIX community's binary encoding) for C++; `rkyv`,
`zerocopy` and `bytemuck` for Rust are the names to evaluate. The trade-off is a fixed layout that
is harder to evolve and a format that must be validated before it is trusted.

## 6. Measuring the tail

Report p50, p99, p99.9, p99.99 and the maximum, never the mean. Two requirements make the numbers
honest:

- **No coordinated omission.** A load generator that waits for each response before sending the
  next request does not record the requests it should have sent during a stall. Drive the load on
  a schedule, or correct the samples (`scripts/latency_stats.py --correct-co`, or the
  HdrHistogram call below). See `benchmarking-and-statistics.md` §4.
- **A histogram, not stored samples, on the hot path.** Recording into a histogram that was
  allocated at start-up (HdrHistogram) allocates nothing; percentiles are computed later.
  Merge histograms across threads or hosts; never average percentiles.

```
// HdrHistogram_c (C API, include/hdr/hdr_histogram.h). Compiled against that header; not linked,
// because Compiler Explorer does not carry the library.
struct hdr_histogram* histogram = nullptr;
// 1 ns to 10 ms, 3 significant figures. Returns 0, or EINVAL / ENOMEM: check it at start-up.
if (hdr_init(1, 10'000'000, 3, &histogram) != 0) { /* report and stop: there is no histogram */ }

// On the hot path: false when the value exceeds the trackable maximum. Count those separately,
// or the maximum the histogram reports is wrong.
if (!hdr_record_value(histogram, latency_ns)) { ++out_of_range; }
// Or, for closed-loop samples, back-fill the requests a stall prevented (same return value):
if (!hdr_record_corrected_value(histogram, latency_ns, expected_interval_ns)) { ++out_of_range; }

// Off the hot path:
const std::int64_t p9999 = hdr_value_at_percentile(histogram, 99.99);
const std::int64_t worst = hdr_max(histogram);
hdr_close(histogram);
```

How many samples a percentile needs: only about ten observations lie beyond p99.99 in 100,000
samples, so a p99.99 from a short run is little more than the maximum under another name.
`latency-budgets-and-tails.md` covers budgets, queueing and fan-out.

## 7. Placement: thread, memory, device

Check all three, because any one alone is not enough:

1. **The thread is pinned** to a core (`pthread_setaffinity_np`, `taskset -c`), and for tail work
   that core is isolated (`os-and-kernel-tuning.md` §2).
2. **Its memory is on the same NUMA node.** First touch decides; `numastat -p <pid>` shows where
   the pages are (`memory-and-cache.md` §9).
3. **Its device is on that node too.** `cat /sys/class/net/<dev>/device/numa_node` gives the node
   of a NIC (-1 when the firmware does not say); route its interrupts to the same node
   (`os-and-kernel-tuning.md` §4).

## 8. The slow path

Keep what is rare out of the instructions that are common:

- Validate at the boundary and hand the hot loop a type that cannot be invalid, so the loop has
  no error branches (`dual-language-idioms.md` §6).
- Move error handling, logging and formatting into functions marked cold and not inlined
  (`[[unlikely]]`, C++20; `__attribute__((cold))` on GCC and Clang; `#[cold]` in Rust).
- Do not format or write a log line on the hot thread. Record a fixed-size binary event into a
  pre-allocated single-producer ring and let another thread format and write it
  (`lock-free-and-memory-model.md` §5 has the ring).
- Read the clock as rarely as the measurement allows (`os-and-kernel-tuning.md` §8).

Each of these makes the code harder to read or to change. State the measurement that justified
it next to the code, and keep the simple version in the tests as the reference result.
