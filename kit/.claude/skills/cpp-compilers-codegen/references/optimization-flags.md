# Optimisation levels, target selection and code-generation flags

What each compiler's switches do according to its own manual, what they cost, and how to see what a
build really used. Checked on 2026-11-26 against the GCC 16.2 manual, the Clang 23.1 documentation,
Microsoft Learn (MSVC 19.51, Visual Studio 2026), the x86-64 psABI and the Linux man pages. The two
example programs were compiled without warnings and run on GCC 16.2, Clang 23.1 and MSVC 19.51; the
first was also run on Intel ICX 2026.0. Shell commands were not executed here unless a result is
quoted.

These flags belong to the repository's build configuration. They are changed as a task of their own,
with a before-and-after measurement, never as a side effect (`.claude/rules/cpp/performance.md`).
Where to put them in CMake: `.claude/skills/cpp-build-tooling/references/warnings-hardening-sanitizers.md`.

## 1. Optimisation levels

### GCC 16.2 (from "Options That Control Optimization")

| Level | What the manual says it is | Notable members |
|---|---|---|
| `-O0` | the default: "reduce compilation time and make debugging produce the expected results"; most passes do not run even if enabled by name | |
| `-Og` | the `-O1` set minus passes that interfere with debugging (among them `-fif-conversion`, `-ftree-sra`, `-fdse`, `-finline-functions-called-once`) | for the edit-compile-debug cycle |
| `-O1` (`-O`) | reduces size and time without passes that take much compile time | `-fomit-frame-pointer`, `-ftree-sra`, `-ftree-ccp`, `-ftree-dce`, `-fipa-pure-const`, `-freorder-blocks`, `-fif-conversion`, `-finline-functions-called-once` |
| `-O2` | "nearly all supported optimizations that do not involve a space-speed tradeoff" | `-finline-functions`, `-finline-small-functions`, `-fdevirtualize`, `-fdevirtualize-speculatively`, `-fstrict-aliasing`, `-fdelete-null-pointer-checks`, `-ftree-vrp`, `-fgcse`, `-fipa-cp`, `-fipa-icf`, `-fipa-sra`, `-freorder-functions`, `-freorder-blocks-and-partition`, `-foptimize-sibling-calls`, `-ftree-loop-vectorize` and `-ftree-slp-vectorize` with `-fvect-cost-model=very-cheap`, the `-falign-*` family |
| `-O3` | `-O2` plus | `-fipa-cp-clone`, `-floop-interchange`, `-floop-unroll-and-jam`, `-fpeel-loops`, `-fpredictive-commoning`, `-fsplit-loops`, `-fsplit-paths`, `-ftree-loop-distribution`, `-funswitch-loops`, `-fgcse-after-reload`, `-fversion-loops-for-strides`, `-fvect-cost-model=dynamic` |
| `-Os` | the `-O2` set except the alignment options, `-fprefetch-loop-arrays` and `-freorder-blocks-algorithm=stc`; tunes for size | |
| `-Oz` | "optimize aggressively for size rather than speed"; may execute more instructions if they encode shorter | GCC has `-Oz` too; it is not Clang-only |
| `-Ofast` | `-O3` plus `-ffast-math`, `-fallow-store-data-races`, and it turns off `-fsemantic-interposition` | not standard-conforming; see section 3 |

- **The exact list for the compiler in use**: `g++ -O2 -Q --help=optimizers` prints every
  optimisation option with enabled or disabled; diff two levels to see what one adds.
- `-O3` over `-O2` is mostly loop transformations, function cloning and a vectoriser that accepts
  run-time checks and scalar remainders. It grows code. Whether that helps a branchy, cache-bound hot
  path is a measurement; for numeric kernels it usually does, per function, which is what
  `[[gnu::optimize("O3")]]` or a separately compiled file is for (the manual warns that the
  `optimize` attribute is for debugging, not production: prefer per-file flags).
- `-fallow-store-data-races` (part of `-Ofast`) lets the optimiser introduce stores that the source
  does not have on some path. That is a data race for another thread that reads the location:
  do not use `-Ofast` in multi-threaded code.
- `-funroll-loops`, `-ftracer`, `-fprofile-values` and friends are enabled by `-fprofile-use`, not by
  any `-O` level: GCC considers them profitable mainly with a profile.

### Clang 23.1

