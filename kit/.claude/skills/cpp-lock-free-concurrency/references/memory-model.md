# The C++ memory model for lock-free code

What the language guarantees about threads that touch the same memory, and what each tool in
`<atomic>` adds. Standard wording is from the working draft (eel.is/c++draft), read on 2026-11-26;
section names are in brackets. Every program was compiled with `-Wall -Wextra -Wpedantic -Werror
-pthread` on GCC 16.2 and Clang 23.1, run, run again under `-fsanitize=thread` on both, and compiled
on MSVC 19.51 (`/W4 /WX /permissive-`), at the standard named on its first line.

## Contents

1. Data races
2. Happens-before, and what an atomic adds
3. The orderings
4. `compare_exchange_weak` and `compare_exchange_strong`
5. Lock-free or not: `is_always_lock_free`
6. `atomic_ref` (C++20)
7. `wait` and `notify` (C++20)
8. `atomic<shared_ptr<T>>` (C++20)
9. x86-64 against Arm: why code that works on one breaks on the other
10. Sources

## 1. Data races

The definition ([intro.races]):

- Two expression evaluations **conflict** if one of them modifies a memory location, or starts or
  ends the lifetime of an object in it, and the other reads or modifies the same location (or starts
  or ends the lifetime of an object that overlaps it).
- Two actions are **potentially concurrent** if different threads perform them (or one runs in a
  signal handler).
- A program has a **data race** if it contains two potentially concurrent conflicting actions, at
  least one of which is not atomic, and neither happens before the other. "Any such data race
  results in undefined behavior."

Consequences that matter in review:

- A data race is a property of the program under the language rules, not of the hardware. "It works
  on x86" is not an argument: the compiler is entitled to assume no race exists, and may read a
  variable twice, keep it in a register across a loop, or invent a read.
- A racing read is undefined even when its result is thrown away. This is what makes the common
  seqlock wrong (`seqlock-spinlock-rcu.md`).
- `volatile` does not make an access atomic and does not order anything between threads.
- A memory location is a scalar object or a maximal run of adjacent bit-fields. Two threads may
  write two different `char` members of one struct without a race. They still share a cache line,
  which is a cost and not a correctness problem (`false-sharing.md`).
- Atomic operations never race, whatever their `memory_order`. A weaker order does not bring the
  data race back; it removes ordering guarantees between *different* operations.

## 2. Happens-before, and what an atomic adds

Within a thread, evaluations are ordered by "sequenced before". Between threads, order comes only
from synchronization: a mutex unlock and the next lock, thread start and join, and atomic
operations with the right orders. Happens-before is the transitive closure of the two.

For one atomic object `M` the draft gives four coherence rules ([intro.races] paragraphs 11 to
14, named in its notes write-write, read-read, read-write and write-read coherence). Together they
say: all modifications of `M` form one total *modification order*; a thread never sees `M` go
backwards in that order; and a load that happens after a store sees that store or a later one.
These hold for every order, `relaxed` included.

What `relaxed` does not give is any relation between `M` and other memory. That is what release and
acquire are for ([atomics.order] paragraph 2): a release operation A on `M` *synchronizes with* an
acquire operation B on `M` that takes its value from A (or from a later value in the release
sequence A heads). Then everything sequenced before A happens before everything sequenced after B.
An acquire load that reads some other store gets nothing from this pair.

## 3. The orderings

| Order | Valid on | What it guarantees |
|---|---|---|
| `relaxed` | load, store, read-modify-write | The operation is atomic and obeys the coherence rules of section 2. Nothing else. |
| `release` | store, read-modify-write | The operation is a release operation: it synchronizes with an acquire operation that reads its value. |
| `acquire` | load, read-modify-write | The operation is an acquire operation. |
| `acq_rel` | read-modify-write | Both: the operation is an acquire and a release operation. `load` and `store` do not accept it (next paragraph). |
| `seq_cst` (the default) | all | Acquire for loads, release for stores, both for read-modify-write, and the operation takes part in the single total order S of all `seq_cst` operations ([atomics.order] paragraph 4). |
| `consume` | load | Do not use. C++17 discouraged it. In the C++26 draft it is deprecated ([depr.atomics.order]): the enumerator "is allowed wherever `memory_order::acquire` is allowed, and it has the same meaning". Compilers already treated it as acquire. |

Passing `release` or `acq_rel` to a load, or `acquire` or `acq_rel` to a store, breaks a
precondition of the function.

When each one is the right choice:

- **`relaxed`**: a value nobody uses to decide whether other memory is safe to touch. Statistics
  counters; a stop flag that is only polled; an index read by the only thread that writes it; a
  reference-count increment by a thread that already owns a reference. The checklist in
  `verification.md` must be answered for each one.
- **`release` and `acquire`**: publication. One thread prepares data, then stores a pointer, index
  or flag with `release`; the other loads it with `acquire` and may then read the data. This pair is
  what the queues in `queues.md` are built from.
- **`seq_cst`**: any algorithm in which a thread *stores one variable and then loads another*, and
  correctness depends on not both threads missing the other's store. Dekker-style mutual exclusion,
  hazard pointers ("announce, then re-check") and epoch schemes ("announce, then confirm") are of
  this kind. Release and acquire cannot express it: they order a store with later loads *of the
  same variable in another thread*, never a store with the same thread's next load of a different
  variable.

The total order S is not required to be consistent with happens-before for operations that are not
`seq_cst` ([atomics.order] note 3, a change made in C++20). Mixing `seq_cst` with weaker orders on
the same variables "can produce surprising results"; if an algorithm needs S, use `seq_cst` on every
operation that takes part in the argument.

The program below shows both patterns. Part 1 is publication. Part 2 is the store-then-load
pattern with `seq_cst`: it asserts that the two threads never both miss.

```cpp
// C++17: release/acquire publication, and the store-then-load pattern that needs seq_cst
#include <atomic>
#include <cstdint>
#include <cstdio>
#include <thread>

static_assert(std::atomic<int>::is_always_lock_free);
static_assert(std::atomic<void*>::is_always_lock_free);
static_assert(std::atomic<std::uint64_t>::is_always_lock_free);

struct Config {
    int depth{0};
    int levels{0};
};

int main() {
    // 1. Publication. The plain writes to `config` happen before the release store; a thread whose
    //    acquire load reads `true` is ordered after them, so its plain reads are not a data race.
    Config config;
    std::atomic<bool> ready{false};
    int seen_depth = 0;
    std::thread reader([&] {
        while (!ready.load(std::memory_order_acquire)) {
            std::this_thread::yield();
        }
        seen_depth = config.depth;
    });
    config = Config{10, 5};
    ready.store(true, std::memory_order_release);
    reader.join();

    // 2. Store buffering (Dekker). Each thread stores its own flag, then loads the other's. With
    //    seq_cst on all four operations at least one thread must see the other's flag. With release
    //    and acquire both loads may return false: no store-to-load ordering is asked for, and x86
    //    produces that outcome too, because a store can wait in the store buffer past a later load.
    int both_zero = 0;
    for (int round = 0; round < 2000; ++round) {
        std::atomic<bool> flag_a{false};
        std::atomic<bool> flag_b{false};
        bool a_saw_b = false;
        bool b_saw_a = false;
        std::thread a([&] {
            flag_a.store(true, std::memory_order_seq_cst);
            a_saw_b = flag_b.load(std::memory_order_seq_cst);
        });
        std::thread b([&] {
            flag_b.store(true, std::memory_order_seq_cst);
            b_saw_a = flag_a.load(std::memory_order_seq_cst);
        });
        a.join();
        b.join();
        both_zero += (!a_saw_b && !b_saw_a) ? 1 : 0;
    }
    std::printf("seen_depth=%d both_zero=%d\n", seen_depth, both_zero);
    return seen_depth == 10 && both_zero == 0 ? 0 : 1;
}
```

Fences (`std::atomic_thread_fence`) let relaxed atomic operations carry release or acquire
semantics ([atomics.fences]). A release fence followed by an atomic store X, and an atomic load Y
that reads X followed by an acquire fence, make the two fences synchronize; plain accesses before
the release fence then happen before plain accesses after the acquire fence. A fence needs such an
atomic operation on each side: on its own it orders nothing between threads. The seqlock is the one
place this skill uses them.

## 4. `compare_exchange_weak` and `compare_exchange_strong`

Both compare the object with `expected`; if equal they store `desired` and return `true`, otherwise
they copy the current value into `expected` and return `false`.

- The weak form "may fail spuriously": it may return `false` and leave the object unchanged even
  though it held `expected` ([atomics.types.operations]). The draft gives the reason: it allows
  the operation on load-locked/store-conditional machines. On AArch64 without the LSE
  extension, GCC 16.2 compiles the strong form to an `ldaxr`/`stlxr` pair inside a retry loop and
  the weak form to the same pair with no loop. On x86-64 both are one `lock cmpxchg`.
- **Use weak when the call is already in a loop** that recomputes `desired`. Use strong when a
  failure is acted on without retrying ("did I win?"): there a spurious failure is a wrong answer.
