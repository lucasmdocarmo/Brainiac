# FFI: calling C and being called from C

The C ABI boundary in both directions: declarations, ABI strings and unwinding, the types
that may cross, who owns what, callbacks, exporting and importing, linking, and how to test
it. Checked on 2026-11-30 against the Rust Reference (external blocks, functions, panic,
linkage, type layout), the Rustonomicon's FFI chapter, the standard library documentation
(`std::ffi`, `CStr`, `CString`, `std::boxed`, `std::option`, `catch_unwind`), the Cargo book
(build scripts, targets) and the release notes for Rust 1.100.0. All programs were built and
run on the Rust Playground (stable 1.100.1, edition 2024; the C library is glibc on Linux),
are clean under Clippy, and are clean under Miri with Stacked Borrows and with Tree Borrows.

The baseline rules (ownership one-directional, no panic across `extern "C"`, strings,
callbacks, enums) are in
`.claude/skills/advanced-rust-engineering/references/unsafe-and-ffi.md`; binding generators
and C++ are in `references/interop-tools.md`.

## 1. What nothing checks

A declaration in an `extern` block is a promise about a symbol that the linker resolves by
name only. If the Rust signature differs from the C definition (argument types, their
order, the return type, the ABI) nothing reports it: the program calls the function with
the wrong arguments, which is undefined behaviour. rustc's `clashing_extern_declarations`
lint (warn) compares Rust declarations of the same name with *each other*, not with C.
That is why edition 2024 makes the block `unsafe extern`: its author vouches for every
signature. Generate declarations from the C header with `bindgen` wherever the header
exists (`references/interop-tools.md`), and keep hand-written ones few and next to a
comment naming the header and version they follow.

## 2. ABI strings and unwinding

| ABI string | Use for |
|---|---|
| `"C"` | the platform's C calling convention; the default choice |
| `"system"` | Windows API functions: `"stdcall"` on 32-bit x86 Windows, `"C"` elsewhere |
| `"C-unwind"`, `"system-unwind"` (Rust 1.71) | the same conventions, for functions through which an unwind may pass |
| `"Rust"` | the default for Rust functions; no stability guarantee across compiler versions |

Others (`"cdecl"`, `"stdcall"`, `"fastcall"`, `"win64"`, `"sysv64"`, `"aapcs"`,
`"thiscall"`, `"efiapi"`) exist for specific platforms. An `extern` block or function without
an ABI string means `"C"`, but the Reference says that form is being phased out and
`missing_abi` warns: always write the string.

What happens when an unwind reaches a boundary, from the Reference's table:

| Panic strategy | ABI at the boundary | A Rust panic | A foreign exception (C++ `throw`) |
|---|---|---|---|
| `unwind` | `"C-unwind"` (or `"Rust"`) | unwinds through | unwinds through |
| `unwind` | `"C"` | the process aborts | **undefined behaviour** |
| `abort` | `"C-unwind"` (or `"Rust"`) | aborts without unwinding | the process aborts |
| `abort` | `"C"` | aborts without unwinding | **undefined behaviour** |

So:

- **A Rust function that C calls** is `extern "C"`. Since Rust 1.81 a panic reaching its
  boundary aborts the process; whether destructors ran first is unspecified. When the C
  caller must survive, catch the panic inside and return an error code (the boundary
  example in `SKILL.md`). A Rust function declared `"C-unwind"` must not be called from C
  or C++ compiled without exception support (`-fno-exceptions`): unwinding into such code
  is undefined behaviour.
- **A C++ function that may throw** must be declared `"C-unwind"` in Rust, or wrapped in
  C++ code that catches everything. A C++ exception that reaches a `"C"` declaration is
  undefined behaviour.
- **`catch_unwind` and foreign exceptions**: catching a C++ exception (or a panic from a
  different copy of the Rust standard library) either aborts the process or returns an
  opaque `Err`; which one is unspecified. Do not design on it.
