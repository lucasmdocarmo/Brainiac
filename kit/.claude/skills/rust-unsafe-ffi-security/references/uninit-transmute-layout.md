# Uninitialised memory, `transmute`, layout and unions

The four places where unsafe code reinterprets bytes, and what each one requires. Checked
on 2026-11-30 against the standard library documentation (`MaybeUninit`, `ManuallyDrop`,
`mem::transmute`, `mem::zeroed`, `std::option`, `std::boxed`), the Rust Reference (type
layout, unions, invalid values), the Rustonomicon (transmutes, uninitialised memory, other
representations) and the release notes, for Rust 1.100.0. The programs were run on the
Rust Playground (stable 1.100.1, edition 2024), are clean under Clippy and, where they
contain `unsafe`, under Miri with Stacked Borrows and with Tree Borrows.

How to fill a `Vec`'s spare capacity without zeroing it first, and layout for the cache
(field order, padding, `repr(packed)`, `repr(align)`, `zerocopy`, `bytemuck`), are in
`.claude/skills/rust-memory-allocators/references/preallocation.md` and
`.claude/skills/rust-memory-allocators/references/layout-and-zero-copy.md`. This file
covers what those leave to it.

## 1. `MaybeUninit<T>`

What the documentation guarantees:

- It has the same size, alignment and call ABI as `T`, and is FFI-safe when `T` is. A type
  *containing* a `MaybeUninit<T>` field need not have the layout of the same type with a `T`
  field, and niches are lost: `Option<bool>` is 1 byte, `Option<MaybeUninit<bool>>` 2.
- It has no validity requirement: any bytes, initialised or not, are a valid
  `MaybeUninit<T>`. Moving or copying one preserves every non-padding byte of `T`,
  provenance included.
- `assume_init` asserts that the value is a valid `T`. Calling it on memory that is not
  fully initialised is undefined behaviour at once, whatever happens to the value later:
  for a `bool`, a reference, and even an integer (an integer must not come from
  uninitialised memory).

Rules that follow:

- **Write, then assume.** Write through `MaybeUninit::write` (which does not drop the old
  contents) or a raw pointer, never by assigning through a `&mut T` to uninitialised
  memory: assignment drops the old value, and there is none.
- **Track what is initialised.** A partially built array or buffer needs a count, and a plan
  for what happens to the initialised prefix on an early return or a panic.
- **Use the slice and array helpers.** `[const { MaybeUninit::uninit() }; N]` (inline
  `const`, Rust 1.79) builds the array; `assume_init_drop`, `assume_init_ref`,
  `assume_init_mut`, `write_copy_of_slice` and `write_clone_of_slice` work on
  `[MaybeUninit<T>]` (Rust 1.93); `[MaybeUninit<T>; N]` and `MaybeUninit<[T; N]>` convert
  into each other with `From` (Rust 1.95).
- **Large values on the heap without a stack copy:** `Box::new_uninit` (Rust 1.82), then
  `Box<MaybeUninit<T>>::write` (Rust 1.87).
- **`mem::zeroed`** is only correct for types for which all-zero bytes are valid: integers,
  floats, raw pointers, and the `Option` types the standard library documents as zero for
  `None` (section 4). It is undefined behaviour for references, `NonZero`, `bool`-like
  enums without a zero discriminant and `!`. rustc's `invalid_value` lint (warn) catches the
  literal cases. `mem::uninitialized` is deprecated: never use it.

The program builds an array from a fallible function. A guard (`std::mem::DropGuard`,
Rust 1.100) owns the borrow of the slots and the count; if the function returns an error
or panics, the guard drops exactly the initialised prefix. Under Miri, a leaked or doubly
dropped `String` on either failure path would be reported; none is.