- The comparison is of the value representation; padding bits that never take part in the value are
  ignored (C++20). Before C++20, a type with padding could fail to compare equal to itself; a
  floating-point value can still fail when the same value has two representations.
- The failure order must be `relaxed`, `acquire` or `seq_cst`. Up to C++14 it also could not be
  stronger than the success order; C++17 removed that restriction. With the single-order overload,
  `acq_rel` gives `acquire` on failure and `release` gives `relaxed`.
- On failure nothing was stored, so the failure order only governs the load of `expected`. If the
  loop dereferences what it loaded, the failure order must be `acquire`. If it only retries with
  the value, `relaxed` is enough.
- C++26 adds `fetch_max` and `fetch_min` for atomics of integer and pointer type (feature-test macro
  `__cpp_lib_atomic_min_max`; libstdc++ 16 defines it, libc++ 23 and MSVC 19.51 do not). Until
  then, the loop below is the idiom.

```cpp
// C++17: compare_exchange_weak in a retry loop, compare_exchange_strong for a single attempt
#include <atomic>
#include <cstdio>
#include <thread>
#include <vector>

// Raise `target` to at least `value`. A loop is needed anyway, so a spurious failure of the weak
// form costs one more turn and nothing else.
inline void store_max(std::atomic<int>& target, int value) noexcept {
    int current = target.load(std::memory_order_relaxed);
    while (current < value &&
           !target.compare_exchange_weak(current, value, std::memory_order_relaxed, std::memory_order_relaxed)) {
        // a failed compare_exchange stored the value it found in `current`: the condition re-tests it
    }
}

// Exactly one caller wins. There is no loop, so a spurious failure would be a wrong answer: strong.
[[nodiscard]] inline bool claim(std::atomic<bool>& taken) noexcept {
    bool expected = false;
    return taken.compare_exchange_strong(expected, true, std::memory_order_acq_rel, std::memory_order_relaxed);
}

int main() {
    std::atomic<int> high_water{0};
    std::atomic<bool> taken{false};
    std::atomic<int> winners{0};
    std::vector<std::thread> threads;
    for (int t = 0; t < 4; ++t) {
        threads.emplace_back([&, t] {
            for (int i = 0; i < 10000; ++i) {
                store_max(high_water, i * 4 + t);
            }
            if (claim(taken)) {
                winners.fetch_add(1, std::memory_order_relaxed);
            }
        });
    }
    for (std::thread& thread : threads) {
        thread.join();
    }
    std::printf("high_water=%d winners=%d\n", high_water.load(), winners.load());
    return high_water.load() == 9999 * 4 + 3 && winners.load() == 1 ? 0 : 1;
}
```

A compare-exchange proves only that the value is the same as the one read, not that nothing
happened in between. When the value is a pointer or an index that can be recycled, that gap is the
ABA problem (`reclamation.md`).

## 5. Lock-free or not: `is_always_lock_free`

`std::atomic<T>` works for any trivially copyable `T`, but an implementation may implement it with
a hidden lock. Operations that are not lock-free "are considered to potentially block"
([atomics.lockfree]), and a hidden lock is not safe in a signal handler and has every problem this
skill is trying to avoid.

- `std::atomic<T>::is_always_lock_free` (C++17) is a compile-time constant. Assert it for every
  atomic on a hot path: `static_assert(std::atomic<T>::is_always_lock_free);`.
- `is_lock_free()` is a non-static member function: it needs an object, and its answer is the same
  for every object of that type in one run of the program.
- Only `std::atomic_flag` is guaranteed lock-free everywhere. On a hosted implementation at least
  one signed integer specialization and its unsigned partner are always lock-free; C++20 names them
  `std::atomic_signed_lock_free` and `std::atomic_unsigned_lock_free`.
- A 16-byte struct (a pointer and a counter) is the usual trap. Measured on Compiler Explorer for
  `struct { void* p; std::uint64_t tag; }` on x86-64: GCC 16.2 reports `is_always_lock_free ==
  false` with and without `-mcx16` (it calls libatomic); Clang 23.1 reports `true` with `-mcx16`
  and fails to link without it unless libatomic is linked. So this type is not portable as a
  lock-free atomic. Pack the tag into a 64-bit word instead (`reclamation.md`).

## 6. `atomic_ref` (C++20)

`std::atomic_ref<T>` applies atomic operations to an object that is not declared atomic. Use it when
data is plain for most of its life (built, sorted, serialized by one thread) and shared for one
phase.

Rules ([atomics.ref.generic]):

