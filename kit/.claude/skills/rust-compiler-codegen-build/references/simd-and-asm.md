# SIMD and inline assembly

How to get vector instructions out of rustc: by letting it vectorise a loop, by writing
`std::arch` intrinsics, or through a portable layer; how to see which of these happened; and
the essentials of `asm!`.

Checked on 2026-11-27 against the standard library documentation (`std::arch`, `f32`,
`std::simd` on nightly), the Reference ("Inline assembly", "The `target_feature` attribute"),
the rustc book and docs.rs for the crates named, for Rust 1.100.0. Every Rust block is a
complete program: built and run on the Rust Playground (stable 1.100.0, edition 2024; the
`std::simd` block on nightly 1.102.0 of 2026-11-25), rustfmt-stable and clean under Clippy.
Miri results are stated per example. Assembly statements are from rustc 1.100.0 on Compiler
Explorer, `-C opt-level=3 --edition=2024`, default target CPU unless one is named.

SIMD is the last step, not the first: a loop that waits on cache misses is limited by
memory, and widening its arithmetic changes nothing. Fix the layout first
(`.claude/skills/rust-memory-allocators/references/layout-and-zero-copy.md`).

## 1. Auto-vectorisation

LLVM vectorises a loop when it can prove that doing several iterations at once gives the
same result. The usual reasons it cannot:

| Obstacle | Why | Way out |
|---|---|---|
| Floating-point reduction (`sum`, dot product) | `(a + b) + c` and `a + (b + c)` differ in the last bits, so the order written in the source is part of the result | Several independent accumulators, or `algebraic_*` operations |
| A possible panic in the loop (bounds check, overflow check, `unwrap`) | A side exit after element `k` must leave exactly the effects of the first `k` iterations | Remove the check (`codegen-control.md`, section 3) |
| An early exit that depends on the data (`break` on a value, `position`, `any`) | The iteration count is unknown until the data is read | Process fixed-size blocks and decide per block |
| A call that is not inlined | The body is opaque | `#[inline]`, generics, LTO |
| A narrow baseline | The default CPU of `x86_64-unknown-linux-gnu` has only SSE2: 128-bit vectors, no `popcnt`, no gather | `-C target-cpu`, or `#[target_feature]` on the kernel |

Aliasing, the classic obstacle in C, is rarely one in safe Rust: a `&mut [T]` cannot overlap
any other live reference, and rustc tells LLVM so (`noalias`).

```rust
/// Integer addition is associative, so the compiler may add in any order: vectorized.
#[inline(never)]
#[must_use]
pub fn sum_u32(values: &[u32]) -> u32 {
    values.iter().fold(0, |acc, &v| acc.wrapping_add(v))
}

/// Floating-point addition is not associative. The source fixes the order
/// `((0 + v0) + v1) + ...`, and the compiler must keep it: one scalar addition per element,
/// each waiting for the one before.
#[inline(never)]
#[must_use]
pub fn sum_f32(values: &[f32]) -> f32 {
    values.iter().sum()
}

/// Eight independent running sums, written out. The order is still fixed, but it is now
/// an order a vector register can follow. The result differs from `sum_f32` in the last
/// bits because the additions are grouped differently.
#[inline(never)]
#[must_use]
pub fn sum_f32_lanes(values: &[f32]) -> f32 {
    let (blocks, rest) = values.as_chunks::<8>();
    let mut lanes = [0.0f32; 8];
    for block in blocks {
        for (lane, &v) in lanes.iter_mut().zip(block) {
            *lane += v;
        }
    }
    let mut total: f32 = lanes.iter().sum();
    for &v in rest {
        total += v;
    }
    total
}

/// `algebraic_add` (Rust 1.98) gives the compiler permission to regroup. The result is
/// some valid `f32`, not a specified one: do not use it where bit-exact results matter.
#[inline(never)]
#[must_use]
pub fn sum_f32_algebraic(values: &[f32]) -> f32 {
    values.iter().fold(0.0, |acc, &v| acc.algebraic_add(v))
}

fn main() {
    let ints: Vec<u32> = (1..=100).collect();
    assert_eq!(sum_u32(&ints), 5050);

    // Small integers are exact in `f32`, so every grouping gives the same sum here.
    let floats: Vec<f32> = (1..=100u8).map(f32::from).collect();
    assert_eq!(sum_f32(&floats).to_bits(), 5050.0f32.to_bits());
    assert_eq!(sum_f32_lanes(&floats).to_bits(), 5050.0f32.to_bits());
    assert_eq!(sum_f32_algebraic(&floats).to_bits(), 5050.0f32.to_bits());
    println!("ok");
}
```

