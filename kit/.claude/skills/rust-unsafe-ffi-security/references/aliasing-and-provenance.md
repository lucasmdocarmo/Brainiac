# Aliasing, provenance and raw pointers

What the language has decided about aliasing, what Miri's two models add, how raw pointers
and references may be mixed, and how to keep a pointer's provenance. Checked on 2026-11-30
against the Rust Reference, the `std::ptr`, pointer, `NonNull`, `Box`, `Vec` and
`UnsafeCell` documentation for Rust 1.100.0, and the Miri README. Every program here was
run on the Rust Playground (stable 1.100.1, edition 2024) and under Miri with both
aliasing models; the results quoted are from those runs.

## 1. What is decided

The Reference states that the exact aliasing rules are not determined yet, and gives the
principles that hold now:

- A `&T` points to memory that is not mutated while the reference is live, except memory
  inside an `UnsafeCell`.
- A `&mut T` points to memory that no pointer not derived from it reads or writes, and that
  no other reference points to, while it is live. No exceptions.
- A `Box<T>` is treated like a `&'static mut T` for these rules.
- The rules apply to references stored in private fields too, and to references passed in
  fields of compound types (not behind further indirection).

When is a reference "live"? Not longer than the lifetime the borrow checker gave it; at
every dereference or reborrow; whenever it is passed to or returned from a function; and,
when passed to a function, for at least the whole call (except a `&T` to memory with an
`UnsafeCell`). That last rule is why a function holding a `&mut` argument may assume no
other pointer touches that memory until it returns.

The `std::ptr` documentation adds the rule for mixing the two kinds of access: a pointer
obtained by casting a reference stays valid while the allocation is live and no reference
is used to access the same memory. Reference and pointer accesses cannot be interleaved.

## 2. Stacked Borrows and Tree Borrows are Miri's models

Miri checks aliasing against one of two experimental models. Stacked Borrows is the
default; `-Zmiri-tree-borrows` selects Tree Borrows. Neither is the language definition.
The Miri README calls Tree Borrows even more experimental than Stacked Borrows, and says
the eventual model of Rust is likely to be stricter than Tree Borrows, which is much less
likely with Stacked Borrows. So:

> Write code that both models accept. When only Tree Borrows accepts it, treat the code as
> wrong until the language decides otherwise.

The Rust Playground's Miri runs either model. Three measured cases show where the models
agree and where they do not.

**Stacked Borrows rejects, Tree Borrows accepts.** A raw pointer to a local, then a new
`&mut` made from the local itself (not from the pointer), then a write through the old
pointer:

```rust
fn main() {
    let mut x = 0_i32;
    let p = &raw mut x; // a raw pointer to `x`
    let r = &mut x; // a new `&mut x`, made from `x` itself, not from `p`
    *r = 1;
    // SAFETY (claimed): `p` points to the live local `x`, which is aligned.
    unsafe { *p = 2 };
    println!("{x}");
}
```

Stacked Borrows reports that the pointer's tag "was later invalidated ... by a Unique
retag" at `let r = &mut x;`. Tree Borrows accepts the program, because `r` is never used
after the write through `p`. Both models accept the program once everything comes from
one origin: finish with `r`, then make the pointer from it (`let p = &raw mut *r;`) and
use only `p` from there on (run under both), or do not create `r` at all.

**Both reject: a pointer into your own field.** This is a real bug class, and Clippy does
not report it:

```rust
struct Writer {
    data: [u8; 4],
    cursor: *mut u8,
}

impl Writer {
    fn start(&mut self) {
        self.cursor = self.data.as_mut_ptr();
    }
    fn clear_first(&mut self) {
        self.data[0] = 0;
    }
    fn put(&mut self, byte: u8) {
        // SAFETY (claimed): `cursor` points into `data`, which is still alive.
        unsafe { self.cursor.write(byte) };
    }
}

fn main() {
    let mut w = Writer {
        data: [9; 4],
        cursor: std::ptr::null_mut(),
    };
    w.start();
    w.clear_first();
    w.put(7);
    println!("{:?}", w.data);
}
```

Under Stacked Borrows, the pointer stored by `start` is invalidated by the function-entry
retag of `&mut self` in `clear_first`; under Tree Borrows, it becomes "Disabled" by the
write `self.data[0] = 0`. Either way the write in `put` is undefined behaviour. A struct
that keeps a raw pointer into itself while still being used through `&mut self` cannot be
correct. Store an offset instead, and the problem and the `unsafe` disappear:

```rust
#![forbid(unsafe_code)]

/// The same writer without a pointer into itself: it stores an offset, and every
/// access goes through `&mut self`, so there is nothing for a borrow to invalidate.
struct Writer {
    data: [u8; 4],
    cursor: usize,
}

impl Writer {
    fn start(&mut self) {
        self.cursor = 0;
    }
    fn clear_first(&mut self) {
        self.data[0] = 0;
    }
    fn put(&mut self, byte: u8) -> Option<()> {
        *self.data.get_mut(self.cursor)? = byte;
        self.cursor += 1;
        Some(())
    }
}

fn main() {
    let mut w = Writer {
        data: [9; 4],
        cursor: 0,
    };
    w.start();
    w.clear_first();
    assert_eq!(w.put(7), Some(()));
    assert_eq!(w.data, [7, 9, 9, 9]);
}
```

**Both accept: reads through the parent.** Taking a shared reference to `x` after
`let p = &mut x as *mut u32;` does not by itself invalidate `p` in either model, and reading
through `p` afterwards is accepted by both. What Stacked Borrows rejects is *using* a `&mut`
made from `p` after `p` itself has been read in between; Tree Borrows accepts that too.
(A skill pack used as input for this kit labelled the first two sequences as violations;
both models accept them. The log of this skill lists the runs.)

## 3. Rules for mixing references and raw pointers

- **One origin per access path.** Derive the raw pointers you will use from one reference
  or one allocation, use only those while they are in use, and only then go back to
  references. Do not take a pointer, make a new `&mut` from the original place, and then use
  the old pointer.
- **Use `&raw const` and `&raw mut` (Rust 1.82) for a pointer to a place.** The Reference
  requires them, instead of `&` or `&mut`, whenever the place may be unaligned or hold an
  invalid value, or when creating a reference would assert something untrue about aliasing.
  `&mut x as *mut T` first creates a `&mut`, with all its assertions.
- **Know which standard methods create references.** `Vec::as_mut_ptr` and `as_ptr` are
  documented not to create a reference to the elements, so pointers from them stay valid
  when mixed with each other. Indexing, iterating, `as_mut_slice` and anything that
  reallocates may invalidate them.
- **A `Box` asserts uniqueness like `&mut`.** The `Box` documentation: raw pointers derived
  from a box may not be used after the box has been mutated through, moved, or borrowed as
  `&mut`. Turn the box into a raw pointer (`Box::into_raw`) for as long as raw pointers
  are in use, and back with `Box::from_raw` at the end.
- **`UnsafeCell` is the only way to write through a shared reference.** `&mut UnsafeCell<T>`
  is not special: it must be unique like any `&mut`. Since Rust 1.99 the contents of an
  `UnsafeCell` may be accessed without going through `get`. Concurrency rules for cells are
  in `.claude/skills/rust-lock-free-concurrency/references/memory-model-and-atomics.md`.
- **A raw pointer stored in a struct is a lifetime the compiler cannot see.** Tie it to a
  lifetime with `PhantomData<&'a T>` where possible (see
  `references/drop-variance-panic-safety.md`), or own what it points to.

## 4. Pointer arithmetic, alignment, null and zero sizes

- **`add` and `offset` are `unsafe` even without a dereference.** For a non-zero offset,
  the pointer must come from an allocation and the whole range from the pointer to the
  result must lie inside it; one past the end is allowed (`v.as_ptr().add(v.len())` is
  always fine). `wrapping_add` and `wrapping_offset` are safe for any count; the result
  "remembers" the original allocation and may be used only to access that allocation.
- **`offset_from`** needs both pointers derived from the same allocation.
- **Alignment.** Dereferencing, `read`, `write` and creating a reference need an aligned
  pointer. For bytes received from outside, use `read_unaligned`, or better, a parser or the
  `zerocopy`/`bytemuck` checks in
  `.claude/skills/rust-memory-allocators/references/layout-and-zero-copy.md`.
  `pointer::is_aligned` (Rust 1.79) checks at run time.
- **Null and dangling are different properties.** A non-null pointer may still dangle.
  `NonNull<T>` encodes only non-null; it is also covariant in `T` where `*mut T` is
  invariant, which matters for soundness (`references/drop-variance-panic-safety.md`).
- **Zero-sized accesses.** The `std::ptr` documentation: every non-null pointer is valid for
  an access of size zero. References and slices must still be non-null and aligned even
  when empty: `slice::from_raw_parts` documents this and recommends `NonNull::dangling()`
  for empty slices. A slice's pointer may therefore be dangling: never hand an empty
  slice's pointer to C without checking (`references/ffi.md`).

