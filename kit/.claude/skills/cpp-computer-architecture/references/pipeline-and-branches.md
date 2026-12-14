# Pipelines, ports, branch prediction and branchless code

What an out-of-order core does with a hot loop, what a mispredicted branch costs, how to write code
without a branch, how to prove what the compiler emitted, and when the branchless version is the slower
one. The last section covers speculation and the mitigations that cost time.

Checked on 2026-11-26. Sources are listed at the end and named next to each number: "Intel ORM" is
Intel's *Optimization Reference Manual*, volume 1, document 248966-051US (October 2026); "Fog" is
Agner Fog's *The microarchitecture of Intel, AMD, and VIA CPUs* (updated 2026-05-23); "AMD HC2024" is
AMD's Hot Chips 2024 presentation of the Zen 5 core; "uops.info" is the measurement page of the named
instruction. AMD's own optimisation guides could not be fetched (amd.com did not answer), so AMD figures
come from AMD's Hot Chips slides, from Fog and from uops.info. The two programs were compiled without
warnings and run on GCC 16.2, Clang 23.1 and MSVC 19.51; the assembly shown is the output of those
compilers at `-O2`, and of GCC 16.2 for AArch64 and RISC-V.

The overview of the pipeline (front end, back end, the four top-down categories) is in
`.claude/skills/low-latency-hpc-engineering/references/computer-architecture.md`. This file goes
further into hazards, ports, prediction and code generation.

## 1. Hazards, and how an out-of-order core removes them

A pipeline overlaps instructions. Three things can stop an instruction from following the one in
front of it at full speed. The names come from the classic five-stage pipeline; the cures below are
those of a current out-of-order core.

| Hazard | What it is | What the core does | What is left for the programmer |
|---|---|---|---|
| Data, true dependency (read after write) | an instruction needs a result that is not computed yet | executes other, independent instructions meanwhile (out-of-order execution) and forwards the result the cycle it is ready | a chain of dependent operations runs at the sum of their latencies, whatever the width of the core: section 3 |
| Data, false dependency (write after read, write after write) | two instructions reuse a register name without using each other's value | register renaming gives every write a new physical register | a few instructions keep a dependency on their destination; Intel lists them for Golden Cove and recommends a zeroing idiom before them (Intel ORM 2.4.1.2). Compilers handle this |
| Control | the next instruction to fetch depends on a branch that has not executed | predicts the outcome and executes down the predicted path; a wrong guess discards that work | data-dependent branches: sections 4 to 6 |
| Structural | two instructions need the same unit in the same cycle | several execution ports, each with a set of units | a loop that needs one scarce unit (the divider, a single shuffle port) is limited by it: section 3 |
| Memory, unknown store address | a load may or may not read what an earlier store wrote | executes the load speculatively and re-executes it and everything after it if the addresses did overlap (Intel ORM 3.6.3) | see store forwarding in `references/memory-hierarchy.md` |

## 2. How wide the machine is

Each stage has a width, and each buffer a size. The smallest one a loop meets is its ceiling.

| Core | Figures | Source |
|---|---|---|
| Intel Skylake (client) | 8 execution ports (0 to 7): four with integer ALUs (0, 1, 5, 6), two for loads (2, 3), store data on 4, a store address unit on 7; the divider on port 0 | Intel ORM, table 2-13 |
| Intel Golden Cove (the P-core of Alder Lake and Sapphire Rapids) | allocation 6 µops per cycle (5 before), 12 execution ports (10 before), retirement 8 per cycle (4 before); 6 decoders (4 before); the µop cache delivers up to 8 µops per cycle; 3 loads per cycle (2 for 512-bit loads); 5 integer ALU ports | Intel ORM 2.4 |
| AMD Zen 4 | 4 instructions per cycle from the decoders, up to 9 µops per cycle from the µop cache (6,912 µops), 6 µops per cycle through the rest of the pipeline; 3 memory operations per cycle | Fog, chapter 24 |
| AMD Zen 5 | dispatch, rename and retire 8 wide; two decode pipes of 4 instructions; 6 integer ALUs (3 with a multiplier, 3 branch units), 4 address-generation units, 4 memory operations per cycle; retire queue of 448 entries (224 per thread with two threads active); 240 general-purpose and 384 vector physical registers | AMD HC2024 |

