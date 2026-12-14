# The compiler pipeline and how to read what it produced

What rustc does between the source and the object file, which backends exist, and the exact
commands that show the result of each stage: expanded macros, MIR, LLVM IR and assembly.

Checked on 2026-11-27 against the rustc book, the rustc development guide, the Reference and
each tool's own documentation, for Rust 1.100.0 (LLVM 23.1.5; `rustc -vV` on Compiler
Explorer). Listings marked "rustc 1.100.0" are the compiler's own output, copied from
Compiler Explorer or the Rust Playground on that day. Shell commands were checked against
the manuals and **not executed here**.

## 1. The stages, and what each one decides

| Stage | What happens there | What you can influence |
|---|---|---|
| Parsing, macro expansion, name resolution | Tokens become the AST; `macro_rules!`, derives and procedural macros run | What macros generate: read it with `cargo expand` (section 3) |
| HIR | A desugared AST (a `for` loop, for example, no longer exists in it). Type inference, trait solving and type checking run on it | Build time spent here grows with trait-heavy generic code |
| THIR | A fully typed, more desugared form that exists only for bodies (functions, constant initialisers); used for exhaustiveness and unsafety checking and for building MIR, then dropped | Nothing directly |
| MIR | A control-flow graph of basic blocks. Borrow checking, constant evaluation (the same interpreter that Miri uses) and a set of optimisations run on it **while the code is still generic** | MIR inlining and simplification happen before LLVM sees the code: `--emit=mir` shows the result |
| Monomorphisation | The collector walks the MIR from the roots and lists every concrete instance of every generic function that is needed. One copy is generated per set of type arguments | The number and size of copies: `cargo llvm-lines` (`binary-size-and-linking.md`) |
| Codegen units | The instances are split into units (16 per crate in a release build, 256 with incremental compilation) that the backend handles in parallel | `codegen-units` (`profiles-and-flags.md`) |
| Backend (LLVM by default) | MIR is translated to LLVM IR, optimised (inlining, vectorisation, bounds-check removal), and turned into machine code | Optimisation level, target CPU, LTO, PGO, attributes and hints |
| Linking | Object files, the standard library and native libraries become the binary | Linker choice, static or dynamic C runtime, stripping |

Two consequences matter for hot-path work:

- **Almost every "why was this not optimised" question is an LLVM inlining or aliasing
  question.** MIR optimisations are useful, but vectorisation, bounds-check removal and most
  inlining are decided in LLVM, on monomorphic code, one codegen unit at a time unless LTO
  widens the view.
- **A generic function is compiled in the crate that instantiates it**, with that crate's
  optimisation settings, not in the crate that defines it. The Cargo book notes one
  refinement: rustc can share monomorphised instances between crates, but at `opt-level` 2
  and 3 a crate neither uses instances from other crates nor exports its own.

## 2. Backends

| Backend | State on 2026-11-27 | Use |
|---|---|---|
| LLVM (`rustc_codegen_llvm`) | The default and the only backend on the stable channel. Rust 1.100.0 uses LLVM 23 (updated in 1.99; LLVM 22 came in 1.95, 21 in 1.91, 20 in 1.87) | Everything that ships |
| Cranelift (`rustc_codegen_cranelift`) | Nightly only. Distributed as a rustup component for nightly on Linux, macOS and x86-64 Windows. Its README lists as not yet supported: full `std::arch` SIMD (`std::simd` works) and unwinding on panic (experimental; `-Cpanic=abort` is its default) | Faster debug builds while developing. It does little optimisation: never a benchmark or a release build |
| GCC (`rustc_codegen_gcc`) | Its README calls it work in progress. It uses a patched libgccjit, ahead of time; the README's instructions build it from source, and the rustup component history lists a `rustc-codegen-gcc` component in current nightlies for `x86_64-unknown-linux-gnu`. The stated goals: targets that LLVM does not support, and finding out whether GCC's optimiser helps | Experiments. No production use today |
| mrustc | A separate compiler written in C++ that emits C. Its README says it is not for everyday use (it assumes the code is valid and gives poor errors) and that it currently bootstraps rustc 1.90.0 | Bootstrapping rustc without a Rust binary |

Cranelift for the `dev` profile only, as its README gives it (the user installs the
component):

