# The contract of `unsafe`

What `unsafe` permits, what it promises, the exact list of undefined behaviour, the two
kinds of invariant, and how to write a proof that a reviewer can check. Checked on
2026-11-30 against the Rust Reference, the Rustonomicon, the standard library
documentation, the edition guide and the release notes for Rust 1.100.0, the
unsafe-code-guidelines glossary, and the rustc and Clippy lint lists. The program in this
file was built and run on the Rust Playground (stable 1.100.1, edition 2024), is clean
under Clippy, and is clean under Miri with Stacked Borrows and with Tree Borrows.

The short form is in `.claude/skills/advanced-rust-engineering/references/unsafe-and-ffi.md`
and foundation 1 of `.claude/brainiac/rust.md`; this file goes further.

## 1. What the keyword does

`unsafe` appears in two roles, and mixing them up is the root of most review confusion:

| Written as | Meaning | Who proves what |
|---|---|---|
| `unsafe { ... }` | "I discharge the obligations of the operations inside" | the author of the block, in its `// SAFETY:` comment |
| `unsafe fn f()` | "callers have obligations" (listed in `# Safety`) | every caller, at its own `unsafe` block |
| `unsafe trait T` | "implementers have obligations" | every `unsafe impl`, in its `// SAFETY:` comment |
| `unsafe impl T for X` | "I discharge the trait's obligations" | the author of the impl |
| `unsafe extern "C" { ... }` | "these declarations match the foreign definitions" | the author of the block |
| `#[unsafe(no_mangle)]` and the other unsafe attributes | "this attribute's link-time obligations hold" | the author of the item |

The Reference lists the operations that only an unsafe context may perform: dereferencing
a raw pointer; reading or writing a `static mut` or an unsafe external static; reading a
union field (assigning one is safe); calling an `unsafe fn`; calling a safe
`#[target_feature]` function from a function that does not enable the same features
(Rust 1.86 or later); implementing an `unsafe trait`; declaring an `extern` block (the
keyword is required from edition 2024); and applying an unsafe attribute. The unsafe
attributes are `export_name`, `link_section`, `naked` and `no_mangle`.

None of this switches anything off. The borrow checker, type checking and lifetimes apply
inside an `unsafe` block exactly as outside it. What changes is who is responsible for
avoiding undefined behaviour: the compiler for safe operations, the author for the
operations listed above.

## 2. Soundness is the property to prove

The Reference: unsafe code is *sound* if no safe code that uses it can cause undefined
behaviour, and *unsound* if some safe code can. The glossary of the unsafe-code-guidelines
working group says the same of a library: sound when no safe use of its public API can
cause undefined behaviour.

So the proof is not "my tests pass" and not "the callers I know are well behaved". It
covers every safe caller, including a hostile one, and that has concrete consequences:

- **Privacy is the boundary.** Any code in the module can write a private field, safely.
  If a field holds an invariant that `unsafe` code relies on (`len <= cap`), every function
  in the module that writes it is part of the proof. Keep such types in small modules and
  write the field invariants next to the fields.
- **A safe trait may be implemented wrongly.** `Ord`, `Hash`, `Iterator::size_hint`,
  `Deref`, `Clone` and every other safe trait can be implemented to return nonsense, and
  that must not lead to undefined behaviour. A sort that indexes with `get_unchecked`
  because "`Ord` is consistent" is unsound. When unsafe code must rely on an
  implementation, the trait has to be `unsafe` (section 3 shows one).
- **Leaking is safe.** `std::mem::forget` is a safe function, and reference cycles leak
  without it. A design whose soundness requires a destructor to run is unsound unless the
  type is pinned (the `Pin` drop guarantee, used in `references/worked-examples.md`).
- **User code can panic and re-enter.** Every closure call, trait method call and
  arithmetic operation with overflow checks on can panic, and every callback can call back
  into your API. Hold no raw-pointer-derived reference across user code unless the type
  system stops that code from invalidating it (`references/drop-variance-panic-safety.md`).

## 3. Validity invariants and safety invariants

