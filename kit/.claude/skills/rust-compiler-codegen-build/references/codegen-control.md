# Controlling code generation from the source

Inlining, cold paths, optimiser hints, bounds checks, static against dynamic dispatch, and
compiling one function for a newer instruction set than the rest of the program. Each
section says what the language guarantees (usually: nothing, these are hints), shows the
assembly rustc 1.100.0 produced, and names the cost.

Checked on 2026-11-27 against the Reference ("Code generation attributes"), the standard
library documentation (`std::hint`, slices) and the release notes for Rust 1.100.0. Every
Rust block is a complete program: built and run on the Rust Playground (stable 1.100.0,
edition 2024), formatted with rustfmt, clean under Clippy; the one with `unsafe` also ran
under Miri. **All assembly observations are from rustc 1.100.0 on Compiler Explorer with
`-C opt-level=3 --edition=2024`, x86-64 unless AArch64 is named, default target CPU.** They
describe that compiler and those flags. Another version, another target CPU or a different
surrounding function can change them: read your own assembly
(`pipeline-and-reading-output.md`) before relying on any of it.

The short table of hints and their stabilisation versions is in
`.claude/skills/advanced-rust-engineering/references/compiler-and-codegen.md` and is not
repeated here.

## 1. Inlining

### 1.1 What the attribute is

The Reference: `#[inline]`, `#[inline(always)]` and `#[inline(never)]` suggest; "in every
form the attribute is a hint. The compiler may ignore it." Further rules from the same page:

- On a trait method it applies to the default body only. On an `async fn` it applies to the
  generated `poll` function, not to the code that creates the future.
- It is ignored on a function exported with `no_mangle` or `export_name`.
- `#[inline(always)]` cannot be combined with `#[target_feature]`.
- It may be applied to closures and async blocks, but the Reference notes that this is of
  limited use because attributes on expressions are not yet supported.

### 1.2 When a call can be inlined at all

Inlining needs the callee's body in the caller's compilation. Inside one crate that is
always possible (within a codegen unit directly, across units through the thin local LTO
that a default release build does). Across crates:

| Callee | Body available in the calling crate? |
|---|---|
| Generic function or method of a generic type | Yes: it is instantiated in the calling crate |
| Marked `#[inline]` or `#[inline(always)]` | Yes |
| Small, non-generic, no attribute | Yes since Rust 1.75, when the compiler judges it small enough. The threshold is an implementation detail |
| Anything else | No: a call instruction, unless the build uses `lto = "thin"` or `"fat"` |

So `#[inline]` matters most on **small non-generic public functions of a library that sits
under a hot loop in another crate**: accessors, newtype conversions, `From` impls,
arithmetic wrappers. Derived trait methods already carry it
(`pipeline-and-reading-output.md`, section 3).

### 1.3 Rules of use

- **Default: no attribute.** The Reference's own note: rustc inlines when it seems
  worthwhile, and poor choices "can slow down programs".
- **`#[inline]`** on a small function in a library when a profile or the assembly of a real
  caller shows the call. It adds work to every crate that uses the function.
- **`#[inline(always)]`** only with assembly that shows plain `#[inline]` was not enough, on
  a function that is small and hot. Applied broadly it grows every caller, which costs
  instruction cache on exactly the paths it was meant to help, and it lengthens builds.
- **`#[inline(never)]`** on cold, large functions called from hot ones (error construction,
  logging, slow paths), and temporarily on a function whose assembly you want to read.
- **Inlining is not transitive** (Rust Performance Book): for `f` and the `g` it calls to
  end up together in a caller, both need to be inlinable.
