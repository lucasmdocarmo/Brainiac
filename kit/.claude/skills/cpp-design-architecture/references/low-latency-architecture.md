# Architecture for low-latency services

The decisions above the level of a function that decide a service's tail latency: which thread
owns what, how work crosses between threads, what happens when a stage falls behind, how the hot
path is kept apart from everything else, how a run can be replayed exactly, and how configuration
changes without a lock. The threading models and backpressure in general are in the baseline
(`.claude/skills/advanced-cpp-engineering/references/concurrency-architecture.md`); the queue
implementations and their proofs in `.claude/skills/cpp-lock-free-concurrency/SKILL.md`; core
isolation and pinning in `.claude/skills/cpp-os-kernel-tuning/SKILL.md`. This file connects them
into one design, with a compiled example of the parts that are code.

## Contents

1. Ownership first: thread per core, shared nothing
2. Pipeline stages with single-producer single-consumer hand-offs
3. Back-pressure: decide what happens when a stage falls behind
4. Hot and cold paths, kept apart
5. Deterministic replay
6. Configuration without hot-path cost
7. Mechanical sympathy, and how to measure the architecture
8. Review questions
9. Sources

## 1. Ownership first: thread per core, shared nothing

Start from the data, not from the threads: list the mutable state on the hot path (books,
positions, open orders, sequence numbers, limits) and give each piece exactly one owning thread.
State with one writer needs no lock, no atomic read-modify-write and no cache-line transfer between
cores; every other design pays for at least one of those per access.

The shapes that follow from it:

| Shape | What it looks like | Latency trade-off |
|---|---|---|
| run to completion on one thread | the thread that reads the packet decodes it, updates the book, runs the strategy and the risk check, and sends the order | no hand-off at all; the whole path must fit the budget on one core, and a slow step delays everything behind it |
| pipeline | feed thread, then strategy thread, then order thread, joined by bounded SPSC queues | each stage stays small and single-threaded; each hand-off moves cache lines between cores (section 2) |
| sharded (thread per core) | N identical threads, instruments partitioned by key, nothing shared; cross-shard requests travel as messages | scales with cores until the partitioning is skewed; Seastar is the framework built on this model (`.claude/skills/cpp-low-latency-networking/references/asio-coroutines-frameworks.md`) |

Rules that keep any of them honest:

- **Hot threads do not block**: no mutex that can sleep, no system call, no allocation in the steady
  state (`.claude/rules/cpp/hot-path.md`). Everything that may block (disk, logging, DNS, a database)
  lives on other threads and is reached through a queue.
- **One writer per cache line.** Data written by different threads lives on different lines; check
  with `perf c2c` (`.claude/skills/cpp-lock-free-concurrency/references/false-sharing.md`).
- **Threads are placed deliberately**: a hot thread on its own core, its producer and consumer on
  cores that share a cache where the hardware allows, and the operating system kept off those cores.
  Placement is a deployment decision taken with the people who run the hosts
  (`.claude/skills/cpp-os-kernel-tuning/references/thread-setup-cpp.md`); the code exposes the
  choice in its configuration and does not hard-code it.

## 2. Pipeline stages with single-producer single-consumer hand-offs

A stage is a single-threaded loop that owns its state and talks to its neighbours only through
bounded queues. One example carries the pieces of this file together: an SPSC ring as the
hand-off, market data and configuration in one ordered stream (section 6), a wait policy for
back-pressure (section 3), the reject path kept out of line (section 4), and a journal that replays
to the same state (section 5).