The unsafe-code-guidelines glossary gives the two terms that every `SAFETY:` comment
should keep apart:

- The **validity invariant** of a type must hold every time a value of the type is
  produced: assigned, read, passed to or returned from a function. The compiler relies on it
  (enum layout, eliding checks). Producing an invalid value is immediate undefined
  behaviour, even if the value is never used afterwards.
- The **safety invariant** is what safe code may assume. Unsafe code may break it
  temporarily, but must restore it before safe code can observe the value. Breaking it is
  not undefined behaviour by itself; it becomes undefined behaviour when code that relies
  on it runs.

The glossary's summary: data must always be valid, but it must be safe only when safe code
can see it. Its own example is a `&str` that is not UTF-8: valid (the Reference treats a
`str` like `[u8]`: initialised bytes), not safe, because `str` methods may assume UTF-8.

The validity rules, from the Reference ("Invalid values"):

| Type | Must be |
|---|---|
| `bool` | `0x00` or `0x01` |
| `char` | at most `char::MAX` and not a surrogate (`0xD800..=0xDFFF`) |
| integers, floats, raw pointers | initialised (not read from uninitialised memory) |
| `str` | initialised, like `[u8]` (UTF-8 is a safety invariant, not validity) |
| `fn` pointers | non-null |
| `!` | never exists |
| enums | a valid discriminant, with the fields of that variant valid |
| structs, tuples, arrays | every field or element valid |
| `&T`, `&mut T`, `Box<T>` | aligned, non-null, not dangling, pointing to a valid value (the last point is still debated) |
| wide pointers | metadata matching the type: a real vtable for `dyn Trait`, and a total size not above `isize::MAX` for references and boxes |
| `NonNull<T>`, `NonZero<T>` | inside the type's valid range (non-zero) |
| unions | not settled; values creatable in safe code are valid, and every value is valid if a field is zero-sized |

Uninitialised memory is invalid for every type with a restricted set of values. The only
places a program may hold uninitialised bytes are union fields (`MaybeUninit<T>` is a
union) and padding.

The program below has one type with a safety invariant of its own (`Ascii`), and one
`unsafe trait` whose implementations unsafe code is allowed to trust (`Slot`). Note what
each `SAFETY:` comment cites: the type's invariant, established by the constructors, and
the trait's promise, established by each `unsafe impl`.

