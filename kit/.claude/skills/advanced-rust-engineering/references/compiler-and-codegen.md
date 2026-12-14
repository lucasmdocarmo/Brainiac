# Domain 7 — Compiler, MIR, and Codegen

Read this when the question is "why is this not optimized," "what does this compile
to," "why is my build slow," or anything about `#[inline]`, LTO, PGO, or macros.

## The pipeline

```
source ──parse──> AST ──expand──> AST' ──lower──> HIR ──type check──> THIR
                                                                        |
                                                                      lower
                                                                        v
        object ◄──LLVM opt+isel──  LLVM IR ◄──monomorphize+codegen── MIR ──borrowck
                                                                     (MIR opts,
                                                                      const eval)
```

What happens where decides what you can influence:

- **HIR/type check** — trait resolution, inference. Slow builds here mean deep generic
  nesting or heavy trait solving.
- **MIR** — borrow checking, const evaluation, and a set of MIR-level optimizations
  (inlining of small functions, constant propagation, dead-code removal). MIR is also
  what Miri interprets.
- **Monomorphization** — one LLVM function per generic instantiation. This is the
  compile-time and binary-size multiplier.
- **LLVM** — the heavy optimization: inlining, vectorization, instruction selection.
  Almost every "why didn't it optimize" question resolves to an LLVM inlining or
  aliasing decision.

## Reading what was generated

```bash
cargo asm --lib 'mycrate::hot_path'             # cargo-show-asm: assembly of one function (release profile by default)
cargo llvm-lines --release | head -30           # cargo-llvm-lines: which generic instantiations dominate codegen
cargo bloat --release --crates                  # cargo-bloat: binary size by crate
RUSTFLAGS="--emit=llvm-ir" cargo build --release  # raw IR in target/.../deps/*.ll
```

The first three are Cargo subcommands from separate crates (`cargo-show-asm`,
`cargo-llvm-lines`, `cargo-bloat`); installing them is the user's step. Compiler
Explorer (godbolt.org) answers the same question for a self-contained snippet. In a
library, mark the function under study `#[inline(never)]`: since Rust 1.75 a small
non-generic function may be treated as inlinable across crates and then has no
symbol of its own to look at.

The workflow when a claim is in doubt: write the two variants, compile both with
`--release`, diff the assembly. This resolves "is this zero-cost" definitively and in
under a minute — do it rather than asserting.

## `#[inline]` semantics

- No attribute: inlinable **within** the crate; across crates if the function is
  generic, if LTO is on, or — since Rust 1.75 — if the compiler judges it small
  enough to inline across crates on its own.
- `#[inline]`: makes the body available to downstream crates so they may inline
  it. A hint, not a command: the Reference says the compiler may ignore every form
  of the attribute.
- `#[inline(always)]`: stronger hint. Overuse hurts by growing code size and
  lengthening compiles.
- `#[inline(never)]`: keeps a symbol visible for profiling, or keeps a cold path out of
  the hot function's I-cache footprint. Useful on error paths.

The most valuable use is the pair: `#[inline]` on the tiny hot accessor,
`#[inline(never)]` + `#[cold]` on the error/slow path so the hot path's straight-line
code stays dense.

## Hints: `#[cold]` and `std::hint`

What is stable in Rust 1.100, and what each one promises (std documentation of the
`hint` module; the Reference for the attribute). All of them are hints: none
guarantees a particular effect on the generated code. The documentation of
`cold_path`, `select_unpredictable` and `assert_unchecked` adds that the hint can make
the code slower, and advises keeping it only with a benchmark that shows the gain.

| Item | Stable | Meaning |
| --- | --- | --- |
| `#[cold]` on a function | Yes | The function is unlikely to be called |
| `hint::cold_path()` | Rust 1.95 | The path that reaches this call is unlikely to be taken |
| `hint::likely(b)`, `hint::unlikely(b)` | **No**: nightly only in 1.100 (feature `likely_unlikely`) | Use `cold_path` in the rare arm instead; its documentation shows how to build both helpers from it |
| `hint::select_unpredictable(c, a, b)` | Rust 1.88 | The condition is hard to predict: the optimizer may pick a conditional move over a branch |
| `hint::assert_unchecked(c)` | Rust 1.81, `unsafe` | `c` holds. Undefined behavior if it does not: it turns a correctness condition into a soundness condition |
| `hint::unreachable_unchecked()` | Rust 1.27, `unsafe` | This point is never reached. Undefined behavior if it is |
| `hint::black_box(x)` | Rust 1.66 | Treat `x` as used and unknown. For benchmarks; best effort only |
| `hint::spin_loop()` | Rust 1.49 | This is a busy-wait loop (`low-latency-and-tail.md`) |
| `hint::prefetch_read` and the other `prefetch_*` functions | **No**: nightly only in 1.100 | On stable x86-64 use `core::arch::x86_64::_mm_prefetch` |