- **A function with one hot and one cold call site** can be split: an `#[inline(always)]`
  body plus an `#[inline(never)]` wrapper for the cold callers (the same book's advice).
- LTO is the build-wide alternative to scattering `#[inline]` over a dependency you do not
  own (`profiles-and-flags.md`).

## 2. Cold paths and hints

```rust
use std::hint;

#[derive(Debug, PartialEq, Eq)]
pub enum Reject {
    Empty,
    TooLong { len: usize, max: usize },
}

/// The error is built out of line. `#[cold]` tells the optimizer that calls are rare, so
/// the caller's hot path is laid out as the fall-through; `#[inline(never)]` keeps the
/// construction out of the caller's body.
#[cold]
#[inline(never)]
fn too_long(len: usize, max: usize) -> Reject {
    Reject::TooLong { len, max }
}

/// Checks a frame and returns its first byte.
///
/// # Errors
///
/// [`Reject::Empty`] for an empty frame, [`Reject::TooLong`] above `max` bytes.
#[inline]
pub fn first_byte(frame: &[u8], max: usize) -> Result<u8, Reject> {
    if frame.len() > max {
        return Err(too_long(frame.len(), max));
    }
    match frame.first() {
        Some(&byte) => Ok(byte),
        None => {
            // No function to mark, so mark the arm (Rust 1.95).
            hint::cold_path();
            Err(Reject::Empty)
        }
    }
}

/// `likely` and `unlikely` on stable, built from `cold_path` as its documentation shows.
#[inline(always)]
#[must_use]
pub const fn unlikely(condition: bool) -> bool {
    if condition {
        hint::cold_path();
    }
    condition
}

/// Sums the values, treating a zero as the rare case that ends the run.
#[inline(never)]
#[must_use]
pub fn sum_until_zero(values: &[u32]) -> u64 {
    let mut total = 0u64;
    for &value in values {
        if unlikely(value == 0) {
            break;
        }
        total += u64::from(value);
    }
    total
}

/// Number of elements of `sorted` that are less than `key`: a binary search whose step is
/// a selection, not a branch (Rust 1.88). The comparison result is close to a coin flip,
/// which is the case `select_unpredictable` is for.
#[inline(never)]
#[must_use]
pub fn lower_bound(sorted: &[u32], key: u32) -> usize {
    let mut size = sorted.len();
    if size == 0 {
        return 0;
    }
    let mut base = 0usize;
    while size > 1 {
        let half = size / 2;
        let mid = base + half;
        base = hint::select_unpredictable(sorted[mid] < key, mid, base);
        size -= half;
    }
    base + usize::from(sorted[base] < key)
}

/// The same search with an ordinary `if`.
#[inline(never)]
#[must_use]
pub fn lower_bound_branchy(sorted: &[u32], key: u32) -> usize {
    let mut size = sorted.len();
    if size == 0 {
        return 0;
    }
    let mut base = 0usize;
    while size > 1 {
        let half = size / 2;
        let mid = base + half;
        if sorted[mid] < key {
            base = mid;
        }
        size -= half;
    }
    base + usize::from(sorted[base] < key)
}

fn main() {
    assert_eq!(first_byte(b"abc", 8), Ok(b'a'));
    assert_eq!(first_byte(b"", 8), Err(Reject::Empty));
    assert_eq!(
        first_byte(&[0; 9], 8),
        Err(Reject::TooLong { len: 9, max: 8 })
    );
    assert_eq!(sum_until_zero(&[1, 2, 3, 0, 9]), 6);

    let sorted: Vec<u32> = (0..100).map(|i| i * 3).collect();
    for key in 0..310 {
        let expected = sorted.partition_point(|&x| x < key);
        assert_eq!(lower_bound(&sorted, key), expected);
        assert_eq!(lower_bound_branchy(&sorted, key), expected);
    }
    assert_eq!(lower_bound(&[], 5), 0);
    println!("ok");
}
```

What the compiler did with it:

- **`#[cold]` on `too_long`** suggests that calls are unlikely (Reference). Together with
  `#[inline(never)]` it gives the classic shape: the hot function contains a compare, a
  forward jump that is normally not taken, and the fast path as straight-line code; building
  the error happens elsewhere.
- **`hint::cold_path()`** (stable since Rust 1.95) marks an arm when there is no function to
  mark. Its documentation builds `likely` and `unlikely` from it exactly as above;
  **`std::hint::likely` and `unlikely` themselves are unstable in 1.100** (feature
  `likely_unlikely`), and the nightly documentation of `likely` itself suggests `cold_path`
  for idiomatic code.
- **`select_unpredictable`** (Rust 1.88): in `lower_bound` the loop body is

  ```text
  cmp     dword ptr [rdi + 4*rax], edx
  cmovb   rcx, rax
  ```

  a conditional move with no branch on the comparison. `lower_bound_branchy`, the same
  search with `if`, has `jb` there: a conditional jump the predictor must guess, on data
  that makes it a coin flip.
- **The lowering is not guaranteed, and here is the proof**: compiled for
  `aarch64-unknown-linux-gnu`, the same `lower_bound` contains a conditional branch
  (`b.lo`) at that place, not a `csel`. The documentation says as much ("not guaranteed (on
  any platform)") and adds that the function "might decrease performance if `condition` is
  well-predictable".
- Both searches keep the bounds check on `sorted[mid]` (one compare and a never-taken jump
  per step): nothing tells the compiler that `base + half` stays below the length.

Rules:

- **Every hint is a claim about run-time behaviour that nobody checks.** A wrong `#[cold]`
  or `cold_path` makes the common path the slow one. The documentation of `cold_path`,
  `select_unpredictable` and `assert_unchecked` each says to benchmark and to expect that
  the hint can make things worse.
- **Prefer facts to hints.** A profile (`lto-pgo-bolt.md`) gives the optimiser measured
  branch frequencies for the whole program; hand-written hints are for the few places where
  the profile cannot be right (a rare path that must be fast) or where there is no PGO.
- **`hint::assert_unchecked(cond)`** (Rust 1.81, `unsafe`) turns a condition into an
  assumption: undefined behaviour if it is false. Its documentation calls it "a situational
  tool for micro-optimization" that "is allowed to do nothing" and asks for a repeatable
  benchmark with every use. A checked `assert!` before the loop often gives the optimiser
  the same fact with a defined failure.
- **`hint::black_box`** (Rust 1.66) is for benchmarks only; it is best-effort and a no-op
  during constant evaluation.
- **`hint::spin_loop`** belongs in every busy-wait loop
  (`.claude/skills/rust-lock-free-concurrency/references/seqlock-and-spinlock.md`).

## 3. Bounds checks

Indexing a slice checks the index and panics when it is out of range. The check is a compare
and a conditional jump that is never taken in correct code, so its direct cost is small. Its
indirect cost can be large: a possible panic inside a loop is a side exit, and it can stop
the loop from being vectorised or the checks from being moved out.

```rust
//! Bounds-check patterns. Every function is `#[inline(never)]` so that it keeps a symbol of
//! its own to read with `cargo asm` or on Compiler Explorer.

/// The bound is a separate argument. The loop has no side effect, so the compiler may
/// test `n` against the length once, before the loop.
#[inline(never)]
#[expect(
    clippy::needless_range_loop,
    reason = "the indexed form is the subject"
)]
#[must_use]
pub fn sum_to(v: &[u64], n: usize) -> u64 {
    let mut total = 0u64;
    for i in 0..n {
        total = total.wrapping_add(v[i]);
    }
    total
}