Read your own core's row from its vendor's manual; do not carry these to another core.

**Two hardware threads share one core.** With SMT enabled, caches and all execution units are shared;
the reorder buffer and the load and store buffers are partitioned, each thread limited to half the
entries (Intel ORM 2.8.2.1; AMD HC2024 gives 448 or 224 retire-queue entries). A busy sibling
therefore takes execution slots and halves the window. For what to do about it see
`references/thread-placement.md`.

## 3. Latency, throughput and ports

Every instruction has two costs, and they answer different questions:

- **Latency**: cycles from its inputs being ready to its result being ready. It matters when the
  next instruction needs the result (a chain).
- **Reciprocal throughput**: the average cycles between starts of independent copies of it. It
  matters when many copies are independent. It is set by how many ports can execute it.

| Instruction | Latency (cycles) | Reciprocal throughput (cycles) | Source: uops.info, page of the instruction |
|---|---|---|---|
| `cmovz r64, r64` | 1 on Skylake, Ice Lake, Alder Lake-P, Zen 3, Zen 4, Zen 5 (2 from the second operand and the flags on Haswell) | 0.5 on Skylake, Ice Lake, Alder Lake-P, Zen 3, Zen 4 | `CMOVZ_R64_R64` |
| `imul r64, r64` | 3 on Haswell, Skylake, Ice Lake, Alder Lake-P, Zen 2 to Zen 5 | 1.0 on those Intel cores and Zen 2 to 4; 0.33 on Zen 5 | `IMUL_R64_R64` |
| `div r64` (64-bit unsigned divide) | 32 to 90 on Skylake; 14 to 18 on Ice Lake and Alder Lake-P; 9 to 18 on Zen 3 and Zen 4; 10 to 18 on Zen 5 | 21 on Skylake; 10 on Ice Lake and Alder Lake-P; 7 on Zen 3 to Zen 5 | `DIV_R64` |
| `mov r64, [mem]` (load, first-level cache hit) | 5 from the address register on Haswell, Skylake, Ice Lake, Alder Lake-P; 4 on Zen 2 to Zen 5 | 0.5 on Skylake and Ice Lake; 0.33 on Alder Lake-P and Zen 3, Zen 4; 0.25 on Zen 5 | `MOV_R64_M64` |

Three rules follow.

1. **A loop-carried dependency sets a floor.** `sum += x[i]` in floating point has one addition per
   element and each waits for the previous one. The core's width does not help.
2. **Independent chains overlap.** Splitting the sum into several accumulators lets the additions
   start as fast as the ports allow. For floating point this changes the order of the additions and
   therefore the last bits of the result, which is why the compiler does not do it unless told to
   (`-ffast-math`, `-fassociative-math`, `#pragma omp simd reduction`): do it in the source.
3. **A division in the hot loop is the loop.** One 64-bit divide on Skylake occupies the divider
   for about 21 cycles; multiply by a precomputed reciprocal, or divide by a constant (compilers
   turn that into a multiplication).

The program below shows rules 1 and 2. It runs anywhere; its timing is for you to take on the target.

