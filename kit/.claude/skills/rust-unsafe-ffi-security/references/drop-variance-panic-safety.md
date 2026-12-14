# Variance, `PhantomData`, drop check and panic safety

The parts of a sound abstraction that the type checker computes from your fields, and the
part it cannot check at all: what happens when code you call panics. Checked on 2026-11-30
against the Rust Reference (subtyping and variance, destructors, panic), the Rustonomicon
(subtyping, `PhantomData`, drop check, exception safety, leaking) and the standard library
documentation (`NonNull`, `Drop`, `std::pin`, `catch_unwind`, `UnwindSafe`, `DropGuard`) for
Rust 1.100.0. The programs were run on the Rust Playground (stable 1.100.1, edition 2024)
and under Miri with Stacked Borrows and with Tree Borrows; the one that is meant to fail
says so.

## 1. Variance is a soundness property

For a type with lifetime or type parameters, variance says when `F<A>` may be used where
`F<B>` is expected. The Reference's table for the building blocks of unsafe types:

| Type | Variance in `T` |
|---|---|
| `&'a T`, `*const T`, `NonNull<T>`, `Box<T>`, `Vec<T>`, `PhantomData<T>`, `fn() -> T` | covariant |
| `&'a mut T`, `*mut T`, `UnsafeCell<T>`, `Cell<T>` and every other interior-mutable type | invariant |
| `fn(T)` | contravariant |

A struct takes its variance from its fields. Raw-pointer types therefore get a variance
from whatever pointer type the author happened to pick, and the choice matters:

- **Covariant** is right for a type that owns or reads `T` (`Vec`, `Box`, an iterator):
  a `MyVec<&'static str>` may be used as a `MyVec<&'a str>`. This is why `NonNull<T>` is
  covariant and recommended for owning containers.
- **Invariant** is required for a type that lets a `T` be written through a shared
  reference, or through any path that a covariant coercion can reach. Otherwise a value with
  a shorter lifetime can be stored where a longer one is promised.

The program below is wrong in exactly that way. It compiles without a warning, and Clippy
is silent:

```rust
use std::ptr::NonNull;

/// A shared slot that can be overwritten through `&self`. UNSOUND: `NonNull<T>` makes
/// `Slot<T>` covariant in `T`, and `set` writes a `T` through a shared reference.
pub struct Slot<T> {
    ptr: NonNull<T>,
}

impl<T: Copy> Slot<T> {
    pub fn new(value: T) -> Self {
        Self {
            ptr: NonNull::from(Box::leak(Box::new(value))),
        }
    }
    pub fn set(&self, value: T) {
        // SAFETY (claimed): `Slot` is not `Sync`, and no reference to the value escapes.
        unsafe { self.ptr.as_ptr().write(value) };
    }
    pub fn get(&self) -> T {
        // SAFETY (claimed): as above.
        unsafe { self.ptr.as_ptr().read() }
    }
}

impl<T> Drop for Slot<T> {
    fn drop(&mut self) {
        // SAFETY: the pointer came from `Box::leak` and is freed once.
        drop(unsafe { Box::from_raw(self.ptr.as_ptr()) });
    }
}

fn store<'a>(slot: &Slot<&'a str>, text: &'a str) {
    slot.set(text);
}

fn main() {
    let slot: Slot<&'static str> = Slot::new("static");
    {
        let local = String::from("short-lived");
        // Accepted because `&Slot<&'static str>` coerces to `&Slot<&'_ str>`.
        store(&slot, &local);
    }
    // `get` now returns a `&'static str` that points into the freed `local`.
    println!("{}", slot.get());
}
```

Miri, with either aliasing model: "Undefined Behavior: constructing invalid value of type
&str: encountered a dangling reference (use-after-free)" in `get`. Run natively, the program
printed freed memory (the Playground could not even return its output). The fix is one
field that makes `Slot` invariant in `T`, as `Cell<T>` is:

```rust,ignore
pub struct Slot<T> {
    ptr: NonNull<T>,
    // Invariant in `T`, as `Cell<T>` is: forbids the coercion that broke the slot.
    _invariant: std::marker::PhantomData<std::cell::Cell<T>>,
}
```

With that field, the same `main` is rejected at compile time: rustc 1.100.1 reports
E0597, "`local` does not live long enough", at `store(&slot, &local)`. (Block marked
`ignore`: it is the struct of the program above with the field added; the whole program
was compiled to obtain the error.) The `NonNull` documentation gives the same advice: add
`PhantomData<Cell<T>>` or `PhantomData<&'a mut T>` when a type exposes mutation of `T`.

## 2. `PhantomData` says what the fields do not

`PhantomData<X>` is zero-sized and makes the compiler treat the type as if it held an `X`,
for variance, for the auto traits (`Send`, `Sync`, `Unpin`, `UnwindSafe`) and for drop
check. The Rustonomicon has the full table; the cases unsafe code needs:

| The type logically | Add | Effect |
|---|---|---|
| holds `&'a T` it got from a raw pointer (an iterator over a buffer) | `PhantomData<&'a T>` | ties the type to `'a`; covariant; `Send` and `Sync` as for `&T` |
| holds `&'a mut T` | `PhantomData<&'a mut T>` | ties to `'a`; invariant in `T` |
| writes `T` through `&self` | `PhantomData<Cell<T>>` or `PhantomData<fn(T) -> T>` | invariant in `T` |
| must not be sent or shared across threads | `PhantomData<*mut ()>` | `!Send` and `!Sync` |
| must not move once pinned | `PhantomPinned` | `!Unpin` (`PhantomData` cannot do this) |
| owns `T` values | `PhantomData<T>`, or nothing if the type implements `Drop` | see section 3 |