/// The same bound, but each iteration writes. A panic at `i == k` must leave the first
/// `k` elements written, so the check cannot simply move in front of the loop.
#[inline(never)]
pub fn scale_to(out: &mut [u64], src: &[u64], n: usize) {
    for i in 0..n {
        out[i] = src[i].wrapping_mul(3);
    }
}

/// Reslice first: two checks before the loop, and the loop bound is now the length.
#[inline(never)]
pub fn scale_resliced(out: &mut [u64], src: &[u64], n: usize) {
    let (out, src) = (&mut out[..n], &src[..n]);
    for i in 0..n {
        out[i] = src[i].wrapping_mul(3);
    }
}

/// Iterators: no index, no check, no panic path. Stops at the shorter slice.
#[inline(never)]
pub fn scale_zipped(out: &mut [u64], src: &[u64]) {
    for (o, &s) in out.iter_mut().zip(src) {
        *o = s.wrapping_mul(3);
    }
}

/// A data-dependent index: nothing relates `i` to `table.len()`, so every load is checked.
#[inline(never)]
#[must_use]
pub fn gather(table: &[u32], indices: &[u32]) -> u32 {
    let mut total = 0u32;
    for &i in indices {
        total = total.wrapping_add(table[i as usize]);
    }
    total
}

/// The table length is a power of two in the type and the index is masked: provably in range.
#[inline(never)]
#[must_use]
pub fn gather_masked(table: &[u32; 1024], indices: &[u32]) -> u32 {
    let mut total = 0u32;
    for &i in indices {
        total = total.wrapping_add(table[i as usize & 1023]);
    }
    total
}

