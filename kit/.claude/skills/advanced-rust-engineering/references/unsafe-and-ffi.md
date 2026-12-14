# Domain 11 — Unsafe Rust, FFI, and C/C++ Interoperability

Read this for any `unsafe` block, any raw pointer, and any boundary with C or C++.

## What `unsafe` actually grants

Five superpowers, as the Rust Book counts them. Everything else stays checked:

1. Dereference a raw pointer.
2. Call an `unsafe fn`, which includes every item of an `extern` block not marked `safe`.
3. Access or modify a mutable `static`.
4. Implement an `unsafe` trait (`Send`, `Sync`).
5. Access a `union` field.

The Reference's list is longer because it also counts declarations: calling a safe
`#[target_feature]` function from code that does not enable the same features (Rust 1.86
or later), declaring an `extern` block, and applying an unsafe attribute. Edition 2024
requires the keyword on the last two: `unsafe extern "C" { ... }` and
`#[unsafe(no_mangle)]` (both accepted in every edition since Rust 1.82). Edition 2024
also warns by default (`unsafe_op_in_unsafe_fn`) when an unsafe operation inside an
`unsafe fn` has no `unsafe` block of its own.

`unsafe` does not disable the borrow checker, does not turn off lifetimes, and does not
make UB acceptable. It moves a proof obligation from the compiler to you, which is why
every block carries a `// SAFETY:` comment naming the invariant that discharges it.

## The UB taxonomy

Name the category the code avoids or risks. The normative list is "Behavior considered
undefined" in the Rust Reference; these are the ones that appear in practice:

| Category | Example | Detector |
| --- | --- | --- |
| Dangling / use-after-free | Holding a pointer past the owner's drop | Miri, ASan |
| Aliasing violation | A `&mut` exists while another reference reads | Miri (Stacked/Tree Borrows) |
| Provenance violation | Pointer derived from one allocation used to touch another | Miri |
| Invalid value | `bool` that is not 0/1, `char` out of range, enum with an invalid discriminant, a null reference | Miri |
| Uninitialized read | Reading `MaybeUninit` before writing | Miri, MSan |
| Misalignment | `read` on an unaligned pointer, typically from `repr(packed)` | Miri. A debug build panics on a misaligned `*ptr` dereference (Rust 1.70 or later); a misaligned `ptr::read` went unreported in a debug build of Rust 1.100.1. There is no UBSan for Rust (`-Zsanitizer=undefined` does not exist) |
| Data race | Unsynchronized concurrent access with a write | Miri, TSan, loom |
| Unwinding past a frame that does not allow it | A C++ exception propagating into Rust through a function declared `extern "C"` | None automatic; review the ABI strings |

The sanitizers (ASan, MSan, TSan) need a nightly toolchain (`-Zsanitizer=...`). A Rust
panic that tries to leave an `extern "C"` function is not undefined behaviour: since
Rust 1.81 the process aborts at the boundary (see "FFI to C").

Aliasing deserves the extra sentence. The Reference says the exact aliasing rules are
not decided yet; it states only the principle that a live `&mut T` must be the sole
way its memory is reached. Stacked Borrows and Tree Borrows are the two experimental
models Miri checks, not the language definition; Miri's README expects the final model
to be stricter than Tree Borrows, so run the tests under both. And do not create a `&mut T` that
overlaps a reference still in use, even if nothing is written through it. This is why
raw-pointer code avoids materializing intermediate references — use `&raw mut` /
`&raw const` (Rust 1.82 or later; `addr_of_mut!` / `addr_of!` before that) rather than
`&mut *ptr` when only a pointer is needed.

## Miri workflow

Miri is a nightly-only component.

```bash
rustup +nightly component add miri                # one-time toolchain install: the user runs this
cargo +nightly miri test                          # runs the test suite under the interpreter
MIRIFLAGS="-Zmiri-strict-provenance" cargo +nightly miri test    # stricter provenance checking
MIRIFLAGS="-Zmiri-tree-borrows" cargo +nightly miri test         # Tree Borrows instead of the default Stacked Borrows
```