```cpp
// C++20
#include <array>
#include <atomic>
#include <cassert>
#include <cstddef>
#include <cstdint>
#include <new>
#include <optional>
#include <thread>
#include <type_traits>
#include <variant>
#include <vector>

#if defined(_MSC_VER)
#pragma warning(disable : 4324)  // padding from alignas is intended
#define COLD_PATH __declspec(noinline)
#else
#define COLD_PATH [[gnu::cold, gnu::noinline]]
#endif

// ---- hand-off: bounded single-producer single-consumer ring ----
// Minimal form; the version with cached indices and its proof are in
// .claude/skills/cpp-lock-free-concurrency/references/queues.md.
template <class T, std::size_t N>
class SpscRing {
    static_assert((N & (N - 1)) == 0, "capacity must be a power of two");
    static_assert(std::is_trivially_copyable_v<T>);

public:
    bool try_push(const T& v) noexcept {
        const std::size_t t = tail_.load(std::memory_order_relaxed);  // only the producer writes tail_
        if (t - head_.load(std::memory_order_acquire) == N) return false;  // full
        slots_[t & (N - 1)] = v;
        tail_.store(t + 1, std::memory_order_release);  // publishes the slot
        return true;
    }
    std::optional<T> try_pop() noexcept {
        const std::size_t h = head_.load(std::memory_order_relaxed);  // only the consumer writes head_
        if (h == tail_.load(std::memory_order_acquire)) return std::nullopt;  // empty
        const T v = slots_[h & (N - 1)];
        head_.store(h + 1, std::memory_order_release);  // returns the slot to the producer
        return v;
    }

private:
    alignas(64) std::atomic<std::size_t> head_{0};  // 64: the cache line of current x86-64 parts
    alignas(64) std::atomic<std::size_t> tail_{0};
    alignas(64) std::array<T, N> slots_{};
};

// ---- events: market data and configuration share one ordered stream ----
struct Tick { std::uint64_t seq; std::uint32_t instrument; std::int64_t price; };
struct SetLimit { std::int64_t max_price; };  // a configuration change is just another event
struct Stop {};
using Event = std::variant<Tick, SetLimit, Stop>;

// ---- the engine: single-threaded, owns all its state, no locks, no allocation per event ----
class Engine {
public:
    explicit Engine(std::size_t journal_capacity) { journal_.reserve(journal_capacity); }

    bool on_event(const Event& e) {
        journal_.push_back(e);  // what was consumed, in order: the input for replay
        if (const Tick* t = std::get_if<Tick>(&e)) {
            if (t->price > max_price_) [[unlikely]] {
                reject(*t);
                return true;
            }
            last_[t->instrument % last_.size()] = t->price;
            state_hash_ = state_hash_ * 1'000'003u ^ static_cast<std::uint64_t>(t->price);
            return true;
        }
        if (const SetLimit* s = std::get_if<SetLimit>(&e)) {
            max_price_ = s->max_price;  // applied between events: no shared state, no lock
            return true;
        }
        return false;  // Stop
    }

    std::uint64_t state_hash() const noexcept { return state_hash_; }
    std::uint64_t rejects() const noexcept { return rejects_; }
    const std::vector<Event>& journal() const noexcept { return journal_; }

private:
    COLD_PATH void reject(const Tick&) noexcept { ++rejects_; }  // out of line, off the hot layout

    std::array<std::int64_t, 64> last_{};
    std::int64_t max_price_ = INT64_MAX;
    std::uint64_t state_hash_ = 0;
    std::uint64_t rejects_ = 0;
    std::vector<Event> journal_;
};

int main() {
    constexpr int ticks = 10'000;
    SpscRing<Event, 1024> ring;

    std::thread feed([&ring] {
        auto push = [&ring](const Event& e) {
            // Back-pressure policy for this stream: wait. A market-data feed that must never
            // fall behind would drop or conflate instead, and count what it dropped.
            while (!ring.try_push(e)) std::this_thread::yield();
        };
        for (int i = 0; i < ticks; ++i) {
            if (i == ticks / 2) push(SetLimit{900});
            push(Tick{static_cast<std::uint64_t>(i), static_cast<std::uint32_t>(i % 7), 500 + (i % 600)});
        }
        push(Stop{});
    });

    Engine live{ticks + 2};
    for (;;) {
        if (const std::optional<Event> e = ring.try_pop()) {
            if (!live.on_event(*e)) break;
        }
    }
    feed.join();

    // Deterministic replay: the same journal into a fresh engine gives the same state,
    // whatever the thread timing was in the live run.
    Engine replay{ticks + 2};
    for (const Event& e : live.journal()) replay.on_event(e);
    assert(replay.state_hash() == live.state_hash());
    assert(replay.rejects() == live.rejects() && live.rejects() > 0);
}
```

Compiled and run on GCC 16.2, Clang 23.1 (libstdc++ and libc++) and MSVC 19.51, and run under
ThreadSanitizer on GCC and Clang with no report; the queue's orderings are the ones explained in
the lock-free skill.

Design notes:

- **The events are trivially copyable values**: a `std::variant` whose alternatives are all
  trivially copyable was trivially copyable on the three libraries (the `static_assert` in `SpscRing`
  checks it), so a hand-off is a copy into a pre-allocated slot: no allocation, no ownership to
  transfer.
- **The consumer busy-polls**: it never sleeps, so it reacts without a scheduler wake-up, and it
  keeps one core at 100%. That is the usual choice for a hot stage on a dedicated core; a stage that
  may idle for long periods needs a different wait (a futex-based wait after a spin budget, at the
  cost of a wake-up latency).
