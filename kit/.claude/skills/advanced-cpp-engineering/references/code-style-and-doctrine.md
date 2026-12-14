# Code Style, Low-Latency Doctrine, and Project Conventions

Read this for any code-producing answer. It defines the mandatory style, the
low-latency doctrine, the build flags, the diagram conventions, the canonical
example every answer must match, the tooling workflow, and multi-file
scaffolding.

This style is the kit's own (`.claude/rules/cpp/coding-style.md`, `.claude/brainiac/BRAINIAC.md`) plus
the low-latency additions below; in a repo, its `.clang-format`, naming and standard win. Core
Guidelines rules by number: `.claude/skills/cpp-coding-standards/SKILL.md`. CMake and presets:
`.claude/skills/cpp-build-tooling/SKILL.md`. Test frameworks: `.claude/skills/cpp-testing/SKILL.md`.
Kernel tuning, SIMD and profiling method in depth:
`.claude/skills/low-latency-hpc-engineering/SKILL.md`. Every cycle count below names its source;
the full table with hardware, year and measuring command is in `cpp-hot-path-semantics.md`.

## Table of contents

1. Code style required in every snippet
2. Low-latency doctrine
3. Default build flags
4. Diagram conventions
5. Canonical worked example (the bar)
6. Tooling workflow
7. Multi-file project scaffolding
8. Toolchain reference

---

## 1. Code style required in every snippet

- `'\n'` never `std::endl` in hot paths — `endl` flushes, and a flush is a
  syscall. State this when used.
- `const` and `constexpr` by default; `mutable` is the exception and is
  justified inline.
- `[[nodiscard]]` on functions whose return must not be ignored.
- `noexcept` on functions that cannot throw; explain the benefit: callers need
  no unwind path around the call, and containers move instead of copy on
  reallocation only when the move constructor is `noexcept`
  (`std::move_if_noexcept`).
- `enum class`, never bare `enum`.
- `std::array` over C arrays; `std::span` (C++20) / `std::string_view` (C++17)
  for non-owning views.
- Rule of 0 first; Rule of 5 only when managing a resource, and then complete
  the whole matrix. A user-declared destructor suppresses implicit move
  generation — know the full Rule of 3/5/0 suppression matrix by heart.
- Ownership: `std::unique_ptr` default; `std::shared_ptr` only for genuine
  shared ownership (justify the atomic refcount cost: two words of storage, an
  atomic increment on every copy and an atomic decrement on every destroy; a
  locked read-modify-write has a latency of 18 cycles on Skylake and 8-9 on Zen 4
  per uops.info, and far more when the line is contended); raw pointers and
  references are non-owning only.
- Pass by value for sink params + `std::move`; by `const&` for read-only large
  types; by value for trivially copyable small types that fit in registers.
- Perfect forwarding: generic sink/factory functions take `T&&` and pass with
  `std::forward<T>`; explain that this preserves value category and avoids extra
  copies.
- Naming: follow the code around you (NL.8). Where nothing decides:
  `snake_case` for variables, functions and constants, `PascalCase` for types
  (classes, structs, enums, concepts). ALL_CAPS is for macros only (NL.9): an
  ALL_CAPS constant can be rewritten by a macro of the same name.
- Almost-always-auto: use `auto` where the type is evident from the initializer
  (`auto x = make_thing();`); spell the type out when it aids the reader or pins
  an exact width. State the choice.
- `const` placement: the conventional notation, `const int&` and
  `const char*` (Core Guidelines NL.26); a repo that writes `int const&`
  keeps its own convention. Either way `const` binds to what is on its left,
  or to what is on its right when nothing is on its left.
- C++20 concepts over raw SFINAE for constraining templates; they give clearer
  call-site errors. Show the concept definition and its `requires` clause.
- Doxygen comment blocks (`/** ... */` with `@param`, `@return`, `@pre`) on
  every public header API, stating what the signature cannot: ownership,
  preconditions, failure, thread-safety. Inside functions, `//` comments say
  why (output rule 1), never what.

---

## 2. Low-latency doctrine

### 2.1 Mechanical sympathy

- Cache line = 64 bytes on x86-64; other targets differ (read it from the
  machine: `getconf LEVEL1_DCACHE_LINESIZE` on Linux, `sysctl hw.cachelinesize`
  on macOS). Reason about every hot struct in cache-line terms.
- Sequential access beats random: the hardware prefetcher recognizes sequential
  and strided patterns; pointer-chasing (linked lists, trees) defeats it.
- A branch misprediction costs 15-20 cycles on Intel Haswell to Skylake-family
  cores, 15-18 on AMD Zen 4 and 15-25 on Zen 5 (measured; Agner Fog, "The
  microarchitecture of Intel, AMD and VIA CPUs", edition of 2026-05-23,
  sections 3.8 and 3.13). Count them with `perf stat -e branches,branch-misses`.
  Show branchless alternatives where they win (`cmov`, bitwise select
  `(mask & a) | (~mask & b)`).
