# SIMD and Vectorization

Same silicon, two languages, four generations of ISA. This file covers how to decide *whether* to
vectorize, *how* to express it portably, and how to avoid the traps that make hand-written SIMD
slower than the compiler's.

Status of the examples (2026-11-26): the C++26 `<simd>` examples compile and run on GCC 16.2 only;
C++26 is a draft, libstdc++ 16.2 implements `<simd>` partially and does not define
`__cpp_lib_simd`, and neither libc++ 23.1 nor MSVC 19.51 has the header. The Highway example was
compiled against Highway trunk on GCC 16.2 and Clang 23.1. The Rust examples were compiled on the
Rust Playground (stable 1.100, and nightly for `portable_simd`).

## Contents

1. When SIMD is the right answer
2. The ISA landscape in 2026
3. The four levels of expression
4. Auto-vectorization: what blocks it
5. Portable SIMD: C++26 `std::simd`, Highway, ISPC
6. Portable SIMD in Rust: `core::simd`, `wide`, `pulp`, `std::arch`
7. Runtime dispatch and multiversioning
8. Loop tails, masking, and alignment
9. Reductions, shuffles, gathers, and their costs
10. Floating-point determinism and reassociation
11. A worked kernel in both languages
12. Verification

---

## 1. When SIMD is the right answer

SIMD multiplies **instruction throughput**. It does nothing for memory bandwidth, memory latency, or
synchronization. Before investing:

```
Is the kernel compute-bound?                 (roofline: above the ridge point?)
├─ NO  → vectorizing gains ~0. Fix bytes/element first. See memory-and-cache.md.
└─ YES → Is the data layout vector-friendly (contiguous, SoA/AoSoA, no gathers)?
         ├─ NO  → fix layout first; SIMD over gathers is often slower than scalar
         └─ YES → Does the loop have control flow?
                  ├─ heavy divergence → consider masking cost vs branchy scalar
                  └─ uniform          → vectorize; the kernel gains at most the lane count
```

Amdahl still applies: an 8x speedup on 25% of runtime is 1.28x overall. Compute the end-to-end
expectation before starting, and state it.

## 2. The ISA landscape in 2026

| ISA | Width | Where | Notes |
|---|---|---|---|
| SSE/SSE4.2 | 128b | universal x86-64 baseline | assume present |
| AVX2 + FMA | 256b | the `x86-64-v3` level | FMA is a separate CPU feature from AVX2: `_mm256_fmadd_ps` needs `-mfma` (Rust: target feature `fma`), not only `-mavx2`. `-march=x86-64-v3` enables both |
| AVX-512 | 512b | Intel server parts from Skylake-SP, AMD from Zen 4 | a family of subsets (F, VL, BW, DQ, ...): each intrinsic names the subset it needs. Masking, embedded broadcast, 32 registers. Whether 512-bit code lowers the clock or is executed as two 256-bit halves depends on the part: measure the achieved frequency |
| **AVX10.2** | 512b | specified by Intel (AVX10.2 Architecture Specification, revision 7.0, April 2026); GCC's `-march=novalake` and `-march=diamondrapids` enable it | consolidates the AVX-512 subsets into one versioned ISA; since revision 4.0 (May 2025) the specification has no 256-bit-only variant: vector lengths of 128, 256 and 512 in all product lines. Read the specification page of the part you deploy on before relying on it |
| **APX** | scalar | GCC `-mapxf`; part of GCC's `-march=novalake` and `-march=diamondrapids` | not SIMD: 32 general-purpose registers, new-data-destination (three-operand) forms, conditional compare (the GCC manual lists EGPR, PUSH2POP2, NDD, PPX, NF, CCMP, ZU) |
| AMX | tile | Intel Xeon (Sapphire Rapids onward) | matrix tiles for int8/bf16 - a matmul accelerator, not general SIMD |
| NEON | 128b | all Arm64 | baseline everywhere including Apple, Graviton, Grace |
| SVE / SVE2 | scalable 128-2048b | Neoverse V/N series, Fugaku (A64FX) | **vector length is unknown at compile time**; predicate-driven; write length-agnostic code |
| RVV 1.0 | scalable | RISC-V parts with the V extension | same length-agnostic model as SVE |