Clang documents its levels in its manual page rather than as pass lists: `-O0` no optimisation,
`-O1` between `-O0` and `-O2`, `-O2` the moderate level that enables most optimisations, `-O3` like
`-O2` with optimisations that take longer or may generate larger code, `-Os` like `-O2` with a
smaller code size, `-Oz` smaller still, `-Og` the `-O1` optimisations plus
`-fextend-variable-liveness` (variables kept live longer for the debugger), and `-O` alone equal to
`-O1`. **`-Ofast` is deprecated** since Clang 19. The 23.1 command-line reference says to use
`-O3 -ffast-math` for the same behaviour or `-O3` for conforming optimisations only; the 23.1 manual
page spells the replacement `-O3 -ffast-math -fstrict-aliasing`, noting that `-fstrict-aliasing` is
already the default except on Windows and UEFI targets.

To see the passes that a level runs: `clang++ -O2 -Xclang -fdebug-pass-manager -c x.cpp` prints
each pass as it runs (checked on Clang 23.1; without `-Xclang` the driver rejects the option). More
in `references/reading-compiler-output.md`.

Differences from GCC that matter when comparing the two:

- Clang's loop and SLP vectorisers are on at `-O2` and add run-time overlap checks; GCC's `-O2`
  vectoriser does not (see the table in `references/source-level-codegen.md`, section 4).
- Clang does not use semantic interposition to block optimisation by default; GCC does for `-fPIC`
  code (section 6).
- Floating-point contraction: GCC defaults to `-ffp-contract=fast` outside strict ISO C modes (it
  forms fused multiply-adds across statements when the target has them); Clang defaults to
  `-ffp-contract=on` (within one expression only). The same source can round differently on the two
  compilers once `-march` enables FMA.

### MSVC 19.51

| Option | Meaning (Microsoft Learn) |
|---|---|
| `/Od` | no optimisation (the default) |
| `/O1` | minimise size: `/Og /Os /Oy /Ob2 /GF /Gy` |
| `/O2` | maximise speed: `/Og /Oi /Ot /Oy /Ob2 /GF /Gy` |
| `/Ox` | a **subset** of `/O2`: the speed options without `/GF` (string pooling) and `/Gy` (function-level linking). It is not "more than `/O2`" |
| `/Ob0`..`/Ob3` | inlining: none, only `inline`/`__forceinline`, any suitable function, more aggressive than `/Ob2` |
| `/Oi` | replace some calls with intrinsics |
| `/Oy` | omit frame pointers: x86 only; the option is not available in the x64 compiler |
| `/GL` + linker `/LTCG` | whole-program optimisation (`references/lto-pgo-bolt.md`) |
| `/Gy` | each function in its own COMDAT, so the linker can drop or fold it (`/OPT:REF`, `/OPT:ICF`) and order it |
| `/Gw` | each global datum in its own COMDAT, off by default; with `/OPT:REF` unreferenced data is dropped |
| `/favor:{blend\|ATOM\|AMD64\|INTEL64}` | tune for a processor family; "by default, `/favor:blend` is in effect" |

`/O2` is the release level. There is no `-O3` equivalent; `/Ob3`, `/GL` with `/LTCG`, `/arch` and
profile-guided optimisation are the further steps.

## 2. Choosing the target: `-march`, `-mtune`, `-mcpu`, `/arch`

| Option | GCC and Clang, x86 | GCC and Clang, AArch64 | Meaning |
|---|---|---|---|
| `-march=X` | instruction sets the compiler may use; also sets `-mtune=X` | the architecture level and extensions (`armv8.2-a+sve`) | the binary may fault with an illegal instruction on anything older |
| `-mtune=X` | scheduling and cost model only; the default is `generic` | the same | never changes which CPUs can run the code |
| `-mcpu=X` | not the x86 spelling: use `-march` and `-mtune` | selects both architecture and tuning for one core (`neoverse-n2`); the usual AArch64 choice | |
| `native` | the build machine's CPU | available on native AArch64 GNU/Linux | not a deployment setting: see below |

**x86-64 micro-architecture levels** (x86-64 psABI, "Micro-Architecture Levels"; accepted as
`-march=x86-64-v2` and so on by GCC since GCC 11, and by Clang 23.1 as tested here). The levels are
cumulative:

