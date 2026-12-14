# The cost of safety on a hot path, and how to review unsafe code

What the checks of safe Rust cost where latency matters, when replacing one with `unsafe`
is justified and how to prove it, and a method and checklist for reviewing `unsafe` and FFI
code. Checked on 2026-11-30 against the standard library documentation and release notes
for Rust 1.100.0; the assembly observations come from rustc 1.100.0 on Compiler Explorer
(compiler `r11000`, `-C opt-level=3 --edition=2024`, x86-64), for code written for this
skill.

## 1. What each check costs

| Check | Machine cost | When it matters | Evidence |
|---|---|---|---|
| Slice bounds check | a compare and a never-taken branch, plus a call to the panic routine on a cold path | inside loops: the possible panic is a side exit that can stop vectorisation | assembly listings and elision patterns in `.claude/skills/rust-compiler-codegen-build/references/codegen-control.md` |
| Integer overflow check (when on) | a branch after each operation | in arithmetic loops: it prevented vectorisation of a summing loop on rustc 1.100.0 | same file; off by default in `release` |
| `RefCell::borrow_mut` | a load and compare of the borrow flag, a branch to `panic_already_borrowed` | per borrow; whether it stays per iteration depends on what else the loop calls | measured below |
| `Arc::clone` / drop | an atomic read-modify-write on a shared counter | per message; the cache line moves between cores | `.claude/rules/rust/hot-path.md` |
| `Option` / `Result` checks | a compare and a branch, often folded into the niche | rarely; a check that is always taken is predicted | read the assembly |
| `catch_unwind` | nothing on the path that does not panic, with the unwind strategy | at boundaries only | release notes, Rust 1.44 |
| Mutex lock and unlock | atomic operations; a system call when contended | under contention | `.claude/skills/rust-lock-free-concurrency/references/locks.md` |

The `RefCell` measurement: a function `*cell.borrow_mut() += 1` compiled to

```text
example::bump_refcell:
        cmp     qword ptr [rdi], 0
        jne     .LBB0_2
        inc     qword ptr [rdi + 8]
        ret
```

with the panic call on the cold branch, against a single `inc` for `&mut u64` and for
`Cell<u64>`. In a loop that borrows on every iteration and does nothing else, LLVM peeled
the first iteration, proved the flag stays zero, and vectorised the rest. When the loop
also calls a function it cannot see (one that takes the `&RefCell`), the compare, the
branch, a load and a store of the value stay in every iteration. The design answer is to
avoid `RefCell` on a hot path (`&mut` passed down, or one borrow taken outside the loop),
not to replace it with `unsafe`.

## 2. When removing a check with `unsafe` is justified

All of these, written down in the change:

1. **The check is visible in a profile** of a release build on production-shaped input:
   `perf annotate` shows the compare or the panic edge in the hot loop, or the listing
   shows a loop that did not vectorise because of it.
2. **The safe restructurings were tried**: iterate instead of indexing; reslice once
   (`&v[..n]`) so later indices are provably in range; `assert!` the length once before the
   loop; `chunks_exact` or `as_chunks` (Rust 1.88); `get_disjoint_mut` (Rust 1.86) for two
   `&mut` into one slice; an index type that can only hold valid values. The codegen skill
   shows which of these remove the check.
3. **The proof holds by construction**, not by the current callers: a validated type, a
   private field invariant, an `unsafe trait` (`references/unsafe-contract.md` section 3).
4. **The precondition is checked in debug builds** (`debug_assert!` next to the unchecked
   operation), so every test run exercises it.
5. **The gain is measured** on the target hardware, as a latency distribution (p50 to
   p99.99 and the maximum) and with the counters that explain it (instructions, branches),
   before and after, same machine and input (`.claude/rules/rust/hot-path.md`).
6. **Miri runs the path**, under both aliasing models, with inputs that reach the edges.

The unchecked tools, and what each turns into undefined behaviour when the proof is wrong:

| Tool | Since | Undefined behaviour if |
|---|---|---|
| `slice::get_unchecked`, `get_unchecked_mut` | 1.0 | the index (or range) is out of bounds |
| `Option::unwrap_unchecked`, `Result::unwrap_unchecked` | 1.58 | the value is `None` / `Err` |
| `std::hint::assert_unchecked(cond)` | 1.81 | `cond` is false |
| `std::hint::unreachable_unchecked()` | 1.27 | it is reached |
| `u32::unchecked_add` and the other `unchecked_*` | 1.79 | the operation overflows |
| `str::from_utf8_unchecked` | 1.0 | the bytes are not UTF-8 (a safety invariant: the undefined behaviour comes later, in code that relies on it) |