```rust
use std::hint;

#[derive(Debug, PartialEq, Eq)]
pub struct TooShort {
    pub wanted: usize,
    pub have: usize,
}

// Out of line and cold: building the error stays out of the caller's straight-line code.
#[cold]
#[inline(never)]
fn too_short(wanted: usize, have: usize) -> TooShort {
    TooShort { wanted, have }
}

/// Sums the first `n` values.
///
/// # Errors
///
/// Returns [`TooShort`] when `values` has fewer than `n` elements.
pub fn sum_prefix(values: &[u64], n: usize) -> Result<u64, TooShort> {
    let Some(prefix) = values.get(..n) else {
        return Err(too_short(n, values.len()));
    };
    Ok(prefix.iter().sum())
}

/// Returns the first value that is not zero.
pub fn first_set(values: &[u64]) -> Option<u64> {
    for &value in values {
        if value != 0 {
            // The caller's data is zero almost everywhere, so this arm is the rare one
            // (Rust 1.95). A hint only: keep it if the benchmark improves.
            hint::cold_path();
            return Some(value);
        }
    }
    None
}

/// Reads `table[index]` without a bounds check.
///
/// # Safety
///
/// `index` must be less than `table.len()`.
pub unsafe fn lookup_unchecked(table: &[u32], index: usize) -> u32 {
    // SAFETY: the caller guarantees `index < table.len()`.
    unsafe { hint::assert_unchecked(index < table.len()) };
    table[index]
}

pub fn lookup_checked(table: &[u32], index: usize) -> u32 {
    table[index]
}

/// Picks one of two values without asking the branch predictor (Rust 1.88).
pub fn clamp_low(value: u32, floor: u32) -> u32 {
    hint::select_unpredictable(value < floor, floor, value)
}
```

What rustc 1.100 makes of it for x86-64 at `opt-level=3` (read on Compiler Explorer,
with `#[inline(never)]` added to the two `lookup` functions: without it they are small
enough to be inlinable across crates and the library emits no code for them):
`lookup_unchecked` is one load with no compare; `lookup_checked`, the same function
without the hint, compares the index with the length and branches to
`panic_bounds_check`; `clamp_low` is a `cmp` and a `cmova` with no branch (and a `csel`
on `aarch64-unknown-linux-gnu`). The example was built, linted with Clippy, checked with
rustfmt and run under Miri (Stacked and Tree Borrows) on Rust 1.100.1. `lookup_unchecked` is there to
show the mechanism: in real code, reslice or assert once outside the loop (next
section) before reaching for an `unsafe` hint, as foundation 1 of
`.claude/brainiac/rust.md` requires.

## Release profile for a hot-path binary

The keys that matter, as the Cargo book documents them (`[profile]` is read from the
workspace root manifest only):

```toml
[profile.release]
opt-level = 3          # the release default; "s" and "z" optimize for size
lto = "fat"            # whole-program LTO; "thin" builds faster; false (the default) is ThinLTO across one crate's codegen units only, and none with codegen-units = 1
codegen-units = 1      # release default is 16: more units compile in parallel but "may produce slower code"
panic = "abort"        # changes behavior: no unwinding, catch_unwind catches nothing (see "Panics and codegen")
debug = "line-tables-only"   # keeps file and line for profilers and backtraces (Cargo 1.71 or later)
```

```toml
# .cargo/config.toml — the CPU the binary may assume
[build]
rustflags = ["-C", "target-cpu=native"]
```

`native` ties the binary to the build machine. For a fleet, name a level (for example
`x86-64-v3`) under `[target.<triple>]` instead; the reasons are
in `.claude/skills/rust-compiler-codegen-build/references/profiles-and-flags.md`.

| Setting | Documented effect | Cost |
| --- | --- | --- |
| `opt-level = 3` | All optimizations; already the release default | None to change; lower levels and `"s"`/`"z"` trade speed for size |
| `codegen-units = 1` | One unit per crate, so the optimizer sees the whole crate | No parallel code generation: longer builds |
| `lto = "thin"` or `"fat"` | Optimizes across crate boundaries: inlining into and out of dependencies | Longer links; `"fat"` the longest |
| `panic = "abort"` | No landing pads; the process ends at the first panic | Destructors do not run on panic; no `catch_unwind`; tokio can no longer turn a panicking task into a `JoinError` |
| `-C target-cpu=native` | Uses every instruction-set extension of the build host | The binary can fault with an illegal instruction on an older CPU: build on, or for, the oldest CPU in the fleet |