| Level | Adds |
|---|---|
| `x86-64` (baseline) | CMOV, CX8, FPU, FXSR, MMX, SCE, SSE, SSE2 |
| `x86-64-v2` | CMPXCHG16B, LAHF-SAHF, POPCNT, SSE3, SSSE3, SSE4.1, SSE4.2 |
| `x86-64-v3` | AVX, AVX2, BMI1, BMI2, F16C, FMA, LZCNT, MOVBE, OSXSAVE |
| `x86-64-v4` | AVX512F, AVX512BW, AVX512CD, AVX512DQ, AVX512VL |

The psABI adds that v3 and v4 count only when the operating system has enabled the state (the XCR0
check), and the levels do not include vendor-specific sets (no AES-NI, no PCLMUL, no AVX-512 VNNI);
add those by name (`-march=x86-64-v3 -maes -mpclmul`) when the fleet has them.

Rules:

- **`-march=native` builds for the build machine.** Use it for a benchmark on the machine that runs
  it, or when build and production hardware are the same model by policy. Otherwise name the oldest
  CPU of the fleet (`-march=x86-64-v3`, `-march=skylake-avx512`, `-mcpu=neoverse-n1`) and tune for the
  most common one (`-mtune=`).
- Find what a machine supports: `g++ -march=native -Q --help=target | grep -E 'march|mtune'` (the
  resolved names), `lscpu` (flags), and at run time `__builtin_cpu_supports("x86-64-v3")` (GCC,
  Clang). A binary built for a level the CPU lacks is not rejected at start-up: it dies with SIGILL
  at the first instruction the CPU does not have, which may be hours into the run.
- 512-bit vectors: `-mprefer-vector-width=128|256|512` tells GCC and Clang which vector width to
  use instead of the default for the selected CPU; an AVX-512 `-march` does not by itself mean 512-bit
  code, so check the assembly for `zmm` registers. Frequency behaviour under wide vectors is a
  hardware subject: measure on the target.
- **MSVC x64**: `/arch:SSE2` is the default; `/arch:SSE4.2`, `/arch:AVX`, `/arch:AVX2` (also enables
  FMA use), `/arch:AVX512`, `/arch:AVX10.1` (Visual Studio 2022 17.13 and later) and `/arch:AVX10.2`.
  `/vlen=256|512` sets the vector length for the AVX-512 and AVX10 modes. There is no `native`.
- Different translation units with different `-march` in one binary are legal but dangerous: an
  inline function or template compiled twice is merged by the linker into **one** copy, possibly the
  one with instructions the CPU lacks. Keep wider code in separate non-inline functions (section 4).
- A shared-library distribution can ship several builds: glibc 2.33 and later searches
  `glibc-hwcaps/x86-64-v4`, `-v3`, `-v2` subdirectories of the library path first (ld.so(8)).

## 3. Floating-point: `-ffast-math` taken apart

`-ffast-math` is seven options in GCC (the manual: `-fno-math-errno`, `-funsafe-math-optimizations`,
`-ffinite-math-only`, `-fno-rounding-math`, `-fno-signaling-nans`, `-fcx-limited-range`,
`-fexcess-precision=fast`), and it defines `__FAST_MATH__`. `-funsafe-math-optimizations` in turn
enables `-fno-signed-zeros`, `-fno-trapping-math`, `-fassociative-math` and `-freciprocal-math`.
Clang's `-ffast-math` is the same idea plus `-ffp-contract=fast`.

| Sub-flag | What it allows | What breaks | Useful alone? |
|---|---|---|---|
| `-fno-math-errno` | `sqrt` and similar as one instruction, no `errno` | code that reads `errno` after a math call | yes: usually safe, and what lets `std::sqrt` inline. Already the default on Darwin |
| `-fno-trapping-math` | assume no floating-point exception is observed | code that uses `fenv` traps or tests exception flags | yes, if the program never reads the flags |
| `-fno-signed-zeros` | treat `+0.0` and `-0.0` as the same | `x + 0.0` no longer preserves `-0.0`; `1/x` tricks, `copysign` logic | sometimes |
| `-freciprocal-math` | `x / y` becomes `x * (1/y)` | last-bit differences | often acceptable |
| `-fassociative-math` | reorder sums and products (requires `-fno-signed-zeros` and `-fno-trapping-math`) | compensated (Kahan) summation, any algorithm that relies on rounding order, reproducibility across compilers and vector widths | this is the one that vectorises reductions |
| `-ffinite-math-only` | assume no NaN and no infinity, as argument or result | `std::isnan`, `std::isinf`, NaN as "missing value", comparisons written to be NaN-safe | rarely worth it; the most dangerous member |
| `-fno-rounding-math`, `-fno-signaling-nans` | these are the defaults | | |
| `-fcx-limited-range` | complex multiply and divide without the overflow-safe steps | `std::complex` near the limits | only for complex-heavy code |
| `-ffp-contract=fast` | fuse `a * b + c` into an FMA | results differ from a non-FMA build in the last bit | GCC's default outside ISO C modes |