What rustc 1.100.0 produced (x86-64):

- `sum_u32`: vectorised (`paddd` on `xmm` registers).
- `sum_f32`: **not** vectorised. The loop is unrolled into eight `addss xmm0, [mem]`
  instructions, each depending on the previous: a chain as long as the data, at the latency
  of one scalar add per element.
- `sum_f32_lanes` and `sum_f32_algebraic`: vectorised (`addps`).

Run on the Playground; no `unsafe`, so no Miri run was needed.

Choosing between the two fixes:

- **Explicit lanes keep the result deterministic**: the same input gives the same bits on
  every machine and compiler, only different from the sequential sum. Required where results
  are compared, replayed or audited.
- **`algebraic_add`, `algebraic_mul` and the others (stable since Rust 1.98)** let the
  compiler regroup, form reciprocals and ignore the sign of zero for those operations only.
  The documentation is explicit about the price: the precision of the result is
  unspecified, two evaluations of the same expression may differ, and "unsafe code must not
  rely on any property of the return value for soundness". There is no undefined behaviour,
  and no global fast-math flag: the permission is per operation.

### Seeing what happened

1. **Read the assembly.** Packed instructions (`addps`, `paddd`, `vpaddd`, `vfmadd231ps`)
   on `xmm`, `ymm` or `zmm` registers mean vectorised; scalar ones (`addss`, `addsd`) on
   `xmm` mean not. On AArch64 look for `v` registers with a lane suffix (`v0.4s`).
2. **Ask LLVM why.** The rustc book documents `-C remark=<passes>`; it needs debug
   information to name source lines:

   ```bash
   cargo rustc --release --lib -- -C remark=loop-vectorize -C debuginfo=1
   ```

   For the program above, rustc 1.100.0 printed (source positions shortened):

   ```text
   note: <source>:24:13 loop-vectorize (analysis): loop not vectorized: cannot prove it is
         safe to reorder floating-point operations
   note: .../core/src/slice/iter/macros.rs:279:24 loop-vectorize (success): vectorized loop
         (vectorization width: 4, interleaved count: 2)
   ```

   Remarks about loops inside iterator adaptors point into the standard library's source;
   match them to your function by order and by the surrounding messages.
3. **Do not guess from the source.** Whether a loop vectorises depends on inlining, on the
   target CPU and on the LLVM version.

## 2. `std::arch` intrinsics

`std::arch` exposes the vendor intrinsics (`_mm256_add_epi8`, `vaddq_u8`) one to one. They
are architecture-specific by design.

Rules, with their sources:

- **Every intrinsic is a `#[target_feature]` function.** Calling one is safe only inside a
  function that enables the feature (Reference). That holds even for SSE2 on x86-64 and NEON
  on AArch64, which every such target has: the compiler checks the attribute, not the
  baseline.
- **Since Rust 1.87, intrinsics without pointer arguments are safe functions** in such a
  context. The ones that take raw pointers (loads, stores, gathers) remain `unsafe`, and
  the proof they need is the ordinary one: the pointer is valid for that many bytes.
- **Rust semantics apply, not hardware semantics** (module documentation): reading or
  changing the floating-point control and status register is generally undefined behaviour;
  non-temporal stores have stricter requirements than in assembly; NaN payloads follow
  Rust's rules.
- AVX-512 intrinsics and the `avx512*` target features are stable since Rust 1.89.