- **`longjmp` over Rust frames** that own values with destructors violates a runtime
  assumption the Reference lists as undefined behaviour. C libraries that report errors
  with `setjmp`/`longjmp` need a C shim that keeps the jump inside C.
- **Mixed panic strategies**: when Rust code can unwind, every crate in the artifact must be
  built with `panic = "unwind"`; rustc enforces this when it links, but not when the
  artifact is linked by a foreign linker or loaded with `dlopen` (Reference, "Prohibited
  linkage and unwinding"). The allow-by-default `ffi_unwind_calls` lint lists calls to
  `-unwind` foreign functions.

## 3. Declaring foreign items

```rust
// Library crate: type-checked and linted (Clippy), not built (libengine does not exist here).
use std::ffi::{c_char, c_int};

#[repr(C)]
pub struct Config {
    pub flags: u32,
}

#[link(name = "engine", kind = "static")] // or "dylib" (default), "framework", "raw-dylib"
unsafe extern "C" {
    pub safe fn engine_version() -> u32; // no precondition: callable without `unsafe`
    pub fn engine_run(cfg: *const Config) -> c_int; // implicitly `unsafe`
    #[link_name = "engine_errno"]
    pub safe static ENGINE_ERRNO: c_int; // a C global, read without `unsafe`
    pub fn engine_log(fmt: *const c_char, ...); // calling a C variadic function
}
```

Notes:

- Items are `unsafe` unless marked `safe`. Mark a function `safe` only when *every*
  argument value of the declared types is acceptable to the C side and it has no other
  precondition. `sqrt(f64)` qualifies; anything taking a pointer does not.
- A foreign `static` is unsafe to read unless marked `safe`, because nothing guarantees
  that C put a valid value of the declared type there (Reference). Immutable statics must be
  initialised before any Rust code runs and never change afterwards.
- `kind = "raw-dylib"` (Windows targets only) links without an import library. Link
  modifiers (`+bundle`, `+whole-archive`, `+verbatim`) control how static libraries are
  packed into rlibs and staticlibs.
- Defining a C-variadic function in Rust is stable since Rust 1.99; calling one has been
  possible for much longer, with the usual C rule that the arguments must match the format.

Linking is usually done from a build script, which can probe the system first
(`pkg-config`, the `cmake` crate, or building the C code with `cc`): it prints
`cargo::rustc-link-lib=static=engine` and `cargo::rustc-link-search=native=<dir>` (the
`cargo::` form needs Rust 1.77; `cargo:` still works). A `-sys` crate sets
`package.links = "engine"`, which lets Cargo ensure that only one crate links the library
and passes the script's `cargo::metadata=KEY=VALUE` lines to dependents as `DEP_ENGINE_KEY`.
Build scripts write only to `OUT_DIR` and should print `rerun-if-changed` lines; details in
`.claude/skills/rust-compiler-codegen-build/references/build-system.md`.

## 4. Types that cross

| C | Rust | Notes |
|---|---|---|
| `int`, `long`, `char`, `unsigned ...` | `core::ffi::c_int`, `c_long`, `c_char`, `c_uint`, ... | `c_long` is `i32` on Windows and `i64` on many 64-bit Linux systems; `c_char` is `i8` or `u8` by platform. In new APIs prefer `int32_t` and friends, which map to `i32` exactly |
| `size_t`, `ptrdiff_t` | `usize`, `isize` | the conventional choice; `core::ffi::c_size_t` and `c_ptrdiff_t` exist but are unstable |
| `bool` (`_Bool`) | `bool` only if C guarantees 0 or 1 | Rust's `bool` has exactly the bit patterns `0x00` and `0x01`; receive anything else as `u8` |
| an `enum` | `c_int` (or the declared underlying type), then `TryFrom` | an out-of-range value in a Rust enum is immediate undefined behaviour |
| a `struct` | a `#[repr(C)]` struct of FFI types | `repr(transparent)` for a newtype that must pass as its field |
| `T *` that may be null | `*mut T`, or `Option<&T>`, `Option<&mut T>`, `Option<NonNull<T>>` | the `Option` forms are guaranteed to be one pointer with null as `None` |
| `T *` owned by the callee, from Rust | `Option<Box<T>>` in a Rust-defined `extern "C" fn` | `std::boxed` endorses this for functions *defined in Rust*, and warns against `Box` in declarations of functions defined in C |
| function pointer, nullable | `Option<extern "C" fn(...) -> ...>` | `None` is NULL |
| `const char *` string | `*const c_char`, then `CStr::from_ptr` | bytes, not UTF-8: `to_str` can fail, `to_string_lossy` replaces |
| buffer + length | `*const T` + `usize`, then `slice::from_raw_parts` | check null with a non-zero length; see below for empty slices |
| `void *` user data | `*mut c_void` | cast back to the exact type it came from |
| `__int128` | `i128`, `u128` | `improper_ctypes_definitions` stopped warning on them in Rust 1.89; check the C compiler's ABI for the target before relying on it |

Two traps with lengths of zero:

- **From Rust to C.** An empty Rust slice may carry a dangling pointer
  (`NonNull::dangling()`, often address 1). Some C library functions require a valid,
  non-null pointer even for a zero length; cppreference documents `memcpy` as undefined
  when either pointer is invalid or null, with no exception for a count of zero. Do not
  pass an empty slice's pointer: return early.
- **From C to Rust.** C commonly passes `NULL` with a length of zero, but
  `slice::from_raw_parts` requires a non-null, aligned pointer even when the length is zero.
  Map that case to `&[]` before calling it (the boundary example in `SKILL.md` does).

rustc checks some of this: `improper_ctypes` warns on non-FFI-safe types in an `extern`
block, `improper_ctypes_definitions` on non-FFI-safe types in an `extern "C" fn` definition,
and `c_void_returns` (Rust 1.98) on `c_void` used as a return type. Treat those warnings as
errors.

Calling into C with glibc's own functions, with the empty-slice guard and the C-string
conversions:

```rust
use std::ffi::{CStr, CString, c_char, c_int, c_void};

// Declarations for functions of the C library (glibc and libm here). The signatures
// must match the C headers exactly: nothing checks them.
unsafe extern "C" {
    /// Defined for every `f64` (NaN in, NaN out): no precondition, so `safe`.
    safe fn sqrt(x: f64) -> f64;
    /// Reads until the first NUL: the caller must pass a NUL-terminated string.
    fn strlen(s: *const c_char) -> usize;
    /// Reads at most `n` bytes from `s`; returns a pointer into them, or null.
    fn memchr(s: *const c_void, c: c_int, n: usize) -> *mut c_void;
}

/// Length of a C string, computed by C.
#[must_use]
pub fn c_strlen(s: &CStr) -> usize {
    // SAFETY: a `&CStr` is NUL-terminated and readable up to the NUL for as long as the
    // borrow lasts; `strlen` reads nothing past it and keeps no pointer.
    unsafe { strlen(s.as_ptr()) }
}

/// Index of the first `byte` in `haystack`, found by C.
#[must_use]
pub fn c_find(haystack: &[u8], byte: u8) -> Option<usize> {
    // An empty slice may carry a dangling pointer, and C library functions may require a
    // valid pointer even for a length of zero: do not pass one.
    if haystack.is_empty() {
        return None;
    }
    let base = haystack.as_ptr();
    // SAFETY: `base` is valid for reads of `haystack.len()` bytes (a live, non-empty
    // slice), and `memchr` reads no more than that and keeps no pointer.
    let hit = unsafe { memchr(base.cast(), c_int::from(byte), haystack.len()) };
    // `memchr` returns null or a pointer into the slice; the offset is computed from
    // addresses only, so no dereference and no `unsafe` is needed.
    (!hit.is_null()).then(|| hit.addr() - base.addr())
}

fn main() {
    assert_eq!(sqrt(9.0), 3.0);

    // A C string literal is a `&'static CStr`: NUL-terminated, checked at compile time.
    assert_eq!(c_strlen(c"latency"), 7);

    // From Rust text: `CString::new` refuses an interior NUL instead of truncating.
    let owned = CString::new("p99.9").expect("no interior NUL");
    assert_eq!(c_strlen(&owned), 5);
    assert!(CString::new("a\0b").is_err());

    // From C back to Rust: bytes are not guaranteed UTF-8; decide what happens if not.
    let from_c: &CStr = c"caf\xE9";
    assert!(from_c.to_str().is_err());
    assert_eq!(from_c.to_string_lossy(), "caf\u{FFFD}");

    assert_eq!(c_find(b"key=value", b'='), Some(3));
    assert_eq!(c_find(b"no separator", b'='), None);
    assert_eq!(c_find(b"", b'='), None);
}
```

## 5. Ownership

- **Memory is freed by the allocator that allocated it.** Rust's global allocator is not
  guaranteed to be C's `malloc`; never `free` a Rust allocation in C or drop a C allocation
  as a `Box`. Export a `*_free` function for every Rust allocation handed out, and wrap
  every C allocation received in a Rust type whose `Drop` calls the C library's free
  function.
- **`CString::into_raw` and `CString::from_raw` are a pair**: `from_raw` takes back only a
  pointer that `into_raw` produced, and the C side must not change the string's length in
  between (documentation). A string allocated by C is read with `CStr::from_ptr` and freed
  by C.
- **Prefer caller-provided buffers to returned allocations.** A function that writes into
  `(buf, capacity)` and returns the length it needs (as `snprintf` does) allocates nothing
  across the boundary and gives the caller control of the memory.
- **A pointer from `CString::new(..).as_ptr()` on a temporary dangles at the end of the
  statement.** rustc's `dangling_pointers_from_temporaries` lint (warn) reports it; keep the
  `CString` in a variable for as long as C uses the pointer.
- **Lifetimes C cannot express go in comments and wrapper types.** If C keeps a pointer
  after the call returns (a registered callback, a buffer it fills later), the Rust side
  must keep the pointee alive and unmoved until C is told to forget it: usually a `Box` (or
  `Pin<Box<_>>`) owned by a wrapper whose `Drop` unregisters first and frees second.

## 6. Callbacks

A C callback is a plain function pointer plus a `void *` of user data. The pattern: one
generic `extern "C"` trampoline per closure type, a context struct behind the `void *`, and
the panic caught inside the trampoline, stored, and re-raised with `resume_unwind` once C has
returned. The "C library" in this program is written in Rust with `#[unsafe(no_mangle)]` so
that the whole program runs under Miri; the Rust side uses only the `extern` declaration,
as it would for a real library.