```cpp
// C++20
#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <span>
#include <vector>

// One accumulator: every addition waits for the previous one (a loop-carried dependency).
[[nodiscard]] double sum_one_chain(std::span<const double> values) noexcept {
    double sum = 0.0;
    for (const double value : values) {
        sum += value;
    }
    return sum;
}

// Four accumulators: four additions are in flight at once. The order of the additions changes,
// so the result can differ from sum_one_chain in the last bits.
[[nodiscard]] double sum_four_chains(std::span<const double> values) noexcept {
    double sum0 = 0.0;
    double sum1 = 0.0;
    double sum2 = 0.0;
    double sum3 = 0.0;
    std::size_t i = 0;
    for (; i + 4 <= values.size(); i += 4) {
        sum0 += values[i];
        sum1 += values[i + 1];
        sum2 += values[i + 2];
        sum3 += values[i + 3];
    }
    double sum = (sum0 + sum1) + (sum2 + sum3);
    for (; i < values.size(); ++i) {
        sum += values[i];
    }
    return sum;
}

int main() {
    constexpr std::size_t count = 4096;   // 32 KiB: stays in the first-level cache
    std::vector<double> values(count);
    for (std::size_t i = 0; i < count; ++i) {
        values[i] = 1.0 / static_cast<double>(i + 1);
    }
    const double one = sum_one_chain(values);
    const double four = sum_four_chains(values);
    const bool ok = std::fabs(one - four) < 1e-9;

    constexpr int repeats = 20000;
    double sink = 0.0;
    auto start = std::chrono::steady_clock::now();
    for (int repeat = 0; repeat < repeats; ++repeat) {
        sink += sum_one_chain(values);
    }
    const std::chrono::duration<double, std::nano> one_time = std::chrono::steady_clock::now() - start;
    start = std::chrono::steady_clock::now();
    for (int repeat = 0; repeat < repeats; ++repeat) {
        sink += sum_four_chains(values);
    }
    const std::chrono::duration<double, std::nano> four_time = std::chrono::steady_clock::now() - start;
    const double per_element = static_cast<double>(count) * repeats;
    std::printf("one chain %.3f ns/element, four chains %.3f ns/element, difference %.3g\n",
                one_time.count() / per_element, four_time.count() / per_element, one - four);
    std::printf("checks %s (sink %.6f)\n", ok ? "passed" : "FAILED", sink);
    return ok ? 0 : 1;
}
```

What a model of the core predicts, without running anything: `llvm-mca` simulates a block of
assembly as the body of a loop on a named core. Mark the region with assembly comments
(`# LLVM-MCA-BEGIN name` and `# LLVM-MCA-END`, which can be inserted from C++ with
`__asm volatile("# LLVM-MCA-BEGIN name");`; the llvm-mca manual warns that such markers can change
what the optimiser does). For the one-accumulator loop and for a two-accumulator loop (which Clang
turned into one packed addition per two elements), with Clang 23.1 `-O2 -fno-unroll-loops` and
`llvm-mca -mcpu=skylake -iterations=100`:

```text
[0] Code Region - one_chain          [1] Code Region - two_chains
Iterations:        100               Iterations:        100
Instructions:      100               Instructions:      200
Total Cycles:      408               Total Cycles:      409
IPC:               0.25              IPC:               0.49
Block RThroughput: 0.5               Block RThroughput: 0.5

addsd (%rdi,%rax,8), %xmm0           movupd -16(%rdi,%rax,8), %xmm0
                                     addpd  %xmm0, %xmm1
```

Both regions need about 4 cycles per iteration, the latency of one addition in that model, although
the ports could start one every half cycle ("Block RThroughput"). The second region adds two elements
in those 4 cycles. That gap between total cycles and block throughput is the signature of a dependency
chain. `llvm-mca -timeline` shows it instruction by instruction, and `-bottleneck-analysis` names
it. llvm-mca models no cache misses and no branch mispredictions: it answers "what if everything hits
and predicts", not "how fast is my program".

```bash
# not executed here; options from the llvm-mca manual
clang++ -O2 -march=skylake -S -o - kernel.cpp | llvm-mca -mcpu=skylake -iterations=100 -timeline
```

To see which ports a real loop saturates, count instead of modelling: `perf stat --topdown` splits
the pipeline slots into retiring, bad speculation, front-end bound and back-end bound;
`perf stat -M <metric group>` and `perf list` show what the core's event list offers
(`.claude/skills/low-latency-hpc-engineering/references/profiling-methodology.md`).

## 4. Branch prediction

The front end must know the next address before the branch has even been decoded. It predicts three
things: whether a conditional branch is taken, where an indirect branch or call goes, and where a
return goes (from a stack of return addresses pushed by calls).

- **Capacity.** Zen 5: a 16,384-entry first-level branch target buffer, a 52-entry return address
  stack, two taken branches predicted per cycle (AMD HC2024). Intel's general guidance gives a
  16-entry return stack and warns that a chain of more than 16 nested calls and returns in quick
  succession will mispredict returns (Intel ORM 3.4.1.3); newer cores are larger, and Intel does
  not publish the size for each.