```rust
//! Counts the bytes equal to `needle`: a scalar version, SSE2 and AVX2 versions for
//! x86-64, a NEON version for AArch64, and a dispatcher that picks one at first use.

use std::sync::OnceLock;

type CountFn = fn(&[u8], u8) -> usize;

/// The reference implementation. Every other version must agree with it.
#[must_use]
pub fn count_scalar(haystack: &[u8], needle: u8) -> usize {
    haystack.iter().filter(|&&byte| byte == needle).count()
}

#[cfg(target_arch = "x86_64")]
mod x86 {
    use std::arch::x86_64::{
        __m128i, __m256i, _mm_cmpeq_epi8, _mm_loadu_si128, _mm_movemask_epi8, _mm_set1_epi8,
        _mm256_cmpeq_epi8, _mm256_loadu_si256, _mm256_movemask_epi8, _mm256_set1_epi8,
    };

    /// Inside a function that enables the feature, the intrinsics without pointer
    /// arguments are safe to call (Rust 1.87). The attribute is needed even for SSE2,
    /// which every x86-64 target has: the rule looks at the attribute, not at the target.
    #[target_feature(enable = "sse2")]
    fn count_sse2_impl(haystack: &[u8], needle: u8) -> usize {
        let (blocks, rest) = haystack.as_chunks::<16>();
        let pattern = _mm_set1_epi8(needle.cast_signed());
        let mut count = 0usize;
        for block in blocks {
            // SAFETY: `block` is a `&[u8; 16]`: 16 readable bytes. `loadu` has no alignment
            // requirement.
            let chunk = unsafe { _mm_loadu_si128(block.as_ptr().cast::<__m128i>()) };
            // One bit per byte: set where the byte equals the needle.
            let mask = _mm_movemask_epi8(_mm_cmpeq_epi8(chunk, pattern));
            count += mask.count_ones() as usize;
        }
        count + super::count_scalar(rest, needle)
    }

    // The build fails here if SSE2 is ever not in the target baseline.
    const _: () = assert!(cfg!(target_feature = "sse2"));

    /// The safe entry point for the baseline version.
    #[must_use]
    pub fn count_sse2(haystack: &[u8], needle: u8) -> usize {
        // SAFETY: the constant assertion above proves that SSE2 is enabled for the whole
        // program, so every CPU this binary may run on supports it.
        unsafe { count_sse2_impl(haystack, needle) }
    }

    /// Compiled with AVX2 and POPCNT enabled for this function only. Safe to declare
    /// (Rust 1.86), but calling it from code without those features needs `unsafe`.
    /// POPCNT is listed because AVX2 does not imply it: without it, `count_ones` below
    /// compiles to about fifteen instructions of shifts and masks, not to one `popcnt`.
    #[target_feature(enable = "avx2,popcnt")]
    #[must_use]
    pub fn count_avx2(haystack: &[u8], needle: u8) -> usize {
        let (blocks, rest) = haystack.as_chunks::<32>();
        let pattern = _mm256_set1_epi8(needle.cast_signed());
        let mut count = 0usize;
        for block in blocks {
            // SAFETY: `block` is a `&[u8; 32]`: 32 readable bytes, no alignment requirement.
            let chunk = unsafe { _mm256_loadu_si256(block.as_ptr().cast::<__m256i>()) };
            let mask = _mm256_movemask_epi8(_mm256_cmpeq_epi8(chunk, pattern));
            count += mask.count_ones() as usize;
        }
        count + super::count_scalar(rest, needle)
    }

    /// The plain signature, so that it can be stored as a `fn` pointer. Private: only
    /// `select` below hands it out.
    fn count_avx2_entry(haystack: &[u8], needle: u8) -> usize {
        // SAFETY: `select` returns this function only after detecting AVX2 and POPCNT on
        // the running CPU, and nothing else in the program can name it.
        unsafe { count_avx2(haystack, needle) }
    }

    /// Detection runs here, once; the per-call path has no feature test.
    #[must_use]
    pub fn select() -> super::CountFn {
        if std::arch::is_x86_feature_detected!("avx2")
            && std::arch::is_x86_feature_detected!("popcnt")
        {
            count_avx2_entry
        } else {
            count_sse2
        }
    }
}

#[cfg(target_arch = "aarch64")]
mod arm {
    use std::arch::aarch64::{vaddlvq_u8, vceqq_u8, vdupq_n_u8, vld1q_u8, vshrq_n_u8};

    #[target_feature(enable = "neon")]
    fn count_neon_impl(haystack: &[u8], needle: u8) -> usize {
        let (blocks, rest) = haystack.as_chunks::<16>();
        let pattern = vdupq_n_u8(needle);
        let mut count = 0usize;
        for block in blocks {
            // SAFETY: `block` is a `&[u8; 16]`: 16 readable bytes.
            let chunk = unsafe { vld1q_u8(block.as_ptr()) };
            // 0xFF where equal; shifted down to 1; summed across the 16 lanes.
            let ones = vshrq_n_u8::<7>(vceqq_u8(chunk, pattern));
            count += usize::from(vaddlvq_u8(ones));
        }
        count + super::count_scalar(rest, needle)
    }

    // NEON is in the baseline of the AArch64 Linux, macOS and Windows targets; the build
    // fails here on a target where it is not.
    const _: () = assert!(cfg!(target_feature = "neon"));

    #[must_use]
    pub fn count_neon(haystack: &[u8], needle: u8) -> usize {
        // SAFETY: the constant assertion above proves that NEON is enabled for the whole
        // program.
        unsafe { count_neon_impl(haystack, needle) }
    }
}

fn select() -> CountFn {
    #[cfg(target_arch = "x86_64")]
    {
        x86::select()
    }
    #[cfg(target_arch = "aarch64")]
    {
        arm::count_neon
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        count_scalar
    }
}

/// Counts the bytes equal to `needle` with the widest implementation this CPU supports.
#[must_use]
pub fn count(haystack: &[u8], needle: u8) -> usize {
    static SELECTED: OnceLock<CountFn> = OnceLock::new();
    SELECTED.get_or_init(select)(haystack, needle)
}

fn main() {
    // Lengths around the block sizes, and offsets that make the data unaligned.
    let data: Vec<u8> = (0..200u32).map(|i| (i % 7) as u8).collect();
    for start in 0..4 {
        for len in [0, 1, 15, 16, 17, 31, 32, 33, 64, 100, 196] {
            let window = &data[start..start + len];
            let expected = count_scalar(window, 3);
            assert_eq!(count(window, 3), expected);
            #[cfg(target_arch = "x86_64")]
            assert_eq!(x86::count_sse2(window, 3), expected);
        }
    }
    println!("ok: {} matches in {} bytes", count(&data, 3), data.len());
}
```