```rust
use std::any::Any;
use std::ffi::{c_int, c_void};
use std::ops::ControlFlow;
use std::panic::{self, AssertUnwindSafe};

/// The callback type the C library expects: `int (*)(void *user, int value)`.
type Visit = unsafe extern "C" fn(user: *mut c_void, value: c_int) -> c_int;

/// Stands in for the C library, so that the program also runs under Miri. Its C
/// contract: calls `visit(user, i)` for `i` in `0..n` until `visit` returns non-zero,
/// never keeps `user` after returning, and returns how many calls it made.
mod c_library {
    use std::ffi::{c_int, c_void};

    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn demo_for_each(
        n: c_int,
        visit: Option<super::Visit>,
        user: *mut c_void,
    ) -> c_int {
        let Some(visit) = visit else { return 0 };
        let mut calls = 0;
        for i in 0..n {
            calls += 1;
            // SAFETY: the caller passed a callback and user pointer that belong together.
            if unsafe { visit(user, i) } != 0 {
                break;
            }
        }
        calls
    }
}

// How Rust code sees the library: a declaration, as it would for a real C library.
unsafe extern "C" {
    fn demo_for_each(n: c_int, visit: Option<Visit>, user: *mut c_void) -> c_int;
}

/// Everything the trampoline needs, behind the `void *`.
struct Context<F> {
    visit: F,
    panic: Option<Box<dyn Any + Send>>,
}

/// One instantiation per closure type `F`: C sees a plain function pointer.
unsafe extern "C" fn trampoline<F>(user: *mut c_void, value: c_int) -> c_int
where
    F: FnMut(c_int) -> ControlFlow<()>,
{
    // SAFETY: `for_each` passes a pointer to its live `Context<F>`, with this `F`, and
    // does not touch the context while C runs; C calls back on the same thread.
    let context = unsafe { &mut *user.cast::<Context<F>>() };
    // A panic must not unwind into C. Catch it, stop the iteration, and re-raise it
    // once C has returned and Rust frames are all that is left to unwind.
    match panic::catch_unwind(AssertUnwindSafe(|| (context.visit)(value))) {
        Ok(ControlFlow::Continue(())) => 0,
        Ok(ControlFlow::Break(())) => 1,
        Err(payload) => {
            context.panic = Some(payload);
            1
        }
    }
}

/// Safe wrapper: a Rust closure in, the C iteration underneath.
pub fn for_each<F>(n: c_int, visit: F) -> c_int
where
    F: FnMut(c_int) -> ControlFlow<()>,
{
    let mut context = Context { visit, panic: None };
    // SAFETY: `trampoline::<F>` has the C signature and expects a `Context<F>`; the
    // pointer stays valid for the whole call, and the library does not keep it.
    let calls = unsafe { demo_for_each(n, Some(trampoline::<F>), (&raw mut context).cast()) };
    if let Some(payload) = context.panic {
        panic::resume_unwind(payload);
    }
    calls
}

fn main() {
    let mut seen = Vec::new();
    let calls = for_each(10, |value| {
        seen.push(value);
        if value == 3 {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    });
    assert_eq!((calls, seen), (4, vec![0, 1, 2, 3]));

    let caught = panic::catch_unwind(|| {
        for_each(5, |value| {
            assert!(value < 2, "visitor failed at {value}");
            ControlFlow::Continue(())
        })
    });
    assert!(
        caught.is_err(),
        "the panic crossed C as data and was re-raised in Rust"
    );
}
```