/// A `u8` index into a 256-entry array is in range by its type.
#[inline(never)]
#[must_use]
pub fn gather_bytes(table: &[u32; 256], indices: &[u8]) -> u32 {
    let mut total = 0u32;
    for &i in indices {
        total = total.wrapping_add(table[usize::from(i)]);
    }
    total
}

/// Fixed-size chunks: `as_chunks` (Rust 1.88) yields `&[[u8; 4]]`, so each element has a
/// length the compiler knows.
#[inline(never)]
#[must_use]
pub fn sum_le_words(bytes: &[u8]) -> u32 {
    let (words, _rest) = bytes.as_chunks::<4>();
    let mut total = 0u32;
    for word in words {
        total = total.wrapping_add(u32::from_le_bytes(*word));
    }
    total
}

/// A fixed header: one length test (`first_chunk`, Rust 1.77), then constant offsets.
#[inline(never)]
#[must_use]
pub fn parse_header(buf: &[u8]) -> Option<(u16, u16, u32)> {
    let head: &[u8; 8] = buf.first_chunk()?;
    let kind = u16::from_le_bytes([head[0], head[1]]);
    let flags = u16::from_le_bytes([head[2], head[3]]);
    let length = u32::from_le_bytes([head[4], head[5], head[6], head[7]]);
    Some((kind, flags, length))
}