How it was checked:

- Built and run on the Playground (x86-64). The Playground's CPU reports AVX2, so the run
  exercised `count_avx2`; the SSE2 version is called directly by the test loop.
- **Under Miri** the program is clean, but `is_x86_feature_detected!("avx2")` is `false`
  there, so Miri exercised the SSE2 path only. Miri's README: target features are enabled
  with `-C target-feature` in `RUSTFLAGS`, which also tells Miri to treat its virtual CPU as
  having them; the Playground offers no way to pass that. Run
  `RUSTFLAGS="-Ctarget-feature=+avx2,+popcnt" cargo +nightly miri test` locally to cover the
  AVX2 function. Check `rustup toolchain list` first and run it with `RUSTUP_AUTO_INSTALL=0`:
  since rustup 1.28.1 a `cargo +nightly` command otherwise installs a missing toolchain, and
  installing the nightly toolchain and its `miri` component is the user's step.
- The AArch64 module was compiled for `aarch64-unknown-linux-gnu` on Compiler Explorer (the
  listing contains `cmeq` on `v` registers). It was not executed.

What the assembly shows (x86-64):

- `count_avx2`'s loop is `vpcmpeqb ymm` / `vpmovmskb` / `popcnt`, unrolled four times.
- **With `#[target_feature(enable = "avx2")]` alone, the same source compiled `count_ones`
  to fifteen instructions of shifts, masks and a multiply per block.** AVX2 does not imply
  POPCNT. `count_sse2` shows that software version, because the x86-64 baseline has no
  `popcnt` either. List every feature the kernel relies on, and detect every one of them.