- **What it learns.** A branch that follows a pattern, or correlates with earlier branches, is
  predicted almost always. Fog's measurements: loops with a fixed count are predicted on Zen 3 and
  Zen 4 up to a count of 64 and on Zen 5 up to 128.
- **No history yet.** A conditional branch the predictor has not seen is predicted not taken;
  from Redwood Cove on, a branch carrying the taken-hint prefix (3EH) is predicted taken at decode
  time (Intel ORM 2.1.1.1). This is why compilers place the likely path as the fall-through, and
  what `[[likely]]`, `[[unlikely]]` (C++20) and `__builtin_expect` change: code layout. They do
  not talk to the predictor of a core that has history for the branch.
- **What it cannot learn.** A branch on data with no pattern. Each wrong guess discards the work
  done since the branch:

  | Core | Misprediction penalty (cycles) | Source |
  |---|---|---|
  | Intel Haswell, Broadwell, Skylake family | 15 to 20 | Fog, section 3.8 |
  | AMD Zen 1 to Zen 3 | about 18 | Fog, section 3.13 |
  | AMD Zen 4 | 15 to 18 | Fog, section 3.13 |
  | AMD Zen 5 | 15 to 25 | Fog, section 3.13 |

- **Indirect branches** (virtual calls, function pointers, `switch` through a jump table,
  `std::function`) are predicted to go where they went before in the same history. One call site
  that alternates between many targets mispredicts like a random conditional branch. Sort the
  objects by type, or dispatch once per batch, or make the type a template parameter.

Measure before changing anything:

```bash
# not executed here; options from perf-stat(1) and perf-record(1)
perf stat -e branches,branch-misses,instructions,cycles ./app     # the rate for the whole run
perf record -e branch-misses:pp -g ./app && perf report           # which branches
perf annotate --stdio -s <function>                               # the instruction inside it
```

A miss rate is not a verdict by itself. Multiply: misses per operation times the penalty above,
compared with the cycle budget of the operation. One miss per message at 20 cycles is about 6 ns
at 3.5 GHz, on every message, and it is not constant: it is worst exactly when the input changes
character, which is when a trading or control system most needs to be on time.

## 5. Writing code without the branch

Five shapes, in one program. Compile it, then read the assembly: the source does not decide whether
there is a branch; the compiler does.