```rust
/// Bytes that are all ASCII. The validity invariant is that of `&[u8]`; the safety
/// invariant, "every byte is below 0x80", is this type's own promise.
#[derive(Debug, Clone, Copy)]
pub struct Ascii<'a>(&'a [u8]);

impl<'a> Ascii<'a> {
    /// Checks the bytes once. The only constructor safe code can call.
    #[must_use]
    pub fn new(bytes: &'a [u8]) -> Option<Self> {
        bytes.is_ascii().then_some(Self(bytes))
    }

    /// Wraps bytes the caller has already checked.
    ///
    /// # Safety
    ///
    /// Every byte of `bytes` is below 0x80.
    #[must_use]
    pub unsafe fn new_unchecked(bytes: &'a [u8]) -> Self {
        // Free in release builds; catches a broken caller in every debug test run.
        debug_assert!(bytes.is_ascii(), "Ascii::new_unchecked: non-ASCII input");
        Self(bytes)
    }

    #[must_use]
    pub fn as_str(self) -> &'a str {
        // SAFETY: both constructors guarantee that every byte is ASCII, and ASCII is
        // valid UTF-8, which is what `from_utf8_unchecked` requires. The field is private,
        // so no code outside this module can replace it with other bytes.
        unsafe { std::str::from_utf8_unchecked(self.0) }
    }
}

/// A key that selects a slot of a fixed-size table.
///
/// # Safety
///
/// `slot` returns a value below `SLOTS` for every value of the type, on every call.
/// `Table` indexes without a bounds check because of this promise, so a wrong
/// implementation is undefined behaviour, not a wrong answer.
pub unsafe trait Slot: Copy {
    const SLOTS: usize;
    fn slot(self) -> usize;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Low,
    Mid,
    High,
}

// SAFETY: the match is exhaustive and returns 0, 1 or 2; `SLOTS` is 3.
unsafe impl Slot for Level {
    const SLOTS: usize = 3;
    fn slot(self) -> usize {
        match self {
            Level::Low => 0,
            Level::Mid => 1,
            Level::High => 2,
        }
    }
}

pub struct Table<K: Slot, V> {
    // Invariant: `values.len() == K::SLOTS`. Set by `new`, never changed.
    values: Box<[V]>,
    _key: std::marker::PhantomData<K>,
}

impl<K: Slot, V: Default> Table<K, V> {
    #[must_use]
    pub fn new() -> Self {
        let values = (0..K::SLOTS).map(|_| V::default()).collect();
        Self {
            values,
            _key: std::marker::PhantomData,
        }
    }
}

impl<K: Slot, V: Default> Default for Table<K, V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: Slot, V> Table<K, V> {
    #[must_use]
    pub fn get_mut(&mut self, key: K) -> &mut V {
        let index = key.slot();
        debug_assert!(index < self.values.len());
        // SAFETY: `K: Slot` promises `index < K::SLOTS`, and the field invariant says
        // `values.len() == K::SLOTS`. A safe trait could not be trusted for this.
        unsafe { self.values.get_unchecked_mut(index) }
    }
}

fn main() {
    let text = Ascii::new(b"order 42").expect("literal is ASCII");
    assert_eq!(text.as_str(), "order 42");
    assert!(Ascii::new("caf\u{e9}".as_bytes()).is_none());
    // SAFETY: the bytes are a literal checked by eye: all ASCII.
    let trusted = unsafe { Ascii::new_unchecked(b"ack") };
    assert_eq!(trusted.as_str(), "ack");

    let mut counts: Table<Level, u64> = Table::new();
    for level in [Level::High, Level::Low, Level::High] {
        *counts.get_mut(level) += 1;
    }
    assert_eq!(*counts.get_mut(Level::High), 2);
    assert_eq!(*counts.get_mut(Level::Mid), 0);
}
```

## 4. The undefined behaviour list, read for practice

The Reference's list, in its order, with what it means for code you will review. The
Reference warns that the list is not exhaustive, that it may grow or shrink, and that
there is no formal model of what unsafe code may do. It also notes that undefined
behaviour anywhere (including in C called through FFI) affects the whole program.

| Reference item | What causes it in practice | Found by |
|---|---|---|
| Data races | Two threads access one location without synchronisation, one of them writing; often a hand-written `unsafe impl Sync` | Miri, ThreadSanitizer (nightly), loom |
| Access through a dangling or misaligned pointer | Use after free; use after a `Vec` reallocated; reading a `u32` from a byte buffer at an odd offset | Miri, AddressSanitizer (nightly) |
| Out-of-bounds place projection | A field or index projection through a raw pointer that leaves the allocation | Miri |
| Breaking the aliasing rules | A `&mut` overlapping another live reference; writing through a pointer derived from `&T` | Miri (experimental models, see `references/aliasing-and-provenance.md`) |
| Mutating immutable bytes | Writing through `&T` to memory outside an `UnsafeCell`; writing to a promoted constant, an immutable `static`, or a string literal | Miri; rustc's `invalid_reference_casting` (deny) catches the cast pattern |
| Undefined behaviour through intrinsics | Reaching `unreachable_unchecked`; `assert_unchecked(false)`; overlapping ranges given to `copy_nonoverlapping` | Miri |
| Executing unsupported target features | Calling an AVX2 function on a CPU without AVX2 | nothing reports it on a machine that has the feature; detect the feature at run time before the call |
| Wrong call ABI, or unwinding through a frame that does not allow it | A declaration whose ABI differs from the definition; a C++ exception reaching Rust through an `extern "C"` declaration | not detected automatically; review the ABI strings (`references/ffi.md`) |
| Producing an invalid value | `transmute::<u8, bool>(2)`; an enum from an unchecked integer; `MaybeUninit::uninit().assume_init()` for an integer | Miri; rustc's `invalid_value` (warn) for the literal cases |
| Incorrect inline assembly | Clobbering a register not declared, breaking the stack rules of `asm!` | not detected |
| Violating assumptions of the runtime | `longjmp` across Rust frames that own values with destructors | not detected |