- `count` is a load of the `OnceLock` state, a test, and `jmp qword ptr [SELECTED]`: one
  indirect jump per call. Asserting the feature inside the entry function instead is not
  free: tried here, the assertion compiled to a load and two bit tests of the standard
  library's detection cache on every call. Detection belongs in `select`, once.

The structure to copy:

1. A scalar reference implementation, kept forever. Every vector version is tested against
   it, on lengths around the block size and on unaligned starts.
2. One function per feature set, `#[target_feature]`, containing the whole loop.
3. A private safe entry function per feature set, whose `// SAFETY:` comment names where
   detection happened.
4. One selection function; the result cached in a `OnceLock<fn(...)>` or resolved at start.
5. A tail handled by the scalar version.

The cost: one implementation per instruction set to write, test and keep equal, `unsafe` at
the loads, and tests that can only run on hardware that has the feature. CI machines without
AVX-512 never execute the AVX-512 path.

## 3. Portable layers

| Layer | State (2026-11-27) | Selection of instructions | Fits |
|---|---|---|---|
| `std::simd` (`core::simd`) | **Unstable**: needs nightly and `#![feature(portable_simd)]` in 1.100 | Compile time: the target features of the build, or of the enclosing `#[target_feature]` function | Code that can require nightly |
| `wide` 1.7.1 | Stable Rust (its minimum is 1.89) | Compile time, through `safe_arch`, which "works purely via `#[cfg()]` and compile time CPU feature declaration"; falls back to arrays the compiler may vectorise | Fixed-width types (`f32x8`, `i32x4`) with operators, where the build sets the target CPU |
| `pulp` 0.22.3 | Stable Rust | **Run time**: `Arch::new()` detects once, `arch.dispatch(...)` runs a closure or a `WithSimd` implementation compiled for the detected level | One source for several levels in a portable binary |
| `macerator` 0.6.0 | Stable Rust (minimum 1.94) for x86-64 v2, v3, v4 and AArch64 NEON; its LoongArch backends need nightly | Run time; type-generic operations. Its documentation says it began as a wrapper around `pulp` and now has its own backend | Generic numeric kernels |
| `multiversion` 0.9.2 | Stable Rust | Run time, by cloning a plain function per target | Loops the auto-vectoriser already handles (`codegen-control.md`, section 5) |

`wide`, compiled and run on the Playground (wide 1.7.1):

```rust
// Cargo.toml: wide = "1"
use wide::f32x8;

/// Sum of squares with an explicit eight-lane accumulator. `wide` picks the instructions
/// at compile time from the target features the crate is built with; there is no runtime
/// detection.
#[must_use]
pub fn sum_of_squares(values: &[f32]) -> f32 {
    let (blocks, rest) = values.as_chunks::<8>();
    let mut acc = f32x8::splat(0.0);
    for block in blocks {
        let v = f32x8::new(*block);
        acc += v * v;
    }
    let mut total = acc.reduce_add();
    for &v in rest {
        total += v * v;
    }
    total
}

fn main() {
    let values: Vec<f32> = (1..=20u8).map(f32::from).collect();
    // 1^2 + ... + 20^2 = 2870, exact in f32 for every grouping.
    assert_eq!(sum_of_squares(&values).to_bits(), 2870.0f32.to_bits());
    println!("ok");
}
```

`std::simd`, compiled and run on the Playground's **nightly** (also clean under Clippy and
Miri there):

```rust
// Nightly only: `portable_simd` is an unstable library feature in Rust 1.100.
#![feature(portable_simd)]
use std::simd::prelude::*;

/// Counts the bytes equal to `needle`, 32 at a time, with no architecture-specific code.
#[must_use]
pub fn count(haystack: &[u8], needle: u8) -> usize {
    let (blocks, rest) = haystack.as_chunks::<32>();
    let pattern = u8x32::splat(needle);
    let mut total = 0usize;
    for block in blocks {
        let equal = u8x32::from_array(*block).simd_eq(pattern);
        total += equal.to_bitmask().count_ones() as usize;
    }
    total + rest.iter().filter(|&&byte| byte == needle).count()
}

fn main() {
    let data: Vec<u8> = (0..200u32).map(|i| (i % 7) as u8).collect();
    let expected = data.iter().filter(|&&byte| byte == 3).count();
    assert_eq!(count(&data, 3), expected);
    println!("ok: {expected}");
}
```