```cpp
// C++20
#include <algorithm>
#include <chrono>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <random>
#include <span>
#include <vector>

// Clang: tells the optimiser that the condition has no pattern, which keeps the select as a
// conditional move. GCC has no equivalent built-in; it chose a conditional move here by itself.
#if defined(__clang__)
#define UNPREDICTABLE(condition) __builtin_unpredictable(condition)
#else
#define UNPREDICTABLE(condition) (condition)
#endif

// 1. A choice between two values that are both already computed.
[[nodiscard]] std::int64_t select_smaller(std::int64_t a, std::int64_t b) noexcept {
    return a < b ? a : b;
}

// 2. A comparison used as a number.
[[nodiscard]] std::size_t count_below(std::span<const std::int32_t> values, std::int32_t limit) noexcept {
    std::size_t count = 0;
    for (const std::int32_t value : values) {
        count += static_cast<std::size_t>(value < limit);
    }
    return count;
}

// 3. A filter written with a branch: the store and the increment happen only when the test passes.
std::size_t copy_below_branch(std::span<const std::int32_t> in, std::span<std::int32_t> out,
                              std::int32_t limit) noexcept {
    std::size_t kept = 0;
    for (const std::int32_t value : in) {
        if (value < limit) {
            out[kept] = value;
            ++kept;
        }
    }
    return kept;
}

// 4. The same filter without a branch: always store, advance by 0 or 1.
//    `out` must have room for in.size() elements, because every element is written once.
std::size_t copy_below_branchless(std::span<const std::int32_t> in, std::span<std::int32_t> out,
                                  std::int32_t limit) noexcept {
    std::size_t kept = 0;
    for (const std::int32_t value : in) {
        out[kept] = value;
        kept += static_cast<std::size_t>(value < limit);
    }
    return kept;
}

// 5. Binary search with a conditional move in place of the branch. Same result as std::lower_bound.
[[nodiscard]] std::size_t lower_bound_branchless(std::span<const std::int32_t> sorted,
                                                 std::int32_t key) noexcept {
    const std::int32_t* base = sorted.data();
    std::size_t length = sorted.size();
    while (length > 1) {
        const std::size_t half = length / 2;
        base = UNPREDICTABLE(base[half - 1] < key) ? base + half : base;
        length -= half;
    }
    const std::size_t index = static_cast<std::size_t>(base - sorted.data());
    return index + static_cast<std::size_t>(length == 1 && *base < key);
}

template <typename Function>
[[nodiscard]] double nanoseconds_per_element(Function&& function, std::size_t elements, int repeats) {
    const auto start = std::chrono::steady_clock::now();
    for (int repeat = 0; repeat < repeats; ++repeat) {
        function();
    }
    const std::chrono::duration<double, std::nano> elapsed = std::chrono::steady_clock::now() - start;
    return elapsed.count() / (static_cast<double>(elements) * repeats);
}

int main() {
    constexpr std::size_t count = 1U << 16U;
    constexpr std::int32_t limit = 0;
    std::mt19937 generator{12345};   // fixed seed: the run is reproducible
    std::uniform_int_distribution<std::int32_t> distribution{-1000, 1000};
    std::vector<std::int32_t> random_values(count);
    for (std::int32_t& value : random_values) {
        value = distribution(generator);
    }
    std::vector<std::int32_t> sorted_values = random_values;
    std::sort(sorted_values.begin(), sorted_values.end());

    std::vector<std::int32_t> out_a(count);
    std::vector<std::int32_t> out_b(count);
    bool ok = select_smaller(3, -4) == -4 && select_smaller(-4, 3) == -4;
    for (const std::vector<std::int32_t>* input : {&random_values, &sorted_values}) {
        const std::size_t kept_a = copy_below_branch(*input, out_a, limit);
        const std::size_t kept_b = copy_below_branchless(*input, out_b, limit);
        ok = ok && kept_a == kept_b && kept_a == count_below(*input, limit) &&
             std::equal(out_a.begin(), out_a.begin() + static_cast<std::ptrdiff_t>(kept_a), out_b.begin());
    }
    for (std::int32_t key = -1002; key <= 1002; ++key) {
        const auto expected = std::lower_bound(sorted_values.begin(), sorted_values.end(), key);
        ok = ok && lower_bound_branchless(sorted_values, key) ==
                       static_cast<std::size_t>(expected - sorted_values.begin());
    }
    ok = ok && lower_bound_branchless({}, 1) == 0;

    // Timing is an illustration only: take real numbers on the target, with `perf stat -e branches,branch-misses`.
    std::size_t sink = 0;
    constexpr int repeats = 200;
    const double branch_random = nanoseconds_per_element(
        [&] { sink += copy_below_branch(random_values, out_a, limit); }, count, repeats);
    const double branchless_random = nanoseconds_per_element(
        [&] { sink += copy_below_branchless(random_values, out_b, limit); }, count, repeats);
    const double branch_sorted = nanoseconds_per_element(
        [&] { sink += copy_below_branch(sorted_values, out_a, limit); }, count, repeats);
    const double branchless_sorted = nanoseconds_per_element(
        [&] { sink += copy_below_branchless(sorted_values, out_b, limit); }, count, repeats);
    std::printf("random data: branch %.2f ns/element, branchless %.2f ns/element\n", branch_random,
                branchless_random);
    std::printf("sorted data: branch %.2f ns/element, branchless %.2f ns/element\n", branch_sorted,
                branchless_sorted);
    std::printf("checks %s (sink %zu)\n", ok ? "passed" : "FAILED", sink);
    return ok ? 0 : 1;
}
```

What the compilers emitted (`-O2`, x86-64 unless noted):