Auto traits follow the fields. A type built on `NonNull<T>` or `*mut T` is neither `Send`
nor `Sync` until an `unsafe impl` says so, and that impl must state its bounds
(`unsafe impl<T: Send> Send for MiniVec<T>`); see
`.claude/skills/rust-lock-free-concurrency/references/memory-model-and-atomics.md` for how
to choose them.

## 3. Drop check

When a value is dropped, its destructor may use what it borrows. The drop checker
therefore requires that data borrowed by a value with a `Drop` impl strictly outlives the
value. A generic `impl<T> Drop for MyVec<T>` makes the checker assume the destructor may
use the `T`s, which is the safe assumption.

The Rustonomicon corrects an old belief here: once a type has a `Drop` impl, adding
`PhantomData<T>` to say "I own `T`s" changes nothing for drop check (since RFC 1238), though
it still changes variance and auto traits. It matters for drop check only in the edge case
of a type with drop glue but no `Drop` impl of its own. The standard library uses an
unstable, unsafe attribute, `#[may_dangle]`, to relax the check for its collections; it is
not available on stable Rust, so a hand-written collection is somewhat stricter for its
users than `Vec`, and that is fine.

## 4. Panic safety

The Rustonomicon distinguishes two levels. *Minimal* exception safety: a panic never leads
to undefined behaviour. *Maximal*: a panic also leaves no observably inconsistent state.
Unsafe code must always be minimally exception-safe, because a panic can come from any call
into code it does not control: a closure, `Clone::clone`, `Ord::cmp`, `Drop::drop`, an
arithmetic operation with overflow checks on, an index.

The method: find every point between "invariant broken" and "invariant restored" where
foreign code runs, and make each one safe to leave early. Four techniques, all used in
`references/worked-examples.md` and in the programs of this skill:

1. **Re-establish the invariant after each step.** `MiniVec::push` writes the value, then
   increments `len`: at no point does `len` claim a slot that is not initialised.
2. **Leak amplification.** Before moving values out, make the container claim none of them
   (`set_len(0)` or `len = 0`). If foreign code panics in the middle, the remaining values
   leak, which is safe, instead of being dropped twice, which is not. `Vec::drain` does this,
   and so does `MiniVec::retain`.
3. **A guard whose `Drop` repairs the state.** It runs on the normal path and during
   unwinding. `MiniVec::retain` uses a small struct (`Backshift`) that moves the unvisited
   tail down and sets the length; `try_array` in `references/uninit-transmute-layout.md`
   uses `std::mem::DropGuard` (Rust 1.100), which runs a closure on a value when dropped and
   is cancelled with `DropGuard::dismiss`.
4. **Count before you drop.** A destructor can panic too. In `retain`, the element is
   counted as processed and deleted *before* `drop_in_place` runs, so the guard never visits
   it again. The `Drop` documentation: a value whose destructor panicked is still considered
   dropped and must not be dropped again.

Two more rules:

- **Do not panic in `Drop`.** The `Drop` documentation: a panic in a destructor that runs
  during unwinding (a "double panic") will likely abort the program.
- **`catch_unwind` is not a correctness tool.** It needs the closure to be `UnwindSafe`;
  `AssertUnwindSafe` is the caller's statement that observing broken state after a panic is
  acceptable. It catches only unwinding panics: with `panic = "abort"` nothing is caught.
  Its legitimate uses are boundaries: a thread or task root, a request handler that must
  answer, and every function called from C (`references/ffi.md`). `Mutex` poisoning is the
  standard library's way of reporting maximal-safety violations to the next user.

## 5. Re-entrancy

A callback may call back into the API that called it, and a user-supplied `Drop` may run
while your method is in the middle of an update. `RefCell` turns this into a panic at run
time ("already borrowed"); raw-pointer code has no such check. Two ways to stay sound:

- **Hold no reference derived from a raw pointer across a call into foreign code**, or
  re-derive it after the call. Prefer APIs that take `&mut self`, so the borrow checker
  rules out re-entry through the same value.
- **Restrict what foreign code can do.** The intrusive list in
  `references/worked-examples.md` copies values out only for `T: Copy`, because a copy runs
  no user code, and allocates before walking, so that not even an allocator runs during the
  walk.

## 6. `Pin` and the drop guarantee

`Pin<P>` promises that the pointee will not move until it is dropped, for types that are
not `Unpin`. The `std::pin` documentation adds the *drop guarantee*: the memory of a pinned
value is not reused or invalidated before its `drop` has run. Safe code cannot break it:
a pinned stack value is dropped at the end of its scope, a pinned box frees its memory only
after dropping. Unsafe code that manages memory itself must call `ptr::drop_in_place` before
reusing it. `mem::forget` of a pinned box leaks the memory, which keeps the promise.

This is what makes self-registering structures (intrusive lists, wait queues, timers that
other code points into) sound: the element's destructor removes it from the structure, and
the drop guarantee ensures that destructor runs before anyone can reuse its address.

## 7. Sources

- Rust Reference: Subtyping and variance; Destructors; Panic.
- Rustonomicon: Subtyping and Variance; `PhantomData`; Drop Check; Leaking; Unwinding;
  Exception Safety.
- `std::ptr::NonNull` (covariance and when to add `PhantomData`); `std::ops::Drop` (Panics);
  `std::pin` (Drop guarantee); `std::panic::catch_unwind`, `UnwindSafe`, `AssertUnwindSafe`;
  `std::mem::DropGuard`.