`pulp` and `macerator` are not on the Playground: no example of them was compiled, and none
is given. Their entry points are named above from their documentation on docs.rs.

How to choose:

- The loop vectorises by itself once the checks are gone: write plain Rust, and use
  `-C target-cpu` or `multiversion` to widen it.
- It needs explicit vectors but one fixed target: `wide`, or `std::arch` directly.
- It needs explicit vectors and run-time dispatch on stable: `pulp`, or hand-written
  `std::arch` as in section 2.
- A dependency in a hot kernel is a decision about maintenance: check its release history
  and its `unsafe` before adopting it.

## 4. `asm!`

Inline assembly is stable (`core::arch::asm!`, `global_asm!`, and `naked_asm!` in naked
functions since Rust 1.88) on x86 and x86-64, ARM, AArch64 and Arm64EC, RISC-V, LoongArch,
s390x, and PowerPC and PowerPC64 (Reference, Rust 1.100).

```rust
use std::arch::asm;

/// The full 128-bit product of two `u64` values as (low, high).
#[cfg(target_arch = "x86_64")]
#[inline(never)]
#[must_use]
pub fn widening_mul_asm(a: u64, b: u64) -> (u64, u64) {
    let low: u64;
    let high: u64;
    // SAFETY: `mul` reads RAX and its operand, and writes RDX:RAX and the status flags.
    // Both registers are declared as outputs, the flags are not declared preserved, and
    // the instruction touches neither memory nor the stack, as the options state.
    unsafe {
        asm!(
            "mul {multiplier}",
            multiplier = in(reg) b,
            inout("rax") a => low,
            out("rdx") high,
            options(pure, nomem, nostack),
        );
    }
    (low, high)
}

/// The same result in plain Rust. Read the assembly before writing `asm!`.
#[inline(never)]
#[must_use]
pub fn widening_mul(a: u64, b: u64) -> (u64, u64) {
    let wide = u128::from(a) * u128::from(b);
    // Truncation is the point: the low and the high half of the product.
    (wide as u64, (wide >> 64) as u64)
}

/// A raw cycle or tick counter: the time-stamp counter on x86-64, the virtual counter on
/// AArch64. The unit differs by architecture and machine; calibrate it before use.
#[inline]
#[must_use]
pub fn raw_ticks() -> u64 {
    #[cfg(target_arch = "x86_64")]
    {
        let low: u32;
        let high: u32;
        // SAFETY: `rdtsc` writes EDX:EAX and nothing else: no memory, no stack, no flags.
        unsafe {
            asm!(
                "rdtsc",
                out("eax") low,
                out("edx") high,
                options(nomem, nostack, preserves_flags),
            );
        }
        (u64::from(high) << 32) | u64::from(low)
    }
    #[cfg(target_arch = "aarch64")]
    {
        let ticks: u64;
        // SAFETY: reading CNTVCT_EL0 has no side effect; Linux allows it from user space.
        unsafe {
            asm!(
                "mrs {ticks}, cntvct_el0",
                ticks = out(reg) ticks,
                options(nomem, nostack, preserves_flags),
            );
        }
        ticks
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        0
    }
}

fn main() {
    let (a, b) = (0xFFFF_FFFF_FFFF_FFFF_u64, 0x1_0000_0001_u64);
    #[cfg(target_arch = "x86_64")]
    assert_eq!(widening_mul_asm(a, b), widening_mul(a, b));
    assert_eq!(widening_mul(a, b), (0xFFFF_FFFE_FFFF_FFFF, 0x1_0000_0000));

    let first = raw_ticks();
    let second = raw_ticks();
    println!("ok: {} ticks between two reads", second.wrapping_sub(first));
}
```

Built and run on the Playground. Miri stops at the first block with "unsupported operation:
inline assembly is not supported", so there is no Miri result for this program. The AArch64
branch was compiled for `aarch64-unknown-linux-gnu` on Compiler Explorer
(`mrs x8, CNTVCT_EL0`) and not executed.