fn main() {
    let src: Vec<u64> = (1..=10).collect();
    let mut out = vec![0u64; 10];
    assert_eq!(sum_to(&src, 4), 10);
    scale_to(&mut out, &src, 3);
    assert_eq!(out[..4], [3, 6, 9, 0]);
    scale_resliced(&mut out, &src, 4);
    assert_eq!(out[3], 12);
    scale_zipped(&mut out, &src);
    assert_eq!(out[9], 30);

    let mut table = [0u32; 1024];
    for (i, slot) in table.iter_mut().enumerate() {
        *slot = u32::try_from(i).expect("1024 fits in u32");
    }
    assert_eq!(gather(&table, &[1, 2, 1023]), 1026);
    assert_eq!(gather_masked(&table, &[1, 2, 1024 + 5]), 8);
    let small: [u32; 256] = std::array::from_fn(|i| u32::try_from(i).expect("fits") * 2);
    assert_eq!(gather_bytes(&small, &[1, 255]), 512);

    assert_eq!(sum_le_words(&[1, 0, 0, 0, 2, 0, 0, 0, 9]), 3);
    assert_eq!(parse_header(&[1, 0, 2, 0, 3, 0, 0, 0, 7]), Some((1, 2, 3)));
    assert_eq!(parse_header(&[1, 2, 3]), None);
    println!("ok");
}
```

What rustc 1.100.0 produced (x86-64, `-C opt-level=3`):

| Function | Checks in the loop | Notes |
|---|---|---|
| `sum_to` | None | One comparison of `n` with the length before the loop, one panic call site; the loop is vectorised |
| `scale_to` | Two per element in a scalar loop | A vectorised loop first handles as many elements as are provably in range of both slices and `n`; the remainder runs one element at a time with a compare against each length, and two panic call sites |
| `scale_resliced` | None | Two comparisons before the loop (the reslices), then a vectorised loop |
| `scale_zipped` | None | No panic path in the function at all |
| `gather` | One per element | `cmp rsi, r8` / `jbe` before every load: the index is data |
| `gather_masked` | None | The mask makes the index provably less than 1024 |
| `gather_bytes` | None | A `u8` cannot exceed 255 |
| `sum_le_words` | None | No panic path; vectorised |
| `parse_header` | One comparison in total | `cmp rdx, 8`, then a single 8-byte load |

The patterns, in the order to try them:

1. **Iterate.** `iter()`, `iter_mut()`, `zip`, `chunks_exact`, `windows`, `as_chunks`
   (Rust 1.88), `first_chunk` and `split_first_chunk` (1.77) carry the range proof in their
   types. This is also what `.claude/rules/rust/coding-style.md` asks for.
2. **Reslice once, before the loop**: `let a = &a[..n];`. The panic happens before any side
   effect, which is usually the better behaviour as well.
3. **Assert the relation once**: `assert!(n <= out.len() && n <= src.len());`. Checked for
   `scale_to` with that line added: one panic call site, no check in the loop, vectorised.
4. **Put the bound in the type**: a fixed-size array with a masked index or an index type
   that cannot exceed it (`u8` for 256 entries).
5. **Validate once, then use an unchecked access**, when the index is data and the check per
   element is measured to matter (below).

Notes:

- **`for i in 0..v.len()` with `v[i]` is already free of checks** (verified for a summing
  loop: no panic path in the function); the compiler knows the relation. The reason to
  prefer the iterator is clarity, not speed (`.claude/rules/rust/performance.md`: do not rewrite
  one into the other for speed without measuring).
- **The semantics differ between the fixes.** `zip` stops at the shorter input where
  indexing would panic. Choose the behaviour first.
- **A check that cannot fail is predicted correctly and costs little.** The cases that pay
  are loops that should vectorise and do not, and very small loop bodies. Look for
  `panic_bounds_check` or `slice_index_fail` call sites in the function
  (`cargo asm --callers-of panic` lists the functions that can reach a panic).
- The Rust Performance Book lists the same safe fixes and names `get_unchecked` as the last
  resort.

### When `get_unchecked` is justified

`slice::get_unchecked` skips the check; an out-of-range index is undefined behaviour. It is
justified when all of these hold: the index is data that the compiler cannot bound, a
measurement shows the per-element check matters, and the proof that every index is in range
can be written down and kept true by construction. The usual construction is a type that
validates once:

```rust
/// Indices that were all proved to be below `table_len`, once, when the value was made.
pub struct CheckedIndices<'a> {
    indices: &'a [u32],
    table_len: usize,
}

impl<'a> CheckedIndices<'a> {
    /// Returns `None` if any index is out of range for a table of `table_len` elements.
    #[must_use]
    pub fn new(indices: &'a [u32], table_len: usize) -> Option<Self> {
        indices
            .iter()
            .all(|&index| (index as usize) < table_len)
            .then_some(Self { indices, table_len })
    }
}

/// Sums `table[i]` for every checked index: one comparison per call, none per element.
///
/// # Panics
///
/// Panics if `table` does not have the length the indices were checked against.
#[inline(never)]
#[must_use]
pub fn gather_checked(table: &[u32], checked: &CheckedIndices<'_>) -> u32 {
    assert_eq!(
        table.len(),
        checked.table_len,
        "indices were checked for another length"
    );
    let mut total = 0u32;
    for &index in checked.indices {
        // SAFETY: `CheckedIndices::new` is the only constructor (the fields are private) and
        // it verified `index < table_len` for every element; the assertion above proves
        // `table.len() == table_len`. So `index` is in bounds for `table`.
        total = total.wrapping_add(unsafe { *table.get_unchecked(index as usize) });
    }
    total
}

