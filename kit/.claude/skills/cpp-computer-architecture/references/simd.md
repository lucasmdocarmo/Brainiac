# SIMD in depth

Intrinsics for x86 (SSE2 to AVX-512), AArch64 (NEON, SVE) and RISC-V (V), with complete programs;
masks and tails; alignment; run-time dispatch; what AVX-512 does to the clock, by generation; the
state of AVX10; `std::simd` and `std::experimental::simd`; the libraries; and how to read the
vectoriser's report.

Checked on 2026-11-26. Examples: the x86 programs were compiled without warnings and run on GCC
16.2, Clang 23.1 and MSVC 19.51; the NEON and SVE functions were compiled for AArch64 with GCC 16.2
and Clang 23.1, the RISC-V function for RV64 with GCC 16.2 and Clang 23.1 (Compiler Explorer does
not execute those targets, so they were not run); the `std::simd` program runs on GCC 16.2 only; the
Highway program was compiled against Highway's trunk and run. Vectoriser messages are quoted from GCC
16.2 and Clang 23.1.

When to vectorise at all, the portable-library overview and floating-point reassociation are in
`.claude/skills/low-latency-hpc-engineering/references/simd-and-vectorization.md`. This file is the
detail underneath it.

## 1. The instruction sets, and how to see what a machine has

| Set | Vector width | What it adds | Where |
|---|---|---|---|
| SSE2 | 128 | float, double and integer vectors | every x86-64 CPU: the baseline (`x86-64` level v1) |
| SSE3, SSSE3, SSE4.1, SSE4.2, POPCNT | 128 | byte shuffle (`pshufb`), blends, rounding, string compares | level `x86-64-v2` |
| AVX | 256 | 256-bit float and double; the three-operand VEX encoding | part of `x86-64-v3` |
| AVX2, FMA, BMI1/2 | 256 | 256-bit integers, gathers; fused multiply-add is its own feature flag | level `x86-64-v3` |
| AVX-512 (F, VL, BW, DQ, CD and more) | 512 (and the new encodings at 128 and 256 with VL) | mask registers `k0` to `k7`, masked forms of nearly everything, 32 vector registers, compress/expand, scatter | `x86-64-v4` needs F, BW, CD, DQ and VL. Intel servers from Skylake server on; AMD from Zen 4; not on Intel's E-cores, and therefore not on its hybrid client parts (Intel ORM 2.3.1) |
| AVX10 | 128, 256, 512 | the AVX-512 feature set under one version number: section 7 | announced Intel parts |
| NEON (Advanced SIMD) | 128 | float, double and integer vectors | every AArch64 CPU |
| SVE, SVE2 | set by the hardware, a multiple of 128 bits | predicates on everything, length-agnostic code | Neoverse V1 (AWS Graviton3): SVE at 256 bits. Neoverse V2 (Graviton4): SVE2 at 128 bits (AWS, Graviton getting-started guide). Apple's M4 has SME and no SVE in LLVM's processor definition |
| RISC-V V (RVV 1.0) | set by the hardware (`VLEN`) | length-agnostic, the vector length is set per loop pass | CPUs with the V extension |

The `x86-64-v2`, `-v3`, `-v4` names are micro-architecture levels defined by the x86-64 psABI;
GCC and Clang accept them in `-march=` (with generic tuning). The contents given above are what
GCC 16.2 predefines for each level (`g++ -march=x86-64-v3 -dM -E -x c++ /dev/null`); v3 also
includes F16C, LZCNT and MOVBE.

```bash
# read-only, not executed here
lscpu | grep -i -E 'model name|flags'       # x86: sse4_2 avx2 fma avx512f ...; AArch64: asimd sve sve2
grep -m1 -i -E '^(flags|Features)' /proc/cpuinfo
```

From code, on Linux:

- **x86**: `__builtin_cpu_supports("avx2")` (GCC, Clang). It tests the CPU and, for AVX and
  AVX-512, that the operating system has enabled the wider register state.