A program that shows two of the breakages:

```cpp
// C++17
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <limits>

// Kahan summation: the compensation term is algebraically zero. A compiler that may re-associate
// floating-point operations is entitled to remove it.
double kahan_sum(const double* values, std::size_t count) {
    double sum = 0.0;
    double compensation = 0.0;
    for (std::size_t i = 0; i < count; ++i) {
        const double corrected = values[i] - compensation;
        const double next = sum + corrected;
        compensation = (next - sum) - corrected;
        sum = next;
    }
    return sum;
}

// With -ffinite-math-only the compiler may assume the argument is never a NaN.
bool is_missing(double value) {
    return std::isnan(value);
}

int main() {
    static double values[10001];
    values[0] = 1.0;
    for (std::size_t i = 1; i < 10001; ++i) {
        values[i] = 1e-16;  // each one is below half an ulp of 1.0
    }
    const double total = kahan_sum(values, 10001);
    const volatile double quiet_nan = std::numeric_limits<double>::quiet_NaN();
    const double missing_value = quiet_nan;
#if defined(__FAST_MATH__)
    std::puts("__FAST_MATH__ is defined");
#endif
    std::printf("kahan_sum - 1 = %.3e (exact answer 1.000e-12)\n", total - 1.0);
    std::printf("is_missing(NaN) = %d\n", is_missing(missing_value) ? 1 : 0);
    return 0;
}
```

Output on Compiler Explorer, 2026-11-26 (x86-64):

| Compiler and flags | `kahan_sum - 1` | `is_missing(NaN)` |
|---|---|---|
| GCC 16.2 `-O2` | 1.000e-12 | 1 |
| GCC 16.2 `-O2 -ffast-math` | 0.000e+00 | 0 |
| GCC 16.2 `-O2 -fassociative-math -fno-signed-zeros -fno-trapping-math` | 0.000e+00 | 1 |
| GCC 16.2 `-O2 -ffinite-math-only` | 1.000e-12 | 0 |
| Clang 23.1 `-O2` | 1.000e-12 | 1 |
| Clang 23.1 `-O2 -ffast-math` | 7.501e-13 | 0 (and a warning: "use of NaN is undefined behavior due to the currently enabled floating-point options", `-Wnan-infinity-disabled`) |
| MSVC 19.51 `/O2` (default `/fp:precise`) | 1.000e-12 | 1 |
| MSVC 19.51 `/O2 /fp:fast` | 0.000e+00 | 1 |
| Intel ICX 2026.0 `-O2` | 9.996e-13 | 1 |
| Intel ICX 2026.0 `-O2 -fp-model=precise` | 1.000e-12 | 1 |

Rules:

- **Enable the sub-flag you need, on the files that need it.** For a reduction that must vectorise:
  `-fassociative-math -fno-signed-zeros -fno-trapping-math` on that file, or
  `#pragma omp simd reduction` on that loop. For inlined `sqrt`: `-fno-math-errno`.
- `-ffinite-math-only` removes NaN checks silently, including the ones in your input validation. If
  NaN is a possible input or a sentinel, never enable it.
- **Global side effect at link time.** The GCC manual: `-Ofast`, `-ffast-math` or
  `-funsafe-math-optimizations` used when linking normally add start-up code that sets the
  flush-to-zero and denormals-are-zero bits in MXCSR for the whole process, except when building a
  shared library; `-mno-daz-ftz` and `-mdaz-ftz` control it explicitly. Clang documents the same
  start-up object (`crtfastmath.o`) under `-ffp-model`. So one fast-math link changes subnormal
  handling for every library in the process.
- A library's headers can change behaviour when `__FAST_MATH__` is defined. A fast-math translation
  unit that shares inline functions with a strict one is an ODR problem with numeric consequences.
- **MSVC**: `/fp:precise` (default), `/fp:strict` (also honours the floating-point environment),
  `/fp:fast` (reassociation and the rest; enables `/fp:contract`), `/fp:except`, and `/fp:contract`
  (new in Visual Studio 2022) to allow FMA contraction under `/fp:precise`.
