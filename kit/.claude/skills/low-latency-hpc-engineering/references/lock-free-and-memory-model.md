# Lock-Free Programming and the Memory Model

C++ and Rust share one memory model for atomics: the Rust documentation states that Rust atomics
follow the rules of C++20 atomics, without the `consume` ordering. Everything here applies to both;
the syntax differs, the reasoning does not. The C++ examples need C++11 unless marked; they were
compiled as C++17 on GCC 16.2, Clang 23.1 and MSVC 19.51.

The cycle counts in §3 come from uops.info and name the cores they were measured on. The file
gives no other durations: how long a context switch or a contended line transfer takes depends on
the machine, so measure on the target (`perf bench sched pipe`, `perf c2c`).

## Contents

1. Decide whether you need lock-free at all
2. The orderings, and what each actually buys
3. The cost model of atomics
4. Progress guarantees and what they mean under preemption
5. SPSC ring buffer: the workhorse
6. MPMC queues
7. Memory reclamation: the hard part
8. Seqlock: the read-mostly pattern
9. Contention management and backoff
10. Verification: TSan, loom, Miri, model checkers
11. Review checklist

---

## 1. Decide whether you need lock-free at all

```
Is the critical section short and contention low?
├─ YES → a plain mutex is fine and often faster. Uncontended lock/unlock is two atomic
│        operations and no syscall on Linux (futex-based mutex).
└─ NO  → Is contention the actual problem, or is it false sharing?
         → run `perf c2c`. Padding fixes false sharing; a better algorithm fixes contention.

Is the requirement latency *predictability* rather than throughput?
├─ YES → lock-free matters: a mutex holder that gets preempted blocks everyone for a scheduling
│        quantum (ms), which is a p999 catastrophe.
└─ NO  → measure the mutex version first. It is the baseline you must beat.

Can you avoid sharing entirely?
└─ Per-thread state + periodic merge, sharding by key, or a single-writer design beats every
   lock-free structure. This is the answer far more often than people expect.
```

The honest ordering of preference: **no sharing > single-writer > mutex > lock-free > wait-free**.
Move right only with a measured reason, because each step right costs a large multiple in
verification effort.

## 2. The orderings

```
relaxed   atomicity only. No ordering with respect to other operations. Legitimate uses:
          statistics counters, flags checked with an independent handshake, reference
          count increments (the decrement needs release, and the thread that sees the count
          reach zero needs an acquire operation before it destroys the object).

acquire   (loads)  informally: nothing after this load can be reordered before it.
release   (stores) informally: nothing before this store can be reordered after it.
          The rule in the standard: if thread B's acquire-load reads the value written by
          thread A's release-store, the store synchronizes with the load, so everything A
          did before the store happens-before everything B does after the load. An acquire
          load that reads a different store gets no guarantee from this pair. This is the
          workhorse of lock-free code.

acq_rel   for read-modify-write operations that both consume and publish.

seq_cst   additionally participates in a single total order of all seq_cst operations.
          Needed for the store-then-load patterns (Dekker-style: "each thread sets its own
          flag, then reads the other's"), which release/acquire cannot make correct.
          x86-64: a seq_cst store is an `xchg` (or `mov` + `mfence`); loads and release
          stores are plain `mov`. AArch64: GCC 16.2 emits `stlr` for both release and
          seq_cst stores and `ldar` for acquire and seq_cst loads.

consume   do not use. Discouraged since C++17 while its specification was under revision;
          the C++26 draft deprecates it and gives it the meaning of acquire. Rust has no
          equivalent.
```

```cpp
// C++11: push onto a lock-free stack (push only; a concurrent pop needs section 7)
#include <atomic>
struct Node {
    int value{0};
    Node* next{nullptr};
};
std::atomic<Node*> head{nullptr};

void push(Node* node) {
    node->next = head.load(std::memory_order_relaxed);
    while (!head.compare_exchange_weak(node->next, node,
                                       std::memory_order_release,     // success: publish the node
                                       std::memory_order_relaxed)) {  // failure: we retry
        // compare_exchange_weak stored the current head in node->next: nothing to do here
    }
}
```