- **AArch64**: `getauxval(AT_HWCAP) & HWCAP_SVE` (kernel documentation: SVE "is reported to
  userspace via HWCAP_SVE in the aux vector"); the vector length of the thread, in bytes, with
  `prctl(PR_SVE_GET_VL)` masked with `PR_SVE_VL_LEN_MASK` (the result also carries flags), or
  `svcntb()` in code compiled for SVE. Clang also accepts
  `__builtin_cpu_supports("sve")`.
- **RISC-V**: the `riscv_hwprobe` system call (`RISCV_HWPROBE_IMA_V` is set when "the V extension
  is supported").

## 2. x86 intrinsics: anatomy and a complete kernel

- **One header**: `<immintrin.h>`. The per-extension headers are not for direct use: GCC 16.2 and
  Clang 23.1 both stop with "Never use <avx2intrin.h> directly; include <immintrin.h> instead."
- **Types**: `__m128`, `__m256`, `__m512` hold floats; the `d` suffix doubles; the `i` suffix
  integers of any lane width (the operation chooses the width, not the type).
- **Names**: `_mm` (128), `_mm256`, `_mm512`, then the operation, then the lane type: `ps`
  packed float, `pd` packed double, `epi8`/`16`/`32`/`64` signed integers, `epu` unsigned,
  `si128`/`si256`/`si512` the whole register. `_mm256_cmpeq_epi8` compares 32 bytes.
- **Loads and stores**: `loadu`/`storeu` accept any address; `load`/`store` require the vector's
  alignment (16, 32 or 64 bytes); a misaligned address there is undefined behaviour, in practice a
  fault.
- **Compares**: up to AVX2 the result is a vector of all-ones or all-zero lanes; `movemask`
  collects one bit per lane into an integer. With AVX-512 the compare returns a mask register
  (`__mmask64` for 64 bytes) directly.
- **Enabling**: GCC and Clang compile an intrinsic only inside a function whose target includes
  its instruction set: globally with `-mavx2` or `-march=`, or per function with
  `__attribute__((target("avx2")))`. Per function is what dispatch needs: the rest of the program
  keeps the baseline. MSVC compiles any intrinsic anywhere; `/arch:` only tells it what it may
  use on its own.

The program is one kernel in four versions, with the choice made once at run time. It is tested for
every length from 0 to 300 against the scalar version, so every tail length is covered.

```cpp
// C++20
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <span>
#include <vector>

// Counts the bytes equal to `needle`: scalar, SSE2, AVX2 and AVX-512BW versions of one kernel,
// selected once at run time.

[[nodiscard]] std::size_t count_scalar(std::span<const std::uint8_t> data, std::uint8_t needle) noexcept {
    std::size_t count = 0;
    for (const std::uint8_t byte : data) {
        count += static_cast<std::size_t>(byte == needle);
    }
    return count;
}

#if defined(__x86_64__) || defined(_M_X64)
#include <immintrin.h>
#if defined(_MSC_VER) && !defined(__clang__)
#include <intrin.h>
#include <windows.h>
#define TARGET(features)                  // MSVC accepts any intrinsic in any function
[[nodiscard]] inline int popcount32(std::uint32_t bits) noexcept { return static_cast<int>(__popcnt(bits)); }
[[nodiscard]] inline int popcount64(std::uint64_t bits) noexcept { return static_cast<int>(__popcnt64(bits)); }
#else
#define TARGET(features) __attribute__((target(features)))
[[nodiscard]] inline int popcount32(std::uint32_t bits) noexcept { return __builtin_popcount(bits); }
[[nodiscard]] inline int popcount64(std::uint64_t bits) noexcept { return __builtin_popcountll(bits); }
#endif

// SSE2 is part of the x86-64 baseline: no attribute and no run-time test needed.
[[nodiscard]] std::size_t count_sse2(std::span<const std::uint8_t> data, std::uint8_t needle) noexcept {
    const __m128i wanted = _mm_set1_epi8(static_cast<char>(needle));
    std::size_t count = 0;
    std::size_t i = 0;
    for (; i + 16 <= data.size(); i += 16) {
        const __m128i block = _mm_loadu_si128(reinterpret_cast<const __m128i*>(data.data() + i));
        const int mask = _mm_movemask_epi8(_mm_cmpeq_epi8(block, wanted));   // one bit per byte
        count += static_cast<std::size_t>(popcount32(static_cast<std::uint32_t>(mask)));
    }
    return count + count_scalar(data.subspan(i), needle);                    // scalar tail
}

TARGET("avx2,popcnt")
[[nodiscard]] std::size_t count_avx2(std::span<const std::uint8_t> data, std::uint8_t needle) noexcept {
    const __m256i wanted = _mm256_set1_epi8(static_cast<char>(needle));
    std::size_t count = 0;
    std::size_t i = 0;
    for (; i + 32 <= data.size(); i += 32) {
        const __m256i block = _mm256_loadu_si256(reinterpret_cast<const __m256i*>(data.data() + i));
        const int mask = _mm256_movemask_epi8(_mm256_cmpeq_epi8(block, wanted));
        count += static_cast<std::size_t>(popcount32(static_cast<std::uint32_t>(mask)));
    }
    for (; i < data.size(); ++i) {                                           // scalar tail
        count += static_cast<std::size_t>(data[i] == needle);
    }
    return count;
}

TARGET("avx512f,avx512bw,popcnt")
[[nodiscard]] std::size_t count_avx512(std::span<const std::uint8_t> data, std::uint8_t needle) noexcept {
    const __m512i wanted = _mm512_set1_epi8(static_cast<char>(needle));
    std::size_t count = 0;
    std::size_t i = 0;
    for (; i + 64 <= data.size(); i += 64) {
        const __m512i block = _mm512_loadu_si512(data.data() + i);
        count += static_cast<std::size_t>(popcount64(_mm512_cmpeq_epi8_mask(block, wanted)));
    }
    if (i < data.size()) {
        // Masked tail: the load touches only the bytes whose mask bit is set, so it cannot fault
        // past the end, and no scalar loop is needed.
        const __mmask64 valid = (std::uint64_t{1} << (data.size() - i)) - 1;
        const __m512i block = _mm512_maskz_loadu_epi8(valid, data.data() + i);
        count += static_cast<std::size_t>(popcount64(_mm512_mask_cmpeq_epi8_mask(valid, block, wanted)));
    }
    return count;
}

using CountFunction = std::size_t (*)(std::span<const std::uint8_t>, std::uint8_t) noexcept;

// The test covers the CPU and the operating system (which must save the wider registers).
[[nodiscard]] CountFunction choose_count(const char** name) noexcept {
#if defined(_MSC_VER) && !defined(__clang__)
    if (IsProcessorFeaturePresent(PF_AVX2_INSTRUCTIONS_AVAILABLE) != 0) {
        *name = "avx2";
        return count_avx2;
    }
#else
    if (__builtin_cpu_supports("avx512bw") && __builtin_cpu_supports("popcnt")) {
        *name = "avx512bw";
        return count_avx512;
    }
    if (__builtin_cpu_supports("avx2") && __builtin_cpu_supports("popcnt")) {
        *name = "avx2";
        return count_avx2;
    }
#endif
    *name = "sse2";
    return count_sse2;
}
#else
using CountFunction = std::size_t (*)(std::span<const std::uint8_t>, std::uint8_t) noexcept;
[[nodiscard]] CountFunction choose_count(const char** name) noexcept {
    *name = "scalar";
    return count_scalar;
}
#endif

int main() {
    const char* name = "";
    const CountFunction count = choose_count(&name);
    bool ok = true;
    std::vector<std::uint8_t> data;
    for (std::size_t size = 0; size <= 300; ++size) {     // every tail length, and the empty input
        data.assign(size, std::uint8_t{0});
        for (std::size_t i = 0; i < size; ++i) {
            data[i] = static_cast<std::uint8_t>((i * 7 + size) % 5);
        }
        ok = ok && count(data, 3) == count_scalar(data, 3);
#if defined(__x86_64__) || defined(_M_X64)
        ok = ok && count_sse2(data, 3) == count_scalar(data, 3);
#endif
    }
    std::printf("selected %s, checks %s\n", name, ok ? "passed" : "FAILED");
    return ok ? 0 : 1;
}
```

On Compiler Explorer hosts this printed `selected avx512bw` on one machine and `selected avx2` on
another, for the same source: the reason a binary must not assume. The MSVC branch stops at AVX2 by
choice; `PF_AVX512F_INSTRUCTIONS_AVAILABLE` exists for the next step.

## 3. Tails, masks and predicates

A vector loop handles `count / lanes` full vectors; `count % lanes` elements remain.

| Strategy | How | Use when |
|---|---|---|
| Scalar tail | a plain loop for the rest (the SSE2 and AVX2 versions above) | the simplest; the tail costs up to `lanes - 1` scalar steps, which matters for short inputs |
| Overlapping last vector | process the last full vector ending exactly at the end, redoing some elements | the operation may be applied twice to an element (pure, written elsewhere), and `count >= lanes` |
| Masked tail | one more vector operation under a mask that covers only the remaining lanes (the AVX-512 version above) | AVX-512, SVE, RVV: the natural form |
| Padding | make the buffer a multiple of the vector size and own the padding | you control the allocation |

Never read past the end "because it is only a load". An unmasked load that crosses into an
unmapped page faults, and sanitizers will not always see it inside an intrinsic. A **masked**
AVX-512 load is safe: "if an operation generates a fault in a particular element, but the element's
operation has been disabled by a zero bit in the mask, then the fault is not reported" (Intel ORM,
AVX-512 chapter). SVE and RVV express the last pass with a predicate or a length, so it loads only
the elements that remain.

Masking is also how branches inside a vector loop are written: compute both sides, then blend
(`_mm256_blendv_ps`, `_mm512_mask_blend_ps`, `svsel`, `std::simd::select`). Both sides are always
computed: an expensive or faulting side has to be guarded another way.

## 4. Alignment

- The aligned load and store intrinsics need the full vector alignment; `alignas(64)` on the
  array, or an aligned allocation (`std::aligned_alloc` needs a size that is a multiple of the
  alignment, and does not exist in the Microsoft runtime: see
  `.claude/skills/cpp-memory-allocators/references/writing-allocators.md`).
- `std::vector<float>` gives the alignment of `float`, not of a vector register. Use `loadu`,
  or an allocator that over-aligns.
- An attribute on a pointer variable (`float* __attribute__((aligned(32))) p`) aligns the pointer
  object, not what it points to. To promise the compiler that the pointee is aligned, use
  `std::assume_aligned<32>(p)` (C++20) or `__builtin_assume_aligned(p, 32)`; if the promise is
  false the behaviour is undefined.
- What misalignment costs is the split: a vector access that crosses a 64-byte line is two
  accesses, and one that crosses a page was 100 cycles before Skylake and 5 cycles since (Intel
  ORM 2.7.3). A 64-byte vector at an address that is not a multiple of 64 always crosses a line.
  For 512-bit code, align the data.
- Non-temporal stores need alignment and have their own rules
  (`references/memory-hierarchy.md`, section 2).

## 5. Run-time dispatch

Building everything with `-march=native` or `/arch:AVX2` produces a binary that dies with an
illegal-instruction fault on an older CPU. The alternatives:

**A. Detect, then call through a pointer** (the program in section 2). Rules that are easy to get
wrong:

- Detection must include operating-system support. A hand-written `cpuid` test of the AVX2 bit is
  not enough: the OS must have enabled saving of the YMM state (the OSXSAVE bit and `xgetbv`).
  `__builtin_cpu_supports` does this (libgcc's detection code reads `xgetbv` before it reports AVX
  or AVX-512 as usable); on Windows ask the operating system with `IsProcessorFeaturePresent`.
- GCC documents that `__builtin_cpu_init()` must be called first when the test runs before static
  constructors, which is the case inside an ifunc resolver.
- Dispatch once, at a coarse grain: choose the function pointer at start-up and call it per
  buffer, not per element. The indirect call is not inlined, so the kernel behind it must do
  enough work to pay for it.
- Test every version on every machine that can run it, including the fallback: the versions are
  different code.

**B. Let the compiler clone the function**: `target_clones` (GCC and Clang, ELF targets).

```cpp
// C++20
#include <cstddef>
#include <cstdio>
#include <vector>

#if defined(__x86_64__) && defined(__ELF__) && (defined(__GNUC__) || defined(__clang__))
#define CLONES [[gnu::target_clones("default", "arch=x86-64-v3", "arch=x86-64-v4")]]
#else
#define CLONES
#endif

// One source function. The compiler emits one copy per listed target plus a resolver that the
// dynamic loader runs once; later calls go straight to the chosen copy.
CLONES void scale_add(float* out, const float* in, std::size_t count, float factor) noexcept {
    for (std::size_t i = 0; i < count; ++i) {
        out[i] += in[i] * factor;
    }
}

int main() {
    std::vector<float> in(1000, 2.0F);
    std::vector<float> out(1000, 1.0F);
    scale_add(out.data(), in.data(), out.size(), 3.0F);
    bool ok = true;
    for (const float value : out) {
        ok = ok && value == 7.0F;
    }
    std::printf("checks %s\n", ok ? "passed" : "FAILED");
    return ok ? 0 : 1;
}
```

GCC 16.2 emitted four symbols for it: `scale_add ... (.default)`, `(.arch_x86_64_v3)`,
`(.arch_x86_64_v4)` and `(.resolver)`. The dynamic loader runs the resolver once and binds the name
to the chosen clone. GCC's manual: this relies on the ELF indirect-function extension (binutils
2.20.1 and glibc 2.11.1 or later), so it is for ELF platforms with such a C library. Each clone is auto-vectorised
for its target, so this suits loops the compiler vectorises well; intrinsics still need approach A.