## 5. Writing the proof down

The rules of foundation 1 in `.claude/brainiac/rust.md`, with what makes them checkable:

- **One `// SAFETY:` comment per `unsafe` block, directly above it.** It names each
  obligation of each operation and why it holds at this point. Clippy's
  `undocumented_unsafe_blocks` (group `restriction`, off by default) enforces the
  placement: the comment must be on the lines just before the block, with nothing between.
- **One unsafe operation per block where practical.** A block that calls three unsafe
  functions needs three arguments; `multiple_unsafe_ops_per_block` (`restriction`) asks
  for a block each.
- **Every `unsafe fn` and `unsafe trait` has a `# Safety` section** listing the
  caller's or implementer's obligations. `missing_safety_doc` (`style`, on by default)
  warns on public `unsafe` functions without one.
- **Inside an `unsafe fn`, still write `unsafe` blocks.** In edition 2024
  `unsafe_op_in_unsafe_fn` warns by default when an unsafe operation in an `unsafe fn`
  body has no block of its own; it is allowed by default in older editions.
- **Check the precondition in debug builds.** `debug_assert!` costs nothing when debug
  assertions are off and turns a broken caller into a panic in every test run.
- **Cite invariants by name or number.** "Invariant 2" next to a field comment is a proof
  a reviewer can follow; "this is fine" is not.
- **Say what the block does *not* need.** When an argument is subtle, write why an
  obvious worry does not apply ("`u8` has alignment 1, so any address is aligned").

A crate that wants these enforced sets them in `Cargo.toml` (Cargo 1.74 or later, see
`.claude/rules/rust/coding-style.md`). Not compiled; key names checked against the Cargo book
and the Clippy lint list for 1.100:

```toml
[lints.rust]
unsafe_op_in_unsafe_fn = "deny"

[lints.clippy]
undocumented_unsafe_blocks = "deny"
multiple_unsafe_ops_per_block = "warn"
missing_safety_doc = "deny"
```

A crate with no `unsafe` at all says so with `unsafe_code = "forbid"` under `[lints.rust]`
instead (foundation 1). Since Rust 1.98 the `unsafe_code` lint also fires on every unsafe
attribute, `#[unsafe(no_mangle)]` included (release notes).

Other lints worth knowing, with their default level in 1.100:

| Lint | Default | Catches |
|---|---|---|
| `invalid_reference_casting` (rustc) | deny | casting `&T` to `&mut T` without interior mutability |
| `deref_nullptr` (rustc) | deny | dereferencing a literal null pointer |
| `invalid_value` (rustc) | warn | `mem::zeroed()` or `uninit().assume_init()` at a type that cannot be zero or uninitialised |
| `dangling_pointers_from_temporaries` (rustc) | warn | `CString::new(s)?.as_ptr()` and similar pointers to a dropped temporary |
| `dangling_pointers_from_locals` (rustc, Rust 1.91) | warn | returning a pointer to a local variable |
| `integer_to_ptr_transmutes` (rustc, Rust 1.91) | warn | `transmute::<usize, *const T>` |
| `static_mut_refs` (rustc) | deny in edition 2024 | any reference to a `static mut` (observed: an error on rustc 1.100.1) |
| `uninit_vec` (Clippy) | deny | `Vec::with_capacity(n)` followed by `set_len(n)` |
| `uninit_assumed_init` (Clippy) | deny | `MaybeUninit::uninit().assume_init()` |
| `mut_from_ref` (Clippy) | deny | a function returning `&mut` from a `&` argument |
| `not_unsafe_ptr_arg_deref` (Clippy) | deny | a safe public function that dereferences a raw pointer argument |
| `size_of_in_element_count` (Clippy) | deny | a byte count passed where an element count is expected |
| `transmute_ptr_to_ref` (Clippy) | warn | `transmute` where `&*ptr.cast()` says the same |
| `cast_ptr_alignment` (Clippy) | allow (`pedantic`) | casting to a pointer type with a larger alignment |