The Rust Performance Book ("Build Configuration") says LTO "can improve runtime speed
by 10-20% or more" and PGO "by 10% or more". It names no hardware and no workload, so
read those figures as the reason to try a setting, not as what to expect. Measure
each setting on its own: the benchmark suite and, for a service, the latency
histogram under production-like load, before and after. A profile change in an
existing repository is its own proposal with those numbers
(`.claude/rules/rust/performance.md`), because it changes build times for everyone and,
with `panic`, behavior.

Why these are grouped: all of them widen what the optimizer can see or assume. Lost
inlining across a crate boundary is the usual reason a small accessor in a dependency
shows up in a profile; `codegen-units = 1` and LTO are the settings that address it,
and `#[inline]` on the accessor is the targeted alternative.

## PGO and BOLT

Profile-guided optimization gives the compiler real branch frequencies: better block
layout, better inlining decisions, cold code moved out of line. The steps as the rustc
book gives them:

```bash
# 1. build instrumented; --target keeps the flags away from build scripts and proc macros
RUSTFLAGS="-Cprofile-generate=/tmp/pgo-data" \
    cargo build --release --target=x86_64-unknown-linux-gnu
# 2. run a representative workload (this step decides the quality of the result)
./target/x86_64-unknown-linux-gnu/release/app --replay production-trace.bin
# 3. merge the raw profiles
llvm-profdata merge -o /tmp/pgo-data/merged.profdata /tmp/pgo-data
# 4. rebuild with the profile (an absolute path: Cargo runs rustc from several directories)
RUSTFLAGS="-Cprofile-use=/tmp/pgo-data/merged.profdata" \
    cargo build --release --target=x86_64-unknown-linux-gnu
```