**C. A library that does both**: Highway compiles one source once per target and dispatches.

```cpp
// C++17, needs the Highway library. One translation unit, compiled once per target by
// foreach_target.h, with the choice made at run time.
#undef HWY_TARGET_INCLUDE
#define HWY_TARGET_INCLUDE "example.cpp"       // the name of this file, as the compiler sees it
#include "hwy/foreach_target.h"                // must come before highway.h
#include "hwy/highway.h"

#include <cstddef>
#include <cstdio>
#include <vector>

HWY_BEFORE_NAMESPACE();
namespace project {
namespace HWY_NAMESPACE {                      // a different namespace for each target
namespace hn = hwy::HWY_NAMESPACE;

void ScaleAdd(float* HWY_RESTRICT out, const float* HWY_RESTRICT in, std::size_t count, float factor) {
    const hn::ScalableTag<float> tag;          // the widest vector of this target
    const std::size_t lanes = hn::Lanes(tag);
    const auto factors = hn::Set(tag, factor);
    std::size_t i = 0;
    for (; i + lanes <= count; i += lanes) {
        const auto source = hn::LoadU(tag, in + i);
        const auto target = hn::LoadU(tag, out + i);
        hn::StoreU(hn::MulAdd(source, factors, target), tag, out + i);   // source * factors + target
    }
    for (; i < count; ++i) {
        out[i] += in[i] * factor;
    }
}

// The name of the target this copy was compiled for.
const char* CompiledTarget() { return hwy::TargetName(HWY_TARGET); }

}   // namespace HWY_NAMESPACE
}   // namespace project
HWY_AFTER_NAMESPACE();

#if HWY_ONCE                                   // the part below is compiled a single time
namespace project {
HWY_EXPORT(ScaleAdd);                          // builds the table of per-target functions
HWY_EXPORT(CompiledTarget);

void scale_add(float* out, const float* in, std::size_t count, float factor) {
    HWY_DYNAMIC_DISPATCH(ScaleAdd)(out, in, count, factor);
}
const char* chosen_target() { return HWY_DYNAMIC_DISPATCH(CompiledTarget)(); }
}   // namespace project

int main() {
    std::vector<float> in(1003, 2.0F);
    std::vector<float> out(1003, 1.0F);
    project::scale_add(out.data(), in.data(), out.size(), 3.0F);
    bool ok = true;
    for (const float value : out) {
        ok = ok && value == 7.0F;
    }
    std::printf("target %s, checks %s\n", project::chosen_target(), ok ? "passed" : "FAILED");
    return ok ? 0 : 1;
}
#endif
```