| Function | Emitted | Note |
|---|---|---|
| `select_smaller` | GCC 16.2 and Clang 23.1: `cmp` then `cmovle`/`cmovl`. GCC 16.2 for AArch64: `csel`. GCC 16.2 for RISC-V `rv64gc`: a conditional branch (`ble`) around a move; with `-march=rv64gc_zicond`: `czero.nez`/`czero.eqz` and an add; with `-march=rva23u64`: one `min` | the base RISC-V ISA has no conditional move; the Zicond and Zbb extensions add branch-free forms |
| `count_below` | GCC at `-O2`: `setl` and an add per element | GCC at `-O3` vectorises the loop and the compare becomes a vector compare (`pcmpgtd`) |
| `copy_below_branch` | GCC and Clang: `cmp` then `jge` around the store | the compiler may not invent a store to `out[kept]` on the path where the source has none |
| `copy_below_branchless` | GCC and Clang: store, `setl`, add; no jump in the loop body | every element is stored, so `out` needs room for all of them |
| `lower_bound_branchless` | GCC: `cmovg`. Clang without the hint: a conditional jump (`jl`). Clang with `__builtin_unpredictable`: `cmovl` (on AArch64: `csel`) | see below |

The assembly of the last row, GCC 16.2, Intel syntax, the loop only:

```asm
.L123:
    mov     rax, rsi
    shr     rax                             ; half = length / 2
    cmp     edi, DWORD PTR [rdx-4+rax*4]    ; key against base[half - 1]
    lea     rcx, [rdx+rax*4]                ; base + half, computed whether needed or not
    cmovg   rdx, rcx                        ; base = key > element ? base + half : base
    sub     rsi, rax
    cmp     rsi, 1
    ja      .L123                           ; the only branch: the loop itself, taken a known number of times
```

And Clang 23.1 for the same source line without `__builtin_unpredictable`:

```asm
.LBB4_1:
    mov     rcx, rsi
    shr     rcx
    mov     r8, rcx
    cmp     dword ptr [rax + 4*rcx - 4], edx
    jl      .LBB4_3                         ; a branch on the data
    xor     r8d, r8d
```

Clang's x86 back end has a pass that turns conditional moves in innermost loops back into branches
when its cost model predicts a gain; its source describes the rule (a conditional move is converted
when the cost of computing its condition exceeds the average cost of its two values by 25% of the
misprediction penalty). In a binary search the condition comes from a load, so the pass converts it.
The lesson is general: **a ternary operator is a request, not a guarantee**. The guarantee is the
assembly, checked again after each compiler upgrade, or kept in a test that greps the disassembly of
the one function that matters.

One run of the program on shared Compiler Explorer hosts (x86-64, model not disclosed; four runs,
three compilers) printed 3.6 to 5.2 ns per element for the filter with a branch on random data, 0.27
to 0.54 ns for the branchless filter on the same data, and 0.3 to 0.65 ns for both on sorted data. Read
that as an illustration of the shape, not as a number for your machine: take your own with the
`perf stat` line above, which also shows `branch-misses` falling to near zero.

Other tools for the same job:

- **Arithmetic on the condition.** `x += flag;`, `mask = -static_cast<std::int64_t>(flag);
  value & mask`, a table indexed by the condition. All are ways to make the data flow carry what
  the control flow carried.
- **Vector compares and blends.** In SIMD code every comparison yields a mask and every choice is a
  blend (`references/simd.md`); AVX-512 mask registers and SVE predicates make this the normal
  form (Intel ORM 3.4.1.1 recommends them for data-dependent branches).
- **Sorting or partitioning the input** so that the branch becomes predictable, when the order of
  processing is free.
- **Hoisting**: a condition that does not change inside the loop belongs outside it (two loops
  instead of one test per element). Compilers do this ("unswitching") only for simple cases.

## 6. When branchless loses

Intel's rule for compilers states the trade exactly: use `setcc` and `cmov` for unpredictable
branches, not for predictable ones, because both sides must be computed and because the conversion
"trades off control flow dependence for data dependence and restricts the capability of the
out-of-order engine" (Intel ORM 3.4.1.1, assembly/compiler coding rule 2).

- **The branch was predictable.** A predicted branch costs almost nothing and, more important,
  the code after it does not wait for the condition. A conditional move makes everything
  downstream wait for the comparison and for both inputs. On sorted data the branchy filter above
  was as fast as the branchless one.