What else to settle with the C library's documentation:

- **Which thread calls back.** If C may call from another thread, the closure must be
  `Send`, and the context must be `Sync` if calls can overlap.
- **For how long.** If C keeps the callback, the context must live until it is
  unregistered, so it is boxed and owned by a registration handle.
- **Re-entrancy.** A callback that calls back into the same C library may be forbidden or
  may deadlock; and a callback that calls back into your Rust API must find it in a
  consistent state.

## 7. Exporting Rust to C

- `#[unsafe(no_mangle)] pub extern "C" fn` exports an unmangled symbol. Edition 2024
  requires the `unsafe(...)` wrapper because symbol names are one global namespace: the
  edition guide shows safe code that crashes because it exports a function named
  `malloc`. Make it `pub unsafe extern "C" fn` with a `# Safety` section when the caller
  must uphold anything a reference type cannot express; keep it a safe `extern "C" fn`
  when its parameter types (`Option<&T>`, `Option<Box<T>>`) already say it all.
- Crate types: `staticlib` builds a `.a`/`.lib` containing the crate, all its dependencies
  and the standard library, and exports all their public symbols, so a shared library built
  from it may need a version script or export list; several Rust staticlibs in one link are
  likely to conflict (Reference, "Linkage"). `cdylib` builds a `.so`/`.dylib`/`.dll` for
  loading from another language. Set them in `[lib] crate-type`.