## 6. What changed recently

Version-sensitive facts that change what correct code looks like (release notes and edition
guide):

| Change | Since |
|---|---|
| `extern "C-unwind"` and the other `-unwind` ABIs | 1.71 |
| C string literals `c"..."` | 1.77 |
| A panic that would unwind out of an `extern "C"` function aborts the process | 1.81 |
| `&raw const` and `&raw mut`; `unsafe extern` blocks with `safe` and `unsafe` items; `unsafe(...)` attributes accepted in all editions | 1.82 |
| Strict and exposed provenance APIs (`addr`, `with_addr`, `map_addr`, `without_provenance`, `expose_provenance`, `with_exposed_provenance`) | 1.84 |
| Safe functions may carry `#[target_feature]` | 1.86 |
| Naked functions, written `#[unsafe(naked)]` | 1.88 |
| `&raw const` and `&raw mut` on a union field in safe code | 1.92 |
| Slice methods `assume_init_ref`, `assume_init_mut`, `assume_init_drop`, `write_copy_of_slice` on `[MaybeUninit<T>]` | 1.93 |
| Conversions between `[MaybeUninit<T>; N]` and `MaybeUninit<[T; N]>` | 1.95 |
| Edition 2024 (1.85): `unsafe extern` required; `no_mangle`, `export_name`, `link_section` must be written `unsafe(...)`; `unsafe_op_in_unsafe_fn` warns; `static_mut_refs` denies; `env::set_var`, `env::remove_var` and `CommandExt::before_exec` are `unsafe` | edition 2024 |
| C-variadic function definitions | 1.99 |
| Contents of an `UnsafeCell` may be accessed without going through `get`; the Reference stops recommending one pattern that matches a union field together with a tag | 1.99 |
| `std::mem::DropGuard`; `std::mem::conjure_zst`; `UnsafeCell::replace`, `as_ref_unchecked`, `as_mut_unchecked`; never type fallback to `!` in every edition; `aligned_fields_in_packed` deny lint | 1.100 |

The never-type change matters to unsafe code in particular: where an expression's type was
inferred only from a diverging branch, it used to fall back to `()` and now falls back to
`!`. rustc's `never_type_fallback_flowing_into_unsafe` lint (deny by default) exists because
an unsafe call such as `mem::zeroed()` inferred at `!` is immediate undefined behaviour.
Give such calls an explicit type.

## 7. Global state

- **`static mut`**: in edition 2024 any reference to one is an error by default. Prefer an
  immutable `static` of a type with interior mutability (an atomic, `OnceLock`, `Mutex`).
  Where a `static mut` is still needed (a buffer shared with C, a single-threaded embedded
  target), access it through `&raw const` / `&raw mut` and argue the absence of
  overlapping access globally, which is exactly why the edition guide discourages it.
- **The process environment**: `std::env::set_var` and `remove_var` are `unsafe` in edition
  2024 because, on some platforms, modifying the environment while another thread reads it
  is unsound. Call them only before any other thread exists, or not at all: pass
  configuration as values.

## 8. Sources

- Rust Reference: Unsafety; The `unsafe` keyword; Behavior considered undefined; External
  blocks; Attributes (unsafe attributes); Static items.
- Rustonomicon: Meet Safe and Unsafe; How Safe and Unsafe Interact; What Unsafe Can Do;
  Working with Unsafe; Leaking.
- Unsafe Code Guidelines, glossary: soundness, undefined behaviour, validity and safety
  invariant.
- Edition guide, Rust 2024: unsafe extern blocks, unsafe attributes,
  `unsafe_op_in_unsafe_fn` warning, disallow references to static mut, newly unsafe
  functions, never type fallback change.
- Rust release notes 1.71 to 1.100.1; rustc lint listing (allowed, warn and deny by
  default); Clippy lint list (stable).
- `std::str::from_utf8_unchecked`, `std::slice::get_unchecked_mut`.