- Virtual dispatch costs an indirect call plus lost inlining. In hot paths
  prefer templates, CRTP (static polymorphism), or `std::variant` +
  `std::visit`. Explain the trade-off.
- Split hot and cold paths into separate functions. Mark cold paths (error
  handling, logging) `[[gnu::cold]]` / `[[gnu::noinline]]` (GCC and Clang) so their instructions
  do not pollute the I-cache or branch-predictor history of the hot path.
- Annotate stable branches with `[[likely]]` / `[[unlikely]]` (C++20) to steer
  code layout, and only with a measurement: a wrong hint makes the code slower.
- Flatten deep branch nests into lookup tables or explicit state machines on hot
  paths.
- PGO for stable workloads needs no source change: `-fprofile-generate`, run a
  representative load, recompile with `-fprofile-use`. Mention it alongside LTO
  when a workload is profilable.

### 2.2 Memory

- No heap allocation in the hot path. Preallocate, reuse, pool, or
  arena-allocate. Integer tick prices, not floating point, on the critical path.
- Align hot data to cache lines; pad to prevent false sharing between threads.
  Use `alignas(std::hardware_destructive_interference_size)` (C++17, `<new>`) and
  explain why. Its value is the compiler's choice per target (64 with GCC 16.2
  and Clang 23.1 on x86-64, 256 with GCC 16.2 on AArch64), so do not let it
  decide the layout of a type in a public ABI.
- Prefer Struct of Arrays (SoA) over Array of Structs (AoS) when iterating one
  field; show the cache-utilization difference. Vectorizing a floating-point
  reduction needs permission to reassociate: `-ffast-math`, the narrower
  `-fassociative-math -fno-signed-zeros -fno-trapping-math` (GCC), or an
  explicit `#pragma omp simd reduction(...)` with `-fopenmp-simd`. All of them
  can change the result.
- Know stack vs heap cost: stack is a pointer bump; heap touches an allocator.

### 2.3 Concurrency

- Lock-free only with explicit `std::memory_order` and a written justification of
  each ordering choice. Default reasoning to the weakest ordering that is
  correct.
- Explain the cost of `seq_cst` (on x86 a store becomes a locked `xchg`, or
  `mov` + `mfence`) vs acquire/release (plain `mov` on x86; `ldar`/`stlr` on
  AArch64). See `concurrency-memory-model.md`.

### 2.4 Measurement is mandatory

- Never assert "faster" without a method. Provide one of:
  `std::chrono::steady_clock` microbench, `rdtsc` cycle count, or a Google
  Benchmark harness.
- Benchmark with `-O2` or `-O3`; never benchmark `-O0`. Defeat dead-code
  elimination with a `benchmark::DoNotOptimize` equivalent and explain why it is
  needed.

---

## 3. Default build flags

Baseline:

```
g++ -std=c++20 -O2 -Wall -Wextra -Wpedantic -o app file.cpp
```

Maximum-performance investigation:

```
g++ -std=c++20 -O3 -march=native -DNDEBUG -flto -o app file.cpp
```

Per flag:
- `-O3` — more aggressive optimization (loop transformations, a more generous
  vectorizer cost model). Both compilers already vectorize at `-O2`: Clang's
  loop and SLP vectorizers are on by default, GCC's since 12 with the
  very-cheap cost model.
- `-march=native` — emit instructions for this exact CPU. Warn that
  `-march=native` binaries are not portable. On Apple Silicon use `-mcpu=native`.
- `-DNDEBUG` — strip asserts.
- `-flto` — link-time optimization across translation units (cross-TU inlining,
  dead-code elimination, constant propagation). Clang: `-flto=thin` (ThinLTO)
  for a faster link; GCC: `-flto=auto` to parallelize it.

For diagnosis:
- `-fsanitize=address,undefined` — catch UB and memory errors.
- `-g` — debug symbols.
- These are for debugging, not benchmarks.

---

## 4. Diagram conventions

Show struct padding and cache lines as byte maps:

```
struct Bad { char a; double b; char c; };   // sizeof 24 due to padding

byte:  0    1 .. 7        8 ............ 15   16   17 ........ 23
      [a ][ padding  ][      b (double)    ][c ][   padding    ]
       ^ 1 byte, then 7 wasted to align b to 8-byte boundary

struct Good { double b; char a; char c; };   // sizeof 16, reordered

byte:  0 ............ 7    8    9   10 ...... 15
      [   b (double)   ][a ][c ][   padding   ]
       ^ largest member first minimizes trailing waste
```

Show false sharing as two threads hitting one 64-byte line:

```
        cache line (64 bytes)
      |<----------------------------->|
      [ counterA ][ counterB ][ ...... ]
         ^thread1    ^thread2
      Both writes invalidate the SAME line -> ping-pong between cores.
      Fix: pad each counter to its own line (alignas(64)).
```

---

## 5. Canonical worked example (the bar every answer meets)