```toml
# .cargo/config.toml  (nightly toolchain: the keys are unstable)
[unstable]
codegen-backend = true

[profile.dev]
codegen-backend = "cranelift"
```

Compiler Explorer offers all four (rustc 1.100.0, `rustc-cg-cranelift (nightly)`,
`rustc-cg-gcc (master)`, `mrustc (master)`), which is the cheapest way to compare what they
emit for one function.

## 3. Reading macro output: `cargo expand`

`cargo-expand` (1.0.129) prints the crate after macro and derive expansion. Its README gives
the equivalent compiler command, `cargo rustc --profile=check -- -Zunpretty=expanded`, and
its options: `cargo expand path::to::module` for one item, `--test <name>` for a test target,
`--ugly` to skip rustfmt.

What rustc generates for `#[derive(Clone, Copy, PartialEq)]` on a two-field struct (Rust
Playground, "Expand macros", nightly of 2026-11-25; shortened to the three impls that matter):

```text
#[automatically_derived]
impl ::core::clone::Clone for Level {
    #[inline]
    #[rustc_trivial_field_reads]
    fn clone(&self) -> Self {
        let _: ::core::clone::AssertParamIsClone<u64>;
        let _: ::core::clone::AssertParamIsClone<u32>;
        *self
    }
}
#[automatically_derived]
impl ::core::marker::Copy for Level { }
#[automatically_derived]
impl ::core::cmp::PartialEq for Level {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.price == other.price && self.quantity == other.quantity
    }
}
```

Two things to take from it: the derived methods carry `#[inline]`, so they can be inlined
into other crates; and the expansion is the place to look when a derive or an attribute
macro is suspected of generating slow or large code.

The README's warning stands: expansion to text is lossy (macro hygiene is not representable
in source), so the output is a debugging aid and may not compile or may behave differently.

## 4. Reading MIR, LLVM IR and assembly

### 4.1 With rustc and Cargo

`--emit` is stable and takes a comma-separated list: `asm`, `llvm-ir`, `llvm-bc`, `mir`,
`obj`, `metadata`, `link`, `dep-info`. Each kind can be given a path, and `-` means standard
output for the text kinds (one kind at a time).

```bash
# one file
rustc --edition=2024 -C opt-level=3 --crate-type=lib --emit=asm=- src/lib.rs
rustc --edition=2024 -C opt-level=3 --crate-type=lib --emit=llvm-ir,mir src/lib.rs

# a Cargo package: flags after `--` go to rustc for the selected target only
cargo rustc --release --lib -- --emit=asm,llvm-ir
#   the .s and .ll files land among Cargo's intermediate artifacts. Cargo 1.100 changed that
#   directory layout and documents it as unstable: search the build directory for the files,
#   or use `cargo asm` (4.3), which finds them itself

# every crate of the build (rebuilds everything, large output)
RUSTFLAGS="--emit=llvm-ir" cargo build --release
```

Useful companions, all in the rustc book's list of codegen options:

- `-C debuginfo=0` removes debug metadata from the IR, which makes it readable.
- `-C no-prepopulate-passes` with `--emit=llvm-ir` shows the IR rustc hands to LLVM **before**
  LLVM optimises it. Comparing it with the normal output tells you whether rustc or LLVM
  produced something.
- `-C llvm-args=--x86-asm-syntax=intel` selects Intel syntax for `--emit=asm`. The flag talks
  to LLVM directly and is outside rustc's stability guarantee.
- `-C remark=<passes>` with `-C debuginfo=1` prints LLVM's optimisation remarks, for example
  why a loop was not vectorised (`simd-and-asm.md`).
- On nightly: `-Zunpretty=hir`, `-Zunpretty=thir-tree`, `-Zunpretty=mir`, and `-Zdump-mir`
  for MIR at chosen points of the pipeline.

### 4.2 The same function at three levels

```rust
#[inline(never)]
#[must_use]
pub fn checked_get(values: &[u32], index: usize) -> u32 {
    match values.get(index) {
        Some(&value) => value,
        None => 0,
    }
}

fn main() {
    assert_eq!(checked_get(&[7, 8, 9], 1), 8);
    assert_eq!(checked_get(&[7, 8, 9], 3), 0);
}
```

MIR (`--emit=mir=-`, rustc 1.100.0, `-C opt-level=3`; scope declarations left out):