fn main() {
    let table: Vec<u32> = (0..100).collect();
    let checked = CheckedIndices::new(&[1, 2, 99], table.len()).expect("all indices below 100");
    assert_eq!(gather_checked(&table, &checked), 102);
    assert!(CheckedIndices::new(&[1, 100], table.len()).is_none());
    println!("ok");
}
```

The assembly has one comparison (the assertion) on entry and a loop, unrolled eight times,
of loads and adds with no compare against the length. `gather` above pays one compare and
one conditional jump per element for the same work.

What this costs: the proof now lives in a comment and in the privacy of two fields. Any
later constructor, any `pub` on a field, or any path that pairs the indices with another
table breaks it silently. Foundation 1 of `.claude/brainiac/rust.md` applies in full:
`// SAFETY:` comment, a Miri run of tests that reach the block, and the benchmark that
justified it kept next to the code.

## 4. Generic code and trait objects

```rust
use std::path::Path;

pub trait Fee {
    fn fee(&self, quantity: u32) -> u64;
}

pub struct Flat(pub u64);
pub struct PerUnit(pub u64);

impl Fee for Flat {
    fn fee(&self, _quantity: u32) -> u64 {
        self.0
    }
}

impl Fee for PerUnit {
    fn fee(&self, quantity: u32) -> u64 {
        self.0 * u64::from(quantity)
    }
}

/// Static dispatch: one copy of this function per `F` it is used with. The call to `fee`
/// is a direct call that can be inlined, and then the loop can be vectorized.
#[inline(never)]
#[must_use]
pub fn total_generic<F: Fee>(schedule: &F, quantities: &[u32]) -> u64 {
    quantities.iter().map(|&q| schedule.fee(q)).sum()
}

/// Dynamic dispatch: one copy in total. Each call loads the function address from the
/// vtable and calls through it; the callee cannot be inlined here.
#[inline(never)]
#[must_use]
pub fn total_dyn(schedule: &dyn Fee, quantities: &[u32]) -> u64 {
    quantities.iter().map(|&q| schedule.fee(q)).sum()
}

/// A closed set as an enum: one copy, a branch on the tag, and both arms can be inlined.
pub enum AnyFee {
    Flat(Flat),
    PerUnit(PerUnit),
}

impl Fee for AnyFee {
    #[inline]
    fn fee(&self, quantity: u32) -> u64 {
        match self {
            Self::Flat(flat) => flat.fee(quantity),
            Self::PerUnit(per_unit) => per_unit.fee(quantity),
        }
    }
}

#[inline(never)]
#[must_use]
pub fn total_enum(schedule: &AnyFee, quantities: &[u32]) -> u64 {
    quantities.iter().map(|&q| schedule.fee(q)).sum()
}

/// The concrete type is visible where the trait object is made, so the optimizer can
/// replace the indirect call by the body of `PerUnit::fee`.
#[inline(never)]
#[must_use]
pub fn known_target(quantity: u32) -> u64 {
    let schedule: &dyn Fee = &PerUnit(7);
    schedule.fee(quantity)
}

/// A generic shell around a non-generic body: each `P` instantiates only the one-line
/// shell; the body is compiled once.
pub fn file_len<P: AsRef<Path>>(path: P) -> std::io::Result<u64> {
    fn inner(path: &Path) -> std::io::Result<u64> {
        Ok(std::fs::metadata(path)?.len())
    }
    inner(path.as_ref())
}

fn main() {
    let quantities = [1, 2, 3, 4];
    assert_eq!(total_generic(&Flat(5), &quantities), 20);
    assert_eq!(total_generic(&PerUnit(2), &quantities), 20);
    assert_eq!(total_dyn(&PerUnit(2), &quantities), 20);
    assert_eq!(total_enum(&AnyFee::Flat(Flat(5)), &quantities), 20);
    assert_eq!(total_enum(&AnyFee::PerUnit(PerUnit(2)), &quantities), 20);
    assert_eq!(known_target(3), 21);
    assert!(file_len("/definitely/not/here").is_err());
    assert!(file_len(String::from("/definitely/not/here")).is_err());
    println!("ok");
}
```