- Every export catches panics or is accepted to abort; validates every pointer, length and
  enum value; and reports errors as return codes with out-parameters written only on
  success.
- Generate the C header with `cbindgen` (`references/interop-tools.md`) and review the
  generated header like code.

An opaque handle API in the style the `std::boxed` documentation recommends, with a
caller-provided buffer for the string:

```rust
use std::ffi::{CStr, c_char};

/// Opaque to C: the header declares only `typedef struct Counter Counter;`.
pub struct Counter {
    name: String,
    hits: u64,
}

/// Creates a counter. Returns null if `name` is null or not UTF-8.
/// The caller owns the result and frees it with `counter_free`.
///
/// # Safety
///
/// `name` is null or points to a NUL-terminated string that stays unchanged during
/// the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn counter_new(name: *const c_char) -> Option<Box<Counter>> {
    if name.is_null() {
        return None;
    }
    // SAFETY: non-null and NUL-terminated by the contract; copied before returning.
    let name = unsafe { CStr::from_ptr(name) }.to_str().ok()?.to_owned();
    // `Box<T>` for `T: Sized` is passed as a plain `T*`; `None` is NULL.
    Some(Box::new(Counter { name, hits: 0 }))
}

/// Counts one hit and returns the new total; returns 0 for a null counter.
#[unsafe(no_mangle)]
pub extern "C" fn counter_hit(counter: Option<&mut Counter>) -> u64 {
    // The C caller must pass null or a live counter no one else is using: the same
    // promise a `&mut` makes in Rust, which is why the parameter type can say it.
    counter.map_or(0, |c| {
        c.hits = c.hits.saturating_add(1);
        c.hits
    })
}

/// Copies the name into `buf` as a NUL-terminated string, truncating to fit, and returns
/// the length the full name needs (without the NUL), as `snprintf` does.
///
/// # Safety
///
/// `buf` is null with `capacity == 0`, or valid for writes of `capacity` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn counter_name(
    counter: Option<&Counter>,
    buf: *mut c_char,
    capacity: usize,
) -> usize {
    let Some(counter) = counter else { return 0 };
    let name = counter.name.as_bytes();
    if !buf.is_null() && capacity > 0 {
        let copied = name.len().min(capacity - 1);
        // SAFETY: `buf` is valid for `capacity` bytes and `copied + 1 <= capacity`; the
        // source is a Rust string, which cannot overlap memory the caller owns.
        unsafe {
            std::ptr::copy_nonoverlapping(name.as_ptr(), buf.cast::<u8>(), copied);
            buf.add(copied).write(0);
        }
    }
    name.len()
}

/// Frees a counter made by `counter_new`. Null is ignored.
#[unsafe(no_mangle)]
pub extern "C" fn counter_free(counter: Option<Box<Counter>>) {
    drop(counter);
}

fn main() {
    // What a C caller does, written in Rust so the whole program runs under Miri.
    // SAFETY: a C string literal is NUL-terminated and immutable.
    let mut counter = unsafe { counter_new(c"orders".as_ptr()) }.expect("valid name");
    assert_eq!(counter_hit(Some(&mut counter)), 1);
    assert_eq!(counter_hit(Some(&mut counter)), 2);
    assert_eq!(counter_hit(None), 0);

    let mut small = [0 as c_char; 4];
    // SAFETY: `small` is valid for 4 writes.
    let needed = unsafe { counter_name(Some(&counter), small.as_mut_ptr(), small.len()) };
    assert_eq!(needed, 6, "the caller learns how large a buffer it needs");
    // SAFETY: `counter_name` wrote a NUL within the 4 bytes.
    let truncated = unsafe { CStr::from_ptr(small.as_ptr()) };
    assert_eq!(truncated, c"ord");

    counter_free(Some(counter));
    counter_free(None);
    // SAFETY: a null name is allowed by the contract.
    assert!(unsafe { counter_new(std::ptr::null()) }.is_none());
}
```