```text
fn checked_get(_1: &[u32], _2: usize) -> u32 {
    scope 2 (inlined core::slice::<impl [u32]>::get::<usize>) {
        scope 3 (inlined <usize as SliceIndex<[u32]>>::get) { ... }
    }
    bb0: {
        _6 = PtrMetadata(copy _1);
        _5 = Lt(copy _2, move _6);
        switchInt(move _5) -> [0: bb3, otherwise: bb2];
    }
    bb1: { return; }
    bb2: {
        _7 = &(*_1)[_2];
        _3 = Option::<&u32>::Some(copy _7);
        _4 = no_retag copy ((_3 as Some).0: &u32);
        _0 = copy (*_4);
        goto -> bb1;
    }
    bb3: {
        _0 = const 0_u32;
        goto -> bb1;
    }
}
```

`slice::get` was already inlined by the MIR inliner: the length comparison is visible in
`bb0`, before LLVM is involved.

LLVM IR (`--emit=llvm-ir=- -C debuginfo=0`, same compiler and level):

```text
define noundef i32 @_RNvCsaSDbxP0OLGG_7example11checked_get(
    ptr noalias nofree noundef nonnull readonly align 4 captures(none) %values.0,
    i64 noundef range(i64 0, 2305843009213693952) %values.1,
    i64 noundef %index) unnamed_addr #0 {
start:
  %_5 = icmp ult i64 %index, %values.1
  br i1 %_5, label %bb2, label %bb1
bb2:
  %_7 = getelementptr inbounds nuw [4 x i8], ptr %values.0, i64 %index
  %0 = load i32, ptr %_7, align 4, !noundef !5
  br label %bb1
bb1:
  %value.sroa.0.0 = phi i32 [ %0, %bb2 ], [ 0, %start ]
  ret i32 %value.sroa.0.0
}
```

What the parameter attributes say is what the optimiser may assume: the slice pointer is
`nonnull`, `noalias` and `readonly` (a shared reference to data without interior
mutability), aligned to 4, and the length is in a `range` that ends at 2^61 (a `[u32]` cannot
be larger than `isize::MAX` bytes). This is the information a `&[u32]` carries and a
`*const u32` does not.

Assembly (x86-64, Intel syntax):

```text
example::checked_get:
        xor     eax, eax
        cmp     rdx, rsi
        jae     .LBB0_2
        mov     eax, dword ptr [rdi + 4*rdx]
.LBB0_2:
        ret
```

### 4.3 `cargo asm` (cargo-show-asm 0.2.65)

The practical tool inside a Cargo project. It builds the package (release profile by default)
and prints one function.

```bash
cargo asm -p pricing --lib                      # lists the functions it can show
cargo asm -p pricing --lib pricing::book::best_bid
cargo asm -p pricing --lib best_bid 1           # one of several matches, by its number in the list
cargo asm -p pricing --lib --rust best_bid      # source lines interleaved
cargo asm -p pricing --lib --llvm best_bid      # LLVM IR; --llvm-input: before LLVM's passes
cargo asm -p pricing --lib --mir best_bid       # MIR
cargo asm -p pricing --lib --mca best_bid       # llvm-mca throughput analysis
cargo asm -p pricing --lib --target-cpu=x86-64-v3 best_bid
cargo asm -p pricing --lib --callers-of panic   # functions that can reach a panic
```

`pricing` and `best_bid` are placeholders. The options are from the README; `--native` is
the short form of "the CPU of this machine", `--target <triple>` cross-compiles, `--att` and
`--intel` choose the syntax, and `--dev` or `--profile <name>` choose the profile. Read the
function with the profile and the target CPU that production uses, or the listing describes
a different program.

**The crate `cargo-asm` (0.1.16, last published in 2018) is a different, abandoned tool.**
The one to install is `cargo-show-asm`, which provides the `cargo asm` command.

### 4.4 "My function is not there"

A function has assembly of its own only if the compiler emitted a standalone copy.

- **A small non-generic function may have no copy in its own crate.** Since Rust 1.75 the
  compiler makes small functions available for inlining into other crates automatically and
  then does not emit them in the defining library. Evidence: on Compiler Explorer (which
  builds an `rlib`), a public nine-line summing loop without attributes produced no assembly
  at all with rustc 1.100.0; adding `#[inline(never)]` made it appear.
