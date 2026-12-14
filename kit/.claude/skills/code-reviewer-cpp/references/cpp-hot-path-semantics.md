# C++ Language Semantics on the Hot Path

The hardware chapters explain what the machine does. This one explains which C++ constructs make
the machine do it, what each one costs according to a published measurement, and how to measure the
same thing on the target. A figure from a table is a starting hypothesis; the measurement on the
target is the evidence.

Depth on the neighbouring topics lives elsewhere and is not repeated here: cache, TLB, NUMA and
kernel tuning, SIMD, lock-free structures and the profiling method are in
`.claude/skills/low-latency-hpc-engineering/SKILL.md`; containers and their complexity guarantees
in `.claude/skills/cpp-stl/SKILL.md`.

## The cost table

Every row names its source, the hardware and the year. Cycle counts are for the named core only;
divide by the clock frequency in GHz to get nanoseconds. Sources, with the edition used:

- **Fog-M**: Agner Fog, "The microarchitecture of Intel, AMD and VIA CPUs", edition of 2026-05-23
  (agner.org/optimize). Measured by the author.
- **Fog-C**: Agner Fog, "Optimizing software in C++", edition of 2026-09-10 (agner.org/optimize).
- **Intel-ORM**: Intel 64 and IA-32 Architectures Optimization Reference Manual, volume 1, document
  248966-051US, October 2026.
- **uops**: uops.info instruction tables (measured latency and throughput per microarchitecture),
  read 2026-11-26.
- **Dean**: J. Dean, "Designs, Lessons and Advice from Building Large Distributed Systems", LADIS
  2009 keynote, slide "Numbers Everyone Should Know". The slide names no machine; P. Norvig's
  "Teach Yourself Programming in Ten Years" carries nearly the same list as "approximate timing
  for various operations on a typical PC". Treat these as 2009-era orders of magnitude.
- **FlexSC**: L. Soares and M. Stumm, "FlexSC: Flexible System Call Scheduling with Exception-Less
  System Calls", OSDI 2010.
- **Li**: C. Li, C. Ding and K. Shen, "Quantifying the Cost of Context Switch", ExpCS 2007.
- **Mallacc**: S. Kanev, S. Xi, G.-Y. Wei and D. Brooks, "Mallacc: Accelerating Memory Allocation",
  ASPLOS 2017.
- **P2544**: T. Neumann, "C++ exceptions are becoming more and more problematic", WG21 paper
  P2544R0, 2022.