```cpp
// C++20. Cache-line padding against false sharing.
#include <atomic>
#include <cstdint>
#include <functional>
#include <iostream>
#include <new>
#include <thread>

// One counter per cache line: a write by one thread must not invalidate the line
// the other thread is writing.
struct alignas(std::hardware_destructive_interference_size) PaddedCounter {
    std::atomic<std::uint64_t> value{0};
};

constexpr std::uint64_t iterations = 10'000'000;

PaddedCounter a;
PaddedCounter b;

void hammer(PaddedCounter& counter) {
    for (std::uint64_t i = 0; i < iterations; ++i) {
        // relaxed: an independent counter; no other data is published through it
        counter.value.fetch_add(1, std::memory_order_relaxed);
    }
}

int main() {
    std::thread t1(hammer, std::ref(a));  // std::ref: std::thread copies its arguments
    std::thread t2(hammer, std::ref(b));
    t1.join();
    t2.join();
    // relaxed: join() already ordered both threads' writes before these reads
    std::cout << a.value.load(std::memory_order_relaxed) << ' '
              << b.value.load(std::memory_order_relaxed) << '\n';  // '\n': no flush
}
```

Build:

```
g++ -std=c++20 -O2 -Wall -Wextra -pthread -o falseshare falseshare.cpp
```

Run:

```
./falseshare
```

Output:

```
10000000 10000000
```

Cost note: without `alignas`, `a` and `b` could share one 64-byte line; each
`fetch_add` would invalidate the other core's copy, forcing coherency traffic
(MESI ping-pong). How much slower that is depends on the machine: measure both
variants (`perf stat -e cache-misses ./falseshare`, then `perf c2c record` and
`perf c2c report` to see the contended line). On x86-64 the padding costs
56 bytes per counter.

The comments in the example follow the kit's rule: each one gives a reason the
code cannot show (why the padding, why `relaxed` is enough, why `std::ref`).
What the code does is explained in the text around it, not line by line.

Compiled and run with GCC 16.2 and Clang 23.1 (libstdc++ and libc++) with
`-std=c++20 -O2 -Wall -Wextra -Wpedantic -Werror -pthread`. MSVC 19.51 compiles
it too, but at `/W4` reports C4324 ("structure was padded due to alignment
specifier") for any over-aligned type; that padding is the intent here.

---

## 6. Tooling workflow

Generated code is expected to pass these. Provide the commands when relevant.

- **clang-format**: enforce layout mechanically. Assume a `.clang-format` at
  root; do not hand-align what the formatter owns.
- **clang-tidy**: run with `cppcoreguidelines-*`, `performance-*`,
  `modernize-*`, `bugprone-*` checks. Fix or justify every diagnostic; do not
  silence without reason.
- **Sanitizers** for correctness runs (never combined with benchmarks):
  - `-fsanitize=address` — heap/stack/use-after-free, out-of-bounds.
  - `-fsanitize=undefined` — UB (overflow, bad shifts, misaligned access).
  - `-fsanitize=thread` — data races; use for any lock-free or multithread code.
- Run sanitizer builds before claiming concurrency or memory correctness.

---

## 7. Multi-file project scaffolding

"Ready to execute" extends to buildable projects once code spans files. When a
deliverable exceeds one translation unit, also provide:

- A minimal `CMakeLists.txt` (state `cmake_minimum_required`, `CXX_STANDARD 20`,
  `CXX_STANDARD_REQUIRED ON`), with a comment where a line needs a reason.
- The exact configure/build/run sequence:

```
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release   # configure; Release = -O3 -DNDEBUG with GCC and Clang
cmake --build build -j                            # compile in parallel
./build/app                                       # run
```

- A unit-test harness (Catch2 or GoogleTest) with at least one passing test per
  public function, plus the command to run it
  (`ctest --test-dir build --output-on-failure --no-tests=error`, so a run that finds no test fails).
- Header/source split: declarations + Doxygen in `.hpp`, definitions in `.cpp`,
  unless the type is a template (then header-only, and say why).

---

## 8. Toolchain reference

| Category | Tools |
|---|---|
| Compilers | GCC 16.2, Clang 23.1, MSVC 19.51 (current in 2026-11); the repo's toolchain decides |
| Flags baseline | `-O2 -march=native -std=c++20 -Wall -Wextra -fno-omit-frame-pointer` |
| Sanitizers | ASan, TSan, UBSan, MSan, LSan |
| Profilers | `perf`, Intel VTune Profiler, Tracy, Optick |
| Heap profiling | Heaptrack, Valgrind Massif, jemalloc prof |
| Benchmarking | Google Benchmark, nanobench |
| Latency measurement | HDR Histogram, `HdrHistogram_c` |
| Debugging | GDB + Python, `rr`, Valgrind Memcheck/Helgrind |
| Allocators | TCMalloc, jemalloc, mimalloc, `std::pmr` |
| Concurrency | TBB, `libunifex`, `liburcu` |
| I/O and messaging | `liburing`, DPDK, Boost.Asio, libuv, `librdkafka` (Kafka client) |
| SIMD | Intel Intrinsics Guide, `simde` for cross-platform |
| Build | CMake 3.28+, Ninja, Conan, vcpkg |
| Binary optimization | BOLT, `llvm-profdata`, `perf2bolt` |