```rust
use std::mem::{DropGuard, MaybeUninit};
use std::panic;

/// Builds `[T; N]` from a fallible function, without `T: Default` and without a `Vec`.
///
/// If `make` returns an error or panics, the elements already built are dropped:
/// none is leaked and none is dropped twice.
pub fn try_array<T, E, const N: usize>(
    mut make: impl FnMut(usize) -> Result<T, E>,
) -> Result<[T; N], E> {
    let mut slots = [const { MaybeUninit::<T>::uninit() }; N];
    // The guard owns the borrow of the slots and the count initialised so far. Dropped
    // early (by `?` or by unwinding), it drops exactly that prefix.
    let mut guard = DropGuard::new((&mut slots, 0_usize), |(slots, done)| {
        // SAFETY: the first `done` slots were written by the loop below and not moved out.
        unsafe { slots[..done].assume_init_drop() };
    });
    for index in 0..N {
        let value = make(index)?;
        let (slots, done) = &mut *guard;
        slots[index].write(value);
        *done += 1;
    }
    DropGuard::dismiss(guard);
    // SAFETY: the loop ran to the end, so all N slots are initialised; dismissing the
    // guard means nothing else will drop them.
    Ok(unsafe { MaybeUninit::from(slots).assume_init() })
}

fn main() {
    let built: Result<[String; 3], ()> = try_array(|i| Ok(format!("slot {i}")));
    assert_eq!(built.expect("no error path taken")[2], "slot 2");

    let failed: Result<[String; 3], usize> =
        try_array(|i| if i == 2 { Err(i) } else { Ok(i.to_string()) });
    assert_eq!(failed, Err(2));

    let panicked = panic::catch_unwind(|| {
        try_array::<String, (), 3>(|i| {
            assert!(i < 1, "make failed at {i}");
            Ok(i.to_string())
        })
    });
    assert!(panicked.is_err());
    // Under Miri, a leaked or doubly dropped String in either failure path is reported.
}
```

## 2. `ManuallyDrop<T>` and `mem::forget`

- `ManuallyDrop<T>` has the layout of `T` and stops the compiler from dropping the value.
  Taking the value out (`ManuallyDrop::take`) and dropping it in place
  (`ManuallyDrop::drop`) are `unsafe`: the wrapper no longer knows whether the value is
  still there, so using it afterwards is a use after free.
- Use it to control drop order (a field that must outlive another during `drop`), or to
  hand ownership to something that will free it (a `Vec`'s parts given to C and later
  rebuilt with `Vec::from_raw_parts` on the same allocator).
- `mem::forget` is safe. Unsafe code must stay sound when a value is forgotten
  (`references/unsafe-contract.md` section 2). Prefer `DropGuard::dismiss` to forgetting a
  guard: it returns the value and drops what the closure captured.

## 3. `transmute`

The contract, from the documentation: both types must have the same size (checked at
compile time); the bits must be a valid value of *both* types; it is a by-value copy, so
the alignment of the value itself is never a problem, but a transmuted pointer must point
to memory aligned for its new pointee type; padding is not preserved. The Rustonomicon
adds: transmuting `&T` to `&mut T` is always undefined behaviour; transmuting to a
reference without an explicit lifetime produces an unbounded lifetime; and layouts must
match, which is only defined for `repr(C)` and `repr(transparent)` types (`Vec<i32>` and
`Vec<u32>` may lay out their fields differently).

Integers and pointers do not mix through `transmute`: integer-to-pointer is "a largely
unspecified operation" and memory accesses through the result are currently undefined
behaviour; pointer-to-integer in a `const` context is undefined behaviour. rustc warns on
the first with `integer_to_ptr_transmutes` (Rust 1.91). Use `addr`, `with_addr` and the
exposed-provenance functions (`references/aliasing-and-provenance.md`).

The most common misuse is extending a lifetime. The documentation shows it as the extreme
case ("advanced, very unsafe"); in a review, a `transmute` whose source and target differ
only in a lifetime needs the strongest proof in the change, or a redesign.

Almost every `transmute` has a safe replacement:

| Instead of `transmute` for | Use |
|---|---|
| float bits | `f32::from_bits`, `f64::to_bits` |
| bytes to an integer | `u32::from_le_bytes`, `from_be_bytes`, `from_ne_bytes` |
| a slice prefix to an array | `<[u8; 4]>::try_from(&bytes[..4])` |
| a pointer to another pointer type | `ptr.cast::<U>()`, `cast_const`, `cast_mut` |
| an integer from C to an enum | a `TryFrom` with a `match` and an error for unknown values |
| bytes to a plain struct | `zerocopy` or `bytemuck`, which check size, alignment and validity |
| a raw pointer to a reference | `&*ptr` with a `SAFETY` comment (Clippy `transmute_ptr_to_ref`) |

Lints: `missing_transmute_annotations` (Clippy, warn) asks for the turbofish
`transmute::<Src, Dst>` so that inference cannot pick a type; `eager_transmute` (Clippy,
deny); `transmute_undefined_repr` (Clippy, `nursery`, off by default) flags transmutes
between types without a defined layout; rustc's `unnecessary_transmutes` (warn) points to
the safe function. `transmute_copy` drops even the size check: avoid it.

