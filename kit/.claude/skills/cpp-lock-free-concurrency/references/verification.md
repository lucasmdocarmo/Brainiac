# Verifying lock-free code

A lock-free structure that passes its tests has shown very little: the bugs live in interleavings
and reorderings that a test run on one machine rarely produces. Verification is layered: a written
argument, ThreadSanitizer for data races, stress tests for the rest of what the hardware at hand can
show, and a model checker for what it cannot.

## Contents

1. The layers
2. ThreadSanitizer and its limits with lock-free code
3. Stress tests
4. Model checkers for C++ atomics
5. The checklist for every `memory_order_relaxed`
6. Review checklist for a lock-free structure
7. Sources

## 1. The layers

| Layer | Finds | Misses |
|---|---|---|
| Written proof (the "why it is correct" sections in this skill) | wrong design, missing happens-before edges | mistakes in the proof and in transcribing it to code |
| ThreadSanitizer | data races on non-atomic memory, on the paths a run takes; lock-order inversions | wrong orders on atomics; logic errors; weak-memory behaviour |
| Stress test with invariants, on x86-64 and on AArch64 | lost and duplicated elements, order violations, crashes; on Arm also too-weak orders that happen to show | rare interleavings; anything the hardware at hand does not reorder |
| Model checker (GenMC, Relacy) on a small core | every interleaving and weak-memory behaviour within the bound, for the model it implements | anything outside the small test; effects of the real compiler |

None replaces another. The cheapest one to skip, and the most often skipped, is the first.

## 2. ThreadSanitizer and its limits with lock-free code

Build with `-fsanitize=thread -g` at `-O1` or higher on GCC or Clang (not available on MSVC; not
combinable with AddressSanitizer). Clang's documentation gives a typical slowdown of 5x to 15x and
memory overhead of 5x to 10x. All code in the process should be instrumented, or races can be
missed and false reports produced.

What it does: it records accesses to memory and the synchronization between threads, and reports
two accesses to the same non-atomic location from different threads, at least one a write, that
are not ordered by the synchronization it saw. The sanitizer wiki states the limit of any dynamic
tool: it "only finds races that happen at runtime, so it can't find races in code paths that are
not executed".

What that means for lock-free code:

- **A wrong `memory_order` is not a data race.** If every shared access is atomic, ThreadSanitizer
  has nothing to report, however wrong the orders are. A queue that publishes with `relaxed` where
  it needs `release` is clean under TSan *unless* the bug makes some plain access unordered. That
  second case is real and useful: TSan understands release and acquire, so in the SPSC ring a
  `relaxed` publish makes the element's plain construction and its plain read unordered, and TSan
  reports it. Keep payloads plain (not atomic) where the design allows; it gives TSan something to
  check.
- **It runs on the real hardware order.** On x86-64 the program still executes with TSO, so
  behaviours that need Arm's reordering do not occur under TSan on x86.
- **`force_seq_cst_atomics=1`** (a run-time flag: `TSAN_OPTIONS=force_seq_cst_atomics=1`) treats
  every atomic operation as `seq_cst`. Clang documents it as "useful for debugging relaxed atomic
  ordering bugs": if a failure disappears with the flag, suspect an order.
- **Fences are not modelled.** GCC says so at compile time: `'atomic_thread_fence' is not supported
  with '-fsanitize=thread' [-Wtsan]` (GCC 11 and later), and its manual warns that false positives
  can result. Clang compiles fences silently, but LLVM's run-time library does not model them
  either: its fence handler only issues a hardware fence, marked "not implemented"
  (`compiler-rt/lib/tsan/rtl/tsan_interface_atomic.cpp`, checked 2026-11-30). Code whose
  correctness rests on a fence between plain accesses cannot be validated by TSan. The seqlock in
  this skill uses fences only between atomic accesses, so TSan has nothing to misjudge there.