| What | Published figure | Hardware, year | Source | Mechanism and notes |
|---|---|---|---|---|
| L1 data cache load | 4 cycles | Intel Skylake; AMD Zen 4 and Zen 5 | Fog-M tables 11.2, 24.1, 25.1; Intel-ORM table 2-16 | Load-to-use latency of a hit. Ice Lake client: 5 cycles with a 48 KB L1D (Intel-ORM table 2-9) |
| L2 cache load | 14 cycles (12 on Skylake client, 13 on Ice Lake client) | Skylake, Zen 4, Zen 5; Skylake client; Ice Lake client | Fog-M same tables; Intel-ORM tables 2-16, 2-9 | Per-core cache: 256 KB to 1 MB on Skylake-family parts, 1 MB on Zen 4 and Zen 5 |
| L3 cache load | 34-85 cycles; 47; about 55 | Skylake family; Zen 4; Zen 5 | Fog-M same tables | Shared between cores. Intel-ORM gives 44 cycles as the fastest latency on Skylake client and notes that software-visible latency varies with the access pattern |
| Main memory reference | 100 ns; 250 cycles | unnamed machine, 2009; 2.3 GHz Core i7 (Nehalem), 2010 | Dean; FlexSC section 2.2 | A load that misses every cache level. The next address of a pointer chase is known only when this load completes, so such misses do not overlap |
| Branch misprediction | 15-20 cycles; 15-18; 15-25 | Haswell to Skylake family; Zen 4; Zen 5 | Fog-M sections 3.8, 3.13 | The pipeline is flushed and refilled from the correct target |
| Virtual call or call through a function pointer | "a few clock cycles more" than a direct call when the target is predicted; a misprediction penalty of 10-20 cycles when the target changes | no machine named, 2026 edition | Fog-C sections 7.7, 7.22 | One load of the vptr and one of the slot, then an indirect branch. The larger cost is usually the inlining that did not happen |
| Store-to-load forwarding | 4 cycles for a 32- or 64-bit operand (5 for other sizes); about 11 cycles extra when the read is larger than the write or straddles written and unwritten bytes | Skylake | Fog-M section 11.13 | Reading back what was just written, for example a value passed through memory |
| Locked read-modify-write (`fetch_add`, `compare_exchange`, a `shared_ptr` reference count) | latency 18 cycles; 18-19; 8-9 | Skylake; Alder Lake P-core; Zen 4 | uops: `LOCK XADD m64,r64`, `LOCK CMPXCHG m64,r64` | Uncontended, with the line already in L1 in exclusive state. Under contention the line moves between cores and the cost is that of the cache-line transfer, not of the instruction |
| `seq_cst` store | `XCHG m64,r64`: latency 18 cycles; 17. `MFENCE`: one per 33 cycles; 38; 58 | Skylake; Alder Lake P-core. Skylake; Alder Lake P-core; Zen 4 | uops | GCC 16.2 and Clang 23.1 emit `xchg`; `mov` + `mfence` is the other valid encoding. Loads and release stores are plain `mov` on x86-64 |
| `PAUSE` in a spin loop | one per 9 cycles; 141; 40; 165; 65 | Haswell; Skylake; Cascade Lake; Alder Lake P-core; Zen 4 | uops (throughput) | The duration differs by more than ten times between cores, so a spin count tuned on one is wrong on another: bound a spin by time, not by iterations |
| `RDTSC` / `RDTSCP` | one per 25 / 32 cycles; 26 / 33; 35 / 65 | Skylake; Alder Lake P-core; Zen 4 | uops (throughput) | The floor for the cost of a timestamp; neither instruction is serializing |
| `malloc`, thread-cache fast path | 18-20 cycles "assuming cache hits"; in four SPEC CPU2006 programs more than 60% of allocator time went to calls under 100 cycles | Haswell, TCMalloc built with GCC 6.1, 2017 | Mallacc section 3 | The fast path is cheap; the tail is the refill from the central lists, the page heap and the kernel, which no published average describes. Measure the distribution |
| Minimal system call | 150 cycles round trip (79 in, 71 out); up to 14,000 cycles before user-mode IPC recovers after a `pwrite` | 2.3 GHz Core i7 (Nehalem), Linux, 2010 | FlexSC sections 1, 2.1 | The direct cost is small; the indirect cost is the kernel's footprint in the caches, TLB and branch predictor. With page-table isolation (the Meltdown mitigation) each entry and exit also writes CR3, "on the order of a hundred cycles" each (Linux kernel documentation, `arch/x86/pti`) |
| Context switch | 3.8 µs direct; several µs to more than 1,000 µs in total once the cache contents have to be reloaded | dual 2.0 GHz Xeon, 512 KB L2, Linux 2.6.17, 2007 | Li sections 2, 3 | The direct cost is the kernel path; the total depends on the working set the thread has to bring back |
| Uncontended mutex lock and unlock | 25 ns | unnamed machine, 2009 | Dean | "Futex operation occurs entirely in user space for the noncontended case" (futex(7)): two locked operations and no system call. A contended lock adds a `futex` system call and usually a context switch: see those rows |
| Exception thrown and caught | 100,000 calls with 10% of them throwing: 19 ms without failures, 23 ms with, on one thread (so roughly 0.4 µs per throw, derived from those two numbers); 247 ms on 12 threads | AMD Ryzen 9 5900X, GCC 11.2, Linux, 2022 | P2544 | The unwinder took a global mutex to protect the unwind tables, so throwing did not scale across threads. glibc 2.35 added `_dl_find_object` so that unwinders can avoid that lock; measure on the toolchain in use. No instructions are added to the path that does not throw |
| Page walk after a TLB miss | variable: "hundreds of cycles" when the page-table entries are no longer in the last-level cache | Intel cores, 2026 edition | Intel-ORM, sections on TLB misses and the `DTLB_LOAD_MISSES` events | Average cost on the target = walk-duration event divided by completed walks (the event names differ per core: `perf list` shows them) |