What rustc 1.100.0 produced:

| Function | Result |
|---|---|
| `total_generic::<Flat>` | 3 instructions: the loop is gone, the answer is `fee * len` |
| `total_generic::<PerUnit>` | An unrolled loop of multiplies and adds, no call |
| `total_dyn` | The function address is loaded from the vtable once (`mov r13, [rsi + 24]`) and the loop does `call r13` for every element; six registers are saved around it |
| `total_enum` | The tag is tested once, before the loop; each arm then has its own specialised code (the `Flat` arm is one multiply) |
| `known_target` | 4 instructions computing `quantity * 7`: the indirect call was replaced by the body, because the concrete type is visible |
| `file_len` | `file_len::inner` exists once; the two instantiations in `main` are shells around it |

What follows:

- **The cost of `dyn` in a loop is rarely the indirect jump itself.** A call through a
  register that always goes to the same target is the easy case for an indirect-branch
  predictor. The cost is everything
  the optimiser can no longer do: inline the callee, see that it is pure, hoist work out of
  the loop, vectorise. `total_generic::<Flat>` against `total_dyn` is that difference.
- **Devirtualisation happens only where the concrete type is visible** in the same function
  after inlining (`known_target`), or with whole-program information. A `Box<dyn Trait>`
  that crosses a function boundary stays an indirect call.
- **Monomorphisation is paid in code size and build time.** Each concrete type gets its own
  copy of every generic function it passes through, compiled in every crate that uses it.
  More machine code also competes for the instruction cache. `cargo llvm-lines` shows which
  generic functions account for the most generated code (`binary-size-and-linking.md`).
- **The non-generic inner function** (`file_len`) keeps a convenient generic signature while
  compiling the body once. Use it where the generic parameter only affects the first line
  (`AsRef`, `Into`).
- **An enum is the third option for a closed set of types**: one copy of the code, a branch
  that the optimiser can move out of loops, and every arm inlinable.

Choosing:

| Situation | Choice |
|---|---|
| Inner loop of a hot path, few concrete types | Generic (or enum for a closed set) |
| Called once per request or per connection, many types, plug-ins | `dyn`: the call cost is noise and the code-size saving is real |
| Heterogeneous collection | `dyn` or enum; with `dyn`, group elements by type if the loop is hot, so that each batch can be processed by monomorphic code |
| Public API of a library | Generic at the boundary, non-generic inner functions behind it |

## 5. One function, a newer instruction set

`-C target-cpu` raises the baseline for the whole program
(`profiles-and-flags.md`). `#[target_feature(enable = "...")]` raises it for one function,
so that a portable binary can still use AVX2 or NEON in a kernel after checking at run time
that the CPU has it.

The rules (Reference, "The `target_feature` attribute"):

- **Calling a function compiled with a feature on a CPU without it is undefined
  behaviour** on x86.
- **A `#[target_feature]` function may be a safe `fn` since Rust 1.86.** It can be called
  without `unsafe` only from a function that enables at least the same features. From
  anywhere else the call needs `unsafe`, and the caller owes the proof that the CPU supports
  the features.
- **The rule looks at attributes, not at the build's baseline.** rustc 1.100.0 rejects a
  call to an SSE2 intrinsic from an ordinary function on x86-64 with: "the sse2 target
  feature being enabled in the build configuration does not remove the requirement to list
  it in `#[target_feature]`".
- Such a function does not implement the `Fn` traits and coerces to a safe function pointer
  only inside a context with the same features. It is not allowed on `main`, on a panic
  handler or on safe trait methods.
- **It is not inlined into a caller that lacks the features.** Put the whole loop inside the
  feature function; a feature function called per element from baseline code is a call per
  element.