Consequence: **do not hardcode a width**. Either write code in which the width is a property of the
type (C++26-draft `std::simd::vec<T>`, Highway's `ScalableTag`) or dispatch at runtime among a small
set of compiled variants. Of these, Highway is the one that also targets the run-time-sized SVE and
RVV vectors; `std::simd::vec<T>` and Rust's `core::simd` types have a width fixed at compile time.

## 3. The four levels of expression

```
Level 0  Scalar + good layout        ← always start here; often 80% of the win
Level 1  Auto-vectorization          ← free; verify it happened
Level 2  Portable SIMD library       ← std::simd / Highway / core::simd / wide / pulp
Level 3  Target intrinsics           ← _mm512_*, vld1q_*, core::arch::x86_64::*
Level 4  Assembly / ISPC / kernel DSL ← only with a measured reason
```

Move down a level only when the level above is measured insufficient, and record the measurement.
Each level costs portability and maintenance; level 3 code needs one implementation per ISA and a
dispatch mechanism, and it will outlive the person who wrote it.

## 4. Auto-vectorization: what blocks it

The compiler will vectorize a loop when it can prove it is safe and profitable. It usually cannot
prove safety because of:

- **Possible aliasing** between input and output pointers. C++: `__restrict__` (a GCC/Clang
  extension, `__restrict` on MSVC; a promise the compiler cannot check - UB if violated). Rust:
  `&mut [T]` cannot alias another live reference, and the compiler checks it.
- **Loop-carried dependencies**, real or apparent. Reductions are the common case: FP addition is
  not associative, so the compiler will not reorder it without permission (see §10).
- **Unknown trip count or complex control flow** - early exits, `break`, function calls that are not
  inlined, exceptions/panics in the body.
- **Non-contiguous access**: strides, gathers, indirections. Vectorizable but often not profitable,
  and the compiler's cost model may correctly decline.
- **Unaligned or unknown-alignment accesses** where the target's cost model penalizes them.

Diagnose with the compiler's own report - do not guess:

```bash
# GCC
g++ -O3 -march=native -fopt-info-vec-missed -fopt-info-vec-optimized ...
# Clang
clang++ -O3 -march=native -Rpass=loop-vectorize -Rpass-missed=loop-vectorize \
        -Rpass-analysis=loop-vectorize ...
# Rust (LLVM remarks)
RUSTFLAGS="-C target-cpu=native -C remark=loop-vectorize" cargo build --release
# Or read the assembly directly
cargo asm my_crate::hot_kernel        # cargo-show-asm
objdump -d --no-show-raw-insn ./app | less
```

The report names the cause: a loop-carried dependency, an access it cannot prove free of overlap,
a call it could not inline. The wording differs between compilers and versions. Fix the cause
named, then re-check - do not jump to intrinsics.

## 5. Portable SIMD in C++: `std::simd`, Highway, ISPC

**`std::simd` (C++26 draft, P1928)** puts data-parallel types in `namespace std::simd`, header
`<simd>`. It is not the same API as the older Parallelism TS v2 `std::experimental::simd`
(`<experimental/simd>`, with `native_simd` and `copy_from`/`copy_to`): the names changed.

```cpp
// C++26 draft; compiled and run on GCC 16.2 only (-std=c++26)
#include <cstddef>
#include <simd>
#include <span>

void scale(std::span<float> values, float factor) {
    using Vec = std::simd::vec<float>;           // width chosen by the target flags
    const std::size_t width = Vec::size();
    std::size_t i = 0;
    for (; i + width <= values.size(); i += width) {
        Vec chunk = std::simd::unchecked_load<Vec>(values.subspan(i, width));
        chunk *= factor;
        std::simd::unchecked_store(chunk, values.subspan(i, width));
    }
    for (; i < values.size(); ++i) {             // scalar tail
        values[i] *= factor;
    }
}
```

Be honest about its limits when recommending it: C++26 is a draft, only libstdc++ 16 has a
(partial) implementation, the width is fixed by the compile flags (`vec<float>` has 4 lanes with
GCC 16.2 defaults on x86-64 and 8 with `-march=x86-64-v3`), and it has no runtime dispatch of its
own. Benchmark it against the alternatives rather than assuming standardization implies
performance.

**Google Highway** is a library available today: length-agnostic, with targets
for x86 (SSE2 up to AVX-512 and AVX10.2), Arm (NEON, SVE, SVE2), RISC-V (RVV 1.0), POWER, IBM Z,
LoongArch and WebAssembly, and with a **runtime dispatch** mechanism:

```cpp
// C++17, needs the Highway library
#include <cstddef>
#include "hwy/highway.h"
HWY_BEFORE_NAMESPACE();
namespace project { namespace HWY_NAMESPACE {
namespace hn = hwy::HWY_NAMESPACE;
void ScaleImpl(float* values, std::size_t count, float factor) {
    const hn::ScalableTag<float> tag;                 // width decided per target
    const auto factors = hn::Set(tag, factor);
    std::size_t i = 0;
    for (; i + hn::Lanes(tag) <= count; i += hn::Lanes(tag)) {
        hn::StoreU(hn::Mul(hn::LoadU(tag, values + i), factors), tag, values + i);
    }
    for (; i < count; ++i) {
        values[i] *= factor;
    }
}
}}
HWY_AFTER_NAMESPACE();
// For runtime dispatch: include hwy/foreach_target.h in the .cc file so this namespace is compiled
// once per target, then HWY_EXPORT(ScaleImpl) and call
// HWY_DYNAMIC_DISPATCH(ScaleImpl)(values, count, factor).
```

**ISPC** is the right tool when the kernel is genuinely data-parallel and large: an SPMD C-like
language that compiles one scalar-looking program to multiple ISA targets with automatic masking and
gather/scatter handling. It interoperates with C++ through a plain C ABI.

Also available: **xsimd** (C++ wrappers for SIMD intrinsics), **EVE** (a C++20 library) and **Vc** (in
maintenance mode; its README points to `std-simd`, the ancestor of
`std::simd`).

## 6. Portable SIMD in Rust: `core::simd`, `wide`, `pulp`, `std::arch`

**`core::simd` / `std::simd`** (the `portable_simd` feature, tracking issue #86656) remains
**nightly-only** as of Rust 1.100 (2026-11). It pins you to a nightly toolchain:

```rust
#![feature(portable_simd)]
use std::simd::f32x8;

pub fn scale(v: &mut [f32], k: f32) {
    let (pre, mid, post) = v.as_simd_mut::<8>();   // aligns and splits for you
    for x in pre  { *x *= k; }
    let vk = f32x8::splat(k);
    for x in mid  { *x *= vk; }
    for x in post { *x *= k; }
}
```

The slice methods `as_simd`/`as_simd_mut` (also nightly) handle prologue, body, and tail in one step.

**Stable-Rust options**, in order of typical preference:

| Crate | Character |
|---|---|
| **wide** | Simple portable vector types (`f32x8`, `i32x8`) on stable; compiles down through autovectorization where no direct instruction exists. No multiversioning. |
| **pulp** | Portable SIMD with **runtime dispatch** built in. Write the kernel once, generic over the `Simd` trait (or as a plain closure to be autovectorized), and run it through `Arch::new().dispatch(...)`, which picks the best instruction set detected at run time. |
| **fearless_simd** | Newer effort at safe, dispatchable portable SIMD. |
| **multiversion** | Attribute macro that compiles a function for several target features and dispatches at runtime; pairs with autovectorization or `wide`. |
| **std::arch intrinsics** | Full control, `unsafe`, one implementation per ISA. |

```rust
// Stable Rust (1.88 or later for as_chunks_mut), explicit, with runtime feature detection
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx")]
fn scale_avx(v: &mut [f32], k: f32) {
    use core::arch::x86_64::*;
    let vk = _mm256_set1_ps(k);
    let (chunks, rest) = v.as_chunks_mut::<8>();
    for c in chunks {
        // SAFETY: `c` is exactly 8 valid, writable f32; loadu/storeu have no alignment requirement.
        unsafe {
            let x = _mm256_loadu_ps(c.as_ptr());
            _mm256_storeu_ps(c.as_mut_ptr(), _mm256_mul_ps(x, vk));
        }
    }
    for x in rest { *x *= k; }
}

pub fn scale(v: &mut [f32], k: f32) {
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx") {
        // SAFETY: the CPU supports AVX, verified on the line above.
        return unsafe { scale_avx(v, k) };
    }
    for x in v { *x *= k; }                       // portable fallback
}
```

Note the shape: detection at the call site, `#[target_feature]` on the implementation, a SAFETY
comment naming the exact precondition, and a scalar fallback that is always correct. The function
enables only `avx`, because that is all its intrinsics need (`_mm256_set1_ps`, `_mm256_loadu_ps`,
`_mm256_mul_ps`, `_mm256_storeu_ps`); enable and detect `fma` as well only if the body calls an FMA
intrinsic such as `_mm256_fmadd_ps`. A `#[target_feature]` function can be a safe `fn` in current
Rust: calling it from code that does not have the feature enabled is what needs `unsafe`.

## 7. Runtime dispatch and multiversioning

Compiling with `-march=native` / `-C target-cpu=native` produces a binary that **crashes with SIGILL
on an older machine**. In containers and heterogeneous clusters that is a production incident, not a
build warning. Three legitimate strategies:

1. **Baseline + dispatch** (recommended for distributed binaries): compile the program for
   `x86-64-v2`/`v3` and the hot kernels for several targets, choose at runtime. Highway, pulp, and
   the `multiversion` crate all automate this; GCC/Clang offer `__attribute__((target_clones(...)))`
   and `target("avx2")` function multiversioning.
2. **Per-microarchitecture builds** selected by the deployment system (`x86-64-v3` and `x86-64-v4`
   images, or Spack/EasyBuild per-target modules on an HPC cluster).
3. **Native builds** only where the build machine and the run machine are provably identical - which
   in Kubernetes and on cloud fleets they are not, unless a node selector enforces it.

Always state which strategy an answer assumes.

## 8. Loop tails, masking, and alignment

Three ways to handle `n % W != 0`:

```
scalar tail       simple, correct, ~W/2 wasted iterations. Fine for large n.
masked tail       AVX-512/SVE/RVV native: one masked iteration handles the remainder.
overlapping tail  process the last full vector ending at n (re-doing some elements).
                  Only valid when the operation is idempotent and side-effect-free.
```

Alignment rules. The aligned load/store intrinsics require an aligned address: `_mm_load_ps`
16 bytes, `_mm256_load_ps` 32, `_mm512_load_ps` 64. The `loadu`/`storeu` forms have no alignment
requirement. Non-temporal stores (`_mm256_stream_ps`, `_mm512_stream_ps`) need the full vector
alignment and an `_mm_sfence` before other code reads the data. An unaligned load that stays
inside one cache line costs about the same as an aligned one; **one that crosses a cache line or
page costs more**, so aligning large arrays to 64 B is cheap insurance, and forcing alignment on
every access via copies is usually a loss. Rust's slice `as_simd` and Highway's aligned
`Load`/`Store` let you take the aligned path when it is available.

## 9. Reductions, shuffles, gathers, and their costs

- **Horizontal reductions are expensive** (log2(W) shuffle+add steps). Keep the accumulator vertical
  across the loop and reduce once at the end. Use *multiple* vector accumulators to break the
  dependency chain (see `computer-architecture.md` §3). The number needed to saturate the units is
  latency times units: a 4-cycle FMA on two FMA units wants 8 chains. Fewer still helps.
- **Cross-lane shuffles** cost more than in-lane ones on many x86 cores (check the instruction on
  uops.info for the target). Design layouts that keep work within 128-bit lanes where possible.
- **Gather/scatter are convenience, not speed.** Hardware gather issues one load per element
  internally; do not assume it beats a scalar loop. Use them to keep code
  vectorized around an unavoidable indirection, not as a performance technique. The real fix is a
  layout change that removes the indirection.
- **Division and transcendentals**: vector divide has poor throughput. Use reciprocal
  approximation + one Newton-Raphson step where accuracy permits; use a vector math library (SLEEF,
  SVML) for `exp`/`log`/`sin` rather than scalar loops.

## 10. Floating-point determinism and reassociation

Vectorizing a reduction **changes the answer** - partial sums are accumulated in a different order,
and FP addition is not associative. This is not a bug, but it must be a decision:

```
-ffast-math / -Ofast          : enables reassociation AND assumes no NaN/Inf, and permits many
                                other value-changing transforms. Rarely the right blanket flag.
-fassociative-math            : narrower; still changes results.
#pragma omp simd reduction(+:s)  : explicit, local permission to reassociate - preferred.
Multiple explicit accumulators   : you perform the reassociation yourself, visibly, and it is
                                   reproducible run to run.
```

Rust has no `fast-math` compiler flag; explicit accumulators or `core::simd` are the route, so the
reassociation is always visible in the source.

When bitwise reproducibility matters (regulated numerics, cross-platform result comparison,
debugging divergence in a parallel run), the requirement propagates: fixed reduction order, fixed
thread count, no `-ffast-math`, no non-deterministic collective algorithms (MPI reductions may
reassociate too - see `parallel-and-distributed-hpc.md`). Say this out loud whenever a
vectorization or parallelization changes reduction order.

## 11. A worked kernel: dot product

The canonical case: memory-bound at large N, compute-bound in cache, and a reduction that needs
explicit accumulators.

```cpp
// C++26 draft; compiled and run on GCC 16.2 only (-std=c++26)
#include <array>
#include <cstddef>
#include <simd>
#include <span>

// Several accumulators break the dependency chain of the running sum
[[nodiscard]] float dot(std::span<const float> a, std::span<const float> b) {
    using Vec = std::simd::vec<float>;
    constexpr std::size_t chains = 4;
    const std::size_t width = Vec::size();
    const std::size_t count = a.size() < b.size() ? a.size() : b.size();
    std::array<Vec, chains> sums{};
    std::size_t i = 0;
    for (; i + chains * width <= count; i += chains * width) {
        for (std::size_t chain = 0; chain < chains; ++chain) {
            const Vec x = std::simd::unchecked_load<Vec>(a.subspan(i + chain * width, width));
            const Vec y = std::simd::unchecked_load<Vec>(b.subspan(i + chain * width, width));
            sums[chain] += x * y;                 // independent chains
        }
    }
    float total = 0.0F;
    for (const Vec& sum : sums) {
        total += std::simd::reduce(sum);
    }
    for (; i < count; ++i) {                      // scalar tail
        total += a[i] * b[i];
    }
    return total;
}
```

```rust
// Rust, stable, with runtime dispatch via `multiversion` + autovectorization-friendly shape
use multiversion::multiversion;

#[multiversion(targets("x86_64+avx2+fma", "x86_64+avx512f", "aarch64+neon"))]
pub fn dot(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    let (ca, ra) = a.as_chunks::<8>();
    let (cb, rb) = b.as_chunks::<8>();
    let mut acc = [0.0f32; 8];                         // 8 independent chains
    for (x, y) in ca.iter().zip(cb) {
        for ((s, p), q) in acc.iter_mut().zip(x).zip(y) { *s += p * q; }
    }
    let mut s: f32 = acc.iter().sum();
    for (p, q) in ra.iter().zip(rb) { s += p * q; }
    s
}
```

The Rust version needs Rust 1.88 or later (`as_chunks`) and the `multiversion` crate (compiled
with 0.8.1). Both versions change the order of the additions compared with a simple loop, so the
result can differ in the last bits (§10).

Expected result to state alongside the code: once the arrays no longer fit in cache, this kernel
is **bandwidth-bound** (per element: two 4-byte loads, one multiply and one add, so arithmetic
intensity is 2 FLOPs per 8 bytes) and SIMD buys little; the vectorized version wins when the data
is resident in cache. Confirm with a measurement at both sizes. Run
`scripts/roofline.py --flops-per-element 2 --bytes-per-element 8 ...` to show this before writing
either version.

## 12. Verification

| Question | Check |
|---|---|
| Did it vectorize? | `-Rpass=loop-vectorize`, `cargo asm`, or look for `zmm`/`ymm`/`z*.s` registers in the disassembly |
| Which ISA did it pick? | disassembly, or a runtime log of the dispatch decision |
| Is it faster on the real input size? | benchmark at cache-resident *and* memory-resident sizes |
| Is the answer still correct? | property test against the scalar version; for FP, compare with a tolerance and state it |
| Does it run on the oldest deployed CPU? | run the test suite on the oldest node or under an emulator such as Intel SDE, and test the dispatch fallback path |
| Did the clock drop? | compare achieved frequency with and without the AVX-512 path under sustained load |