Built with `-I.` so that `foreach_target.h` can re-include the file; on Compiler Explorer it printed
`checks passed` with `target AVX3_SPR`, `AVX3_DL` or `AVX2` depending on the host, with GCC 16.2
and with Clang 23.1 (runs on 2026-11-26 and 2026-11-30). Highway's README requires C++17
and lists the targets (x86 from SSE2 to AVX10.2, NEON, SVE, SVE2, RVV 1.0 and more); the first
dispatched call selects the target, or call
`hwy::GetChosenTarget().Update(hwy::SupportedTargets())` at start-up to do it before the hot path.

**D. One binary per level**, chosen by the deployment (an `x86-64-v3` image and an `x86-64-v4`
image). No dispatch cost and the whole program benefits, at the price of more artefacts.

## 6. AVX-512 and the clock, by generation

Wide vector instructions draw more power; some cores answer by lowering the frequency or by
starting slowly. For a latency-critical thread this matters more than the throughput figure, because
the cost lands on the code that runs *after* the vector burst.

| Core | Documented behaviour | Source |
|---|---|---|
| Intel Skylake server (Xeon Scalable, first generation) | three frequency "licences": level 0 for scalar, SSE and light AVX2 code; level 1 for heavy AVX2 (floating-point and integer multiply, FMA) and light AVX-512; level 2 for heavy AVX-512. The more cores in a level, the lower its maximum frequency. A request for a higher licence takes "up to 500 micro-seconds" to grant, during which the core "operates at a lower peak capability"; a timer of about 2 ms runs before the core returns to the faster level. A request can be triggered on a mis-speculated path | Intel ORM 2.6.3 |
| Intel Skylake, measured | the upper half of the 256-bit units is powered down when unused; the first 256-bit instructions run about 4.5 times slower for about 56,000 cycles (14 µs at 4 GHz), and the core returns to that state 675 µs after the last one; "similar times apply to 512-bit vectors" | Fog, chapter 11 |
| Intel Ice Lake, Tiger Lake | a warm-up of about 50,000 cycles at about 4.5 times lower throughput for 512-bit instructions | Fog, chapter 12 |
| Intel Golden Cove and later servers | Intel still refers to frequency licences (the AMX chapter points back to 2.6.3); no per-level table is published in the manual. Measure | Intel ORM |
| AMD Zen 4 | 512-bit instructions are one µop executed on two 256-bit pipes; throughput for 512-bit vectors is half that of 256-bit ones. Fog's chapter mentions no frequency reduction for 512-bit code | Fog, chapter 24 |
| AMD Zen 5 | full 512-bit data paths in desktop and server parts (512-bit stores are executed as two 256-bit operations); mobile parts have 256-bit data paths. AMD: "configurable FP512/FP256 datapath" | Fog, chapter 25; AMD HC2024 |