```rust
// Rust: identical model, different names
use core::sync::atomic::{AtomicPtr, Ordering};

pub struct Node {
    pub value: u64,
    pub next: *mut Node,
}

/// # Safety
/// `n` must point to a valid `Node` that no other thread accesses until it is published here.
pub unsafe fn push(head: &AtomicPtr<Node>, n: *mut Node) {
    let mut old = head.load(Ordering::Relaxed);
    loop {
        // SAFETY: the caller guarantees `n` is valid and still private to this thread.
        unsafe { (*n).next = old };
        // ORDERING: Release on success publishes the node's initialization to any thread that
        // acquires `head`; Relaxed on failure is sound because the value is only used to retry.
        match head.compare_exchange_weak(old, n, Ordering::Release, Ordering::Relaxed) {
            Ok(_) => return,
            Err(current) => old = current,
        }
    }
}
```

**Rule for this codebase**: every atomic operation carries a comment naming the invariant its
ordering protects. `Relaxed` without justification is a review rejection - not because it is always
wrong, but because it is right for reasons that must be written down.

The x86 trap: on x86 an ordinary load or store already behaves like acquire or release at the
hardware level, so code whose orderings are too weak can **pass every test on x86 and break on
Arm**. Too-weak orderings are still wrong on x86: the compiler optimizes against the language
rules, not the hardware's. Always reason from the model, never from x86 behaviour, and run the
test suite on a weakly ordered machine.

## 3. The cost model of atomics

The instructions are those GCC 16.2 emits at `-O2` (inspected on Compiler Explorer). The cycle
counts are uops.info measurements of `LOCK XADD m64, r64`, memory-to-memory latency, read on
2026-11-26: look the instruction up there for another core.

| Operation | Uncontended | Contended |
|---|---|---|
| relaxed load | an ordinary load | an ordinary load, plus a miss if another core wrote the line |
| acquire load | x86-64: `mov`; AArch64: `ldar` | same |
| release store | x86-64: `mov`; AArch64: `stlr` | the line must be taken exclusive |
| seq_cst store | x86-64: `xchg`, which waits for the store buffer to drain | same, plus the exclusive line |
| `fetch_add` / CAS | x86-64: a `lock`-prefixed instruction: 18 to 20 cycles on Intel Skylake, Ice Lake, Golden Cove and Arrow Lake P-cores; 8 on AMD Zen 3 and Zen 4; 15 on Zen 5 | a line transfer between cores per operation, which costs far more than the instruction; measure it with `perf c2c` |
| failed CAS in a loop | - | each attempt still takes the line exclusive and delays other cores |

The expensive part is never the instruction; it is **acquiring the cache line exclusively**. This
yields the two design rules that matter more than ordering choice:

1. **Reduce the number of cache lines that are written by more than one core.** Shard, batch, or
   use per-core state with periodic aggregation.
2. **Never spin on a CAS that keeps failing.** Spin on a *relaxed load* until the value looks
   promising, then attempt the CAS (test-and-test-and-set). A naked CAS loop invalidates the line on
   every attempt, including for the thread that would have succeeded.

## 4. Progress guarantees

```
wait-free    every thread finishes in a bounded number of its own steps. Strongest, rarest,
             usually needs fetch_add-style algorithms rather than CAS loops.
lock-free    some thread makes progress. Individual threads can starve.
obstruction-free  a thread makes progress if it runs alone.
blocking     a preempted thread can stall everyone (mutex).
```

The practical reason this matters is **preemption, not deadlock**. A thread holding a mutex that is
descheduled by the OS blocks every waiter until it runs again, which can be a whole scheduling
delay. In a system with a tail target in microseconds, that single event dominates the SLO. Lock-free structures remove that
failure mode; they do not make the uncontended path faster.

If you cannot isolate cores (see `os-and-kernel-tuning.md`), consider that the same preemption
hazard applies to spin-waiting: a spinning thread that is preempted wastes its whole quantum. Adaptive
spin-then-block (what a good mutex already does) is often the right answer.

## 5. SPSC ring buffer

The single most valuable lock-free structure: one producer, one consumer, no CAS at all, only
acquire/release on two indices. Use it for hot-path handoff (network thread → strategy thread,
worker → logger).