**The first lesson is in the listing**: `widening_mul_asm` compiled to `mov rax, rdi` /
`mul rsi` / `ret`, and the plain-Rust `widening_mul` to `mov rax, rsi` / `mul rdi` / `ret`.
The compiler already emits the instruction. `asm!` is for what Rust cannot express: a
system register, an instruction without an intrinsic, a calling convention of your own. For
the time-stamp counter on x86-64 there is an intrinsic (`core::arch::x86_64::_rdtsc`); the
example uses `asm!` to show the operand forms.

The essentials (Reference, "Inline assembly"):

- **Syntax.** On x86 the template is Intel syntax unless `options(att_syntax)` is given.
  Operands are `{name}` or `{}` placeholders, or explicit registers.
- **Operands.** `in(reg) x`, `out(reg) y`, `inout(reg) x => y`, `lateout` and `inlateout`
  (may share a register with an input, so the output must be written only after all inputs
  are read), `const`, `sym`, and explicit registers such as `in("rax")`. `out(reg) _`
  declares a clobber.
- **Everything not declared as an output must be unchanged on exit.** Forgetting a clobber
  is undefined behaviour that shows up only when the optimiser happens to keep a value in
  that register. `clobber_abi("C")` declares all registers a C call may change.
- **Options are promises, and breaking one is undefined behaviour**: `nomem` (no memory
  access), `readonly` (reads only), `pure` (no side effects, same output for the same
  inputs; only together with `nomem` or `readonly`), `nostack` (nothing is pushed and the
  red zone is not written), `preserves_flags`, `noreturn`.
- **Registers that cannot be operands**: the stack pointer, the frame pointer, and the
  register LLVM uses as base pointer, which is `rbx` on x86-64 and `x19` on AArch64. An
  instruction that writes `rbx` (`cpuid`) needs the value saved and restored inside the
  template; use `core::arch::x86_64::__cpuid` instead.
- **The compiler treats the block as opaque** and may duplicate it (when the function is
  inlined) or never run it. Unwinding out of it is undefined behaviour. On x86 the direction
  flag must be clear on exit.
- A naked function (`#[unsafe(naked)]`) has no prologue or epilogue; its body is exactly one
  `naked_asm!`.

What it costs: the block is not portable, not checked by the borrow checker or by Miri,
invisible to the optimiser (nothing inside is folded, vectorised or reordered), and each
block is one more place where a compiler upgrade cannot help. Keep each one behind a safe
function with a plain-Rust fallback, and test the two against each other.

## 5. On a hot path

- **Measure the kernel with realistic sizes and alignments.** A vector kernel that wins on
  64 KB buffers can lose on 40-byte messages, where the set-up and the tail dominate.
- **Wider is a hypothesis.** Check the latency histogram of the whole path, on the
  production CPU model, not only the micro-benchmark of the kernel.
- **Count instructions and misses, not just time**: `perf stat -e
  instructions,cycles,branches,branch-misses` for the benchmark before and after says
  whether the change did what it claims (`measuring-and-review.md`).
- **Keep the scalar path honest**: it is the oracle for tests and the path that runs on a
  machine without the feature.

## Sources

- Standard library documentation (1.100.0): `std::arch` module, `is_x86_feature_detected!`,
  `f32` ("Algebraic operators", `algebraic_add`), `std::hint`; nightly `std::simd`.
- Rust Reference: "Inline assembly" (stable targets, operands, options, rules, registers),
  "Code generation attributes" (`target_feature`, `naked`).
- rustc book: "Codegen options" (`remark`, `target-cpu`, `target-feature`).
- Rust release notes: 1.59, 1.60, 1.86, 1.87, 1.88, 1.89, 1.98.
- Miri README ("Controlling target features").
- docs.rs: wide 1.7.1, safe_arch 1.2.0, pulp 0.22.3, macerator 0.6.0, multiversion 0.9.2;
  `rust-lang/portable-simd` README; crates.io for versions and minimum Rust versions.
- Compiler Explorer (rustc 1.100.0, x86-64 and AArch64) and the Rust Playground for the
  listings and runs; recorded in the kit's review log.