- **Clang** also has `-ffp-model=precise|strict|fast|aggressive` as an umbrella option.
- Subnormals are slow on many x86 cores (a microcode assist). If a filter or decay loop produces
  them on a hot path, setting FTZ and DAZ for that thread (`_MM_SET_FLUSH_ZERO_MODE`,
  `_MM_SET_DENORMALS_ZERO_MODE` from `<xmmintrin.h>` / `<pmmintrin.h>`) is a decision local to the
  thread, unlike a fast-math link. See it with `perf stat -e assists.fp` where the CPU offers the
  event (the name is CPU-specific: `perf list | grep -i assist`).

## 4. One binary, several instruction sets: function multi-versioning

| Mechanism | Compilers | How it selects |
|---|---|---|
| `[[gnu::target_clones("default", "avx2", "arch=x86-64-v4")]]` on one definition | GCC, Clang; x86, and AArch64, RISC-V, LoongArch in GCC 16 | the compiler emits one clone per entry and a resolver; the symbol is an ELF `IFUNC`, bound once by the dynamic loader |
| several definitions with `[[gnu::target("...")]]` (x86, C++) or `target_version` (AArch64, RISC-V, LoongArch) | GCC, Clang | the same resolver mechanism, hand-written bodies |
| `[[gnu::ifunc("resolver")]]` | GCC, Clang on ELF with a C library that supports IFUNC (glibc) | you write the resolver |
| `__builtin_cpu_init()`, `__builtin_cpu_supports("avx2")`, `__builtin_cpu_is("...")` | GCC, Clang, x86 | a run-time test for a manual dispatch through a function pointer |
| MSVC | no function multi-versioning | dispatch by hand with `__cpuid` / `__cpuidex` or `IsProcessorFeaturePresent`, wide code in files compiled with their own `/arch` |

```cpp
// C++17
#include <cstddef>
#include <cstdint>
#include <cstdio>

#if defined(__x86_64__) && defined(__linux__) && defined(__GNUC__)
// One source function, three compiled versions. The dynamic loader runs a resolver once (an ELF
// IFUNC) and binds the symbol to the best version this CPU supports.
[[gnu::target_clones("default", "avx2", "arch=x86-64-v4")]]
std::int64_t dot(const std::int32_t* a, const std::int32_t* b, std::size_t count) {
    std::int64_t total = 0;
    for (std::size_t i = 0; i < count; ++i) {
        total += static_cast<std::int64_t>(a[i]) * b[i];
    }
    return total;
}

const char* widest_level() {
    __builtin_cpu_init();
    if (__builtin_cpu_supports("x86-64-v4")) { return "x86-64-v4"; }
    if (__builtin_cpu_supports("x86-64-v3")) { return "x86-64-v3"; }
    if (__builtin_cpu_supports("x86-64-v2")) { return "x86-64-v2"; }
    return "x86-64";
}
#else
std::int64_t dot(const std::int32_t* a, const std::int32_t* b, std::size_t count) {
    std::int64_t total = 0;
    for (std::size_t i = 0; i < count; ++i) {
        total += static_cast<std::int64_t>(a[i]) * b[i];
    }
    return total;
}

const char* widest_level() { return "not detected on this platform"; }
#endif

int main() {
    std::int32_t a[32];
    std::int32_t b[32];
    for (std::int32_t i = 0; i < 32; ++i) {
        a[i] = i;
        b[i] = 2;
    }
    std::printf("this CPU: %s\n", widest_level());
    return dot(a, b, 32) == 992 ? 0 : 1;
}
```

What `readelf -sW` showed for the GCC 16.2 build (Compiler Explorer; the run printed
"this CPU: x86-64-v3"):

```text
 4: 00000000004027c0    70 FUNC    LOCAL  DEFAULT   14 _Z3dotPKiS0_m.default
 5: 0000000000402810   205 FUNC    LOCAL  DEFAULT   14 _Z3dotPKiS0_m.avx2
 6: 00000000004028e0   273 FUNC    LOCAL  DEFAULT   14 _Z3dotPKiS0_m.arch_x86_64_v4
34: 0000000000402a40    51 IFUNC   GLOBAL DEFAULT   14 _Z3dotPKiS0_m
35: 0000000000402a40    51 FUNC    WEAK   DEFAULT   14 _Z3dotPKiS0_m.resolver
```

Costs and limits:

- A call to a multi-versioned function goes through the PLT or GOT (an indirect call) and **is not
  inlined** into callers compiled for the baseline. Version the loop, not the per-element helper: the
  clone must contain the whole hot loop.
- IFUNC needs support in the C library's loader: glibc has it; upstream musl does not (GCC has
  disabled IFUNC by default for musl targets since 2016), so `target_clones` and `ifunc` do not build
  or do not load there. Use a function pointer set at start-up on such targets.
- The resolver runs before most of the program is initialised; a hand-written resolver must not call
  into code that needs relocations or constructors.
- Each clone is compiled with different flags: check each one in the assembly, and test each one. A
  clone that is never selected on the CI machine is untested code; force a path in tests by calling
  the specific versions or by running under an emulator that masks features (QEMU `-cpu`).
- Libraries such as Highway do the same dispatch in portable source form; see
  `.claude/skills/low-latency-hpc-engineering/references/simd-and-vectorization.md`.

## 5. Frame pointers

| Compiler | Default when optimising | Switches |
|---|---|---|
| GCC | `-fomit-frame-pointer` is part of `-O1` and above (the manual; Fedora since release 38 and Ubuntu since 24.04 LTS build their own packages with frame pointers kept, which is a distribution choice for its packages) | `-fno-omit-frame-pointer`; `-mno-omit-leaf-frame-pointer` also keeps it in leaf functions (the manual notes that `-fno-omit-frame-pointer` alone does not guarantee a frame pointer everywhere) |
| Clang | "on many targets, `-O1` and higher omit the frame pointer by default" | the same two switches |
| MSVC x64 | `/Oy` does not exist for x64: unwinding uses the tables in `.pdata`/`.xdata` | |

Keeping the frame pointer costs one general register on x86-64 (RBP) and two instructions per
non-leaf function. It buys cheap, reliable stack walking for `perf record --call-graph fp`, eBPF
profilers and sanitizers; the alternatives are DWARF unwinding (`--call-graph dwarf`, large samples,
done after the fact) and LBR (`--call-graph lbr`, short depth, Intel). For a service that is profiled
in production, keep frame pointers and measure the difference on the hot path rather than assuming
it: it is workload-dependent and no figure is given here.

## 6. Code for shared libraries: PIC, PLT, visibility, interposition

Summary; the mechanics (GOT, PLT, lazy binding) are in `references/binaries-and-linking.md`.