- **Features do not imply everything one expects.** `avx2` implies `avx` and the SSE levels,
  but not `popcnt`, `bmi1`, `bmi2`, `lzcnt` or `fma`. A function with only `avx2` enabled
  compiles `count_ones` to shifts and masks. List what the kernel uses
  (`simd-and-asm.md`, section 2, shows the listing).

Run-time detection:

- `std::arch::is_x86_feature_detected!("avx2")` (and `is_aarch64_feature_detected!`) return
  whether the running CPU has the feature. The result is cached by the standard library, but
  each use still loads and tests the cache. When the feature is enabled at compile time the
  macro expands to `true`.
- **Detect once, store a function pointer** (in a `OnceLock`, or resolve at start-up), and
  call through it. The complete pattern, with the safety argument, is in
  `simd-and-asm.md`.
- The dispatch is an indirect call per invocation of the kernel. It pays when the kernel
  processes a buffer, not a single element.

### `multiversion`

The `multiversion` crate (0.9.2) generates the clones and the dispatch from one function:

```rust
// Cargo.toml: multiversion = "0.9"
use multiversion::multiversion;

/// Compiled three times: for x86-64 with AVX2 and FMA, for AArch64 with NEON, and for
/// the build's baseline. The first call picks the best version the CPU supports.
#[multiversion(targets("x86_64+avx2+fma", "aarch64+neon"))]
pub fn scale_add(out: &mut [f32], a: &[f32], factor: f32) {
    for (o, &x) in out.iter_mut().zip(a) {
        *o = x.mul_add(factor, *o);
    }
}

fn main() {
    let a = [1.0f32, 2.0, 3.0, 4.0, 5.0];
    let mut out = [10.0f32; 5];
    scale_add(&mut out, &a, 2.0);
    assert_eq!(out, [12.0, 14.0, 16.0, 18.0, 20.0]);
    println!("ok");
}
```

Compiled and run on the Playground, which carries multiversion 0.8.1; the attribute syntax
used is the same in the 0.9.2 documentation. From that documentation:
`targets = "simd"` selects a predefined list of common SIMD feature sets; the dispatcher is
chosen with `dispatcher = "default" | "static" | "indirect" | "direct"`; a multiversioned
function cannot use `self` or return `impl Trait`.

It suits loops that the auto-vectoriser handles once it is allowed wider registers. It does
not help a loop the vectoriser rejects (`simd-and-asm.md`, section 1), and every listed
target is another copy of the function.

## 6. What this costs

- **Hints and attributes are unverified promises about the workload.** They rot when the
  workload changes. Keep few, each with the measurement that put it there.
- **Assembly-level expectations break on compiler upgrades.** A test that a loop
  vectorises does not exist in Cargo; the latency benchmark is the regression test.
- **`unsafe` shortcuts (`get_unchecked`, `assert_unchecked`, calling a feature function)
  move a checked failure to undefined behaviour.** They need the proof, Miri, and the
  number.
- **Generic code moves cost from run time to build time and binary size**; `dyn` moves it
  back.

## Sources

- Rust Reference: "Code generation attributes" (`inline`, `cold`, `target_feature`).
- Standard library documentation, 1.100.0: `std::hint` (module, `cold_path`,
  `select_unpredictable`, `assert_unchecked`, `black_box`; `likely` on nightly),
  `slice::as_chunks`, `first_chunk`, `get_unchecked`,
  `std::arch::is_x86_feature_detected!`.
- Rust release notes: 1.66, 1.75, 1.77, 1.81, 1.86, 1.88, 1.95.
- The Rust Performance Book: "Inlining", "Bounds Checks".
- docs.rs: multiversion 0.9.2 (crate page and the `multiversion` attribute), 0.8.1.
- Compiler Explorer, rustc 1.100.0, for every assembly statement; the Rust Playground for
  the programs. The commands and outputs are recorded in the kit's review log.