- "While any `atomic_ref` instances exist that reference the object, all accesses to that object
  shall exclusively occur through those `atomic_ref` instances." Mixing plain and `atomic_ref`
  access at the same time is a data race.
- The object must outlive every `atomic_ref` to it, and must be aligned to
  `atomic_ref<T>::required_alignment`, which may be stricter than `alignof(T)`.
- Check `atomic_ref<T>::is_always_lock_free` as for `atomic`.

```cpp
// C++20: atomic operations on plain objects for one phase of the program
#include <atomic>
#include <cstddef>
#include <cstdio>
#include <thread>
#include <vector>

static_assert(std::atomic_ref<long>::is_always_lock_free);
static_assert(alignof(long) >= std::atomic_ref<long>::required_alignment);  // else over-align the data

int main() {
    std::vector<long> histogram(16, 0);  // plain storage: built, read and reset without atomics
    {
        std::vector<std::jthread> workers;
        for (int t = 0; t < 4; ++t) {
            workers.emplace_back([&histogram, t] {
                for (std::size_t i = 0; i < 40000; ++i) {
                    std::atomic_ref<long> bin(histogram[(i * 7 + static_cast<std::size_t>(t)) % histogram.size()]);
                    bin.fetch_add(1, std::memory_order_relaxed);  // a count: orders nothing else
                }
            });
        }
    }  // jthread joins here; from now on no atomic_ref to the bins exists
    long total = 0;
    for (const long count : histogram) {  // single-threaded phase: plain reads are fine again
        total += count;
    }
    std::printf("total=%ld\n", total);
    return total == 160000 ? 0 : 1;
}
```

This program also compiles and runs with libc++ 23.

## 7. `wait` and `notify` (C++20)

`atomic<T>::wait(old)` blocks while the value equals `old`; `notify_one` and `notify_all` wake
waiters. It replaces a polling loop or a mutex and condition variable around one value; how it sleeps
is up to the implementation.

- `wait` compares the value representation and returns only when it observes a different value, so a
  spurious wake-up inside the implementation is not visible. A value that changes and changes back
  between two checks can be missed: `wait` is not a way to count events.
- Store the new value first, then notify. A waiter that checks the value after the store never
  sleeps.
- The standard does not say what a notify costs when nobody waits. An algorithm that must not make
  a system call on an uncontended release should record "someone may be waiting" in the value
  itself and notify only then. The lock in `seqlock-spinlock-rcu.md` section 3 does that.

```cpp
// C++20: block until an atomic changes, without a mutex and a condition variable
#include <atomic>
#include <cstdio>
#include <thread>

int main() {
    std::atomic<int> stage{0};
    int observed = 0;
    std::thread waiter([&] {
        int seen = stage.load(std::memory_order_acquire);
        while (seen != 2) {
            stage.wait(seen, std::memory_order_acquire);  // returns once the value differs from `seen`
            seen = stage.load(std::memory_order_acquire);
        }
        observed = seen;
    });
    stage.store(1, std::memory_order_release);
    stage.notify_one();  // change the value first, then notify: the waiter re-checks the value
    stage.store(2, std::memory_order_release);
    stage.notify_one();
    waiter.join();
    std::printf("observed=%d\n", observed);
    return observed == 2 ? 0 : 1;
}
```

## 8. `atomic<shared_ptr<T>>` (C++20)

Declared in `<memory>`; feature-test macro `__cpp_lib_atomic_shared_ptr`. It makes `load`, `store`,
`exchange` and compare-exchange on one `shared_ptr` object safe from several threads. The older free
functions `std::atomic_load(const shared_ptr<T>*)` and friends are deprecated in C++20 and removed
in the C++26 draft.

Status from compiling on Compiler Explorer (2026-11-26; MSVC row 2026-11-30):

| Library | Has it | Lock-free |
|---|---|---|
| libstdc++ 16 (GCC 16.2), and Clang 23.1 using libstdc++ 15 | yes | no: `is_always_lock_free` is `false` |
| MSVC STL (19.51) | yes | no: `static_assert(!std::atomic<std::shared_ptr<int>>::is_always_lock_free)` compiles |
| libc++ 23 | no: `std::atomic<std::shared_ptr<T>>` does not compile ("requires that 'T' be a trivially copyable type") | - |

It is correct and convenient, and it is not a lock-free primitive on the libraries above. When that
is acceptable, and a complete stack built on it, are in `reclamation.md` section 6.

## 9. x86-64 against Arm