What to do with this:

- **Sustained vector work** (a thread that does little else): use the widest set, after measuring
  throughput at the frequency the machine actually reaches. Intel's own advice for Skylake server
  is to build both ways and measure; GCC's `-mprefer-vector-width=256` is the default for
  `-march=skylake-avx512` for this reason (Intel ORM 2.6.3).
- **Occasional vector bursts in a latency-critical thread** (a 512-bit `memcpy` in a message
  handler): on a core with licences this can cost that core hundreds of microseconds of reduced
  speed, for all the scalar code that follows. Keep such threads at 256 bits, or keep the vector
  units warm deliberately, and measure the tail, not the mean.
- **Measure on the target**: `turbostat` shows the frequency each core achieved; Intel's events
  `core_power.lvl0_turbo_license`, `lvl1` and `lvl2` count the cycles spent in each licence on the
  cores that have them (Intel ORM 2.6.3; look them up in `perf list`). Then compare the latency
  distribution of the real workload with the 256-bit and the 512-bit build.
- **`vzeroupper`.** Mixing VEX-encoded 256-bit code with legacy SSE code without clearing the upper
  halves causes a transition penalty or a false dependency, depending on the core (Intel ORM,
  chapter 15). Compilers insert `vzeroupper` at function boundaries; hand-written assembly and
  JIT output must do it themselves.

## 7. AVX10

Intel's AVX10.2 Architecture Specification (document 361050, revision 7.0, April 2026) defines AVX10
as a versioned vector ISA that gathers the AVX-512 feature set. Since revision 4.0 (May 2025) it has
no 256-bit-only variant: "AVX10/512 will be used in all Intel products, supporting vector lengths of
128, 256, and 512 in all product lines". AVX10.1 corresponds to the AVX-512 features of Granite
Rapids. GCC 16 has `-mavx10.1` and `-mavx10.2`; `-march=novalake` and `-march=diamondrapids` enable
AVX10.2; the earlier options `-mavx10.1-256`, `-mavx10.1-512` and `-mevex512` were removed in GCC 16.
For code, AVX10 changes detection (a version number in place of a list of feature bits) and not the
intrinsics. Treat any statement about a specific unreleased CPU as provisional and read the vendor's
specification page for the part.

## 8. AArch64: NEON, then SVE

**NEON** is fixed at 128 bits and always present. Header `<arm_neon.h>`; types such as
`float32x4_t` and `uint8x16_t` name the lane type and count; intrinsics are `v<operation>q_<type>`
(`q` = the 128-bit form).

```cpp
// C++17, AArch64 with NEON (Advanced SIMD, part of the AArch64 baseline)
#include <arm_neon.h>
#include <cstddef>

// out[i] += in[i] * factor, four floats per step.
void scale_add_neon(float* out, const float* in, std::size_t count, float factor) noexcept {
    const float32x4_t factors = vdupq_n_f32(factor);
    std::size_t i = 0;
    for (; i + 4 <= count; i += 4) {
        const float32x4_t source = vld1q_f32(in + i);
        const float32x4_t target = vld1q_f32(out + i);
        vst1q_f32(out + i, vfmaq_f32(target, source, factors));   // target + source * factors, fused
    }
    for (; i < count; ++i) {                                       // scalar tail
        out[i] += in[i] * factor;
    }
}

// Horizontal sum: one instruction on AArch64.
float sum_neon(const float* values, std::size_t count) noexcept {
    float32x4_t sums = vdupq_n_f32(0.0F);
    std::size_t i = 0;
    for (; i + 4 <= count; i += 4) {
        sums = vaddq_f32(sums, vld1q_f32(values + i));
    }
    float total = vaddvq_f32(sums);
    for (; i < count; ++i) {
        total += values[i];
    }
    return total;
}
```

`vfmaq_f32(a, b, c)` is `a + b * c`: the accumulator comes first, unlike x86's `_mm_fmadd_ps`.
`vaddvq_f32` reduces a vector to a scalar in one instruction; x86 needs a short sequence of
shuffles and adds.

**SVE** has no fixed width: the hardware chooses a vector length that is a multiple of 128 bits,
and the same binary runs on all of them. Three ideas carry the model:

- Sizes are run-time values: `svcntw()` is the number of 32-bit lanes. An SVE vector type has no
  compile-time size, so it cannot be a class member or an array element.
- Every operation takes a **predicate** (`svbool_t`) that says which lanes are active.
  `svwhilelt_b32(i, n)` builds the predicate for "lanes whose index is below `n`", which makes
  the last pass a normal pass with fewer active lanes.