- **A generic function has no copy until something instantiates it.** Write a small public,
  non-generic wrapper that calls it with the concrete types of interest.
- **A function that was inlined into all its callers leaves nothing** in a binary.

For reading, mark the function `#[inline(never)]` (and remove the attribute afterwards if it
was only for reading: it changes the program you measure). The cargo-show-asm README gives
the same advice.

### 4.5 Compiler Explorer

For a self-contained snippet, `godbolt.org` with the compiler "rustc 1.100.0" shows the
assembly next to the source and offers MIR and LLVM IR views for that compiler (its API
reports both as supported). Optimisation remarks come through the flag of section 4.1 and
appear in the compiler-output pane.

- It runs rustc with the **2015 edition** unless told otherwise: add `--edition=2024` to the
  options. Without it, edition-2024 code fails in ways that look unrelated (for example
  `u32::try_from` "not found", because `TryFrom` is not in the 2015 prelude).
- Add `-C opt-level=3`: the default is no optimisation.
- Add `-C target-cpu=...` or `--target aarch64-unknown-linux-gnu` to see another machine.
- It builds a library: section 4.4 applies. Its filters hide the text of an `asm!` block
  unless the comment filter is switched off.

## 5. Symbol names

Rust mangles item names. **The v0 scheme is the default since Rust 1.97** and, according to
the rustc book for 1.100, the only stable one; switching back to the legacy scheme with
`-C symbol-mangling-version` works on nightly only. A v0 name starts with `_R` and encodes
the full path with generic arguments, for example
`_RNvCsaSDbxP0OLGG_7example11checked_get` above. The legacy scheme was modelled on the C++
(Itanium) one and ended every name in an opaque hash; it did not record generic arguments.

- **v0 names tell the instantiations apart.** A backtrace or a profile shows
  `f::foo::<alloc::vec::Vec<...>>` where the legacy scheme showed `f::foo` (the example of
  the announcement). For a hot generic function this answers "which copy is hot".
- The release notes for 1.97 warn that old debuggers and profilers may fail to demangle v0
  names, and that backtrace text changes. A `perf`, `gdb` or flame-graph tool that prints
  `_R...` names is too old.
- The announcement names the cost: v0 symbols can be longer, which can slightly increase
  link time and the size of a binary whose symbols are not stripped.
- To demangle by hand: `rustfilt` (a command-line filter) or the `rustc-demangle` crate
  (0.1.28), both named by the rustc book. `cargo asm` and `cargo-binutils` demangle by
  themselves.
- An item marked `#[unsafe(no_mangle)]` or `#[unsafe(export_name = "...")]` keeps the given
  name (edition 2024 spelling). The Reference adds that `#[inline]` is ignored on such an
  exported function.

## 6. What this means on a hot path

- **Read the assembly of the hot function before and after a change, with production's
  profile and target CPU.** It answers in a minute what an argument cannot: whether the call
  was inlined, whether the bounds check is in the loop, whether the loop was vectorised.
- **Then measure.** Fewer instructions is not the goal; the latency distribution is
  (`measuring-and-review.md`).
- **Keep the reading reproducible**: note the compiler version, the flags and the function
  in the change description, so that the next compiler upgrade can be checked against it.

## Sources

- rustc book: "Command-line arguments" (`--emit`, emitting to stdout), "Codegen options"
  (`no-prepopulate-passes`, `llvm-args`, `remark`, `symbol-mangling-version`), "Symbol
  mangling" and "v0 symbol format".
- rustc development guide: "Overview of the compiler", "The HIR", "The THIR", "The MIR",
  "MIR optimizations", "Monomorphization", "Code generation".
- Rust release notes: 1.75 (cross-crate inlining of small functions), 1.87, 1.91, 1.95, 1.99
  (LLVM versions), 1.97 (v0 mangling by default). Rust Blog, "Switching to Rust's own
  mangling scheme on nightly" (2025-11-20).
- Cargo book, "Profiles" (overrides and generics); `cargo rustc` manual page.
- READMEs: `rust-lang/rustc_codegen_cranelift`, `rust-lang/rustc_codegen_gcc`,
  `thepowersgang/mrustc`, `pacak/cargo-show-asm`, `dtolnay/cargo-expand`; rustup component
  history page; crates.io for versions.
- Compiler Explorer (compiler list and output, rustc 1.100.0); Rust Playground (macro
  expansion).