- **Each hand-off moves data between cores**: the slot's cache line and the index lines travel from
  the producer's core to the consumer's. Batching (pop several, process several) amortises the index
  traffic; keeping each slot within one cache line keeps it to one line per message. `perf c2c`
  shows which lines move (`.claude/skills/cpp-lock-free-concurrency/references/queues.md` has the
  version that caches the other side's index to cut this traffic).
- **Single-threaded stages make the rest simple**: the engine needs no atomics, its state can be
  hashed and compared, and the same code runs live and in replay.

## 3. Back-pressure: decide what happens when a stage falls behind

Every bounded queue fills eventually. The policy is a design decision per stream, written next to
the queue:

| Policy | Fits | Cost |
|---|---|---|
| wait (spin, then yield or sleep) | internal streams where the producer can afford to slow down (the order path waiting for the gateway) | the producer's latency grows; only safe where nothing upstream overflows instead |
| drop newest and count | data whose loss is detected and recovered elsewhere (a feed with sequence numbers and a snapshot service) | a gap, then a recovery; the counter is an alert |
| conflate: keep only the latest value per key | prices and other state where only the newest value matters | intermediate values vanish; needs a keyed slot table instead of a FIFO |
| shed by age | requests that are worthless when late | needs a timestamp per item; turns overload into bounded latency |

Two facts to design around. The first queue of a market-data path is usually not yours: it is the
socket's receive buffer, and when it is full the kernel drops datagrams for that socket (on Linux,
the socket option `SO_RXQ_OVFL`, since 2.6.33, reports how many: socket(7)). The feed handler sees
the loss as a sequence gap (`trading-system-examples.md`, section 2, and
`.claude/skills/cpp-low-latency-networking/references/udp-multicast-market-data.md`). And a queue
size is a latency budget: by Little's law the time an item waits is the queue length divided by the
service rate (baseline, section 3), so size queues for the burst you must absorb, not "large to be
safe".

## 4. Hot and cold paths, kept apart

The hot path's instructions and data should be the only thing in the core's caches while it runs.

- **Error, logging and recovery code goes into separate functions** marked cold and not inlined. In
  the example, `reject` is `[[gnu::cold, gnu::noinline]]` (GCC and Clang) or `__declspec(noinline)`
  (MSVC). Compiled at `-O2`, GCC 16.2 and Clang 23.1 both placed it in the `.text.unlikely` section;
  GCC also split the caller's branch to it into a separate `(.cold)` fragment, and Clang reached it
  with a single conditional jump. The hot function's body stays short and contiguous.
- **`[[likely]]` and `[[unlikely]]` (C++20) only with a measurement** (`.claude/rules/cpp/performance.md`);
  a wrong hint makes the common case slower.
- **Hot and cold fields live apart.** The fields the per-message code reads go together in one small
  struct; descriptive data (names, configuration text, statistics read once a second) goes in
  another (`.claude/skills/cpp-computer-architecture/SKILL.md`).
- **Start-up is a different program from the steady state.** Allocate, reserve, pre-fault and load
  everything before the first message; the hot path then only reuses memory
  (`.claude/skills/cpp-memory-allocators/SKILL.md`). The example's journal is reserved for its full
  size before the first event for this reason.

## 5. Deterministic replay

If the engine is a deterministic function of its input stream, every production incident can be
reproduced exactly, every change can be tested against yesterday's traffic, and a shadow
implementation can run off the hot path (`refactoring-legacy.md`, section 4). The rules that make it
deterministic:

- **One ordered input stream per engine**, consumed by one thread. Everything that can change the
  engine's behaviour is an event in that stream: market data, order acknowledgements, timer ticks,
  configuration changes.
- **No hidden inputs.** The engine does not read the clock, a random generator, the environment or a
  global; time arrives as a field of the events (an injected clock), and seeds are configuration.
- **Journal what was consumed, not what was sent**, with a sequence number, at the point where the
  engine takes the event. Drops and reordering upstream then do not matter for replay: the journal
  is exactly what the engine saw.
- **Nothing depends on addresses or unordered iteration**: iteration over an `unordered_map` keyed by
  pointers, or a decision that depends on an allocation's address, changes between runs.
- **Check it**: replay the journal into a fresh engine and compare a hash of the state (the example's
  last assertions), in a test and in production tooling.
- **Same binary, same flags.** Floating-point results can change with the compiler, the flags
  (`-ffast-math`, FMA contraction) and the instruction set; replay with the build that produced the
  journal, or keep the engine in integer arithmetic (ticks, not floating-point prices).