The two architectures give different guarantees for plain loads and stores, and the same C++ source
compiles to different instructions. Instructions below are what GCC 16.2 emits at `-O2` for
`std::atomic<long>` (Compiler Explorer, 2026-11-26; re-checked 2026-11-30).

| Operation | x86-64 | AArch64 |
|---|---|---|
| load, `relaxed` | `mov` | `ldr` |
| load, `acquire` or `seq_cst` | `mov` | `ldar` |
| store, `relaxed` | `mov` | `str` |
| store, `release` | `mov` | `stlr` |
| store, `seq_cst` | `xchg` (implicitly locked) | `stlr` |
| `fetch_add`, `relaxed` | `lock xadd` | Armv8.0: a call to `__aarch64_ldadd8_relax` (see below); with `-march=armv8.1-a`: `ldadd` |
| `fetch_add`, `seq_cst` | `lock xadd` | Armv8.0: a call to `__aarch64_ldadd8_acq_rel`; with `-march=armv8.1-a`: `ldaddal` |
| compare-exchange, `seq_cst` | `lock cmpxchg` | Armv8.0: a call to `__aarch64_cas8_acq_rel`; with `-march=armv8.1-a`: `casal` |
| `atomic_thread_fence(seq_cst)` | `lock or QWORD PTR [rsp], 0` | `dmb ish` |

On AArch64 Linux GCC enables `-moutline-atomics` by default: when compiling for base Armv8.0 the
atomic read-modify-write operations call helpers that "at runtime, determine if the LSE instructions
from ARMv8.1-A can be used" (GCC manual, AArch64 options). Targeting Armv8.1 or later inlines the
LSE instructions.

**x86-64 is TSO (total store order).** Each core has a store buffer; a store waits there before it
reaches the cache, and the core's own later loads of *other* locations can complete first. Intel's
manual states the one reordering that is allowed: "Reads may be reordered with older writes to
different locations but not with older writes to the same location". Loads are not reordered with
other loads, nor stores with other stores. So on x86 a plain `mov` already behaves as an acquire
load or a release store, and only the store-then-load pattern needs an extra instruction (`xchg`,
or `mov` followed by `mfence`).

**Arm is weakly ordered.** Independent loads and stores can be reordered in all four combinations
unless an ordering instruction (`ldar`, `stlr`, `dmb`) or a dependency prevents it.

Why code that passes on x86 fails on Arm:

- **Too-weak orders are invisible on x86 hardware.** Publishing with a `relaxed` store compiles to
  the same `mov` as `release` on x86, so tests pass. On AArch64 it compiles to `str` instead of
  `stlr`, and a reader can observe the published pointer before the data it points to.
- **The compiler is also a source of reordering**, on x86 too. Two `relaxed` stores can legally be
  emitted in either order; plain accesses around a `relaxed` atomic can be moved across it. A bug of
  this kind can appear on x86 after a compiler upgrade.
- **The store-then-load pattern is wrong on both** without `seq_cst`. x86 gives no protection here:
  it is exactly the reordering TSO allows.
- **ThreadSanitizer on x86 does not find these.** It detects data races on non-atomic memory. A
  wrong `memory_order` on an atomic is not a data race (`verification.md`).

What to do: reason from the C++ rules, never from one machine's behaviour; run the stress tests on
AArch64 hardware (the weak behaviour needs real cores, an emulator on x86 does not reproduce it
reliably); and model-check the small core of the algorithm (`verification.md`).

## 10. Sources

- C++ working draft: [intro.races], [intro.progress], [atomics.order], [atomics.fences],
  [atomics.lockfree], [atomics.types.operations], [atomics.ref.generic], [depr.atomics.order]
  (eel.is/c++draft, 2026-11-26).
- cppreference: `std::memory_order`, `std::atomic<T>::compare_exchange_weak`, `std::atomic_ref`,
  `std::atomic<std::shared_ptr>`, `std::atomic<T>::wait`, `std::atomic_flag`.
- GCC manual, "AArch64 Options" (`-moutline-atomics`).
- Intel 64 and IA-32 Architectures Software Developer's Manual, volume 3, "Memory Ordering in P6
  and More Recent Processor Families".
- P. Sewell, S. Sarkar, S. Owens, F. Zappa Nardelli, M. O. Myreen, "x86-TSO: A Rigorous and Usable
  Programmer's Model for x86 Multiprocessors", Communications of the ACM 53(7), 2010, pages 89-97.
- L. Maranget, S. Sarkar, P. Sewell, "A Tutorial Introduction to the ARM and POWER Relaxed Memory
  Models", 2012 (cl.cam.ac.uk/~pes20/ppc-supplemental/test7.pdf).