| Flag | Effect | Cost or caveat |
|---|---|---|
| `-fPIC` / `-fpic` | position-independent code for a shared library | global data and non-local calls go through the GOT and PLT |
| `-fPIE` / `-fpie` + `-pie` | position-independent executable (the default configuration of most distributions' compilers) | symbols defined in the executable are bound locally, so the cost is small on x86-64 |
| `-fno-plt` | calls to external functions load the address from the GOT and call through it, no PLT stub; lazy binding is given up (the manual: "with `-fno-plt` all external symbols are resolved at load time") | start-up does all the symbol lookups |
| `-fvisibility=hidden` (+ `-fvisibility-inlines-hidden`) | symbols are not exported unless marked `[[gnu::visibility("default")]]` | the API must be annotated; see `.claude/skills/cpp-build-tooling/references/warnings-hardening-sanitizers.md` for `GenerateExportHeader` |
| `-fno-semantic-interposition` (GCC) | the compiler may inline and analyse calls to exported functions of the same library, assuming an interposed definition would behave the same | `LD_PRELOAD` replacement of those functions is no longer seen by calls inside the library |
| `-Wl,-Bsymbolic-functions`, `-Wl,-Bsymbolic` | the linker binds references to the library's own global functions (or all symbols) inside the library | interposition is off for them; function-pointer equality across libraries can break with `-Bsymbolic` |
| `-static-pie` | a static executable that is still position-independent (ASLR without a dynamic loader); needs a C library built for it | |

Why this is a hot-path subject: in a `-fPIC` shared library built by GCC with default visibility,
every call from one exported function to another goes through the PLT and is **not inlined**, because
the ELF rules let another library replace the callee at load time. Hidden visibility,
`-fno-semantic-interposition` or a static link each remove that boundary. Clang does not block
inlining for this reason by default (its `-fsemantic-interposition` option turns the GCC behaviour
on). The performance-critical binary is best linked statically with LTO; where a shared library is
required, build it with hidden visibility.

## 7. Intel ICX in outline

- ICX (`icx`, `icpx`; `icx-cl` on Windows) is Intel's LLVM-based compiler; Intel discontinued the
  classic `icc`/`icpc` with the oneAPI 2024.0 release (Intel's release notes and removal notice).
  Compiler Explorer offers ICX 2026.0.
- It accepts Clang's options and adds Intel's: `-xHost` (like `-march=native`), `-x<code>` and
  `-ax<code>` (an automatic dispatch between a baseline and one or more wider code paths),
  `-ipo` (LTO), `-qopt-report` (optimisation reports), `-fp-model=`.
- **Its floating-point default is not Clang's.** Intel documents `-fp-model=fast` as the default;
  the table in section 3 shows the effect on a compensated sum (9.996e-13 against 1.000e-12 with
  `-fp-model=precise`). Compare ICX with GCC or Clang only with the floating-point model stated.
  Intel's option pages could not be fetched as text for this file (they are rendered by script).
  What was checked instead: ICX 2026.0 on Compiler Explorer accepted `-xHost`, `-axCORE-AVX2`,
  `-qopt-report=2`, `-ipo` and `-fp-model=precise`, and the measurement in section 3. Treat the
  descriptions as an outline and confirm each option with `icpx --help`.

## 8. See what a build used

| Question | Command (not executed here unless noted) |
|---|---|
| which optimisations does this level enable (GCC) | `g++ -O2 -Q --help=optimizers` |
| what does `native` resolve to | `g++ -march=native -Q --help=target \| grep -E -- '-march=\|-mtune='`; `clang++ -march=native -### -c x.cpp` (prints the `-target-cpu` and `-target-feature` list passed to the front end) |
| which flags built this object | compile with `-frecord-gcc-switches` (GCC; Clang spells it `-frecord-command-line` and accepts the GCC name): the command line is stored in the object, on ELF in a section named `.GCC.command.line`, readable with `readelf -p .GCC.command.line app` |
| which flags does CMake pass | `compile_commands.json`, or `cmake --build <dir> --verbose` |
| is this function vectorised with the instruction set I expect | `objdump -d --no-show-raw-insn app \| grep -c zmm` and the reports in `references/source-level-codegen.md` |
| MSVC | the build log for the command line; `/FAs` writes an assembly listing with the source lines |

## Sources

- GCC 16.2 manual: Optimize Options (levels, `-ffast-math` and its members, `-ffp-contract`,
  `-fno-semantic-interposition`, `-fomit-frame-pointer`), x86 Options (`-march`, `-mtune`, the
  `x86-64-v2/v3/v4` levels, `-mdaz-ftz`, `-momit-leaf-frame-pointer`, `-mprefer-vector-width`),
  AArch64 Options, Code Gen Options (`-fpic`, `-fno-plt`, `-fvisibility`, `-frecord-gcc-switches`),
  Link Options (`-static-pie`), Function Multiversioning, Common and x86 Attributes
  (`target_clones`, `target`, `ifunc`), Overall Options (`--help=`).
- Clang 23.1: Command Line Reference (`-O`, `-Ofast` deprecation, `-fomit-frame-pointer`,
  `-fsemantic-interposition`, `-fno-plt`), Users Manual (`-ffast-math`, `-ffp-contract`,
  `-ffp-model`, `crtfastmath.o`), Attribute Reference (`target_clones`).
- Microsoft Learn: `/O1`, `/O2`; `/Ox`; `/Ob`; `/Oy`; `/arch (x64)`; `/vlen`; `/favor`; `/fp`;
  `/Gw`; `/Gy`; `/OPT`.
- x86-64 psABI, "Micro-Architecture Levels" (gitlab.com/x86-psABIs/x86-64-ABI,
  `low-level-sys-info.tex`).
- ld.so(8), Linux man-pages: "glibc Hardware capabilities (from glibc 2.33)".
- Intel: "Intel C++ Compiler Classic Release Notes" and the removal notice on community.intel.com
  (discontinued in oneAPI 2024.0). musl: wiki.musl-libc.org "Functional differences from glibc" and
  the GCC patch "disable ifunc on *-musl by default" (2016). Frame pointers in distributions:
  fedoraproject.org/wiki/Changes/fno-omit-frame-pointer; ubuntu.com/blog "Ubuntu performance
  engineering with frame pointers by default".
- Compiler Explorer runs of the two programs above on GCC 16.2, Clang 23.1, MSVC 19.51 and ICX
  2026.0, 2026-11-26.