Miri interprets MIR and checks aliasing (under its experimental models), out-of-bounds
and use-after-free accesses, alignment, initialization, invalid values, data races, and
leaks. Its limits, which must be stated when recommending it: by default it cannot call
foreign functions and supports only a few system APIs (no networking), it is much
slower than native execution so tests must be small, it runs one of the possible thread
interleavings per seed, and it explores only the paths your tests exercise. Its README
says it does not catch every violation; a clean run is evidence, not a proof. Pair it
with a sanitizer (nightly) for the FFI half and `loom` for the atomics half.

Every unsafe abstraction you write ships with a Miri-runnable test. That is the
non-negotiable acceptance criterion — not "it passed review." The same obligation is in
`.claude/brainiac/rust.md` (foundation 1) and `.claude/rules/rust/testing.md`.

## Writing a sound abstraction

The shape: unsafe internals, safe public API, documented invariants.

```rust
// edition 2024, stable
/// A fixed-capacity byte buffer over a raw allocation.
pub struct RingBuf {
    // Owns `cap` bytes from the global allocator.
    ptr: *mut u8,
    // A power of two, never zero.
    cap: usize,
    // Invariant: `len <= cap`, and the first `len` bytes are initialized.
    len: usize,
}

// SAFETY: RingBuf uniquely owns its allocation; no other handle exists, and every
// method takes &self or &mut self, so Rust's aliasing rules govern access as usual.
unsafe impl Send for RingBuf {}

impl RingBuf {
    /// # Panics
    ///
    /// Panics if `cap` is not a power of two.
    pub fn with_capacity(cap: usize) -> Self {
        // The only constructor, so this check establishes the invariant every method
        // relies on. It rejects 0 as well.
        assert!(cap.is_power_of_two());
        let layout = std::alloc::Layout::from_size_align(cap, 64)
            .expect("the capacity should fit in a Layout");
        // SAFETY: layout has non-zero size (a power of two is never 0), which alloc requires.
        let ptr = unsafe { std::alloc::alloc(layout) };
        if ptr.is_null() {
            std::alloc::handle_alloc_error(layout);
        }
        Self { ptr, cap, len: 0 }
    }

    /// Appends a byte. Returns `false` when the buffer is full.
    pub fn push(&mut self, byte: u8) -> bool {
        if self.len == self.cap {
            return false;
        }
        // SAFETY: len < cap, so ptr.add(len) stays inside the allocation of `cap` bytes,
        // and &mut self proves no slice from as_slice is alive.
        unsafe { self.ptr.add(self.len).write(byte) };
        // Only now does `len` cover the byte: it is initialized before it is readable.
        self.len += 1;
        true
    }

    pub fn as_slice(&self) -> &[u8] {
        // SAFETY: ptr is non-null, valid for `cap` bytes, the first `len` are initialized by push,
        // and &self prevents any mutation for the returned slice's lifetime.
        unsafe { std::slice::from_raw_parts(self.ptr, self.len) }
    }
}

impl Drop for RingBuf {
    fn drop(&mut self) {
        // The same size and alignment as in `with_capacity`: `dealloc` requires the
        // layout the block was allocated with.
        let layout = std::alloc::Layout::from_size_align(self.cap, 64)
            .expect("the layout was valid when the buffer was allocated");
        // SAFETY: ptr came from alloc with this exact layout and has not been freed;
        // &mut self proves no other reference exists.
        unsafe { std::alloc::dealloc(self.ptr, layout) }
    }
}
```

The pattern to teach: invariants are established at a single construction point,
maintained by every method, and relied on by the `SAFETY` comments. If a caller could
break an invariant through the safe API, the API is unsound — not the caller's fault.

## FFI to C

```rust
// C layout: the C side sees the fields in this order, with C padding rules.
#[repr(C)]
pub struct Config {
    pub timeout_ms: u32,
    pub retries: u32,
}

// Edition 2024 requires `unsafe` on the block. The symbol comes from a C library.
unsafe extern "C" {
    // Returns 0 on success and a negative errno value otherwise (engine.h).
    fn engine_init(cfg: *const Config) -> i32;
}

/// Initializes the engine.
///
/// # Errors
///
/// Returns the engine's negative error code.
pub fn init(cfg: &Config) -> Result<(), i32> {
    // SAFETY: cfg is a valid reference, so the pointer is non-null, aligned, and valid
    // for the duration of the call; engine_init does not retain it (documented in engine.h).
    let rc = unsafe { engine_init(cfg as *const Config) };
    if rc == 0 { Ok(()) } else { Err(rc) }
}
```