- Each predicated operation says what happens to inactive lanes by its suffix: `_m` merges (they
  keep the first operand), `_z` zeroes them, `_x` leaves them unspecified, which lets the compiler
  pick the cheapest form.

```cpp
// C++17, AArch64 with SVE: build with -march=armv8.2-a+sve (or any -mcpu that has SVE)
#include <arm_sve.h>
#include <cstddef>
#include <cstdint>

// out[i] += in[i] * factor for any vector length. No scalar tail: the predicate of the last
// iteration covers only the elements that remain.
void scale_add_sve(float* out, const float* in, std::size_t count, float factor) noexcept {
    const std::uint64_t total = count;
    for (std::uint64_t i = 0; i < total; i += svcntw()) {          // svcntw(): 32-bit lanes per vector
        const svbool_t active = svwhilelt_b32_u64(i, total);        // lanes with i + lane < total
        const svfloat32_t source = svld1_f32(active, in + i);       // loads the active lanes
        const svfloat32_t target = svld1_f32(active, out + i);
        svst1_f32(active, out + i, svmla_n_f32_x(active, target, source, factor));
    }
}
```

GCC 16.2 turned the loop into seven instructions: `whilelo`, two `ld1w`, `fmla`, `st1w`, `add`,
`cmp`/`bhi`. `-msve-vector-bits=` (GCC: `scalable` for length-agnostic output, or 128 to 2048) fixes the length
at compile time for code that will only run on one width; the binary then depends on that width.
SVE2 adds integer and bit-manipulation operations; SME (matrix extension) is a separate feature with
its own "streaming" mode and is what Apple's M4 offers in place of SVE.

## 9. RISC-V V

The V extension is also length-agnostic, with a different mechanism: the program asks for a number
of elements and the hardware answers with how many it will process in this pass.

```cpp
// C++17, RISC-V with the V extension: build with -march=rv64gcv
#include <cstddef>
#include <riscv_vector.h>

// out[i] += in[i] * factor for any VLEN. vsetvl returns how many elements this pass handles,
// so the last pass is simply shorter: no scalar tail.
void scale_add_rvv(float* out, const float* in, std::size_t count, float factor) noexcept {
    while (count > 0) {
        const std::size_t length = __riscv_vsetvl_e32m1(count);
        const vfloat32m1_t source = __riscv_vle32_v_f32m1(in, length);
        vfloat32m1_t target = __riscv_vle32_v_f32m1(out, length);
        target = __riscv_vfmacc_vf_f32m1(target, factor, source, length);   // target += factor * source
        __riscv_vse32_v_f32m1(out, target, length);
        in += length;
        out += length;
        count -= length;
    }
}
```

- `__riscv_vsetvl_e32m1(count)` selects 32-bit elements (`e32`) in one register per operand
  (`m1`) and returns the granted length. `m2`, `m4`, `m8` group registers into longer vectors;
  the intrinsic and type names carry the same suffix (`vfloat32m1_t`).
- Every intrinsic takes the length explicitly. There is no tail: the last pass is shorter.
- GCC 16.2 emitted a ten-instruction loop: `vsetvli`, two `vle32.v`, `vfmacc.vf`, `vse32.v` and
  pointer updates. The `ta, ma` in `vsetvli` (tail-agnostic, mask-agnostic) means lanes beyond the
  length may be overwritten.
- Build with `-march=rv64gcv`; without `v` the header's functions are not available.

## 10. `std::simd` (C++26) and `std::experimental::simd`

C++26 is a draft. Its data-parallel library is `<simd>`, namespace `std::simd`. On 2026-11-26 it
compiles on GCC 16.2 only: Clang 23.1 with libc++ 23 and MSVC 19.51 do not have the header, and
Clang with libstdc++ 15 does not either. libstdc++ 16 implements it partially and GCC 16.2 does not
define `__cpp_lib_simd` (checked 2026-11-30), which is why the guard below tests the header and the
compiler instead of the macro. Guard it, and do not put it in an interface that other compilers
must build.

```cpp
// C++26
#include <cstddef>
#include <cstdio>
#include <vector>
#include <version>

#if __has_include(<simd>) && defined(__GNUC__) && !defined(__clang__) && __cplusplus > 202302L
#include <simd>
#include <span>

// Replaces every negative element with zero and returns how many were replaced.
// The comparison yields a mask; select() is the vector form of `condition ? a : b`.
std::size_t clamp_negative(std::span<float> values) {
    using Vec = std::simd::vec<float>;                 // width set by the target flags
    const std::size_t width = Vec::size();
    std::size_t replaced = 0;
    std::size_t i = 0;
    for (; i + width <= values.size(); i += width) {
        const Vec chunk = std::simd::unchecked_load<Vec>(values.subspan(i, width));
        const auto negative = chunk < Vec{0.0F};
        replaced += static_cast<std::size_t>(std::simd::reduce_count(negative));
        std::simd::unchecked_store(std::simd::select(negative, Vec{0.0F}, chunk), values.subspan(i, width));
    }
    for (; i < values.size(); ++i) {                   // scalar tail
        if (values[i] < 0.0F) {
            values[i] = 0.0F;
            ++replaced;
        }
    }
    return replaced;
}

int main() {
    std::vector<float> values(103);
    for (std::size_t i = 0; i < values.size(); ++i) {
        values[i] = (i % 3 == 0) ? -1.0F : static_cast<float>(i);
    }
    const std::size_t replaced = clamp_negative(values);
    bool ok = replaced == 35;
    for (const float value : values) {
        ok = ok && value >= 0.0F;
    }
    std::printf("lanes %zu, replaced %zu, checks %s\n", static_cast<std::size_t>(std::simd::vec<float>::size()),
                replaced, ok ? "passed" : "FAILED");
    return ok ? 0 : 1;
}
#else
int main() {
    std::puts("no C++26 <simd> in this standard library");
    return 0;
}
#endif
```

