# Log: `rust-unsafe-ffi-security` skill (new)

Date: 2026-11-30 (sources fetched, files written, examples compiled and verified). Scope:
`kit/.claude/skills/rust-unsafe-ffi-security/` (`SKILL.md`, `NOTICE.md` and ten files under
`references/`). The skill is new; nothing was imported. It serves items 22, 23 and the
`unsafe` part of item 16 of the maintainer's master guideline, Rust column.

## How the content was verified

- **Toolchain for programs:** the Rust Playground, stable channel. Its version endpoint
  reported rustc 1.100.1, Clippy 0.1.100 and rustfmt 1.11.0 on the day (the coordinator's
  note said 1.100.0; the Playground had moved to 1.100.1, the library fix released on
  2026-11-27). Miri ran on the Playground's nightly (rustc 1.102.0-nightly).
- **Both aliasing models.** The Playground's `/miri` endpoint accepts an `aliasingModel`
  field (`"stacked"` or `"tree"`; any other value is refused with "is not a valid aliasing
  model"). Every program with `unsafe` was run under both. This contradicts the coordinator's
  note that the Playground's Miri accepts no settings: it accepts this one, and it was used.
- **Published text is what was compiled.** After the files were written, a script
  (`verify.js` in the task's scratch folder) extracted every `rust` block from the published
  files and sent each to `/format` (must come back unchanged), `/clippy`, `/execute` and,
  when the block contains `unsafe`, `/miri` twice. Blocks fenced `rust,ignore` are skipped
  and are marked as not compiled in the text.
- **Compiler output:** Compiler Explorer, compiler `r11000` (rustc 1.100.0),
  `-C opt-level=3 --edition=2024 --crate-type=rlib`, x86-64, for the `RefCell` listings.
- **Facts** come from pages fetched on the day; stabilisation versions from the release
  notes (`doc.rust-lang.org/stable/releases.html`); crate versions, dates and minimum Rust
  versions from the crates.io API; repository state (archived, moved, last push) from the
  GitHub API.
- **Not executed:** every shell command, every `Cargo.toml`, `deny.toml` and
  `.cargo/config.toml` fragment, the `readelf` and `checksec` checks, and the tool
  invocations (`cargo fuzz`, `cargo audit`, `cargo vet`, `cargo kani`, `maturin`). No
  toolchain is installed on this machine.

## Results: Rust blocks

19 blocks. "fmt" = rustfmt left the block unchanged; "Clippy" = no warning with the default
lints; SB and TB = Miri with Stacked Borrows and with Tree Borrows.

| Block | fmt | Clippy | Run | Miri SB | Miri TB |
|---|---|---|---|---|---|
| `SKILL.md` 1 (exported decoder, the C boundary) | unchanged | clean | exit 0 | clean | clean |
| `unsafe-contract.md` 1 (`Ascii`, `unsafe trait Slot`) | unchanged | clean | exit 0 | clean | clean |
| `aliasing-and-provenance.md` 1 (raw pointer, then a new `&mut`) | unchanged | clean | exit 0 | **UB, as intended** | clean |
| `aliasing-and-provenance.md` 2 (pointer into `self`) | unchanged | clean | exit 0 | **UB, as intended** | **UB, as intended** |
| `aliasing-and-provenance.md` 3 (the same writer with an offset) | unchanged | clean | exit 0 | clean | clean |
| `aliasing-and-provenance.md` 4 (tagged pointer, strict provenance) | unchanged | clean | exit 0 | clean | clean |
| `uninit-transmute-layout.md` 1 (`try_array` with `DropGuard`) | unchanged | clean | exit 0 | clean | clean |
| `uninit-transmute-layout.md` 2 (conversions, NPO assertions) | unchanged | clean | exit 0 | no `unsafe` | |
| `uninit-transmute-layout.md` 3 (C tagged union) | unchanged | clean | exit 0 | clean | clean |
| `drop-variance-panic-safety.md` 1 (covariant `Slot`) | unchanged | clean | **request failed**: the program prints freed memory and the Playground could not return its output (HTTP 500) | **UB, as intended** | **UB, as intended** |
| `worked-examples.md` 1 (`MiniVec`) | unchanged | clean | exit 0 | clean | clean |
| `worked-examples.md` 2 (intrusive list) | unchanged | clean | exit 0 | clean | clean |
| `ffi.md` 1 (`extern` declarations) | unchanged | clean (as a library) | not linked: the C library does not exist there | not run | |
| `ffi.md` 2 (glibc `strlen`, `memchr`, `sqrt`) | unchanged | clean | exit 0 | clean | clean |
| `ffi.md` 3 (callbacks, trampoline, panic re-raised) | unchanged | clean | exit 0 | clean | clean |
| `ffi.md` 4 (exported handle API) | unchanged | clean | exit 0 | clean | clean |
| `ffi.md` 5 (imported opaque handle with RAII) | unchanged | clean | exit 0 | clean | clean |
| `security-hardening.md` 1 (bounded parser and fuzz body, `arbitrary` 1.5.0) | unchanged | clean | exit 0 | no `unsafe` | |
| `security-hardening.md` 2 (`subtle` 2.6.1, `zeroize` 1.9.1) | unchanged | clean | exit 0 | no `unsafe` | |

The block in `unsafe-contract.md` was changed after the full run (`#[must_use]` added on
`Table::get_mut`) and checked again: unchanged by rustfmt, Clippy clean, exit 0, clean under
both models.

Not compiled, and marked so in the text (`rust,ignore` fences or a note): the `Slot` struct
with the invariance field (the whole program was compiled to obtain E0597), the
`fuzz_target!` wrapper (`libfuzzer-sys` is not on the Playground; checked against docs.rs
0.4.13), the Kani harness (checked against Kani's README and tutorial). TOML fragments
(`[lints]`, `deny.toml`) and the `text` assembly excerpt are not code to compile.

## Observations quoted in the skill (all on the Playground unless stated)

| Statement | Evidence |
|---|---|
| Stacked Borrows rejects, Tree Borrows accepts (`&raw mut x`, then `&mut x`, then a write through the raw pointer) | Miri SB: "that tag does not exist in the borrow stack ... invalidated ... by a Unique retag"; TB: clean |
| Fixing it by deriving the pointer from the reference and using only the pointer afterwards | a separate program, clean under both models |
| A raw pointer into `self` is invalidated by `&mut self` in both models | SB: "invalidated ... by a Unique function-entry retag"; TB: "has state Disabled ... due to a foreign write access" |
| Reading through a parent after taking a raw pointer is accepted; using a `&mut` made from the raw pointer after reading through it is rejected by SB only | four programs (the skill pack's three patterns and a variant), each run under both models |
| A covariant `Slot<T>` written through `&self` allows a use after free | Miri, both models: "constructing invalid value of type &str: encountered a dangling reference (use-after-free)"; native run: the Playground returned HTTP 500 because the program's output could not be read (it printed freed memory) |
| With `PhantomData<Cell<T>>` the same `main` does not compile | E0597 "`local` does not live long enough", rustc 1.100.1 |
| `static_mut_refs` is an error in edition 2024 | "error: creating a shared reference to mutable static ... `#[deny(static_mut_refs)]` (part of `#[deny(rust_2024_compatibility)]`) on by default", rustc 1.100.1 |
| Stack overflow aborts and is not caught by `catch_unwind` | 50 million `[` into a recursive function inside `catch_unwind`: "has overflowed its stack", "fatal runtime error: stack overflow, aborting", SIGABRT |
| Miri can call a Rust `#[no_mangle]` function through an `extern` declaration, and `strlen`, `memchr`, `sqrt` | probe program, clean |
| Miri cannot call `qsort` or `strchr` | "unsupported operation: can't call foreign function `qsort` on OS `linux`" (same for `strchr`) |
| The `extern` declaration block (link attribute, `safe fn`, `link_name` on a `safe static`, variadic) is valid | compiled and linted as a library crate; not linked |
| `RefCell::borrow_mut` costs a compare and branch; in a plain loop LLVM peels one iteration and vectorises; with an opaque call in the loop the check, load and store stay per iteration | Compiler Explorer listings of `bump_refcell`, `bump_cell`, `bump_mut`, `add_each_borrow`, `add_one_borrow`, `add_each_borrow_opaque` |
| `arbitrary` on the Playground has no `derive` feature | E0599/"cannot find derive macro `Arbitrary`"; the example implements the trait by hand instead (which also bounds nesting) |

## Sources fetched, per file

- **`SKILL.md`**: everything below, summarised; Playground `/meta/versions`.
- **`references/unsafe-contract.md`**: Reference (unsafety, `unsafe` keyword, behavior
  considered undefined, external blocks, attributes, static items, operator expressions);
  Nomicon (meet safe and unsafe, what unsafe does, working with unsafe, safe/unsafe
  meaning, leaking); UCG glossary; edition guide (unsafe extern, unsafe attributes,
  `unsafe_op_in_unsafe_fn`, static mut references, newly unsafe functions, never type
  fallback); release notes 1.71 to 1.100.1; rustc lint listings (allow, warn, deny); Clippy
  lint list (stable); Cargo book (lints); `std::str::from_utf8_unchecked`.
- **`references/aliasing-and-provenance.md`**: Reference (undefined behaviour, raw borrow
  operators); `std::ptr` module; pointer methods (`add`, `wrapping_add`, `offset_from`,
  `is_aligned`, `addr`, `map_addr`); `NonNull`; `std::boxed`; `Vec::as_mut_ptr`;
  `UnsafeCell`; `slice::from_raw_parts`; Miri README.
- **`references/uninit-transmute-layout.md`**: `MaybeUninit`, `ManuallyDrop`, `transmute`,
  `zeroed`, `forget`, `DropGuard`, `conjure_zst`, `std::option`, `Box::new_uninit`,
  `GlobalAlloc::alloc`; Reference (type layout, unions, invalid values); Nomicon
  (transmutes, unchecked uninitialised memory, other reprs); release notes.
- **`references/drop-variance-panic-safety.md`**: Reference (subtyping and variance,
  destructors, panic); Nomicon (subtyping, `PhantomData`, drop check, exception safety,
  unwinding, leaking); `NonNull`, `std::ops::Drop`, `std::pin`, `catch_unwind`,
  `UnwindSafe`.
- **`references/worked-examples.md`**: `std::alloc` (`alloc`, `realloc`, `dealloc`,
  `handle_alloc_error`, `Layout::array`), `GlobalAlloc`, `std::ptr`, `std::pin`, Nomicon's
  `Vec` chapter.
- **`references/ffi.md`**: Reference (external blocks, functions, panic, linkage,
  behaviour considered undefined); Nomicon FFI; `std::ffi` (`c_int`, `c_long`, `c_char`,
  `CStr`, `CString`), `std::boxed`, `std::option`, `catch_unwind`, `resume_unwind`; Cargo
  book (build scripts, targets); rustc lint listing; cppreference (`memcpy`, `memchr`);
  Miri README; release notes 1.44, 1.71, 1.77, 1.81, 1.89, 1.98, 1.99.
- **`references/interop-tools.md`**: bindgen User Guide (introduction, requirements,
  allowlisting, C++, FAQ), docs.rs `bindgen` (`Builder`, `RustEdition`), bindgen
  `CHANGELOG.md`; cbindgen `README.md`, `docs.md`, `CHANGES`; docs.rs `cc` (crate and
  `Build`), `cmake`, `cpp`, `libloading`, `pyo3::panic::PanicException`; cxx.rs (index,
  `extern "C++"`, `extern "Rust"`, `Result`, bindings, async, Cargo); autocxx.dev (index,
  safety), READMEs of `google/autocxx` and `Choochmeque/autocxx`; Corrosion README and usage
  page, its latest GitHub release; PyO3 guide (index, parallelism, migration, features,
  free-threading); maturin guide; Wasmtime security page; wasm-bindgen README; rustc
  platform support.
- **`references/security-hardening.md`**: rustc book (exploit mitigations, codegen
  options); Unstable Book (`sanitizer`, `stack-protector`, `cf-protection`,
  `branch-protection`); Cargo book (profiles); integer methods (`strict_add`,
  `unchecked_add`); Reference (overflow in operator expressions); `handle_alloc_error`;
  `std::thread`; docs.rs `subtle` (crate, `ConstantTimeEq`), `zeroize` (crate,
  `Zeroizing`), `secrecy`, `rustls` (crate, `client`), `aws-lc-rs`, `getrandom`, `rand`
  (`ThreadRng`), `libfuzzer-sys`; `ring` README; checksec README and release; Miri README.
- **`references/supply-chain-and-verification.md`**: rustsec.org; advisory-db README;
  `cargo-audit` README; cargo-deny (index, advisories, licenses, bans, sources); cargo-vet
  book (index, how it works, audit criteria); READMEs of cargo-geiger, cargo-auditable,
  cargo-cyclonedx, cargo-fuzz, bolero, Kani, Prusti, Creusot, Verus, Flux; Rust Fuzz Book
  (cargo-fuzz, setup, structure-aware fuzzing, afl and its tutorial); LLVM libFuzzer
  documentation; docs.rs `libfuzzer-sys` (`fuzz_target!`, `Corpus`), `arbitrary` (crate,
  trait, `Unstructured`), `proptest`; Kani installation guide, Rust feature support and
  tutorials; nextest Miri page; Cargo book (configuration, resolver, lints, unstable);
  rustup book (components); rust-analyzer configuration.
- **`references/hot-path-and-review.md`**: standard library pages for the unchecked
  operations; release notes 1.27 to 1.88; Compiler Explorer.

## The guideline's names, each checked

| Name | Result |
|---|---|
| `cxx` 1.0.205 | Maintained (dtolnay); bridge model, supported types, exception and panic behaviour from cxx.rs |
| `autocxx` 0.31.0 | **`google/autocxx` is archived**; Google's README says it is no longer maintained by Google and points to the fork `Choochmeque/autocxx`, which now publishes the crate (Rust 1.88+, C++14+), and suggests `cxx` or Crubit for new users. The skill states this |
| `cbindgen` 0.29.4 | Maintained (Mozilla); handles `#[unsafe(no_mangle)]` since 0.28 (changelog) |
| Corrosion 0.6.1 | Maintained; CMake 3.22 or later |
| rustup, cargo, Clippy, rustfmt, rust-analyzer | Covered for what concerns this skill (components, lints, `check.command`) |
| Miri | README read in full for flags and limits; both models run |
| cargo-nextest 0.9.152 | `cargo miri nextest run` per its documentation |
| `cargo-audit` 0.23.0, `cargo-deny` 0.22.2 | Maintained; current configuration keys taken from the cargo-deny documentation |
| `cargo-fuzz` 0.13.2, `libfuzzer-sys` 0.4.13 | Maintained; needs nightly. The README says not on Windows; the Fuzz Book's setup page lists Windows with MSVC AddressSanitizer. The skill reports both |
| loom 0.7.3, shuttle 0.9.10 | Belong to `rust-lock-free-concurrency`; pointed to |
| `rustls` 0.23.46 | Maintained; default provider `aws-lc-rs`; verification cannot be disabled in the main API; a `danger` module exists |
| `ring` 0.17.14 | Last release 2025-03-11; README calls the project "an experiment" and advises reviewing every commit; the repository is not archived (last push 2026-11-07). The skill says to prefer a maintained provider for new code |

Also checked and used: `bindgen` 0.73.2, `cc` 1.12.0, `cmake` 0.1.58, `pkg-config` 0.3.34,
`cpp` 0.5.12, `pyo3` 0.30.1, `maturin` 1.16.0, `wasm-bindgen` 0.2.130 (repository moved to
`wasm-bindgen/wasm-bindgen`), `wasmtime` 51.0.0, `wasmer` 7.5.0, `libloading` 0.9.1, `afl`
0.19.0, `honggfuzz` 0.5.63, `arbitrary` 1.5.0, `proptest` 1.12.0, `bolero` 0.13.7,
`kani-verifier` 0.68.0, Prusti (repository moved to `prusti/prusti`), Creusot, Verus, Flux,
`cargo-vet` 0.10.3, `cargo-geiger` 0.14.0 (repository moved to `geiger-rs/cargo-geiger`),
`cargo-auditable` 0.7.8, `cargo-cyclonedx` 0.5.10, `subtle` 2.6.1, `zeroize` 1.9.2,
`secrecy` 0.10.3, `aws-lc-rs` 1.19.0, `getrandom` 0.4.3, `rand` 0.10.4, `landlock` 0.4.8,
`seccompiler` 0.5.0, `libseccomp` 0.4.0, `caps` 0.5.6, checksec 3.2.0.

## Errors found in the skill pack

`rust/rust-unsafe` and its reference:

- "`unsafe` grants exactly five capabilities": the Reference lists eight unsafe operations
  (also declaring an `extern` block, applying an unsafe attribute, and calling a safe
  `#[target_feature]` function from a function without those features).
- The transmute section turns a `&[u8]` into a `&[f32]` with
  `from_raw_parts(bytes.as_ptr() as *const f32, 1)`: the bytes have alignment 1, so this is
  undefined behaviour (misaligned reference). It also calls `u32::from_ne_bytes(bytes)` with
  a `&[u8]`, which does not compile (it takes `[u8; 4]`).
- `MyVec`: starts with `NonNull::dangling()` and `cap = 0`, and its `Drop` calls
  `dealloc` unconditionally: deallocating a pointer that was never allocated is undefined
  behaviour. Zero-sized types are not handled.
- `AlignedBuffer`: the comment says `Layout::from_size_align` checks that the size is
  non-zero (it does not; allocating zero bytes is undefined behaviour); `as_slice` returns
  uninitialised memory as `&[u8]` (undefined behaviour); no `Drop` (leak).
- `SelfRef` pinned without `PhantomPinned`: the type is `Unpin`, so `Pin` guarantees
  nothing and the self-pointer can dangle after a move out of the pin.
- The Stacked Borrows "violation" (`let raw = &mut x as *mut u32; let shared = &x;` then a
  read through `raw`) is accepted by Miri under both Stacked and Tree Borrows (run).

`rust/rust-sanitizers-miri` and its reference:

- `-Z sanitizer=undefined` does not exist for Rust (Unstable Book list of sanitizers).
- "`cargo-sanitize` (wrapper) ... `cargo sanitize address`" as a stable alternative: the
  crate of that name (0.2.0) "sanitize[s] a Cargo.toml file to remove dependencies outside
  of the default registry" (its crates.io description); it runs no sanitizer.
- Miri is described as "compile-time UB detection"; it is an interpreter that checks at run
  time, on the executed paths.
- "Data races (with `-Zmiri-tree-borrows`)" and "detects races via Stacked Borrows": data
  race detection is on by default and independent of the aliasing model (README).
- `-Zmiri-strict-provenance` described as "Stacked Borrows model (strict aliasing)": it is
  provenance checking (integer-to-pointer casts stop execution).
- `-Zmiri-check-number-validity` and `-Zmiri-tag-raw-pointers` are not in the current
  README's flag list.
- Two more aliasing "violations" are accepted by both models when run: `ptr = &mut x as
  *mut u32; _ref = &x; *ptr = 10`, and `r = &mut *raw; *raw` with `r` not used afterwards
  (that one becomes a Stacked Borrows error only if `r` is used after the read).
- Overhead figures ("~100x", "2x", "5-15x", "3x", "<2x") without sources: not carried over.

`rust/rust-ffi` and its reference:

- `unsafe impl Sync for MyLib {}` justified by "handle is not shared across threads": that
  is the argument for `Send` at most; `Sync` means shared.
- Exported functions `mylib_destroy` and `mylib_process` are safe `extern "C" fn`s that
  dereference raw pointer arguments (`&mut *ptr`, `from_raw_parts`) with no null or length
  check and no `unsafe` on the signature: unsound from Rust (Clippy's
  `not_unsafe_ptr_arg_deref`, deny by default), plus `n as c_int` truncation and no panic
  handling.
- bindgen reference: `.no_partialeq("MyStruct")` is labelled "Raw pointer → NonNull" and
  `.raw_line(...)` "Callback type as function pointer"; neither does that. A `bindgen.toml`
  configuration file is shown; no such file is described in bindgen's guide or API docs.
- cbindgen's `build.rs` writes `include/mylib.h` into the source tree; Cargo says build
  scripts should not modify files outside `OUT_DIR`.
- `cc`: `.static_flag(true) // Build static lib`: deprecated, "cc only creates static
  libraries, setting this does nothing" (docs.rs `cc` 1.12.0).

`rust/rust-security`:

- `deny.toml` uses `vulnerability = "deny"`, `[licenses] unlicensed` and `[licenses] deny`:
  those keys were removed and now produce errors; and `unmaintained = "warn"`, where the key
  now takes `all`, `workspace`, `transitive` or `none` (cargo-deny documentation).
- Advisory "types" list `yanked` next to `unsound` and `unmaintained`: the informational
  kinds in advisory-db are `unsound`, `unmaintained` and `notice`; yanked versions are a
  registry state the tools report, not an advisory type.
- The "SAFE pattern" for FFI is again a safe `extern "C" fn` dereferencing a raw pointer.

`runtimes/fuzzing`: "`return 0; // Always return 0 (non-zero means discard input)`": the
LLVM documentation says `-1` rejects an input and other non-zero values are reserved
(consistent with the C++ kit's finding).

`runtimes/binary-hardening`, `runtimes/sanitizers`, `runtimes/wasm-*`, `security/*`: C and
C++ material; used only as a topic checklist. `runtimes/formal-verification`: the Kani
points used here (`kani::any`, `kani::assume`, `#[kani::proof]`) agree with Kani's own
documentation.

## Errors and outdated statements found in the books

- *Programming Rust* (2018), chapter "Unsafe Code": lists "`str` values that are not
  well-formed UTF-8" among invalid values; the Reference now treats a `str` like `[u8]`
  (initialised bytes), and the UCG glossary uses the non-UTF-8 `str` as its example of a
  valid but unsafe value. Says the program "must not unwind across a call made from another
  language": since Rust 1.81 an `extern "C"` boundary aborts, and `"C-unwind"` (1.71) makes
  unwinding across defined. Its `Zeroable` example uses an unstable `core` trait of 2018.
  `extern` blocks without `unsafe` and `std::os::raw` types reflect the pre-2024 language.
- *Rust for C++ Developers* (2026), optimisation chapter: says that after
  `Vec::with_capacity` and `set_len` "we are given an entirely uninitialized buffer and are
  free to write into any element". `Vec::set_len` requires the elements up to the new length
  to be initialised, Clippy denies the pattern (`uninit_vec`), and writing through indexing
  would drop uninitialised "old" values. In the C++ chapter, `toml_free_table` is declared
  with `*const c_void` for a C parameter `void *`.
- *Rust Standard Library Cookbook* (2018): "the `unsafe` keyword ... disables the borrow
  checker". The Rust Book (chapter 20) says the opposite: `unsafe` does not turn off the
  borrow checker.
- *Speed Up Your Python with Rust* (2021): `Python::acquire_gil` (removed in PyO3 0.19) and
  `&PyModule` parameters (the GIL-refs API, removed in 0.23); `Python::with_gil` and
  `allow_threads`, which later replaced them, were themselves renamed `attach` and `detach`
  in 0.26.
- *Programming WebAssembly with Rust* (2019, beta): "Any extern function must be wrapped in
  an unsafe block to invoke it": since Rust 1.82 items of an `unsafe extern` block can be
  declared `safe`. `#[no_mangle]` must be written `#[unsafe(no_mangle)]` in edition 2024.
- *Effective Rust* (2024), items on `unsafe` and FFI: nothing wrong found; its syntax is
  pre-edition-2024.

## Disagreements between primary sources

- `rustls` documentation: "aws-lc-rs has additional build-time dependencies like cmake";
  `aws-lc-rs` documentation: non-FIPS builds never require CMake (FIPS builds do). The skill
  follows `aws-lc-rs`, which owns the question, and mentions the other statement.
- `cargo-fuzz` README (not Windows) against the Rust Fuzz Book's setup page (Windows with
  MSVC AddressSanitizer): both reported.
- The Reference says a pointer for a zero-sized access is never dangling, "even if it is a
  null pointer"; `std::ptr` says a null pointer is never valid for reads or writes and
  that every *non-null* pointer is valid for zero-sized accesses. The skill gives the
  stricter rule (non-null), which also matches what references and slices require.

## Differences from the kit's baseline, for the final consistency pass

- `advanced-rust-engineering/references/unsafe-and-ffi.md` says, for `cxx`, that an exception
  from a C++ function not declared with `Result` calls `std::terminate`. It does not mention
  the other direction, which this skill adds from cxx.rs: a panic in *any* `extern "Rust"`
  function aborts, `Result` or not.
- The same file's UB table lists Miri as the detector for aliasing violations without saying
  that Miri has two models that disagree; this skill shows a measured case.
- The baseline's `RingBuf` example is consistent with this skill's `MiniVec` (single
  construction point, invariants, `SAFETY` comments); no conflict.

## Left unconfirmed

None in the published text. Items deliberately left out because they could not be
confirmed: whether bindgen 0.73 emits `unsafe extern` blocks for edition 2024 by default
(the API offers `RustEdition::Edition2024` and its default is the newest edition the target
supports; the output was not generated); C's `_Bool` ABI equivalence with Rust's `bool`
(the Reference fixes only `bool`'s own representation, which is what the skill states);
`-Z ehcont-guard` status; the meaning of `cargo-web` in the WebAssembly book today.

## For the maintainer or the coordinator

- Root files: add the skill to `README.md`, `CHANGELOG.md`, `docs/roadmap.md` and
  `THIRD-PARTY-NOTICES.md` (the MIT skill pack as consulted; six books as consulted, listed
  in `NOTICE.md`).
- `advanced-rust-engineering/SKILL.md` and `references/unsafe-and-ffi.md`, and
  `.claude/rules/security.md`, could point to this skill.
- The Playground's `/miri` endpoint takes `aliasingModel: "tree"`; other skills that said
  Tree Borrows could not be run there can now run it.
- The Playground's stable channel is 1.100.1 as of 2026-11-30.
- The examples follow rustfmt and default Clippy, and carry `#[must_use]` on functions whose
  result is their purpose, as `kit/.claude/rules/coding-style.md` asks.

## Final revision (2026-12-07)

An independent second review of every file, as part of the kit's soundness core: every
`// SAFETY:` argument re-derived from the Reference (unsafety, behaviour considered undefined,
invalid values, functions and unwinding, panic), the Nomicon and the std documentation; every
block with `unsafe` run again under Miri with Stacked Borrows and with Tree Borrows; every
`unsafe impl` and every exported `extern "C"` function checked against its contract.

### Changes, with sources

| File | Was | Now | Source |
|---|---|---|---|
| `SKILL.md` | "One block of `extern` declarations was compiled as a library and not linked" | Type-checked and linted with Clippy as a library, not built: with `kind = "static"` rustc needs the library to build the crate | Playground build of `ffi.md` 1: "error: could not find native static library `engine`, perhaps an -L flag is missing?"; Clippy on the same block clean |
| `ffi.md`, first line of block 1 | "compiled and linted, not linked" | "type-checked and linted (Clippy), not built" | Same |
| `interop-tools.md` | `cc` 1.12.0; `wasmtime` 51.0.0; `wasmer` 7.5.0; versions "(2026-11-30)" | `cc` 1.13.0 (2026-12-04; `cargo_metadata` still defaults to true and still emits `rustc-link-lib` and `rustc-link-search`; `flag_if_supported`, `warnings`, `define` unchanged); `wasmtime` 51.0.1 (52.0.0-rc.1 is a pre-release); `wasmer` 7.6.0; versions dated 2026-12-07 | crates.io API; docs.rs `cc` 1.13.0 `Build` |
| `security-hardening.md` | `rustls` 0.23.46, `getrandom` 0.4.3; Playground `zeroize` 1.9.1 | `rustls` 0.23.48 (aws-lc-rs still the default provider; "Certificate verification cannot be turned off or disabled in the main API" still in its documentation); `getrandom` 0.4.4 (released 2026-12-07); the Playground now carries `zeroize` 1.9.2 | crates.io API; docs.rs rustls 0.23.48 and getrandom 0.4.4 |
| `security-hardening.md`, `fuzz_one` | `let _ = parse(data);` with a comment naming the property only | The comment also says why the `Result` is dropped: an `Err` is a correct answer to bad input | `.claude/rules/error-handling.md` (`let _ =` on a `Result` needs the reason) |
| `supply-chain-and-verification.md`, Kani harness | `let _ = crate::parse(..)` with no comment | Comment: the property is "no panic"; an `Err` is a correct result | Same rule |
| same | `cargo-deny` 0.22.2; `afl` 0.19.0 | 0.22.3 (2026-12-03; a fix, no configuration change); 0.19.2 (2026-12-05; 0.19.1 and 0.19.2 are fixes and a republish) | crates.io API; cargo-deny `CHANGELOG.md`; afl.rs `CHANGES.md` |
| File headers | First-pass dates | Re-check date added where versions were re-read | This revision |

### Re-verified and found correct (bulk)

- **Reference**: the operations that need `unsafe` (including declaring an `extern` block,
  edition 2024, and applying an unsafe attribute) and the four unsafe attributes
  (`export_name`, `link_section`, `naked`, `no_mangle`); the whole undefined-behaviour list
  and the invalid-values list against both tables of `unsafe-contract.md`; the unwinding
  table of "Functions" (including "either no destructors ... or all destructors up until the
  ABI boundary will run ... unspecified") and "Unwinding across FFI boundaries"; the aliasing
  principles and the liveness rules quoted in `aliasing-and-provenance.md`.
- **std**: `ptr` module (provenance cannot grow or be recombined; reference and pointer
  accesses cannot be interleaved; exposed provenance "on much less solid footing"; MMIO always
  exposed); `Option` representation (the NPO list and the zero-bytes column, `U: Sized`);
  `transmute` (integer-to-pointer "a largely unspecified operation"); `MaybeUninit`
  (`Option<bool>` 1 byte, `Option<MaybeUninit<bool>>` 2); `conjure_zst` (1.100, `unsafe`,
  inhabited ZSTs only, forgeable-token warning); `Drop` (double panic, a value whose
  destructor panicked counts as dropped); Nomicon `PhantomData` (RFC 1238, the no-`Drop`
  edge case, `#[may_dangle]`).
- **Miri README**: Tree Borrows "even more experimental", the final model "likely ... stricter
  than Tree Borrows"; `-Zmiri-strict-provenance`, `-Zmiri-permissive-provenance`.
- **Release notes** for every row of the "What changed recently" table (1.71, 1.77, 1.81,
  1.82, 1.84, 1.86, 1.88, 1.92, 1.93, 1.95, edition 2024, 1.99, 1.100), the `unsafe_code`
  change of 1.98, `missing_abi` warn by default since 1.86, `c_void_returns` 1.98, `i128`
  leaving `improper_ctypes_definitions` 1.89, `catch_unwind` zero cost 1.44, `repr(C)` enum
  warning 1.93, `repr(transparent)` change 1.98, `strict_add` 1.91, `-C relro-level` 1.79,
  `-C control-flow-guard` 1.47, `unwrap_unchecked` 1.58, `assert_unchecked` 1.81,
  `unchecked_add` 1.79, `get_disjoint_mut` 1.86, `as_chunks` 1.88, `is_aligned` 1.79, Cargo
  1.100 (lint system with `unused_dependencies`, minimum publish age).
- **Lint levels** in 1.100 (rustc lint listing and Clippy list): every row of the lint table
  of `unsafe-contract.md`, and `missing_transmute_annotations` (suspicious, warn),
  `eager_transmute` (deny), `transmute_undefined_repr` (nursery), `unnecessary_transmutes`
  (warn), `improper_ctypes_definitions` (warn), `clashing_extern_declarations` (warn),
  `ffi_unwind_calls` (allow).
- **Cargo book**: `cargo::unused_dependencies` is in group `style`, level `warn`;
  `registry.global-min-publish-age`, `registries.<name>.min-publish-age` and
  `resolver.incompatible-publish-age` (default `deny`).
- **The `RefCell` assembly** of `hot-path-and-review.md` produced again on Compiler Explorer
  (rustc 1.100.0, `-C opt-level=3`): `cmp`/`jne`/`inc` for one borrow, a single `inc` for
  `&mut u64` and `Cell<u64>`, the first iteration peeled and the rest vectorised in a plain
  loop, and the compare and branch kept per iteration when the loop calls an opaque function.
- **Soundness** of every `unsafe` block and impl: the C boundary example (null and zero
  length before `from_raw_parts`, output written only on success, panics caught); `Ascii` and
  the `unsafe trait Slot` table; `TaggedBox` (strict provenance only); `try_array` with
  `DropGuard` (exactly the initialised prefix dropped on error and on panic); the union read
  after the tag test; `MiniVec` (allocation invariants, leak amplification and the `Backshift`
  guard, `Send`/`Sync` bounds as `Vec`'s); the intrusive list (pinned nodes, unlink in `Drop`,
  no user code during a walk, `!Send`/`!Sync` by its fields); the callback trampoline (context
  valid for the call, panic carried across C as data); the opaque `Counter` and `RingHandle`
  APIs (ownership through `Box`/`Drop`, no `Send`/`Sync`).
- **Repository state**: Corrosion v0.6.1 still the latest release; `google/autocxx` archived;
  checksec 3.2.0 still the latest release; RFC and crate versions as above.

### What was run (Rust Playground, 2026-12-07)

Stable 1.100.1, edition 2024; rustfmt; Clippy 0.1.100; Miri on nightly 1.102 with
`aliasingModel` `stacked` and `tree`.

| Result | Blocks |
|---|---|
| rustfmt unchanged | All 19 `rust` blocks and the 3 `rust,ignore` blocks |
| Built, run, Clippy clean | 17 programs |
| Clippy clean, build fails for want of the C library, as now stated | `ffi.md` 1 |
| Run prints freed memory, as the text says (the Playground returned an error for its output) | `drop-variance-panic-safety.md` 1 |
| Miri clean, both models | `SKILL.md` 1; `aliasing-and-provenance.md` 4; `ffi.md` 2, 3, 4, 5; `uninit-transmute-layout.md` 1, 3; `unsafe-contract.md` 1; `worked-examples.md` 1, 2 |
| Miri as the text says | `aliasing-and-provenance.md` 1 (Stacked Borrows rejects, Tree Borrows accepts), 2 (both reject); `drop-variance-panic-safety.md` 1 (both: dangling reference, use after free) |

The two edited blocks (`ffi.md` 1, first line; `security-hardening.md` 1, a comment) were run
again after the edit with the same results. The Kani harness (`rust,ignore`) was checked with
rustfmt only.

### For the coordinator

- No disagreement with `FACTS-RUST.md` was found. The crate versions above can be added to it.