```rust
use std::ffi::c_int;
use std::num::NonZero;
use std::ptr::NonNull;

/// A status code received from C as an integer. Never transmute it: a value outside the
/// listed discriminants would be an invalid enum value, which is immediate UB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum Status {
    Ready = 0,
    Busy = 1,
    Failed = -1,
}

impl TryFrom<c_int> for Status {
    type Error = c_int;
    fn try_from(raw: c_int) -> Result<Self, c_int> {
        match raw {
            0 => Ok(Self::Ready),
            1 => Ok(Self::Busy),
            -1 => Ok(Self::Failed),
            other => Err(other),
        }
    }
}

/// A newtype with the same layout and call ABI as its field, so it can appear in an
/// `extern "C"` signature where C has a plain `uint32_t`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(transparent)]
pub struct OrderId(u32);

type Callback = extern "C" fn(c_int) -> c_int;

// The null-pointer optimisation, as the `std::option` documentation guarantees it:
// `Option<T>` has the size, alignment and call ABI of `T` for these types.
const _: () = assert!(size_of::<Option<&u64>>() == size_of::<&u64>());
const _: () = assert!(size_of::<Option<NonNull<u64>>>() == size_of::<*mut u64>());
const _: () = assert!(size_of::<Option<Callback>>() == size_of::<Callback>());
const _: () = assert!(size_of::<Option<NonZero<u32>>>() == 4);
const _: () = assert!(size_of::<OrderId>() == 4 && align_of::<OrderId>() == 4);

extern "C" fn double(x: c_int) -> c_int {
    x.wrapping_mul(2)
}

fn main() {
    // The conversions `transmute` is often used for, each with a safe function:
    assert_eq!(f32::from_bits(0x3F80_0000), 1.0); // bits to float
    assert_eq!(u32::from_le_bytes([0x78, 0x56, 0x34, 0x12]), 0x1234_5678); // bytes to int
    let bytes: &[u8] = &[1, 2, 3, 4, 5];
    let head: [u8; 4] = bytes[..4].try_into().expect("slice has 4 bytes"); // slice to array
    assert_eq!(u32::from_be_bytes(head), 0x0102_0304);
    let value = 7_u64;
    let erased: *const () = (&raw const value).cast(); // pointer to pointer: `cast`
    assert!(!erased.is_null());

    assert_eq!(Status::try_from(1), Ok(Status::Busy));
    assert_eq!(Status::try_from(9), Err(9));

    // A nullable C function pointer is `Option<extern "C" fn>`; `None` is NULL.
    let maybe: Option<Callback> = Some(double);
    assert_eq!(maybe.map(|f| f(21)), Some(42));
    assert_eq!(OrderId(5), OrderId(5));
}
```

## 4. Layout that unsafe code may rely on

From the Reference ("Type layout"):

- **Default (`repr(Rust)`)** guarantees only what soundness needs: each field's offset is a
  multiple of its alignment, the type's alignment is at least the largest field alignment,
  and struct fields do not overlap. Field order is not guaranteed. Code that computes field
  offsets by hand for such a type is wrong; use `offset_of!` (Rust 1.77; nested fields
  1.82).
- **`repr(C)`** has two purposes, C interoperability and a layout you can rely on for
  reinterpretation, and can therefore describe types C cannot use. A `repr(C)` enum without
  a primitive representation has `isize` discriminant values; since Rust 1.93 rustc warns
  (future-incompatibility) when such values do not fit a C `int` or `unsigned int`.
- **`repr(transparent)`** gives a struct, or a one-variant enum, the layout *and call ABI* of
  its single non-trivial field (other fields must be zero-sized with alignment 1). Unlike
  `repr(C)`, a transparent wrapper around a `u32` is passed exactly as a `u32`. Since Rust
  1.98 fields that are `repr(C)`, have private fields, or are `#[non_exhaustive]` no longer
  count as trivial.
- **Primitive representations** (`repr(u8)`, `repr(i32)`, ...) fix an enum's discriminant
  type; combined with `C` (`repr(C, u8)`) they define the layout of enums with fields.
- **`repr(packed)`** can make fields misaligned; references to them are rejected at
  compile time (E0793) and since Rust 1.100 a `repr(align)` field inside a packed type is a
  deny-by-default lint (`aligned_fields_in_packed`).

The null-pointer optimisation is guaranteed by the `std::option` documentation, not by
luck: `Option<T>` has the size, alignment and call ABI of `T` for `Box<U>` (with the global
allocator), `&U`, `&mut U`, function pointers including `extern "C" fn`, `NonZero*`,
`NonNull<U>`, and `repr(transparent)` wrappers of these. For each of them, all-zero bytes
are `None`, provided `U: Sized` where the type has a `U`. That is what makes
`Option<extern "C" fn(...)>` the right type for a nullable C callback and `Option<&T>`
the right type for a nullable `const T*` that Rust only reads.