Rows that an earlier version of this table carried without a source were removed: a non-inlined
direct call, a `std::function` call, a contended `compare_exchange`, a contended mutex and the
`malloc` slow path. Their mechanism is described below, and each is measured with the commands
that follow; no trustworthy general figure exists for any of them.

### Measuring the same thing on the target

Linux; `perf` needs access to the counters (`perf_event_paranoid`, an administrator's setting).

```bash
# Cache, TLB and branch behaviour of the whole run (-d adds L1 and LLC events, -d -d adds dTLB and iTLB)
perf stat -d -d ./app <workload>
perf stat -e branches,branch-misses,page-faults,minor-faults,major-faults,context-switches,cpu-migrations ./app <workload>

# Memory latency per cache level (lmbench): array sizes up to 1024 MB, stride 128 bytes
lat_mem_rd 1024 128

# Cache-line contention between threads (false and true sharing)
perf c2c record ./app <workload>
perf c2c report

# System calls: how many, which, and how long each took in total
perf trace -s ./app <workload>
perf bench syscall basic            # cost of a minimal system call on this kernel and CPU
perf bench sched pipe               # two tasks passing a token through pipes: context-switch cost

# Lock contention. A contended std::mutex reaches the kernel only as futex calls and off-CPU
# time; perf lock reports the kernel's lock types (perf-lock(1) lists them), not user-space mutexes
perf trace -s -e futex ./app <workload>
perf record --off-cpu -g ./app <workload>     # where threads wait (perf 5.19 or later, built with BPF)

# Where the cycles go, with call stacks (frame pointers by default; --call-graph dwarf otherwise)
perf record -g ./app <workload>
perf report
```

For the cost of one construct (an atomic operation, an allocation, a virtual call, a throw), write
a Google Benchmark case that does only that and report cycles and instructions with
`--benchmark_perf_counters=CYCLES,INSTRUCTIONS` (the library must be built with libpfm);
`benchmarking-and-statistics.md` has the hazards. These commands are Linux-only; the Windows and
macOS profilers are not covered here.

## What costs time on a hot path, and how to see it

| Cost | Why it is expensive | How to see it | What to change |
|---|---|---|---|
| Allocation | The fast path is tens of cycles, but a miss in the thread cache takes a lock or enters the kernel, and the time is unbounded | Count calls: a counting `operator new` in tests, or `perf record -g` and the share of `malloc`/`free` | Pre-size, pool, arena; no allocation after start-up on the path |
| System call | Mode switch plus the kernel's cache and TLB footprint | `perf trace -s`, or `strace -c` | Batch (`writev`, `sendmmsg`, io_uring), move to a different thread, or avoid (vDSO clocks) |
| Page fault | A minor fault is a trap and a page-table update; a major fault waits for storage | `perf stat -e minor-faults,major-faults`; `perf record -e page-faults -g` | Pre-fault (`MAP_POPULATE`, or touch every page at start-up), `mlockall(MCL_CURRENT \| MCL_FUTURE)`, reuse memory instead of returning it |
| Lock and futex wait | An uncontended lock is two atomic operations; a contended one sleeps in the kernel and pays a context switch on wake-up | `perf trace -s -e futex` counts the `futex` calls; an off-CPU profile (`perf record --off-cpu`) shows where threads wait; `perf lock` covers kernel locks only | One owner per datum, a queue between threads, shorter critical sections |
| Cache and TLB miss | 4 cycles becomes 14, about 50, or a memory access (table above) | `perf stat -d -d`; `perf mem record` for the addresses | Contiguous data, hot and cold fields split, smaller elements, huge pages for large working sets |
| Branch misprediction | 15-20 cycles each | `perf stat -e branches,branch-misses`; `perf annotate` for the branch | Sort or partition the data, make the hot case fall through, branch-free selects where the data is unpredictable |
| Virtual or indirect dispatch | Cheap when predicted; a misprediction when the target varies; inlining is lost either way | `perf annotate` on the call site; `branch-misses` | `final`, templates, a `variant`, or batching by concrete type |
| False sharing | Two threads writing different objects in one line keep moving the line between cores | `perf c2c report` (the HITM columns) | `alignas(std::hardware_destructive_interference_size)`, per-thread data |
| Copies | A copy the code did not ask for: a throwing move, a `const` member, a by-value parameter | Count copies in a test type; `perf report` shows `memcpy`/`memmove` and copy constructors | The rules in the next section |

Report the effect of any change as a latency distribution, not a mean: p50, p99, p99.9, p99.99 and
the maximum, recorded in an HdrHistogram from the intended start time of each operation so that a
stall is not hidden by coordinated omission (`benchmarking-and-statistics.md`, section 4). An
optimization that lowers the mean and leaves the maximum where it was has not changed what a
latency budget cares about.

## Copies, moves, and elision: eliminating work rather than speeding it up

The fastest operation is the one that does not happen. Ranked by effect:

1. **Guaranteed elision** (C++17). `return T{...}` and `f(T{...})` construct in place. Free.
2. **NRVO**. `return local;` - and never `return std::move(local);`, which defeats it.
3. **Move**. A pointer steal, if the type is designed for it.
4. **Copy**. What you actually get when any of the above is broken.

Three things silently break the chain on hot paths:

- **A non-`noexcept` move constructor.** `std::vector` growth calls `std::move_if_noexcept`, so a
  throwing-move type is *copied* on every reallocation. Assert it:
  `static_assert(std::is_nothrow_move_constructible_v<Order>);` in the same header as the type.
- **A user-declared destructor** suppresses implicit move generation entirely. A logging
  destructor added for debugging turns a movable message type into a copy-only one.
- **`const` return values or `const` members.** A `const` member is copied by the implicit move
  constructor and deletes the implicit move assignment; a `const` return value cannot be moved
  from. Both compile and silently copy.

Interface rules that follow: take `std::string_view`/`std::span` when you only read; take by value
and `std::move` into place when you store; take `const&` for large read-only parameters; never take
`const std::string&` for something you will copy anyway.

## Allocation: the only optimization that changes the tail

Mean allocation cost is small; allocation *variance* is what breaks p99.9. Steady-state
zero-allocation on the hot path is the target, and it is achievable:

- Pre-size everything at init (`reserve`, fixed-capacity types, object pools) and make post-startup
  allocation a CI-detected bug with a counting allocator or a `malloc` hook that aborts.
- `std::pmr::monotonic_buffer_resource` over a stack or static buffer gives per-request arena
  semantics with standard containers and no custom allocator type infecting the signatures
  (C++17; a fragment from inside a function, `Quote` being your element type, headers `<array>`,
  `<cstddef>`, `<memory_resource>`, `<vector>`):

```cpp
std::array<std::byte, 64 * 1024> buf;
std::pmr::monotonic_buffer_resource arena{buf.data(), buf.size(), std::pmr::null_memory_resource()};
std::pmr::vector<Quote> quotes{&arena};   // no malloc; null upstream makes overflow throw, not silently allocate
```

- `std::pmr::unsynchronized_pool_resource` for uniform-size churn; a hand-rolled free list when the
  size class is single and known.
- Small-buffer optimization is why a short `std::string` (up to 15 chars in libstdc++ and the MSVC
  STL, 22 in 64-bit libc++; measured) and a small `std::function` target (libstdc++ 16: at most 16 bytes and trivially copyable; libc++ 23: up to 24 bytes; measured) are
  allocation-free. None of these sizes is guaranteed by the standard. Design your own hot types
  with an inline capacity rather than a `vector` member.
- `std::allocate_at_least` (C++23; libstdc++ 16, libc++ 15, MSVC 19.30) returns the real capacity
  the allocator rounded up to. A container benefits only if its implementation calls it.
- Stateful allocators propagate by the `propagate_on_container_*` traits. With
  `propagate_on_container_move_assignment` false and unequal allocators, a move-assign degrades to
  an element-by-element move; with `propagate_on_container_swap` false and unequal allocators,
  `swap` is undefined behaviour. `std::pmr` containers never propagate (the allocator is a runtime
  pointer that stays with its container), so the same two cases apply to them when the resources
  differ.

## Dispatch: what to use when the branch is hot

| Mechanism | Cost | Use when |
|---|---|---|
| Templates / CRTP | No dispatch at run time; the call can be inlined | The set of types is known at compile time and the code-size multiplication is acceptable |
| `if`/`switch` over an enum + `std::variant` | A compare-and-branch or a jump table on the index; the alternatives are stored in place | Closed set, and visitation should be checked for exhaustiveness |
| Virtual | One load + indirect branch | Genuinely open set, call site is monomorphic in practice |
| `std::function` | Indirect call + maybe an allocation | Cold paths and configuration only - never the hot loop |
| Function pointer / `std::function_ref` (C++26 draft; libstdc++ 16 only, not in libc++ 23 or MSVC 19.51) | Indirect call, no allocation | Non-owning callback on a hot path |

The decisive question is not "virtual is slow" but **is the indirect branch predictable**. A call
site that always reaches the same target costs a few cycles more than a direct call; a site whose
target keeps changing pays a misprediction (cost table above). Sorting work by type before
dispatching (batching by concrete type) turns the second into the first. Whether that or removing
`virtual` helps more is a measurement: compare `branch-misses` and the time of both variants.

Devirtualization is real but fragile: it needs `final`, a locally-provable dynamic type, or LTO's
whole-program view. Verify on Compiler Explorer rather than assuming - see
`.claude/skills/low-latency-hpc-engineering/references/profiling-methodology.md` for confirming it
in the built binary.

## Exceptions, RTTI, and the flags people reach for reflexively

- The Itanium model adds **no instructions to the non-throwing path** - no branch, no flag. The
  cost is binary size (unwind and handler tables, landing pads) and an expensive throw; measure
  both on the target.
- `-fno-exceptions` therefore should not be expected to speed up the happy path; measure before
  claiming it does. Its usual justifications are determinism (no unbounded unwinder call in a
  real-time deadline), binary size, and freestanding targets. Under it (GCC 16.2 and Clang 23.1,
  tested), `throw` and `try` in your own code are compile errors, the standard library's throwing
  paths end the program, and `new` still does not return null on failure unless you use
  `std::nothrow`.
- On a hard-deadline path the right pattern is not "no exceptions" globally but **no throwing
  inside the deadline**: pre-allocate, use `std::expected`/error codes inside the loop, and let the
  cold configuration paths throw normally.
- `-fno-rtti` is a separate decision (it removes `typeid` and every `dynamic_cast` that needs
  run-time type information; exceptions still work); do not bundle it with `-fno-exceptions` out
  of habit.
- `noexcept` on hot functions is worth marking where nothing can throw: callers need no cleanup
  code for an exception from that call, and it enables the move optimizations above. It is a
  promise: a `noexcept` function that does throw terminates the program.

## Compiler hints that are worth their risk

- `[[likely]]`/`[[unlikely]]` (C++20) affect block layout; use only where the profile proves the
  bias, and prefer PGO, which measures it. `__builtin_expect_with_probability` where a number is
  known.
- `[[assume(expr)]]` (C++23; GCC 13, Clang 19, MSVC 19.51) tells the optimizer a fact it cannot
  prove - alignment, ranges, non-null. **A false assumption is UB**, so each one needs an
  assertion in the debug build: `assert(x > 0); [[assume(x > 0)]];`
- `std::assume_aligned<64>(p)` (C++20) is the portable spelling of the alignment promise that
  unlocks aligned vector loads. The promise attaches to the pointer it *returns*; use that one.
- `__restrict` on pointer parameters (a GCC, Clang and MSVC extension; C++ has no `restrict`)
  removes aliasing pessimism and can be the change that lets a loop vectorize; it is a promise
  the compiler cannot check.
- GCC `-fno-semantic-interposition` for shared libraries, so intra-library calls to exported
  functions can be inlined.
- What not to reach for: `inline` as a performance hint (its meaning is the one-definition rule;
  compilers are free to ignore it for inlining), `register` (removed in C++17),
  `volatile` for anything but MMIO and `sig_atomic_t`, and `-ffast-math` on code that inspects NaN,
  relies on FP ordering, or needs reproducible results across machines.

## Review questions for a hot path

- How many allocations per operation, measured - not reasoned about?
- Is every type stored in a container nothrow-movable, and asserted?
- Is any hot dispatch site polymorphic in practice, and can the work be batched by type?
- Does any hot loop take `std::function`, `shared_ptr` by value, or `const std::string&` it then
  copies?
- Is any `[[assume]]` unaccompanied by a debug assertion?
- Are the exception paths outside the deadline, or inside it?