## 5. Provenance

A pointer is not just an address. The `std::ptr` documentation: a pointer value has an
address and a provenance, the permission to access some memory, with a spatial part
(which addresses), a temporal part (until when) and a mutability part. Provenance is
inherited by every pointer derived from the original one, can shrink (a field or a
subslice) but never grow, and two adjacent provenances cannot be merged. Accessing memory
through a pointer without provenance over it is undefined behaviour, even if the address
is right. Pointer comparison ignores provenance.

Two sets of APIs, both stable since Rust 1.84:

| Need | Strict provenance (preferred) | Exposed provenance |
|---|---|---|
| The address as an integer, for hashing, alignment, tagging | `ptr.addr()` | `ptr.expose_provenance()` (what `ptr as usize` does) |
| An address change that keeps the permission | `ptr.with_addr(a)`, `ptr.map_addr(f)` | not needed |
| A pointer from an integer alone | not possible: there is no provenance to give it | `ptr::with_exposed_provenance(a)` (what `a as *const T` does) |
| A sentinel that is never dereferenced | `ptr::without_provenance(a)` | not needed |

The documentation calls exposed provenance's semantics "much less solid" and says it will
not work well with Miri or CHERI; use it only where an integer really must become a
pointer: memory-mapped registers (always considered exposed), or a pointer that a C API
stores as an integer type and hands back. `-Zmiri-strict-provenance` makes Miri stop at
any integer-to-pointer cast. `AtomicPtr`, not `AtomicUsize`, is the type for a pointer
updated atomically.

A tagged pointer done with strict provenance. The flag lives in a bit that alignment
guarantees is zero, and every address change goes through `map_addr`:

```rust
/// An owned `Box<u64>` with one flag stored in the lowest bit of its pointer.
///
/// Strict provenance: the address is changed only with `map_addr`, which keeps the
/// pointer's provenance, so the untagged pointer may still read and free the box.
pub struct TaggedBox {
    // Invariant: with bit 0 cleared, this is the pointer `Box::into_raw` returned, and
    // only `drop` frees it. `u64` is 8-aligned, so bit 0 of that pointer is always 0.
    ptr: *mut u64,
}

const FLAG: usize = 1;
const _: () = assert!(align_of::<u64>() > FLAG);

impl TaggedBox {
    #[must_use]
    pub fn new(value: u64, flag: bool) -> Self {
        let raw = Box::into_raw(Box::new(value));
        Self {
            ptr: raw.map_addr(|addr| addr | usize::from(flag)),
        }
    }

    #[must_use]
    pub fn flag(&self) -> bool {
        self.ptr.addr() & FLAG != 0
    }

    fn untagged(&self) -> *mut u64 {
        self.ptr.map_addr(|addr| addr & !FLAG)
    }

    #[must_use]
    pub fn get(&self) -> u64 {
        // SAFETY: the untagged pointer is the live, aligned box (invariant) and keeps its
        // provenance; nothing writes to the value while `&self` is held.
        unsafe { self.untagged().read() }
    }
}

impl Drop for TaggedBox {
    fn drop(&mut self) {
        // SAFETY: the untagged pointer is the one `Box::into_raw` returned, with the same
        // provenance, and it is freed here once: `drop` runs once per value.
        drop(unsafe { Box::from_raw(self.untagged()) });
    }
}

fn main() {
    let on = TaggedBox::new(41, true);
    let off = TaggedBox::new(7, false);
    assert!(on.flag() && !off.flag());
    assert_eq!(on.get() + 1, 42);
    assert_eq!(off.get(), 7);

    // A pointer without provenance is a valid sentinel value. It may be compared and
    // printed, never dereferenced: it has permission to access no memory.
    let sentinel: *const u64 = std::ptr::without_provenance(usize::MAX);
    assert!(!sentinel.is_null());
}
```

## 6. Sources

- Rust Reference: Behavior considered undefined (aliasing, dangling, misaligned places);
  Operator expressions (raw borrow operators).
- `std::ptr` module documentation (Safety, Provenance, Strict and Exposed Provenance);
  primitive pointer methods `add`, `wrapping_add`, `offset_from`, `is_aligned`,
  `read_unaligned`, `addr`, `map_addr`; `NonNull`; `std::boxed` (Considerations for unsafe
  code); `Vec::as_mut_ptr`; `UnsafeCell` (aliasing rules); `slice::from_raw_parts`.
- Miri README: Stacked Borrows and Tree Borrows flags, `-Zmiri-strict-provenance`.
- Rust release notes 1.82, 1.84, 1.99.