The trade is always the same: a panic, which is a bug report, becomes undefined behaviour,
which is silent memory corruption. The codegen skill's `CheckedIndices` example
(`.claude/skills/rust-compiler-codegen-build/references/codegen-control.md`, "When
`get_unchecked` is justified") shows the shape that makes the trade defensible: validate
once at construction, index unchecked inside.

## 3. Auditing the unsafe code of a crate

For a crate you own, or a dependency you are about to trust:

1. **Inventory.** `cargo geiger` counts `unsafe` per crate in the dependency tree; a text
   search for `unsafe`, `extern`, `#[unsafe(` and `static mut` lists every site. Read the
   modules that contain them in full: the invariants are in the safe code around them.
2. **For each `unsafe` block**: a `// SAFETY:` comment exists, names every obligation of
   every operation (valid for the access size, aligned, initialised, not aliased by a live
   `&mut`, within one allocation, lifetime bounded), and each claim follows from code you
   can point to.
3. **For each `unsafe fn` and `unsafe trait`**: the `# Safety` section lists everything the
   body relies on, and every caller or implementer discharges it.
4. **For each type with an invariant**: every function in the module that writes the fields
   preserves it, including on early returns and panics; no safe public method can break it.
5. **Variance and auto traits**: raw-pointer fields have the variance the type needs
   (`NonNull` covariant, `PhantomData<Cell<T>>` to make it invariant); each
   `unsafe impl Send` or `Sync` has the right bounds and a written argument.
6. **Foreign code that can run in the middle**: closures, trait methods, destructors,
   callbacks. Panic safety and re-entrancy at each
   (`references/drop-variance-panic-safety.md`).
7. **FFI**: declarations match the C header (generated, or compared by hand), ABI strings
   are right for unwinding, every pointer, length and enum value from C is checked, and the
   ownership of each allocation is documented (`references/ffi.md`).
8. **Evidence**: Miri under both models on tests that reach the unsafe paths; fuzzing for
   parsers and exported functions; sanitizers where C is linked; Kani for small, critical
   kernels.
9. **Report**: if safe code can turn a published crate's API into undefined behaviour,
   tell the maintainers; RustSec records such findings as informational `unsound`
   advisories, which `cargo audit` and `cargo deny` then report to every user.

## 4. Review checklist for a change that touches `unsafe` or FFI

Consistent with `.claude/rules/rust/security.md` and foundation 1 of `.claude/brainiac/rust.md`.

**Necessity**

- [ ] No safe alternative was overlooked: a standard function (`split_at_mut`,
  `get_disjoint_mut`, `from_fn`, `spare_capacity_mut`), a maintained crate (`zerocopy`,
  `bytemuck` for byte views), or a restructuring.
- [ ] If the reason is speed: the profile, the safe attempts and the measurement are in the
  change (section 2).

**Proof**

- [ ] Each `unsafe` block is as small as the operation and has a `// SAFETY:` comment that
  covers every obligation.
- [ ] Each `unsafe fn` and `unsafe trait` has a `# Safety` section.
- [ ] Field invariants are written next to the fields, and every writer in the module keeps
  them.
- [ ] No reference is created to memory that may be uninitialised, misaligned, or aliased by
  a live `&mut`; raw places use `&raw const` / `&raw mut`.
- [ ] No struct keeps a raw pointer into itself while being used through `&mut self`.
- [ ] Integer-to-pointer casts are absent, or use the exposed-provenance API with a reason.
- [ ] `transmute`, if any, has explicit types, both sides valid, layouts defined, and no
  lifetime change.
- [ ] Every value produced is valid for its type (enums and `bool` from outside go through
  `TryFrom`).

**Failure paths**

- [ ] A panic in any closure, trait method or destructor called in the middle cannot cause
  a double drop, a use after move or a read of uninitialised memory.
- [ ] Soundness does not depend on a destructor running (leaking is safe), unless the type
  is pinned and relies on the drop guarantee.
- [ ] No user code runs while a raw-pointer-derived reference is held, unless the borrow
  checker prevents interference.

**FFI**

- [ ] Declarations generated from the header, or each checked against it, with the header
  version noted.
- [ ] `extern "C"` exports catch panics or accept the abort; `"C-unwind"` only where
  unwinding is intended and both sides support it.
- [ ] Null pointers, zero lengths, empty slices, string encodings and out-of-range enum
  values are handled; values from C are converted with checks.
- [ ] Every allocation is freed by the allocator that made it; ownership is documented on
  both sides.
- [ ] `Send` and `Sync` of wrappers follow the C library's documentation.

**Evidence**

- [ ] Miri runs the new paths under Stacked Borrows and Tree Borrows (or the reason it
  cannot, and the stand-in used).
- [ ] New parsing or exported surface has a fuzz target, and its corpus is replayed in CI.
- [ ] Clippy's unsafe lints (`references/unsafe-contract.md` section 5) are clean.
- [ ] `cargo deny check` (or `cargo audit`) is clean after any dependency change, and new
  dependencies were reviewed (`references/supply-chain-and-verification.md`).

## 5. Sources

- Standard library: `slice::get_unchecked`, `Option::unwrap_unchecked`,
  `std::hint::assert_unchecked`, `unreachable_unchecked`, integer `unchecked_add`,
  `str::from_utf8_unchecked`, `as_chunks`, `get_disjoint_mut`, `RefCell`.
- Release notes 1.27, 1.44, 1.58, 1.79, 1.81, 1.86, 1.88.
- Compiler Explorer, rustc 1.100.0: the `RefCell` listings described in section 1.
- RustSec advisory-db README (informational `unsound` advisories).