## 8. Importing a C library behind a safe type

The raw layer mirrors the header (opaque struct, declarations); the safe layer owns the
handle, frees it in `Drop`, takes `&mut self` for operations the library does not make
thread-safe, converts every C value that comes back, and is `Send` or `Sync` only if the
library documents that it may be. The opaque-struct form is the Rustonomicon's: a private
zero-sized field and a `PhantomData` that removes `Send`, `Sync` and `Unpin`. (An empty
`enum` must not be used for this: it is uninhabited, and references to it are a footgun.)

```rust
use std::ffi::c_int;
use std::marker::{PhantomData, PhantomPinned};
use std::ptr::NonNull;

/// The raw binding, as `bindgen` would produce it for `typedef struct ring ring;`.
mod sys {
    use super::{PhantomData, PhantomPinned};
    use std::ffi::c_int;

    /// Opaque: no constructor, no size known to Rust, not `Send`, `Sync` or `Unpin`.
    #[repr(C)]
    pub struct Ring {
        _data: (),
        _marker: PhantomData<(*mut u8, PhantomPinned)>,
    }

    unsafe extern "C" {
        /// Returns a new ring of `capacity` slots, or null on failure.
        pub fn ring_open(capacity: c_int) -> *mut Ring;
        /// Returns 0, or -1 when full. `ring` must be live.
        pub fn ring_push(ring: *mut Ring, value: c_int) -> c_int;
        /// Returns the number of values stored. `ring` must be live.
        pub fn ring_len(ring: *const Ring) -> c_int;
        /// Frees the ring. `ring` must be live; it is dangling afterwards.
        pub fn ring_close(ring: *mut Ring);
    }
}

/// The safe wrapper: owns one ring, frees it exactly once.
pub struct RingHandle {
    raw: NonNull<sys::Ring>,
    // The library documents nothing about threads, so the wrapper stays `!Send` and
    // `!Sync` (the raw pointer already makes it so; this field says it on purpose).
    _not_thread_safe: PhantomData<*mut ()>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Full;

impl RingHandle {
    #[must_use]
    pub fn open(capacity: u16) -> Option<Self> {
        // SAFETY: no preconditions; any `c_int` capacity is accepted by the library.
        let raw = unsafe { sys::ring_open(c_int::from(capacity)) };
        NonNull::new(raw).map(|raw| Self {
            raw,
            _not_thread_safe: PhantomData,
        })
    }

    pub fn push(&mut self, value: i32) -> Result<(), Full> {
        // SAFETY: `raw` is live until `drop`; `&mut self` rules out concurrent calls.
        match unsafe { sys::ring_push(self.raw.as_ptr(), value) } {
            0 => Ok(()),
            _ => Err(Full),
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        // SAFETY: `raw` is live until `drop`.
        let len = unsafe { sys::ring_len(self.raw.as_ptr()) };
        // Values from C are input: convert with a check, not with `as`.
        usize::try_from(len).expect("the library never reports a negative length")
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Drop for RingHandle {
    fn drop(&mut self) {
        // SAFETY: `raw` came from `ring_open`, is live, and is closed only here, once.
        unsafe { sys::ring_close(self.raw.as_ptr()) };
    }
}

/// A stand-in for the C library, so the program runs under Miri. In a real build this
/// module does not exist and the symbols come from the linked C library.
mod fake_c_library {
    use std::ffi::c_int;

    struct Ring {
        values: Vec<c_int>,
        capacity: usize,
    }

    #[unsafe(no_mangle)]
    extern "C" fn ring_open(capacity: c_int) -> *mut super::sys::Ring {
        let Ok(capacity) = usize::try_from(capacity) else {
            return std::ptr::null_mut();
        };
        Box::into_raw(Box::new(Ring {
            values: Vec::with_capacity(capacity),
            capacity,
        }))
        .cast()
    }

    #[unsafe(no_mangle)]
    unsafe extern "C" fn ring_push(ring: *mut super::sys::Ring, value: c_int) -> c_int {
        // SAFETY: the caller passes a live pointer from `ring_open`.
        let ring = unsafe { &mut *ring.cast::<Ring>() };
        if ring.values.len() == ring.capacity {
            return -1;
        }
        ring.values.push(value);
        0
    }

    #[unsafe(no_mangle)]
    unsafe extern "C" fn ring_len(ring: *const super::sys::Ring) -> c_int {
        // SAFETY: as above.
        let ring = unsafe { &*ring.cast::<Ring>() };
        c_int::try_from(ring.values.len()).unwrap_or(c_int::MAX)
    }

    #[unsafe(no_mangle)]
    unsafe extern "C" fn ring_close(ring: *mut super::sys::Ring) {
        // SAFETY: the pointer came from `Box::into_raw` in `ring_open` and is closed once.
        drop(unsafe { Box::from_raw(ring.cast::<Ring>()) });
    }
}

fn main() {
    let mut ring = RingHandle::open(2).expect("allocation succeeds");
    assert!(ring.is_empty());
    assert_eq!(ring.push(7), Ok(()));
    assert_eq!(ring.push(8), Ok(()));
    assert_eq!(ring.push(9), Err(Full));
    assert_eq!(ring.len(), 2);
}
```