```cpp
// C++17 (alignas on members of a class that may be heap-allocated needs C++17 aligned new)
#include <array>
#include <atomic>
#include <cstddef>

template <class T, std::size_t N>       // N must be a power of two
class SpscRing {
    static_assert(N != 0 && (N & (N - 1)) == 0);
    alignas(64) std::atomic<std::size_t> head_{0};      // written by consumer
    alignas(64) std::atomic<std::size_t> tail_{0};      // written by producer
    alignas(64) std::array<T, N> buffer_{};
    // cached copies avoid touching the other core's line on every operation
    alignas(64) std::size_t cached_head_{0};            // producer's view of head_
    alignas(64) std::size_t cached_tail_{0};            // consumer's view of tail_

public:
    [[nodiscard]] bool push(const T& value) {            // producer thread only
        const std::size_t tail = tail_.load(std::memory_order_relaxed);   // we are the only writer
        if (tail - cached_head_ == N) {                                   // maybe full: refresh
            cached_head_ = head_.load(std::memory_order_acquire);  // ORDERING: see consumer's release
            if (tail - cached_head_ == N) {
                return false;
            }
        }
        buffer_[tail & (N - 1)] = value;
        tail_.store(tail + 1, std::memory_order_release);   // ORDERING: publishes the buffer_ write
        return true;
    }
    [[nodiscard]] bool pop(T& out) {                     // consumer thread only
        const std::size_t head = head_.load(std::memory_order_relaxed);
        if (head == cached_tail_) {
            cached_tail_ = tail_.load(std::memory_order_acquire);  // ORDERING: sees producer's data
            if (head == cached_tail_) {
                return false;
            }
        }
        out = buffer_[head & (N - 1)];
        head_.store(head + 1, std::memory_order_release);   // ORDERING: frees the slot for reuse
        return true;
    }
};
```