Assert the layout you rely on where it is used, so the build fails if it changes:
`const _: () = assert!(size_of::<T>() == N);`, and `offset_of!` for field offsets.

## 5. Unions

- Reading a field is `unsafe`; writing one is safe (union fields never have drop glue, so a
  write drops nothing). A field is `Copy`, a reference, a `ManuallyDrop<T>`, or a tuple
  or array of those.
- A read is undefined behaviour unless the bytes are a valid value of the field's type.
  Which bytes count as a valid *union* value is not decided yet (the Reference); values that
  safe code can create are valid.
- **Test the tag, then read the field.** The Reference (updated for Rust 1.99): the order in
  which subpatterns are tested is unspecified, so a pattern that names both the tag and a
  union field may read the field when the tag does not match. Match on the tag first and
  read the field inside the arm.
- `&raw const` / `&raw mut` of a union field is allowed in safe code since Rust 1.92.

A C tagged value, read into a Rust enum at the boundary so that nothing past it can read
the wrong field:

```rust
use std::ffi::c_int;

/// The payload of a C tagged value: `union { int64_t i; double f; }`.
#[repr(C)]
#[derive(Clone, Copy)]
pub union Payload {
    pub int: i64,
    pub float: f64,
}

/// `struct { int tag; union payload; }` as C lays it out.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct RawValue {
    pub tag: c_int,
    pub payload: Payload,
}

pub const TAG_INT: c_int = 1;
pub const TAG_FLOAT: c_int = 2;

/// The Rust view: an enum, so code past the boundary cannot read the wrong field.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Value {
    Int(i64),
    Float(f64),
}

impl TryFrom<RawValue> for Value {
    type Error = c_int;
    fn try_from(raw: RawValue) -> Result<Self, c_int> {
        // Test the tag first, then read the field inside the arm. Matching the tag and
        // the union field in one pattern may read the field before the tag is checked.
        match raw.tag {
            // SAFETY: by the C contract, TAG_INT means `int` was the last field written,
            // and every bit pattern of an initialised `i64` is valid.
            TAG_INT => Ok(Self::Int(unsafe { raw.payload.int })),
            // SAFETY: as above for TAG_FLOAT and `float`.
            TAG_FLOAT => Ok(Self::Float(unsafe { raw.payload.float })),
            other => Err(other),
        }
    }
}

impl From<Value> for RawValue {
    fn from(value: Value) -> Self {
        // Writing a union field is safe; only reading needs `unsafe`.
        match value {
            Value::Int(int) => Self {
                tag: TAG_INT,
                payload: Payload { int },
            },
            Value::Float(float) => Self {
                tag: TAG_FLOAT,
                payload: Payload { float },
            },
        }
    }
}

const _: () = assert!(size_of::<Payload>() == 8);

fn main() {
    for value in [Value::Int(-3), Value::Float(0.5)] {
        assert_eq!(Value::try_from(RawValue::from(value)), Ok(value));
    }
    let unknown = RawValue {
        tag: 99,
        payload: Payload { int: 0 },
    };
    assert_eq!(Value::try_from(unknown), Err(99));
}
```

## 6. Zero-sized types

Zero-sized types need no memory: a pointer to one may be any non-null, aligned address
(`NonNull::dangling()`), `ptr.add(n)` on one moves zero bytes, and allocating zero bytes
from the global allocator is undefined behaviour, so generic code must branch on
`size_of::<T>() == 0` (`references/worked-examples.md` does). `std::mem::conjure_zst`
(Rust 1.100, `unsafe`) creates a value of an inhabited zero-sized type; its documentation
warns that a library may use zero-sized types as tokens that must not be forged, and that
uninhabited types (`!`, empty enums) must never be conjured.

## 7. Sources

- `std::mem::MaybeUninit` (Layout, Validity, `assume_init`), `ManuallyDrop`, `forget`,
  `zeroed`, `transmute` (and its sections on pointers and integers and on alternatives),
  `DropGuard`, `conjure_zst`; `std::option` (Representation); `Box::new_uninit`.
- Rust Reference: Type layout; Unions; Behavior considered undefined (invalid values).
- Rustonomicon: Transmutes; Unchecked uninitialized memory; Alternative representations.
- `GlobalAlloc::alloc` (zero-sized layouts).
- Clippy lint list and rustc lint listing for 1.100; release notes 1.77 to 1.100.