`llvm-profdata` must match rustc's LLVM; the rustup component `llvm-tools` (the rustc
book still uses its older name, `llvm-tools-preview`) provides one, outside `PATH` (see
the rustc book's PGO chapter). The rustc book also
says to delete profile data left from an earlier run first. `app` and its `--replay`
option stand for the program and its workload.

`cargo-pgo` (0.3) wraps the same steps: `cargo pgo info` checks the environment,
`cargo pgo build` makes the instrumented binary, and after the workload has run
`cargo pgo optimize` builds with the collected profiles. It can also drive BOLT
(`cargo pgo bolt build`, `cargo pgo bolt optimize`), which its README calls
experimental. Rust 1.100 also stabilized `-Cprofile-sample-use`, which takes a profile
from a sampling profiler instead of an instrumented run.

BOLT (an LLVM post-link optimizer that rearranges code layout from a sampled profile
such as Linux `perf` data) can be applied on top of PGO. The size of the gain from
either depends on the program and has to be measured. The prerequisite for both is a
**representative** profile: the cargo-pgo README warns that a binary run on a
substantially different workload may not benefit, or may get slower. All of these
commands install tools or write outside the repository, so they are the user's to run.

## Bounds-check elimination

LLVM removes a bounds check when it can prove the index is in range. Help it:

```rust
// Indexing with a bound the compiler cannot relate to the slice lengths: every access
// is checked, and the writes to `out` must happen before a later panic, so the checks
// stay in the loop (here: in the scalar tail loop that follows a vectorized prefix).
pub fn add_indexed(out: &mut [u64], a: &[u64], b: &[u64], n: usize) {
    for i in 0..n {
        out[i] = a[i] + b[i];
    }
}

// One assertion that covers every index: three compares and one panic path before the
// loop, none inside it.
pub fn add_asserted(out: &mut [u64], a: &[u64], b: &[u64], n: usize) {
    assert!(n <= out.len() && n <= a.len() && n <= b.len());
    for i in 0..n {
        out[i] = a[i] + b[i];
    }
}

// Reslice first: three checks before the loop, none inside it.
pub fn add_resliced(out: &mut [u64], a: &[u64], b: &[u64], n: usize) {
    // Panics here, before any write, if a slice is shorter than `n`.
    let (out, a, b) = (&mut out[..n], &a[..n], &b[..n]);
    for i in 0..n {
        out[i] = a[i] + b[i];
    }
}

// Iterators carry the proof: no index, no check, no panic path at all. The meaning
// differs: the loop stops at the shortest slice instead of panicking.
pub fn add_zipped(out: &mut [u64], a: &[u64], b: &[u64]) {
    for ((o, &x), &y) in out.iter_mut().zip(a).zip(b) {
        *o = x + y;
    }
}
```

The comments describe the assembly rustc 1.100 produces for x86-64 at `opt-level=3`.
Do not generalize from them: for a loop with no side effects, such as
`for i in 0..n { sum += v[i]; }`, the same compiler already hoists the check out of
the loop and vectorizes it. Prefer the iterator form by default
(`.claude/rules/rust/coding-style.md`), and read the assembly before restructuring a loop
for speed.

The three fixes are the safe ones the Rust Performance Book lists ("Bounds Checks"):
iterate, reslice before the loop, or assert on the range of the index. Its last resort
is the `unsafe` `get_unchecked`.

`get_unchecked` exists but is rarely the answer — reslicing usually removes the
checks with no unsafe. Verify with `cargo asm` before reaching for it: if the check
is already gone, the unsafe buys nothing and costs a soundness obligation.

## Aliasing and `noalias`

The aliasing rules say that nothing else reads or writes the memory behind a live
`&mut T` (Rust Reference, "Behavior considered undefined"), and rustc passes that to
LLVM as `noalias` on reference parameters (on by default for `&mut` since Rust 1.54).
A C compiler has this information only where the code says `restrict`. So the
optimizer may assume two `&mut` slices do not overlap and can reorder and vectorize
accordingly. Raw pointers carry no such promise: converting a `&mut [T]` path to
`*mut T` for "performance" can remove optimizations instead of adding them.

## Const evaluation

`const fn` runs at compile time when the result is needed in a const context. Lookup
tables, bit masks, and protocol constants computed at compile time cost zero at
runtime and cannot drift from their definition.

```rust
/// The CRC-32 lookup table (reflected polynomial 0xEDB8_8320).
const fn crc_table() -> [u32; 256] {
    let mut t = [0u32; 256];
    // `while`, not `for`: a `for` loop calls `Iterator::next`, which is not `const`, so
    // Rust 1.100 rejects it in a `const fn` (E0015).
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 == 1 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
            k += 1;
        }
        t[i] = c;
        i += 1;
    }
    t
}

// Evaluated by the compiler: the table is data in the binary, so there is no start-up
// work and no lazy-initialization check on each use.
pub static TABLE: [u32; 256] = crc_table();
```

## Procedural macros and compile time

A proc-macro crate is compiled first, for the host, and then run by the compiler; its
output is parsed and type-checked like hand-written code. Heavy derives across many
types can slow a build noticeably. Diagnose with:

```bash
cargo build --timings                       # HTML report: which crates dominate wall time
cargo +nightly rustc -- -Zself-profile      # nightly only: per-phase profile data for one crate (read it with measureme's tools)
```

Compile-time triage order: (1) `cargo llvm-lines` — is it monomorphization? Add thin
generic wrappers. (2) `--timings` — is it one dependency? Feature-gate it. (3) Is it
proc-macro expansion? Reduce derives or precompute. (4) `codegen-units` and `lto` in
the dev profile — dev should keep its defaults (`lto = false`, `codegen-units = 256`,
`opt-level = 0`), optionally with `opt-level = 3` for dependencies only:

```toml
[profile.dev.package."*"]      # optimize dependencies once, keep your own crate fast to rebuild
opt-level = 3
```

## Panics and codegen

`panic = "abort"` terminates the process on a panic instead of unwinding: no landing
pads are needed, the code is usually smaller, destructors do not run on panic, and
`catch_unwind` catches nothing. `panic = "unwind"` is required if you use
`catch_unwind` to contain a task failure (tokio does this for spawned tasks: a
panicking task becomes a `JoinError`), or if a panic must travel through an
`extern "C-unwind"` boundary (stable since Rust 1.71). With either setting, a panic
that reaches a plain `extern "C"` boundary aborts the process (since Rust 1.81).
Cargo ignores the `panic` setting for tests, benchmarks, build scripts and proc
macros. Choose on semantics, and measure if speed is the argument.

## Target features and portability

`-C target-cpu=native` enables every instruction-set extension of the build host (for
example AVX2 or AVX-512 where the host has them) and produces a binary that can die
with an illegal-instruction fault on a CPU without them. For a heterogeneous fleet,
compile a portable baseline and dispatch at runtime:

```rust
// x86 and x86-64 only: `is_x86_feature_detected!` does not exist on other targets.
// The same source, compiled once with AVX2 allowed and once for the baseline.
#[target_feature(enable = "avx2")]
fn sum_avx2(data: &[u64]) -> u64 {
    data.iter().sum()
}

fn sum_scalar(data: &[u64]) -> u64 {
    data.iter().sum()
}

pub fn sum(data: &[u64]) -> u64 {
    if std::arch::is_x86_feature_detected!("avx2") {
        // SAFETY: the check above proves the CPU supports AVX2, which is the only
        // requirement for calling a `#[target_feature(enable = "avx2")]` function.
        unsafe { sum_avx2(data) }
    } else {
        sum_scalar(data)
    }
}
```

The standard library caches what `is_x86_feature_detected!` found, but each use still
loads and tests that cache. For a kernel called often, detect once and keep a function
pointer (`.claude/skills/rust-compiler-codegen-build/references/codegen-control.md`,
section 5); either way, dispatch once per buffer, not once per element, because the
call through the pointer is an indirect call that cannot be inlined.