This ring was run with one producer and one consumer thread on GCC 16.2 and Clang 23.1, and under
ThreadSanitizer on Clang 23.1, without a report. It is correct only with exactly one thread calling
`push` and exactly one calling `pop`. It requires `T` to be default-constructible and copy-assignable
(the `std::array<T, N>` holds N live objects). MSVC at `/W4` reports C4324 ("structure was padded
due to alignment specifier") for it; the padding is the intent.

Four design points to reproduce in any language:

- **Power-of-two capacity** so wraparound is a mask, not a modulo.
- **Cached opposite index** so the common case does not read the other core's cache line. It is the
  optimization most often missing from hand-written rings; measure what it gains on your workload.
- **Padding to the destructive interference size** between head, tail, and data. The example writes
  64 because `std::hardware_destructive_interference_size` (C++17, `<new>`) is implementation-defined
  and not uniform: GCC 16.2 gives 64 on x86-64 and 256 on AArch64.
- **Monotonic counters** (not wrapped indices) so `tail - head` is unambiguous; rely on unsigned
  wraparound arithmetic being well-defined.

In Rust, the same structure needs `UnsafeCell<[MaybeUninit<T>; N]>` and a SAFETY argument that
producer and consumer never touch the same slot; or use `crossbeam::queue::ArrayQueue` (MPMC,
slightly more expensive) or the `rtrb`/`ringbuf` crates for a ready-made SPSC.

## 6. MPMC queues

Hard to get right; prefer a proven implementation.

| Structure | Character |
|---|---|
| **Vyukov bounded MPMC** (sequence-numbered array slots) | The usual choice: bounded, no allocation after construction, no reclamation problem. `crossbeam::queue::ArrayQueue` states in its source that it is based on this design. `folly::MPMCQueue` and `moodycamel::ConcurrentQueue` are other widely used MPMC queues with their own designs. |
| Michael-Scott linked queue | Unbounded but requires memory reclamation (§7) and allocates per node. |
| Work-stealing deque (Chase-Lev) | The right structure for task schedulers: owner pushes/pops one end lock-free, thieves steal the other. `crossbeam::deque`, TBB, Rust `rayon` internals. |
| Sharded / striped queues | Sidestep the problem: N SPSC queues plus a routing rule beats one MPMC almost every time when the routing is natural. |

The Vyukov sequence trick, worth knowing because it explains why the structure works: each slot
carries a sequence number. A producer reads the tail position `pos` and the slot's sequence; only
if `seq == pos` does it try to claim the slot by CAS on the tail (`pos` to `pos + 1`). After writing
the value it stores `seq = pos + 1`, which is what a consumer at head `pos` waits for. The consumer
claims the slot by CAS on the head, reads the value, and stores `seq = pos + capacity`, which makes
the slot writable for the producer one lap later. The slots are never freed, so there is no
reclamation problem.

## 7. Memory reclamation

The central difficulty of lock-free data structures: **when is it safe to free a node another
thread might still be reading?**

| Scheme | How | Cost / trade-off |
|---|---|---|
| **Hazard pointers** | Each reader publishes the pointer it is about to dereference and re-checks it; reclaimers scan published hazards before freeing | Bounded unreclaimed memory; each protected read costs a store that must be ordered before the re-check (a seq_cst store or an equivalent barrier). Folly's hazard pointers, the `haphazard` crate. `<hazard_pointer>` is in the C++26 draft and no standard library ships it as of 2026-11 |
| **Epoch-based reclamation (EBR)** | Threads enter epochs; memory is freed once all threads have advanced past the epoch in which it was retired | Low read cost; unbounded memory if a thread stalls inside a critical section. `crossbeam-epoch` |
| **RCU** | Readers mark a read-side critical section cheaply; a writer defers reclamation until a grace period has passed | The Linux kernel's model; user space via `liburcu` or Folly's RCU. Best when reads dominate. `<rcu>` is in the C++26 draft and no standard library ships it as of 2026-11 |
| **Reference counting** | Atomic refcount per node | Simple; the counter itself becomes the contention point. C++20 `std::atomic<std::shared_ptr<T>>` is correct, but an implementation may use an internal lock: check `is_lock_free()` and measure |
| **Deferred/quiescent reclamation** | Free only at a known quiescent point (end of an event-loop iteration) | Trivially correct in a design that has such points - often the best real answer |
| **Never free** | Preallocated pool, indices instead of pointers | The hot-path answer in latency-critical systems: no reclamation problem exists |

The **ABA problem** is closely tied to reclamation: a CAS succeeds because the pointer value
matches, but the object was removed and the same address was reused in between (typically freed and
reallocated), so the structure is no longer what the thread read. Defences: tagged
pointers with a version counter (double-width CAS, `cmpxchg16b`, or packing a tag into unused
pointer bits), or any of the reclamation schemes above, or indices into a stable array (which is why
index-based designs are so much easier to get right).

## 8. Seqlock

For read-mostly data where readers must never block writers (configuration, market data snapshots,
clock values):

```cpp
// C++17; one writer thread, any number of readers
#include <array>
#include <atomic>
#include <cstddef>
#include <cstdint>

constexpr std::size_t word_count = 4;
using Payload = std::array<std::uint64_t, word_count>;

std::atomic<std::uint64_t> sequence{0};                      // even = stable, odd = write in progress
std::array<std::atomic<std::uint64_t>, word_count> words{};  // payload as atomic words: no data race

void write(const Payload& payload) {                         // single writer only
    const std::uint64_t start = sequence.load(std::memory_order_relaxed);
    sequence.store(start + 1, std::memory_order_relaxed);    // odd: write in progress
    std::atomic_thread_fence(std::memory_order_release);     // ORDERING: a reader that sees any
                                                             // store below also sees the odd value
    for (std::size_t i = 0; i < word_count; ++i) {
        words[i].store(payload[i], std::memory_order_relaxed);
    }
    sequence.store(start + 2, std::memory_order_release);    // ORDERING: publishes the payload
}

[[nodiscard]] bool read(Payload& out) {                      // false = retry
    const std::uint64_t before = sequence.load(std::memory_order_acquire);
    if ((before & 1U) != 0) {
        return false;                                        // writer active
    }
    for (std::size_t i = 0; i < word_count; ++i) {
        out[i] = words[i].load(std::memory_order_relaxed);
    }
    std::atomic_thread_fence(std::memory_order_acquire);     // ORDERING: pairs with the writer's fence
    return sequence.load(std::memory_order_relaxed) == before;   // unchanged: the copy is consistent
}
```

Why the two fences are needed: the standard says a release fence A synchronizes with an acquire
fence B when A is sequenced before an atomic store X, an atomic load Y reads the value X wrote, and
Y is sequenced before B ([atomics.fences]). So a reader that copied any word of a write in progress
is guaranteed to see that write's odd sequence value (or a later one) in its final load, and
retries. Without the fences, relaxed word accesses give no such guarantee.

The version above is the one to write: every access to the payload is an atomic operation, so the
program has no data race. Limits that come with any seqlock: one writer at a time (serialize
writers with a lock if there are several), a reader can retry without bound while writes keep
arriving, and the payload must not contain pointers a reader would follow, because a reader can
see a half-written or stale value before it retries.

Testing it under ThreadSanitizer: GCC does not support `std::atomic_thread_fence` with
`-fsanitize=thread` and warns about it (`-Wtsan`, an error under `-Werror`; GCC 16.2 checked on
Compiler Explorer). Clang 23.1 builds and runs it. Test this seqlock under TSan with Clang, or on
GCC with `-Wno-error=tsan` and knowing that TSan does not model the fences.
`.claude/skills/cpp-lock-free-concurrency/references/seqlock-spinlock-rcu.md` describes a variant
without fences.

### Note: the common plain-payload form is outside the C++ rules

Most seqlocks in the wild keep a plain struct and copy it:

```
Payload data;                       // plain object, not atomic
// reader:  before = sequence.load(acquire);  out = data;  fence(acquire);
//          ok = (sequence.load(relaxed) == before);
```

- **Why it is a data race.** The reader's copy and the writer's store are conflicting accesses in
  different threads, neither is atomic, and neither happens before the other. That is the
  standard's definition of a data race, and a data race is undefined behaviour ([intro.races]).
  Discarding the copy after the sequence check does not help: the behaviour was already undefined
  when the racing read ran. The fences do not help either, because fences order atomic accesses
  only. WG21 paper P1478 ("Byte-wise atomic memcpy", Boehm) states exactly this about the seqlock
  reader and proposes `atomic_load_per_byte_memcpy` / `atomic_store_per_byte_memcpy` for it; that
  facility is not in C++23 and is not part of the C++26 draft's `<atomic>`.
- **What can go wrong in practice.** The compiler may assume the plain object does not change
  during the copy: it may read a field twice and expect equal values, or reuse a value it loaded
  before the loop. ThreadSanitizer reports the race, so a code base that uses this form cannot run
  its tests under TSan without suppressions.
- **What the Linux kernel does.** The kernel's `seqcount_t` / `seqlock_t` readers do read plain
  data between `read_seqbegin()` and `read_seqretry()` (kernel documentation, "Sequence counters
  and sequential locks"). The kernel is not written against the ISO rules: it is GNU C built with
  options such as `-fno-strict-aliasing`, it defines its own memory model (the LKMM, in
  `tools/memory-model/`), and `seqlock.h` tells the kernel's race detector that the read section
  is to be treated as atomic (`kcsan_atomic_next()`, `kcsan_nestable_atomic_begin()`). The kernel
  documentation adds the pointer restriction given above. None of this transfers to a C++ program
  built by an optimizing compiler under the ISO rules.
- **What Rust code does.** The `seqlock` crate reads through `ptr::read_volatile` into a
  `MaybeUninit<T>` and says in its source that this steps outside the language rules.

If a code base keeps the plain-payload form anyway (for a payload too large to split into words, or
shared with C code), it is a deliberate, documented exception: restrict the payload to trivially
copyable data with no pointers, say at the read that the access races by design, and state which
compilers and flags it was validated on. Do not let a reviewer discover it.

## 9. Contention management

- **Test-and-test-and-set**: read relaxed until the value suggests success, then CAS.
- **Exponential backoff** with a spin hint (`_mm_pause()` on x86, declared in `<immintrin.h>`; `core::hint::spin_loop()` in Rust; the `YIELD` instruction on Arm) - reduces
  coherence traffic and, on SMT, yields pipeline resources to the sibling.
- **Bounded spin then block**: spin for roughly the cost of a context switch (measure it: `perf bench sched pipe`), then park
  on a futex. This is what a good mutex does; hand-rolled spinners usually forget the second half.
- **Backoff on the failure path only.** Backing off on success adds latency for nothing.
- **Sharding beats every backoff strategy.** A contended counter split into per-core counters
  aggregated on read has zero coherence traffic on the write path.

## 10. Verification

Lock-free code that passes tests is not evidence of anything. Use tools that explore interleavings.

| Tool | Language | What it does |
|---|---|---|
| **ThreadSanitizer** (`-fsanitize=thread` on GCC and Clang; Rust: nightly only, `RUSTFLAGS="-Zsanitizer=thread"`) | both | Data-race detection at run time. Finds races only on the paths and interleavings the run executes. Clang's documentation gives a typical slowdown of 5x-15x and 5x-10x memory. Not available on MSVC. |
| **loom** | Rust | Model checker: runs a test many times, permuting the possible concurrent executions under the C11 memory model, with atomics and threads replaced under `cfg(loom)`. Its README states two limits: it does not explore every execution the C11 model allows, and it treats `SeqCst` accesses as `AcqRel`, so a clean run is strong evidence, not a proof. |
| **Miri** | Rust | Detects UB in `unsafe` code, including some data races and invalid atomic usage, under an interpreter. |
| **Relacy Race Detector** | C++ | Dmitry Vyukov's verifier for synchronization algorithms; runs a unit test under many simulated interleavings with a model of relaxed atomics. |
| **CDSChecker / C11Tester** | C/C++ | Stateless model checking / race detection for C/C++ atomics; loom's state-reduction techniques come from the CDSChecker paper. |
| **herd7 / cppmem** | - | Litmus-test tools for understanding what the model permits. Use to settle "can this reordering happen on Arm?" |
| **Stress + core isolation on Arm** | both | Empirical last resort: run the stress test on a weakly-ordered machine, under load, for hours. |

```rust
// The loom pattern: same code, run under loom's scheduler when built with --cfg loom
#[cfg(loom)]
use loom::sync::atomic::{AtomicUsize, Ordering};
#[cfg(not(loom))]
use std::sync::atomic::{AtomicUsize, Ordering};

pub fn bump(counter: &AtomicUsize) -> usize {
    // ORDERING: Relaxed; the counter is a statistic and orders nothing else.
    counter.fetch_add(1, Ordering::Relaxed)
}

#[cfg(all(test, loom))]
mod loom_tests {
    use super::*;
    use loom::sync::Arc;

    #[test]
    fn two_threads_never_lose_an_increment() {
        loom::model(|| {
            let c = Arc::new(AtomicUsize::new(0));
            let c2 = c.clone();
            let t = loom::thread::spawn(move || {
                bump(&c2);
            });
            bump(&c);
            t.join().unwrap();
            assert_eq!(c.load(Ordering::Relaxed), 2);
        });
    }
}
```

The non-loom half of this example was compiled on stable Rust (edition 2024). The loom half could
not be compiled here (the Rust Playground has no `loom` crate); it follows the loom README. Declare
loom under `[target.'cfg(loom)'.dependencies]`, and declare the custom cfg to the compiler
(`[lints.rust] unexpected_cfgs = { level = "warn", check-cfg = ['cfg(loom)'] }` in `Cargo.toml`),
otherwise current compilers warn about an unexpected `cfg`.

```bash
RUSTFLAGS="--cfg loom" cargo test --release two_threads   # keep the model tiny
cargo +nightly miri test                                   # UB checking
clang++ -fsanitize=thread -O1 -g stress.cpp -o stress && ./stress   # TSan
```

Keep loom models minimal (2-3 threads, capacity 2, 2 items). The state space explodes; a model that
takes an hour is a model nobody will run.

## 11. Review checklist for lock-free code

```
[ ] Every atomic operation has a comment naming the invariant its ordering protects.
[ ] No `relaxed` without a written justification.
[ ] The structure has been reasoned about under a weak model (Arm), not just x86.
[ ] Shared, concurrently-written data is padded to the destructive interference size.
[ ] CAS loops use test-and-test-and-set and back off on failure only.
[ ] The reclamation scheme is named, and its worst-case memory behaviour is stated.
[ ] ABA is addressed explicitly (tagged pointer, epoch/hazard, or index-based design).
[ ] There is a loom model (Rust) / Relacy or TSan stress test (C++) in CI.
[ ] The uncontended path was benchmarked against a plain mutex, and the mutex lost.
[ ] The failure mode under thread preemption is stated (this is usually the whole point).
```