- **The condition comes from a slow load.** With a branch, the core guesses and runs ahead, which
  may start the next cache miss early; with a conditional move on an address, the next load cannot
  start until the previous one has arrived. A branchless binary search over an array larger than
  the cache is a chain of dependent misses. Measure both forms at the real size; the answer differs
  between an array that fits in the first-level cache and one that does not.
- **One side is expensive.** Branchless means computing both sides every time.
- **One side has an effect**: a store, a call, a division that can trap, a dereference that can
  fault. It cannot be made unconditional without changing the program. Writing the "always store"
  form by hand (as in the filter) is your decision and needs the extra room in the output.
- **It costs clarity.** A mask trick is harder to review than an `if`. Keep the plain version in
  a test as the reference and assert equality over random inputs, as the program above does.

Decision: a branch belongs on the hot path when the profiler shows its misses are rare; replace it
when `perf` attributes misses to it and the measured latency distribution improves with the
branchless form.

## 7. Hints, and what each one does

| Tool | Effect | Standard or compiler |
|---|---|---|
| `[[likely]]`, `[[unlikely]]` | the likely path becomes the fall-through; the unlikely block may move out of line. No effect on a predictor that has history | C++20 |
| `__builtin_expect(expr, value)` | the same, as an expression | GCC, Clang |
| `__builtin_expect_with_probability(expr, value, probability)` | the same with an explicit probability | GCC, Clang |
| `__builtin_unpredictable(expr)` | marks the condition as having no pattern: favours a conditional move over a branch | Clang only |
| `[[gnu::cold]]`, `[[gnu::hot]]` on functions | cold functions are optimised for size and placed away from hot code | GCC, Clang |
| profile-guided optimisation | measured branch probabilities replace all guesses, including the choice between branch and conditional move | every compiler; build configuration is the repo's decision |

Do not add any of them on a guess (`.claude/rules/cpp/performance.md`): a wrong `[[likely]]` moves the
real hot path out of line.

## 8. Speculation, its attacks, and the cost of the mitigations

Speculative execution leaves traces in caches that a program can time. The Linux kernel
documentation describes the two classic attacks: variant 1 abuses the speculative execution of a
conditional branch (a bounds check that is bypassed transiently); variant 2 abuses indirect branches,
whose predictor an attacker can train ("branch target injection"). The mitigations are relevant to
performance work because they are placed exactly where a low-latency system is sensitive: system
calls, context switches, indirect calls in the kernel, and sibling hardware threads.

| Mitigation | What it does (kernel documentation, "Spectre Side Channels") | Where the time goes |
|---|---|---|
| Retpoline | the compiler replaces every indirect call or jump in the kernel with a return trampoline; the speculative path is trapped in a loop, so the indirect branch predictor is not consulted | every indirect call inside the kernel (system calls, drivers, the network stack) |
| IBRS and enhanced IBRS | a CPU feature that restricts indirect branch speculation. The kernel turns IBRS on around calls into firmware; on CPUs with such a hardware mitigation it disables retpolines at run time | not stated by the kernel documentation: measure |
| IBPB | a barrier that clears the indirect branch predictor between processes of different users, or for every task with the `always-on` setting | context switches |
| STIBP | stops one hardware thread's indirect-branch training from steering its sibling | both hyper-threads of the core while it is on; the kernel documentation says these features "may impact performance when used" |
| LFENCE barriers after bounds checks | stop speculation past a check on a user-controlled value (variant 1) | the kernel's copy-from-user paths and entry code |

How to see what a machine runs, without changing anything:

```bash
# read-only; paths from the kernel documentation
grep . /sys/devices/system/cpu/vulnerabilities/*      # one line per vulnerability: the mitigation in use
cat /proc/cmdline                                      # whether mitigations= or spectre_v2= was set at boot
```

The boot parameters `mitigations=`, `spectre_v2=` and `spectre_v2_user=` choose the policy;
`mitigations=off` "improves system performance, but it may also expose users to several CPU
vulnerabilities" (kernel parameters documentation). That choice belongs to whoever owns the machine's
threat model, not to a performance change: describe the cost, measure it, and let the administrator
decide. To measure the kernel-side cost on the target, compare `perf bench syscall basic` and
`perf bench sched pipe` between two boots; for your own service compare the latency distribution.
The application-side answer does not depend on the setting: a hot path that makes no system call and
takes no context switch pays none of this.