## 9. Testing FFI code

- **Miri** cannot call most C functions. Measured on the Playground's Miri: calls through an
  `extern` declaration to a Rust `#[no_mangle]` function, and to `strlen`, `memchr` and
  `sqrt`, work; `qsort` and `strchr` stop with "unsupported operation: can't call foreign
  function". Structure code so that the Rust logic and the trampolines can be tested with a
  stand-in implementation (as in the examples above), and gate tests that need the real
  library with `#[cfg_attr(miri, ignore)]`. `-Zmiri-native-lib` (Unix only) calls real
  native code, but the Miri README calls it experimental and unsound: Miri stops tracking
  memory shared with native code.
- **Sanitizers** (nightly, `-Zsanitizer=address` and others, with `-Zbuild-std`) see both
  languages when the C code is built with the same sanitizer; the details belong to the
  debugging skill of this kit (`rust-debugging-profiling-observability`).
- **Fuzz the boundary**: the exported functions with arbitrary pointers-and-lengths built
  from fuzz input, and the wrappers with arbitrary values coming back from C
  (`references/supply-chain-and-verification.md`).

## 10. Cost on a hot path

- **An FFI call is never inlined** across the language boundary unless both sides go
  through LLVM with cross-language LTO
  (`.claude/skills/rust-compiler-codegen-build/references/lto-pgo-bolt.md`). Batch work per
  call: one call with a slice, not one call per element.