Boundary rules to apply every time:

- **Ownership must be explicit and one-directional.** Document who frees. Rust memory
  freed by C, or C memory freed by Rust, is UB unless both use the same allocator — they
  usually do not. Provide a `*_free` on the side that allocated.
- **Never let a panic cross `extern "C"`.** Since Rust 1.81, in every edition, a panic
  that would unwind out of an `extern "C"` function aborts the process, which is safe
  but abrupt. Wrap the body in `std::panic::catch_unwind` and convert to an error code
  when the C side must survive. `extern "C-unwind"` (stable since Rust 1.71) is the ABI
  for the rare boundary where unwinding across it is intended. The reverse direction is
  undefined behaviour: a foreign exception must not unwind into Rust through a function
  declared `extern "C"`.
- **Strings.** C strings are NUL-terminated and not UTF-8-guaranteed; Rust `str` is
  UTF-8 and not NUL-terminated. Convert explicitly with `CStr`/`CString` and handle the
  invalid-UTF-8 case rather than `unwrap`. A constant C string is written `c"text"`
  (Rust 1.77 or later), which has type `&CStr`.
- **Callbacks.** Pass an `extern "C" fn` plus a `void*` user-data pointer; on the Rust
  side recover the context with a cast. The `void*` must outlive every possible
  invocation, which usually means `Box::into_raw` and an explicit unregister step.
- **Enums.** A C enum with an out-of-range value transmuted into a Rust enum is instant
  UB. Receive it as an integer and match, with an explicit unknown arm.

## Generating bindings

| Tool | Direction | Notes |
| --- | --- | --- |
| `bindgen` | C headers → Rust | Run in `build.rs` or as a CLI; use an allowlist to keep output small; every generated function is `unsafe` to call |
| `cbindgen` | Rust → C header | For exposing a Rust library to C consumers; keep the exported surface `repr(C)` |
| `cxx` | Rust ↔ C++ | Bidirectional bridge declared once in a `#[cxx::bridge]` module |
| `autocxx` | C++ headers → Rust via cxx | Higher automation, less control |

## C++ specifically

Rust has no ABI string for C++ (the Reference lists `"C"`, `"system"` and
platform-specific ones), so interop goes through an `extern "C"` layer or
through `cxx`, which generates matching glue for both sides. `cxx` understands
`std::unique_ptr`, `std::string`, `std::vector`, and Rust's `Box`/`String`/`Vec`, and
enforces at compile time that types crossing the bridge are legal on both sides.
Exceptions cross only where the bridge says so: a C++ function declared in the bridge
as returning `Result<T>` has its exception caught and returned as `Err`; an exception
from a function not declared that way calls `std::terminate`. RAII maps naturally in both directions, since both languages have deterministic
destruction — that correspondence is worth naming, because it is the reason this bridge
is far cleaner than an FFI to a garbage-collected language.

## Migrating a legacy C/C++ codebase

The pattern that works is leaf-first strangling, not a rewrite:

```
1. Pick a leaf module with a narrow interface and heavy bug history (parsers,
   codecs, and protocol handlers are the usual first targets).
2. Freeze its C interface and write a characterization test suite against it,
   plus a fuzz target; this suite is the contract for the replacement.
3. Reimplement in Rust behind the same extern "C" surface, built as a staticlib
   and linked into the existing build.
4. Differential-test old against new on recorded production inputs until they
   agree, including on malformed inputs.
5. Cut over behind a runtime flag; keep the C version for one release.
6. Move the boundary outward and repeat.
```

Why leaves first: they have the smallest interface, so the unsafe FFI surface is
smallest, and parsers are where memory-safety bugs concentrate, so the payoff is
immediate. Do not start with the core data structures — that maximizes boundary
complexity at the point of least experience.

Build integration: `cc` crate to compile the C alongside, or `cmake` crate to invoke an
existing CMake build, with `build.rs` emitting the link directives. Keep the Rust side a
`staticlib` (or `cdylib` where dynamic loading is required) and let the existing build
system remain in charge until the balance shifts.
