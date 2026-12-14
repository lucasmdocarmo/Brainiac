---
name: rust-unsafe-ffi-security
description: Unsafe Rust, FFI and security for latency-critical code - the exact list of undefined behaviour, validity and safety invariants, soundness and how to write SAFETY proofs; aliasing (Stacked and Tree Borrows as Miri's models), provenance and the strict-provenance APIs, raw pointers and &raw, NonNull; MaybeUninit, ManuallyDrop, transmute and its safe replacements, reprs and the null-pointer optimisation, unions; variance, PhantomData, drop check, panic safety with guards and DropGuard, Pin's drop guarantee; edition 2024 changes (unsafe extern, unsafe attributes, unsafe_op_in_unsafe_fn, static mut, set_var); complete Miri-clean examples (a Vec-like buffer, an intrusive list); FFI with C in both directions (ABI strings and C-unwind, types, CStr and CString, ownership, callbacks with panics, opaque handles, linking, staticlib and cdylib); bindgen, cbindgen, cc, cmake, cxx, autocxx, Corrosion, PyO3 and maturin, WebAssembly and libloading; integer overflow, panics and stack overflow as denial of service, secrets with subtle, zeroize and secrecy, rustls and its crypto providers, randomness, the exploit mitigations of Rust binaries and how to check them; RustSec, cargo-audit, cargo-deny, cargo-vet, cargo-geiger, cargo-auditable, SBOMs, Cargo's minimum publish age, fuzzing with cargo-fuzz, afl.rs and arbitrary, Kani, Prusti, Creusot, Verus and Flux; and the measured cost of safety checks on a hot path with a review method and checklist. Use when writing, reviewing or auditing unsafe code or an FFI boundary, when exposing Rust to C, C++, Python or WebAssembly, when hardening a build or a binary, when handling untrusted input, secrets or dependencies, or when deciding whether a check may be removed for speed.
---

# Unsafe Rust, FFI and security

How to write `unsafe` code that is sound and can be shown to be, how to cross a C boundary
in both directions without undefined behaviour, and what security work remains in a
memory-safe language. Depth is in the files under `references/`; this page is the map, the
rules and one complete example.

Facts were checked on 2026-11-30, and again on 2026-12-07, against primary sources for Rust
1.100.0 (edition 2024; 1.100.1, a library fix released on 2026-11-27, changes nothing
here): the Rust Reference, the Rustonomicon, the standard library documentation, the
edition guide, the release
notes, the rustc, Cargo and Unstable books, the unsafe-code-guidelines glossary, the Miri
README, the Clippy and rustc lint lists, and each tool's own documentation with versions
from crates.io. Every Rust program in this skill was built and run on the Rust Playground
with stable 1.100.1 (on 2026-11-30 and again on 2026-12-07), is clean under Clippy 0.1.100 and unchanged by rustfmt, and every one
that contains `unsafe` is clean under Miri with Stacked Borrows *and* with Tree Borrows,
except the three that exist to show undefined behaviour and say so. One block of `extern`
declarations was type-checked and linted with Clippy as a library and not built (its
`kind = "static"` library does not exist there, and rustc needs it to build the crate), and
the blocks that could not be compiled are marked next to them. **Shell commands and
tool configurations were checked against the manuals and not executed.**

Before acting: the repo's own lints, `rust-version`, dependency policy and FFI conventions
win (`.claude/brainiac/BRAINIAC.md`). `unsafe` needs a `// SAFETY:` comment, a Miri run and,
when the reason is speed, a measurement (foundation 1 in `.claude/brainiac/rust.md`). Installing tools, changing
toolchains, and changing `.cargo/config.toml` or build profiles are the user's decisions.

## Which file to read

| Question | File |
|---|---|
| What exactly is undefined behaviour? What may `unsafe` do, and what must it prove? Validity versus safety invariants, soundness, `// SAFETY:` and `# Safety`, the lints that enforce them, what edition 2024 and recent releases changed, `static mut` and `set_var` | `references/unsafe-contract.md` |
| May I mix this reference and this raw pointer? Stacked Borrows against Tree Borrows, measured; `&raw`, `NonNull`, pointer arithmetic, alignment, zero sizes; provenance and the strict and exposed APIs | `references/aliasing-and-provenance.md` |
| `MaybeUninit`, `ManuallyDrop`, `mem::zeroed`, `transmute` and its replacements, `repr(C)`/`transparent`/primitive, the null-pointer optimisation, unions, zero-sized types | `references/uninit-transmute-layout.md` |
| Variance as a soundness property, `PhantomData`, drop check, panic safety (guards, leak amplification, `DropGuard`), re-entrancy, `Pin`'s drop guarantee | `references/drop-variance-panic-safety.md` |
| A complete Vec-like buffer and an intrusive list with pinned nodes, with their proofs | `references/worked-examples.md` |
| Calling C, being called from C: ABI strings and unwinding, declarations, types, strings, ownership, callbacks, exports, opaque handles, linking, testing, cost | `references/ffi.md` |
| `bindgen`, `cbindgen`, `cc`, `cmake`, `cxx`, `autocxx`, Corrosion, `cpp`, PyO3 and maturin, WebAssembly, `libloading`: what each does and its state | `references/interop-tools.md` |
| Integer overflow, panics and stack overflow as denial of service, secrets in memory, TLS and randomness, exploit mitigations of Rust binaries and how to check them, sandboxing | `references/security-hardening.md` |
| Build scripts as a risk, RustSec, `cargo-audit`, `cargo-deny`, `cargo-vet`, `cargo-geiger`, `cargo-auditable`, SBOMs, Cargo's publish-age delay, fuzzing, Miri and sanitizers, formal verification, a CI layout | `references/supply-chain-and-verification.md` |
| What do safety checks cost on a hot path? When is removing one justified? How do I audit unsafe code? The review checklist | `references/hot-path-and-review.md` |

Related subjects that live elsewhere in the kit:

| Subject | Where |
|---|---|
| The short form of unsafe and FFI, and migrating C or C++ leaf-first | `.claude/skills/advanced-rust-engineering/references/unsafe-and-ffi.md` |
| Always-on security rules | `.claude/rules/rust/security.md` |
| Atomics, `UnsafeCell` across threads, `Send` and `Sync` bounds, loom | `.claude/skills/rust-lock-free-concurrency/references/memory-model-and-atomics.md` |
| Allocators, `spare_capacity_mut`, layout for the cache, `zerocopy` and `bytemuck` | `.claude/skills/rust-memory-allocators/SKILL.md` |
| Bounds-check elision, `get_unchecked`, `std::hint`, build scripts, cross-language LTO | `.claude/skills/rust-compiler-codegen-build/SKILL.md` |
| Miri flags in depth, sanitizers, debuggers | the debugging skill of this kit, `rust-debugging-profiling-observability` |

## What unsafe code, FFI and security cost on a hot path

- **A check that stayed in the loop.** Bounds, overflow and `RefCell` checks are a compare
  and a never-taken branch each; the cost is what they prevent (vectorisation, keeping a
  value in a register). Measured in `references/hot-path-and-review.md`.
- **An FFI call.** It is never inlined across the language boundary without cross-language
  LTO, and per-call conversions (`CString::new`) allocate. Batch, and pass `(ptr, len)`.
- **A panic path.** `catch_unwind` costs nothing until a panic happens; a panic that becomes
  an abort costs the process.
- **Security work done per message.** Constant-time comparison reads the whole input;
  zeroising writes every byte; a TLS handshake belongs at connection set-up.
- **Undefined behaviour itself.** It does not cost time; it costs correctness everywhere,
  and the optimiser is entitled to make it arbitrarily wrong. Removing a check with
  `unsafe` is a trade of a panic for that risk, justified only by a measurement and a proof.

## The shape of a C boundary

An exported decoder that meets every rule of the boundary: a C-compatible type, a
`# Safety` contract written for the C caller, null and zero-length cases handled before any
slice is made, the logic kept in safe Rust, panics caught, and the output written only on
success. The `main` plays the C caller so that Miri can run the whole program.

```rust
use std::ffi::c_int;
use std::mem::MaybeUninit;
use std::panic::{self, AssertUnwindSafe};
use std::ptr;

/// What the C caller receives. `repr(C)` fixes the field order, offsets and padding.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub version: u8,
    pub flags: u8,
    pub length: u16,
}

pub const DEMO_OK: c_int = 0;
pub const DEMO_ERR_NULL: c_int = -1;
pub const DEMO_ERR_INVALID: c_int = -2;
pub const DEMO_ERR_PANIC: c_int = -3;

/// The logic, in safe Rust: tested and fuzzed without any `unsafe`.
fn decode(input: &[u8]) -> Option<Header> {
    let [version @ 1, flags, high, low, ..] = *input else {
        return None;
    };
    let length = u16::from_be_bytes([high, low]);
    Some(Header {
        version,
        flags,
        length,
    })
}

/// Decodes a header from the `len` bytes at `input` into `*out`.
///
/// Returns `DEMO_OK`, or a negative error code. `*out` is written only on success.
///
/// # Safety
///
/// - `input` is null with `len == 0`, or valid for reads of `len` bytes that nothing
///   writes to during the call.
/// - `out` is null, or aligned and valid for writing one `Header`; it may be
///   uninitialised and must not overlap the input bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn demo_decode_header(
    input: *const u8,
    len: usize,
    out: *mut Header,
) -> c_int {
    if out.is_null() || (input.is_null() && len != 0) {
        return DEMO_ERR_NULL;
    }
    let bytes: &[u8] = if len == 0 {
        &[] // C may pass NULL here; `from_raw_parts` needs non-null even for length 0.
    } else {
        // SAFETY: `input` is non-null and, by the contract, valid for reads of `len`
        // bytes that are not written during the call. `u8` has alignment 1.
        unsafe { std::slice::from_raw_parts(input, len) }
    };
    // A panic must not reach C. Without this, an `extern "C"` function aborts the
    // process instead; with it, the caller gets an error code.
    match panic::catch_unwind(AssertUnwindSafe(|| decode(bytes))) {
        Ok(Some(header)) => {
            // SAFETY: `out` is non-null, aligned and valid for one write (contract).
            // `write` neither reads nor drops the old, possibly uninitialised, value.
            unsafe { out.write(header) };
            DEMO_OK
        }
        Ok(None) => DEMO_ERR_INVALID,
        Err(payload) => {
            // Dropping a payload can itself panic; leak it rather than risk that here.
            std::mem::forget(payload);
            DEMO_ERR_PANIC
        }
    }
}

fn main() {
    // The C caller's side, written in Rust so that the whole program runs under Miri.
    let input = [1_u8, 0x80, 0x01, 0x02];
    let mut out = MaybeUninit::<Header>::uninit();
    // SAFETY: `input` is readable for 4 bytes; `out` is aligned, writable and separate.
    let rc = unsafe { demo_decode_header(input.as_ptr(), input.len(), out.as_mut_ptr()) };
    assert_eq!(rc, DEMO_OK);
    // SAFETY: `DEMO_OK` means the call wrote `*out`.
    assert_eq!(unsafe { out.assume_init() }.length, 0x0102);

    // SAFETY: a null `input` with `len == 0` is allowed by the contract.
    let empty = unsafe { demo_decode_header(ptr::null(), 0, out.as_mut_ptr()) };
    assert_eq!(empty, DEMO_ERR_INVALID);
    // SAFETY: a null `out` is allowed by the contract and is refused.
    let no_out = unsafe { demo_decode_header(input.as_ptr(), 4, ptr::null_mut()) };
    assert_eq!(no_out, DEMO_ERR_NULL);
}
```

## Rules

**Writing `unsafe`**

- **Prove soundness, not correctness for today's callers.** No safe code, including a
  wrong trait impl, a panicking closure, a leak or a re-entrant callback, may be able to
  cause undefined behaviour through your API.
- **Write invariants next to the fields** and cite them in every `// SAFETY:` comment.
  Privacy is the boundary: every writer in the module is part of the proof.
- **Keep validity and safety apart.** An invalid value (a `bool` of 2, an uninitialised
  integer, a dangling reference) is immediate undefined behaviour, even unused.
- **One operation per block, a `// SAFETY:` comment above each, a `# Safety` section on each
  `unsafe fn` and `unsafe trait`.** Enforce with `undocumented_unsafe_blocks`,
  `multiple_unsafe_ops_per_block`, `missing_safety_doc` and `unsafe_op_in_unsafe_fn`.
- **Trust only `unsafe` traits.** Unsafe code must stay sound whatever a safe trait's
  implementation returns.
- **`debug_assert!` every precondition** that an unchecked operation relies on.

**Aliasing and pointers**

- **Write code that both Stacked Borrows and Tree Borrows accept**, and run Miri with both.
  Treat code that only Tree Borrows accepts as wrong: Miri's README expects the final rules
  to be stricter than Tree Borrows.
- **Derive raw pointers from one origin and do not interleave them with references** to the
  same memory. Use `&raw const` / `&raw mut` instead of `&mut x as *mut _`.
- **Never keep a raw pointer into `self`** while the value is used through `&mut self`;
  store an offset.
- **Keep provenance**: `addr`, `with_addr`, `map_addr`; integer-to-pointer casts only where
  unavoidable, with the exposed-provenance API and a reason.
- **An empty slice's pointer may dangle; C's may be null.** Handle zero lengths before
  building a slice or calling C.

**Reinterpreting bytes**

- **Write, then `assume_init`**, and track what is initialised for the failure paths.
- **No `transmute` where a safe function exists**; when one remains, write both types
  (`transmute::<A, B>`), and never change a lifetime with it.
- **Rely only on layouts that are guaranteed**: `repr(C)`, `repr(transparent)`, primitive
  reprs, and the null-pointer optimisation the `std::option` documentation lists. Assert
  sizes at compile time.
- **Test a union's tag, then read the field**, in separate steps.

**Types the compiler derives from your fields**

- **Choose variance on purpose.** A type that writes `T` through `&self` must be invariant
  (`PhantomData<Cell<T>>`); a covariant one was measured to allow a use after free.
- **State `Send` and `Sync` with bounds**, never blanket `unsafe impl`s.
- **Make every panic point safe to leave**: update after each step, claim nothing while
  moving values (leak amplification), repair in a guard (`DropGuard`, Rust 1.100).
- **Run no user code while holding a reference derived from a raw pointer**, unless the
  borrow checker rules out interference.

**FFI**

- **Generate declarations from the header** (`bindgen`); hand-written ones name the header
  version they follow. Nothing checks them.
- **Use the right ABI string**: `"C"` for exports (a panic aborts since Rust 1.81),
  `"C-unwind"` only where unwinding is intended on both sides. A C++ exception into a
  `"C"` declaration is undefined behaviour.
- **Catch panics in exports** when the C caller must survive; report errors as codes, write
  outputs only on success.
- **Convert every value from C with checks**: pointers, lengths, enums (`TryFrom`), strings
  (`CStr`, then `to_str` or `to_string_lossy`), integers (`try_from`).
- **Free with the allocator that allocated**; wrap foreign resources in types with `Drop`;
  make wrappers `Send` or `Sync` only as the library documents.

**Security**

- **Explicit arithmetic on every value input can influence** (`checked_*`), and no panicking
  operation on paths input reaches; depth and count limits before recursive or allocating
  work. Stack overflow aborts and cannot be caught.
- **Secrets**: constant-time comparison, zeroised on drop, never in `Debug` or logs; the
  crates' limits are in `references/security-hardening.md`.
- **No cryptography of your own**; TLS through `rustls`, randomness from the operating
  system or the crypto library.
- **Verify the shipped binary**, not the build file: PIE, NX, full RELRO, and what the
  mitigations table says rustc does not do on stable.
- **Dependencies run code at build time.** Lock files and `--locked`, `cargo deny` or
  `cargo audit` on every dependency change, audits recorded with `cargo vet` where adopted,
  and a publish-age delay (Cargo 1.100) if the repository chooses it.

## How to see it

The user runs these; each is explained in the file named.

| Question | Tool | File |
|---|---|---|
| Is this unsafe code free of undefined behaviour on these paths? | `cargo +nightly miri test`, and again with `MIRIFLAGS="-Zmiri-tree-borrows"` | `references/aliasing-and-provenance.md` |
| Where is the unsafe code in my dependency tree? | `cargo geiger`; a search for `unsafe` and `extern` | `references/hot-path-and-review.md` |
| Are the proofs written down? | Clippy with `undocumented_unsafe_blocks`, `multiple_unsafe_ops_per_block` | `references/unsafe-contract.md` |
| Does the C side corrupt memory? | nightly sanitizers with `-Zbuild-std`, C built with the same sanitizer | `references/ffi.md` |
| Which inputs break the parser? | `cargo fuzz run <target>`; corpus replayed under Miri | `references/supply-chain-and-verification.md` |
| Is the function free of panics and overflow for all small inputs? | Kani (`cargo kani`) | `references/supply-chain-and-verification.md` |
| Does a dependency have a known vulnerability or unsoundness? | `cargo audit`; `cargo deny check advisories` | `references/supply-chain-and-verification.md` |
| What does the shipped binary contain and enable? | `cargo auditable build` then `cargo audit bin`; `readelf -h -l -d`; `checksec file ./bin` | `references/security-hardening.md` |
| What does this check cost in the hot loop? | `cargo asm` or Compiler Explorer; `perf annotate` | `references/hot-path-and-review.md` |

## What this costs

- **Proof work.** Every `unsafe` block is a proof to write, review and keep true through
  later changes to the safe code around it.
- **Test time.** Miri is far slower than native execution and runs only the paths tests
  reach; fuzzing needs hours and a corpus; formal tools need specifications.
- **Portability of guarantees.** Miri cannot run most foreign code; sanitizers, CFI, stack
  protectors and CET need nightly Rust; layout and ABI facts can differ by target.
- **Maintenance of boundaries.** Bindings follow the C header's versions; generated headers
  are a public contract; each tool in the build (bindgen's libclang, CMake, a C compiler) is
  one more thing that can break or be compromised.
- **Decisions only the repository can make**: `panic` strategy, release overflow checks,
  dependency policy, publish-age delay, binary hardening flags. Propose them with a
  measurement; never change them as a side effect.