- **Do not allocate per call.** `CString::new` allocates and scans for interior NULs; keep a
  reusable buffer, or pass `(ptr, len)` when the C API accepts a length.
- **`catch_unwind` costs nothing on the path that does not panic** with the unwind strategy
  (release notes for Rust 1.44: "zero-cost, unless unwinding is enabled and a panic is
  thrown"). Measure if in doubt; do not remove it to save time.
- **Trampolines are monomorphised per closure type**, so the call from the trampoline to the
  closure is a direct call the optimiser may inline; the call from C into the trampoline
  stays an indirect call.

## 11. Sources

- Rust Reference: External blocks (ABI strings, `link`, `link_name`, `safe` items,
  variadics); Functions (unwinding table); Panic (unwinding across FFI); Linkage (crate
  types, mixed Rust and foreign code, prohibited linkage and unwinding); Behavior considered
  undefined (runtime assumptions).
- Rustonomicon: FFI (callbacks, nullable pointer optimisation, FFI and unwinding, opaque
  structs).
- `std::ffi` (`c_int`, `c_long`, `c_char`, `CStr`, `CString`), `std::boxed` (memory layout),
  `std::option` (representation), `std::panic::catch_unwind`, `resume_unwind`,
  `slice::from_raw_parts`.
- Cargo book: Build scripts (`links`, `cargo::` directives, `OUT_DIR`), Cargo targets
  (`crate-type`).
- rustc lint listing (`clashing_extern_declarations`, `improper_ctypes`,
  `improper_ctypes_definitions`, `c_void_returns`, `missing_abi`, `ffi_unwind_calls`,
  `dangling_pointers_from_temporaries`); release notes 1.44, 1.71, 1.77, 1.81, 1.89, 1.98,
  1.99.
- cppreference: `memcpy` (invalid or null pointers), `memchr`.
- Miri README: `-Zmiri-native-lib`.