In user space:

- GCC `-mindirect-branch=thunk` (default `keep`) and `-mfunction-return=thunk` convert indirect
  branches and returns to thunks; Clang has `-mretpoline`. A program built this way pays for every
  virtual call and every call through a pointer: the predictor is bypassed on purpose. Use it only
  when the program runs untrusted code in its own address space.
- `__builtin_speculation_safe_value(value)` (GCC; Clang 23.1 does not have it) returns the value
  only if execution is not speculative, for the bounds-check pattern; Clang offers the
  whole-program option `-mspeculative-load-hardening`.
- `LFENCE` does not execute until all earlier instructions have completed, and no later
  instruction starts until it has (Intel SDM, LFENCE). It measured 4 cycles on Skylake, 12 on
  Alder Lake-P and 10 to 11 on Zen 3 to Zen 5 (uops.info, `LFENCE`), and it stops the overlap of
  everything behind it: keep it out of hot loops.

A constant-time requirement (cryptography, comparing secrets) is a different reason for branchless
code: there the branch is removed because its timing leaks, and the compiler must not put it back.
That is the subject of the kit's security rules (`.claude/rules/cpp/security.md`): use a reviewed
library.

## 9. Review checklist

- Does the hot loop carry a dependency from one iteration to the next that is longer than it needs
  to be (one accumulator, a pointer chase, a division)?
- For each branch on data in the hot path: what does `perf` say its miss count is? If nobody
  measured, the branch stays as written.
- For each branchless rewrite: was the assembly checked on every compiler the project builds with?
  Is there a test against the plain version? Was it measured on data that makes the branch
  predictable as well as on random data?
- Does a `[[likely]]` or `__builtin_expect` rest on a measurement or a profile?
- Is a virtual or indirect call inside the per-element loop, and how many targets does it see?
- Are numbers quoted with the core they were measured on?

## Sources

- Intel, *Intel 64 and IA-32 Architectures Optimization Reference Manual*, volume 1, 248966-051US,
  October 2026: sections 2.1.1.1, 2.4, 2.4.1.2, 2.7.2 (table 2-13), 2.8.2.1, 3.4.1, 3.4.1.1 to
  3.4.1.5, 3.6.3. https://cdrdv2.intel.com/v1/dl/getContent/671488
- Agner Fog, *The microarchitecture of Intel, AMD, and VIA CPUs*, updated 2026-05-23: sections 3.8
  and 3.13, chapters 24 and 25. https://www.agner.org/optimize/microarchitecture.pdf
- B. Cohen, M. Subramony, "Next Generation Zen 5 Core", Hot Chips 2024.
  https://hc2024.hotchips.org/assets/program/conference/day2/24_HC2024.AMD.Cohen.Subramony.final.pdf
- uops.info, instruction pages `CMOVZ_R64_R64`, `IMUL_R64_R64`, `DIV_R64`, `MOV_R64_M64`, `LFENCE`
  (https://uops.info/html-instr/<name>.html).
- Linux kernel documentation: "Spectre Side Channels" (docs.kernel.org/admin-guide/hw-vuln/spectre.html)
  and "The kernel's command-line parameters" (`mitigations=`, `spectre_v2=`).
- GCC 16 manual: "x86 Options" (`-mindirect-branch`, `-mfunction-return`), "Other Built-in
  Functions" (`__builtin_expect_with_probability`, `__builtin_speculation_safe_value`).
- Clang 23 documentation: "Language Extensions" (`__builtin_unpredictable`), command-line reference
  (`-mretpoline`, `-mspeculative-load-hardening`); LLVM source `llvm/lib/Target/X86/X86CmovConversion.cpp`.
- LLVM, `llvm-mca` manual (https://llvm.org/docs/CommandGuide/llvm-mca.html).
- Intel SDM volume 2, LFENCE, read in the HTML rendering at https://www.felixcloutier.com/x86/lfence.
- `perf-stat(1)`, `perf-record(1)` (man7.org).