GCC 16.2 printed `lanes 4` with default flags and `lanes 8` with `-march=x86-64-v3`: the width of
`std::simd::vec<float>` is a compile-time property of the translation unit. Two consequences: there
is no run-time dispatch in the library (compile the kernel several times and dispatch yourself), and
two translation units built with different `-march` disagree about the type's size, which is an ABI
break across a function boundary.

The older **Parallelism TS v2** type is `std::experimental::simd` in `<experimental/simd>`. It is a
different API (constructors and `copy_to` in place of load and store functions, `where(mask, v) = x`
in place of `select`). The program below is for libstdc++, whose manual lists the supported
targets: on x86 the native width follows the enabled instruction set; on Arm and POWER it is 16
bytes or scalar; on any other target (RISC-V included) it is scalar.

```cpp
// C++17, libstdc++ only: <experimental/simd> from the Parallelism TS v2
#include <cstddef>
#include <cstdio>
#include <vector>

#if __has_include(<experimental/simd>) && defined(__GLIBCXX__)
#include <experimental/simd>
namespace stdx = std::experimental;

std::size_t clamp_negative(float* values, std::size_t count) {
    using Vec = stdx::native_simd<float>;
    const std::size_t width = Vec::size();
    std::size_t replaced = 0;
    std::size_t i = 0;
    for (; i + width <= count; i += width) {
        Vec chunk(values + i, stdx::element_aligned);
        const auto negative = chunk < 0.0F;
        replaced += static_cast<std::size_t>(stdx::popcount(negative));
        stdx::where(negative, chunk) = 0.0F;            // masked assignment
        chunk.copy_to(values + i, stdx::element_aligned);
    }
    for (; i < count; ++i) {
        if (values[i] < 0.0F) {
            values[i] = 0.0F;
            ++replaced;
        }
    }
    return replaced;
}

int main() {
    std::vector<float> values(103);
    for (std::size_t i = 0; i < values.size(); ++i) {
        values[i] = (i % 3 == 0) ? -1.0F : static_cast<float>(i);
    }
    const std::size_t replaced = clamp_negative(values.data(), values.size());
    bool ok = replaced == 35;
    for (const float value : values) {
        ok = ok && value >= 0.0F;
    }
    std::printf("lanes %zu, replaced %zu, checks %s\n", stdx::native_simd<float>::size(), replaced,
                ok ? "passed" : "FAILED");
    return ok ? 0 : 1;
}
#else
int main() {
    std::puts("no <experimental/simd> in this standard library");
    return 0;
}
#endif
```

It compiled and ran on GCC 16.2 and on Clang 23.1 with libstdc++ 15 (4 lanes), and compiled for
AArch64 and RV64 with GCC 16.2.

## 11. Libraries, in outline

Versions and dates were read from each project's repository on 2026-11-26.

| Library | Version | What its own documentation says |
|---|---|---|
| Highway (Google) | 1.4.0, released 2026-04-23; repository active | C++17. Length-agnostic API; targets x86 from SSE2 to AVX-512 and AVX10.2, Arm NEON, SVE and SVE2, RISC-V RVV 1.0 and others; static or dynamic dispatch (section 5) |
| xsimd (xtensor-stack) | tag 14.3.0; repository active | "builds with any C++17 compliant compiler". Batch types over SSE2 to AVX-512, NEON, SVE at fixed sizes of 128, 256 or 512 bits, WebAssembly, VSX |
| EVE (jfalcou) | last tagged release v2023.02.15; repository active in November 2026 | C++20. SSE to AVX-512 (Skylake subset), NEON, SVE with fixed sizes of 128, 256 and 512 bits; its README states that SVE with dynamic size is not supported |

Only Highway, of these three, targets the run-time-sized forms of SVE and RVV. Choose a library by
the targets you must ship on, and pin its version (`.claude/skills/cpp-build-tooling/SKILL.md`).

## 12. Auto-vectorisation: reading the report

GCC enables its loop and SLP vectorisers at `-O2` with the `very-cheap` cost model, which
vectorises only when no run-time check and no epilogue loop is needed; `-O3` lifts that
restriction. Clang vectorises at `-O2`. Ask the compiler what it did instead of guessing:

```bash
# flags from the GCC and Clang manuals; the messages below are real output
g++ -O3 -fopt-info-vec-optimized -fopt-info-vec-missed kernel.cpp
clang++ -O3 -Rpass=loop-vectorize -Rpass-missed=loop-vectorize -Rpass-analysis=loop-vectorize kernel.cpp
```

Four loops and what GCC 16.2 and Clang 23.1 said about each (`-O3`, x86-64 baseline):

| Loop | GCC 16.2 | Clang 23.1 |
|---|---|---|
| `out[i] = in[i] * factor` through two pointers | "loop vectorized using 16 byte vectors", and "loop versioned for vectorization because of possible aliasing" | "vectorized loop (vectorization width: 4, interleaved count: 2)" |
| `total += values[i]` in `float` | "loop vectorized using 16 byte vectors" | "loop not vectorized: cannot prove it is safe to reorder floating-point operations" |
| search with `return i` inside the loop | "couldn't vectorize loop" | "the cost-model indicates that vectorization is not beneficial" |
| a call to a function defined elsewhere | "statement clobbers memory: _10 = opaque (_3);" | "loop not vectorized: call instruction cannot be vectorized" |