- **Deliberate races are reported.** Plain-payload seqlocks and free lists that read a node being
  reused (Boost.Lockfree's `queue`, `libraries.md` section 5) produce reports. Suppress them by
  name in a suppressions file (`race:<function or file pattern>`), one line per known case with a
  comment; never disable the tool for the test.
- **History is finite.** When a report says the stack could not be restored, raise `history_size`
  (0 to 7).
- **Small machines hide races.** Run the TSan suite with more threads than the structure's normal
  use and several times; one clean run is weak evidence.

Reading a report: the first stack is the access that completed the race, the second ("Previous
read/write") the earlier conflicting access; "Location" names the object; the thread-creation
stacks tell you which threads they were. The fix is a happens-before edge between the two (a
release/acquire pair, a lock), never a `volatile` and never a sleep.

## 3. Stress tests

A stress test does not prove absence of bugs; a well-built one finds the common ones in seconds.

```cpp
// C++20: the shape of a stress test: many short rounds, threads released together, invariant checked
#include <atomic>
#include <barrier>
#include <cstdint>
#include <cstdio>
#include <thread>
#include <vector>

struct Counter {  // the unit under test: replace with the structure being verified
    std::atomic<std::uint64_t> value{0};
    void add() noexcept { value.fetch_add(1, std::memory_order_relaxed); }
};

int main() {
    constexpr int threads_count = 4;  // also run with more threads than cores: preemption finds bugs
    constexpr int rounds = 2000;      // many short rounds beat one long one: the start is the racy part
    constexpr int per_round = 64;
    Counter counter;
    bool failed = false;
    std::uint64_t expected = 0;
    std::atomic<bool> done{false};
    std::barrier sync(threads_count + 1);  // workers and the checker meet here between rounds
    std::vector<std::jthread> workers;
    for (int t = 0; t < threads_count; ++t) {
        workers.emplace_back([&] {
            for (;;) {
                sync.arrive_and_wait();  // start of a round: every thread leaves at the same time
                if (done.load(std::memory_order_acquire)) {
                    return;
                }
                for (int i = 0; i < per_round; ++i) {
                    counter.add();
                }
                sync.arrive_and_wait();  // end of the round: all workers are idle
            }
        });
    }
    for (int round = 0; round < rounds; ++round) {
        sync.arrive_and_wait();
        sync.arrive_and_wait();
        expected += static_cast<std::uint64_t>(threads_count) * per_round;
        failed = failed || counter.value.load(std::memory_order_relaxed) != expected;  // invariant, every round
    }
    done.store(true, std::memory_order_release);
    sync.arrive_and_wait();
    workers.clear();
    std::printf("failed=%d\n", failed ? 1 : 0);
    return failed ? 1 : 0;
}
```

Compiled as C++20 on GCC 16.2, Clang 23.1 (libstdc++ and libc++) and MSVC 19.51; run on GCC and
Clang, also under `-fsanitize=thread`. `std::barrier` is C++20.

What makes a stress test effective:

- **Release the threads together.** Most races are in the first operations; a thread that is still
  being created while the others run tests nothing. A barrier or latch does it. Never use a sleep.
- **Many short rounds** on a fresh or quiescent structure, rather than one long run.
- **Check an invariant, not just "no crash":** every element pushed is popped exactly once (sum, or
  a per-producer sequence check as in `queues.md`), order per producer, the number of nodes that
  remain, no index handed to two owners (`reclamation.md` section 3).
- **Stress the boundaries:** capacity 1 or 2, queue full and empty most of the time, more threads
  than cores (to force preemption inside operations) and exactly one per core.
- **Vary the timing:** random short pauses or yields between operations change which interleavings
  occur; fix and log the seed so a failure can be replayed (`.claude/rules/cpp/testing.md`).
- **Run it where the memory model is weak.** An AArch64 machine with several real cores is the
  target that shows too-weak orders. x86-64 cannot show most of them.
- **Run it under the sanitizers** (TSan as above; AddressSanitizer separately, for use after free
  in reclamation code), and for a long time in CI on a schedule, not only on each change.
- Bound every wait in a test, so a deadlock or a lost wake-up fails the test instead of hanging it.

## 4. Model checkers for C++ atomics

Status checked on 2026-11-26 from each project's own site or repository; versions and last commits
re-checked on 2026-11-30.

| Tool | What it does | Input | Status |
|---|---|---|---|
| **GenMC** (plv.mpi-sws.org/genmc, github.com/MPI-SWS/genmc) | Stateless model checker working on LLVM IR. Explores all executions of a small bounded program under a chosen memory model: `-sc`, `-tso`, `-ra`, `-rc11` (the default), `-imm`. Reports assertion failures, races on non-atomic variables and some memory errors. | C or C++ source using `<stdatomic.h>` and a subset of pthreads; the manual does not list `std::atomic` or `std::thread` as supported. `genmc [OPTIONS] -- [COMPILER_FLAGS] <file>` | Active: v0.20.0, October 2026. Apache-2.0 or MIT. Builds against LLVM 19 to 22. |
| **Relacy Race Detector** (github.com/dvyukov/relacy) | Header-only library by Dmitry Vyukov. A unit test is run under its own scheduler with its own atomics, simulating relaxed, acquire, release, acq_rel and seq_cst (consume as acquire). Detects races, use after free, double free, leaks, deadlock, livelock, failed assertions. Three schedulers: random, full search, context-bound. | C++ test written against `rl::atomic`, `rl::var` (or `std::atomic` through its `relacy_std.hpp`). | No releases; last commit 2026-11-27; the README lists GCC 11 to 14 and Clang 18 to 21 as tested. BSD-style licence. |
| **CDSChecker** (plrg.ics.uci.edu) | Model checker for C11/C++11 atomics (OOPSLA 2013). | C threads API (`<threads.h>`), Linux and macOS. | Research artefact from 2013, GPL v2. The source links on its page did not resolve on 2026-11-26. Not a tool to adopt now. |
| **C11Tester** (plrg.ics.uci.edu/c11tester, github.com/bdemsky/c11tester) | From the same group: explores behaviours randomly under the C/C++ memory model, with race detection. Needs their LLVM pass. | C/C++11, Linux. | Last commit September 2022, GPL v2. |
| **herd7** (github.com/herd/herdtools7), **CppMem** (svr-pes20-cppmem.cl.cam.ac.uk/cppmem) | Simulators for *litmus tests*: a few lines per thread, all outcomes a model allows. herd7 handles AArch64, x86, a subset of C11 and the Linux-kernel model; it is the tool the kernel's memory model is written for. | litmus files; a small C-like language | herd7 is active (commit 2026-11-30). CppMem's page answered on 2026-11-26. |

How to use them:

- Model the **core** of the algorithm, not the product: two or three threads, capacity two, one or
  two operations each. State spaces grow explosively; a model that takes an hour is not run.
- For **GenMC**, write the core in C with `<stdatomic.h>` and `assert`, or keep the C++ code
  generic over the atomic type so that the same algorithm text can be instantiated for the test.
  `rigtorp::SPSCQueue` documents a GenMC check under RC11 in its test suite, which shows the
  approach works for a real ring.
- For **Relacy**, the test is a struct deriving from `rl::test_suite<Test, thread_count>` with
  `before()`, `thread(unsigned index)` and `after()`, run with `rl::simulate<Test>()`. The shape
  below follows the examples in its repository; it was not compiled here (Relacy is not on Compiler
  Explorer).

```
#include <relacy/relacy.hpp>

struct PublishTest : rl::test_suite<PublishTest, 2> {
    rl::atomic<int> ready;       // Relacy's instrumented atomic
    rl::var<int> data;           // a plain variable Relacy watches for races

    void before() {
        ready.store(0, rl::memory_order_relaxed);
        data($) = 0;                                 // "$" passes source-location information
    }
    void thread(unsigned index) {
        if (index == 0) {
            data($) = 42;
            ready.store(1, rl::memory_order_release);
        } else if (ready.load(rl::memory_order_acquire) == 1) {
            RL_ASSERT(data($) == 42);                // a relaxed store above makes Relacy report a race
        }
    }
};

int main() { rl::simulate<PublishTest>(); }
```

  The exact spelling of the order constants and whether `$` is needed depend on the Relacy version
  and language standard (its header says that from C++20 the debug information is supplied without
  the macro): check the examples of the revision you vendor.
- Use **herd7 or CppMem** to settle a question about the model itself ("can both loads read 0
  here?") before arguing about it in review.
- A clean model-checker run is evidence for the model checked, within the bound. It is not a proof
  for other sizes, and each tool documents which behaviours of the C++ model it does not cover.

## 5. The checklist for every `memory_order_relaxed`

Answer each question in a comment next to the operation, or change the order.

1. **What is the value used for?** If any thread uses it to decide that *other memory* is safe to
   read or write (an index into a buffer, a pointer, a "ready" flag, a count of initialized
   elements), the store needs `release` and the load `acquire`. `relaxed` is for values that are
   only data: statistics, hints, progress indicators.
2. **Who else writes this variable?** A relaxed load of a variable that only the loading thread
   writes is always right (it reads its own last store). That is the `relaxed` in the ring's own
   counter.
3. **Is it part of a store-then-load handshake?** (Store my flag, then read yours.) Then neither
   `relaxed` nor `release`/`acquire` is enough: it needs `seq_cst` on all four operations.
4. **Is the relaxed operation a compare-exchange failure order?** Fine if the failed value is only
   retried with; `acquire` if the loop dereferences it.
5. **Is it a reference-count increment?** `relaxed` is right when the thread already holds a
   reference. The decrement must be `release` (or `acq_rel`), and the thread that brings the count
   to zero needs an `acquire` (an `acq_rel` decrement, or an acquire fence) before destroying the
   object, so that it sees every other owner's last writes.
6. **Does a later non-relaxed operation in the same thread cover it?** State which one. A relaxed
   store followed by a release store *to another variable* is published by that release store only
   to readers that acquire that other variable first.
7. **Would the code be correct if the load returned any value coherence allows?** That is any
   value in the variable's modification order that is not earlier than the last one this thread
   has already read or written, or than one whose store happens before the load. That is all
   `relaxed` promises: a relaxed load can lag behind another thread's latest store.
8. **Has it been measured?** On x86-64 `relaxed`, `acquire` and `release` loads and stores compile
   to the same `mov` (`memory-model.md` section 9): weakening them changes no instruction there. The gain
   exists for `seq_cst` stores on x86-64 and for all of them on Arm. If the target is x86-64 only
   and the operation is not a `seq_cst` store, prefer the stronger order and the simpler argument.
9. **Is it tested where it matters?** A stress test on AArch64, or a model-checker run, exercises
   it; a run on x86-64 does not.

A `relaxed` without a comment that answers these is a review finding, even when it is correct.

## 6. Review checklist for a lock-free structure

- [ ] A measurement shows the mutex version was the problem (`mutexes-and-contention.md` section 7).
- [ ] A maintained library was considered (`libraries.md`), and the reason for not using it is written down.
- [ ] The threading contract is stated and checked where possible: how many producers and consumers, which thread may call what.
- [ ] The progress guarantee is stated in exact terms, with what happens when a thread is suspended at the worst point (`progress-guarantees.md`).
- [ ] Every atomic operation names the reason for its order; every `relaxed` passes section 5.
- [ ] Every store-then-load handshake uses `seq_cst` on all its operations.
- [ ] Every hot atomic has `static_assert(std::atomic<T>::is_always_lock_free)`.
- [ ] No plain (non-atomic) object is read while another thread may write it, even if the result is discarded.
- [ ] ABA is addressed by name: counters that only grow, a tag of stated width, or a reclamation scheme (`reclamation.md`).
- [ ] The reclamation scheme is named, with its worst-case memory use when a thread stalls.
- [ ] Fields written by different threads are on different cache lines, using a project constant (`false-sharing.md`); `perf c2c` was run on the target.
- [ ] Waiting is deliberate: what callers do when a `try_` call fails, and no spinning with more threads than cores.
- [ ] Tests: invariant-checking stress test, run under ThreadSanitizer, and on a weakly ordered machine or in a model checker; suppressions are named and justified.
- [ ] Benchmarks report latency percentiles up to p99.99 and the maximum, against the mutex baseline, on the target hardware.

## 7. Sources

- Clang documentation, "ThreadSanitizer" (overheads, limitations, run-time flags, suppressions);
  google/sanitizers wiki, "ThreadSanitizerCppManual" and "ThreadSanitizerAtomicOperations".
- GCC manual, `-Wtsan`; GCC 11 release notes; diagnostics of GCC 16.2 observed on Compiler Explorer.
- GenMC manual and changelog (plv.mpi-sws.org/genmc, github.com/MPI-SWS/genmc).
- Relacy README, `relacy/relacy.hpp`, `relacy/test_params.hpp`, `example/` (github.com/dvyukov/relacy).
- CDSChecker and C11Tester pages (plrg.ics.uci.edu); herdtools7 repository; CppMem page.
- rigtorp/SPSCQueue README (GenMC in its test suite).