The journal costs a copy per event into pre-allocated memory on the hot thread, then a write by
another thread; it must not be a system call on the hot path. For reproducing the *thread*
interleavings of a bug rather than the engine's input, `rr` records and replays a whole process
(`.claude/skills/cpp-debugging/references/gdb-and-rr.md`).

## 6. Configuration without hot-path cost

Three tiers, cheapest first:

1. **Fixed at build time**: policies as template parameters, `constexpr` tables, compile-time
   options. No run-time cost, and the compiler can specialise the code (`.claude/skills/cpp-templates-generic-programming/references/static-dispatch.md`).
2. **Fixed at start-up**: read, validated and stored in plain members before the first message, then
   only read by the owning thread. No synchronisation is needed for data that does not change after
   the threads that read it were started (thread creation orders everything before it).
3. **Changed at run time**: delivered to the owning thread as an event in its input stream, as
   `SetLimit` is in the example, and applied between two events. The hot path reads a plain member; a
   change is ordered with respect to the data it affects; and the change is in the journal, so replay
   reproduces it.

What to avoid: a hot thread that reads configuration through a mutex, re-reads a file, or follows a
pointer that another thread may swap without a reclamation scheme. Where many threads must see the
same changing configuration, the read-mostly patterns (seqlock, RCU-style pointer publication) and
their costs are in `.claude/skills/cpp-lock-free-concurrency/references/seqlock-spinlock-rcu.md`.

## 7. Mechanical sympathy, and how to measure the architecture

Martin Thompson's blog took the term from the racing driver Jackie Stewart: a driver who understands
the machine works in harmony with it (post of 15 July 2011). For a C++ service it means designing
with the machine's mechanisms in view: cache lines and the coherence traffic of shared writes, the
prefetcher's preference for sequential access, the branch predictor, the cost of a system call and
of a page fault. The mechanisms and their numbers, with sources, are in
`.claude/skills/cpp-computer-architecture/SKILL.md`.

Measure the architecture, not only the functions:

- **Per-stage latency**: timestamp an event when it enters and leaves each stage (a cycle counter or
  `std::chrono::steady_clock`, chosen as the profiling skill describes), and keep a histogram per
  stage with p50 to p99.99 and the maximum, corrected for coordinated omission
  (`.claude/skills/cpp-profiling-observability/references/latency-measurement.md`).
- **Queue depth** sampled per stage: a queue that is usually non-empty means the next stage is the
  bottleneck.
- **Cross-core traffic** with `perf c2c record` and `perf c2c report` on the running pipeline, and
  scheduling interference with `perf sched` or the kernel's tracing
  (`.claude/skills/cpp-profiling-observability/references/linux-perf.md`). Not executed here.
- **Replays** of recorded traffic for before-and-after comparisons, on the same machine and build
  (`refactoring-legacy.md`, section 5).

## 8. Review questions

- Does every piece of mutable hot-path state have exactly one owning thread? Which data crosses
  threads, through which queue, and is every queue bounded with a named full policy?
- Does any hot thread block, allocate, make a system call or take a lock in the steady state?
- Are error, logging and recovery paths out of line, and are hot and cold fields separated?
- Is the engine a deterministic function of a journaled input stream? Does it read the clock or any
  global directly? Is there a replay test that compares state hashes?
- How does configuration reach the hot thread? Is a run-time change an event in the same stream?
- Is latency measured per stage, as percentiles up to p99.99 and the maximum?

## 9. Sources

Checked on 2026-11-30:

- cppreference: `std::atomic` and memory orders, `std::variant`, `std::thread` constructor (its
  completion synchronizes with the start of the new thread), `[[likely]]`/`[[unlikely]]`.
- GCC manual: Common Function Attributes (`cold`, `noinline`); Microsoft Learn: `noinline`.
- Linux man-pages: socket(7) (`SO_RXQ_OVFL`), udp(7) (an unreliable datagram service).
- Martin Thompson, "Why Mechanical Sympathy?", mechanical-sympathy.blogspot.com, 15 July 2011.
- The example was compiled with warnings as errors on GCC 16.2, Clang 23.1 (libstdc++ and libc++) and
  MSVC 19.51, run on all of them, and run under AddressSanitizer with UndefinedBehaviorSanitizer and
  under ThreadSanitizer on GCC and Clang. The placement of the cold function was read from the
  assembly of GCC 16.2 and Clang 23.1 at `-O2` on Compiler Explorer.
- Books consulted for topics: *Software Architecture with C++* (chapters 4 and 11), *Clean Code in
  C++* (chapter 9). The guideline file of this round lists Seastar, the Disruptor pattern and `rr`
  for these topics; they are covered, with their versions, in the sister skills named above.