Read these with three cautions:

- **"Versioned because of possible aliasing"** means the compiler emitted two loops and a run-time
  overlap test. It works, at the cost of code size and a check per call. `__restrict__` on the
  pointers (GCC, Clang; `__restrict` on MSVC) removes the check; it is a promise the compiler
  cannot verify, and breaking it is undefined behaviour.
- **"Vectorized" is not "faster".** For the float sum GCC reports success, but the assembly is
  four `addss` instructions in sequence on one register: the additions still happen in source
  order, so the dependency chain of `references/pipeline-and-branches.md`, section 3, is intact.
  Clang reports the truth more bluntly. To get real vector accumulation, write several
  accumulators, or allow reordering for that loop only (`#pragma omp simd reduction(+:total)` with
  `-fopenmp-simd`, or Clang's `#pragma clang loop vectorize(enable)`), accepting that the result
  changes in the last bits.
- **The message names the obstacle; fix that.** A call: make it inlinable or use a vector math
  library. An early exit: restructure into blocks (test a whole vector, then locate the element),
  as `memchr` implementations do. A possible dependency between iterations that you know is
  absent: `#pragma GCC ivdep`.

Then confirm in the assembly (packed `ps`/`pd` instructions and `ymm`/`zmm` registers on x86;
`v` or `z` registers on AArch64) and with a measurement at a size inside the cache and one outside
it: a loop limited by memory bandwidth gains little from wider vectors.

## 13. Verifying SIMD code

- **A scalar reference and every tail length.** Compare against the plain loop for all lengths
  from 0 to a few vector widths, and for unaligned starting offsets.
- **Floating point**: bit-exact when the vector code performs the same operations in the same
  order per lane; a tolerance, stated, when it reorders or uses fused multiply-add where the scalar
  code did not.
- **Sanitizers** check the accesses the compiler can see. An intrinsic load is a builtin: ASan does
  not always flag an out-of-bounds one. The tail tests are the defence.
- **Every dispatch target.** Run the tests with each version forced (Highway:
  `hwy::DisableTargets`; your own dispatcher: an override), and on the oldest CPU in the fleet.
- **Another vector length** for SVE and RVV code: run under an emulator configured for a
  different length before trusting "length-agnostic".

## 14. Review checklist

- Is there a measurement showing the loop is compute-bound, and a scalar version to compare with?
- Does the binary run on the oldest deployed CPU? Which of A to D in section 5 is used, and is
  operating-system support part of the detection?
- Are tails handled without reading past the end? Are all tail lengths tested?
- Are aligned loads used only on storage whose alignment is guaranteed by its declaration?
- For 512-bit code on Intel: was the tail latency of the surrounding code measured, not only the
  kernel's throughput?
- Is the dispatch outside the per-element loop?
- For SVE and RVV: does anything assume a width (an array sized by a constant, a `sizeof`)?
- Does a vectoriser report claim success for a reduction? Check the assembly.
- Is `std::simd` guarded and kept out of cross-compiler interfaces?

## Sources

- Intel, *Optimization Reference Manual*, volume 1, 248966-051US, October 2026: 2.3.1, 2.6.3, 2.7.3,
  chapter 15, the AVX-512 chapter (masking and fault suppression).
- Intel, *Advanced Vector Extensions 10.2 Architecture Specification*, 361050-007US, revision 7.0,
  April 2026. https://cdrdv2.intel.com/v1/dl/getContent/828965
- Agner Fog, *The microarchitecture of Intel, AMD, and VIA CPUs*, 2026-05-23: chapters 11, 12, 24, 25.
- B. Cohen, M. Subramony, "Next Generation Zen 5 Core", Hot Chips 2024.
- GCC 16 manual: "x86 Options" (`-march=x86-64-v3`, `-mprefer-vector-width`, `-mavx10.2`), "x86
  Built-in Functions" (`__builtin_cpu_supports`, `__builtin_cpu_init`), "Function Multiversioning",
  "Optimize Options" (`-O2` list, `-fvect-cost-model`), "AArch64 Options" (`-msve-vector-bits`),
  "Loop-Specific Pragmas"; GCC 16 release notes; libstdc++ manual, implementation status of the
  Parallelism TS v2.
- Clang 23: attribute reference (`target_clones`), language extensions (`__builtin_cpu_supports`).
- Arm C Language Extensions (https://github.com/ARM-software/acle): NEON and SVE intrinsics, the
  `_m`, `_z`, `_x` forms.
- Linux kernel documentation: "Scalable Vector Extension support for AArch64 Linux"
  (docs.kernel.org/arch/arm64/sve.html), "RISC-V Hardware Probing Interface".
- RISC-V: vector extension specification 1.0 and the RVV intrinsics specification
  (https://github.com/riscv-non-isa/rvv-intrinsic-doc).
- AWS, *Graviton getting-started guide* (https://github.com/aws/aws-graviton-getting-started);
  LLVM, `llvm/lib/Target/AArch64/AArch64Processors.td` (features of `apple-m4`, `neoverse-v2`).
- Microsoft: "IsProcessorFeaturePresent", "__cpuid, __cpuidex", "/arch (x64)".
- cppreference: data-parallel types (C++26), `std::experimental::simd`, `std::assume_aligned`.
- Highway README and quick reference (https://github.com/google/highway), xsimd README
  (https://github.com/xtensor-stack/xsimd), EVE README (https://github.com/jfalcou/eve).
