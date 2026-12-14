# Lints and tools that help a review

Mechanical help for the areas of `../SKILL.md`. A tool narrows where to look; a clean run proves
nothing, and a warning is a finding only when the change introduced it and its mechanism holds
in this code. Every tool here is optional in a review, and the review never applies a fix.

Checked on 2026-12-07: Clippy lint names, groups and default levels against the Clippy lint
list for `rust-1.100.0` (clippy.rust-lang.org, identical to the stable list that day); rustc
lint levels against the rustc book's lint listing; Cargo options against the Cargo book; the
other tools against their own documentation (sources at the end).

## Running Clippy for a review

```bash
# Only on code the user trusts: compiling runs the change's build scripts and procedural macros.
# --locked: Cargo exits with an error instead of writing a new Cargo.lock.
cargo clippy --locked --workspace --all-targets --all-features -- \
  -W clippy::undocumented_unsafe_blocks -W clippy::multiple_unsafe_ops_per_block
```

- `-W clippy::<lint>` after `--` turns a lint on for this run only, without touching the repo's
  configuration (Clippy README). The repo's `[lints]` table and `clippy.toml` still apply.
- It writes build output under `target/` and nothing else in the repo. Never `--fix`.
- **Groups** (Clippy README): `correctness` (deny), `suspicious`, `style`, `complexity` and
  `perf` (warn) are on by default; `pedantic` ("rather strict or have occasional false
  positives"), `restriction` ("prevent the use of language and library features", never to be
  enabled as a whole) and `nursery` ("still under development") are off. A `restriction` lint
  reports a use, not a defect; a `nursery` lint can be wrong.
- Read a warning back in the code before reporting it, and drop any that the repo turned off on
  purpose.

## Clippy lints by area (Clippy 1.100)

| Area | Lint | Group, default | What it reports |
|---|---|---|---|
| `unsafe` | `undocumented_unsafe_blocks` | restriction, allow | An `unsafe` block or impl without a `// SAFETY:` comment on the lines before it |
| `unsafe` | `multiple_unsafe_ops_per_block` | restriction, allow | More than one unsafe operation in one block |
| `unsafe` | `missing_safety_doc` | style, warn | A public `unsafe fn` without a `# Safety` section |
| `unsafe` | `uninit_vec` | correctness, deny | `Vec::with_capacity` or `reserve` followed by `set_len` |
| `unsafe` | `uninit_assumed_init`, `mem_replace_with_uninit` | correctness, deny | Reading uninitialised memory as a value |
| `unsafe` | `not_unsafe_ptr_arg_deref` | correctness, deny | A public safe function that dereferences a raw-pointer argument |
| `unsafe` | `transmute_undefined_repr` | nursery, allow | A transmute between types whose layout is not defined |
| `unsafe` | `ptr_as_ptr`, `borrow_as_ptr`, `cast_ptr_alignment` | pedantic, allow | `as` casts between pointer types; `&x as *const _`; casts to a stricter alignment |
| Send and Sync | `non_send_fields_in_send_ty` | nursery, allow | An `unsafe impl Send` for a type with a field that is not `Send` |
| Send and Sync | `arc_with_non_send_sync` | suspicious, warn | `Arc<T>` where `T` is not `Send + Sync` |
| Errors and panics | `unwrap_used`, `expect_used`, `panic`, `todo`, `unimplemented`, `unreachable` | restriction, allow | The panicking calls themselves |
| Errors and panics | `indexing_slicing`, `get_unwrap` | restriction, allow | Indexing and slicing that can panic; `.get(..).unwrap()` |
| Errors and panics | `arithmetic_side_effects` | restriction, allow | Arithmetic that can overflow or panic |
| Errors and panics | `cast_possible_truncation`, `cast_sign_loss`, `cast_possible_wrap` | pedantic, allow | `as` casts that change the value |
| Errors and panics | `unwrap_in_result`, `panic_in_result_fn` | restriction, allow | Panics inside a function that returns `Result` |
| Errors and panics | `let_underscore_must_use` | restriction, allow | `let _ =` on a `#[must_use]` value |
| Errors and panics | `exit` | restriction, allow | `std::process::exit` |
| Errors and panics | `missing_errors_doc`, `missing_panics_doc` | pedantic, allow | Public functions without `# Errors` or `# Panics` |
| Ownership and copies | `ptr_arg` | style, warn | `&String`, `&Vec<T>`, `&PathBuf` parameters |
| Ownership and copies | `unnecessary_to_owned` | perf, warn | An owned copy that is only borrowed |
| Ownership and copies | `redundant_clone`, `needless_collect` | nursery, allow | A clone or a `collect` that is not needed |
| Ownership and copies | `clone_on_ref_ptr` | restriction, allow | `.clone()` on `Rc`, `Arc` or `Weak` instead of `Arc::clone(&x)` |
| Ownership and copies | `needless_pass_by_value`, `large_types_passed_by_value` | pedantic, allow | An argument taken by value and not consumed; a large `Copy` argument passed by value |
| Ownership and copies | `mem_forget` | restriction, allow | `mem::forget` on a type with a destructor |
| Layout | `large_enum_variant`, `box_collection` | perf, warn | One variant much larger than the others; `Box<Vec<T>>` and similar |
| Layout | `large_stack_arrays` | pedantic, allow | Large arrays on the stack |
| Locks | `mutex_atomic`, `mutex_integer` | restriction, allow | A `Mutex` around a value an atomic could hold |
| Locks | `significant_drop_in_scrutinee`, `significant_drop_tightening` | nursery, allow | A guard kept alive by a `match` scrutinee, or longer than its last use |
| Async | `await_holding_lock`, `await_holding_refcell_ref` | suspicious, warn | A `std`/`parking_lot` guard or a `RefCell` borrow alive across `.await` |
| Async | `await_holding_invalid_type` | suspicious, warn | Types the repo lists in `clippy.toml` (`await-holding-invalid-types`) held across `.await` |
| Async | `let_underscore_future` | suspicious, warn | A future bound to `_`, which is never polled |
| Async | `large_futures` | pedantic, allow | A future larger than `future-size-threshold` (default 16 384 bytes) |
| Async | `future_not_send` | nursery, allow | A function or method whose returned future is not `Send` |
| Hot path | `print_stdout`, `print_stderr`, `dbg_macro`, `use_debug` | restriction, allow | Writes to stdout or stderr, and `Debug` formatting |
| Hot path | `inline_always` | pedantic, allow | `#[inline(always)]` |
| API | `must_use_candidate` | pedantic, allow | Public functions whose result is the only reason to call them |
| API | `wildcard_enum_match_arm` | restriction, allow | A `_` arm over an enum |

## rustc lints worth knowing

| Lint | Level (rustc 1.100) | Note |
|---|---|---|
| `unsafe_op_in_unsafe_fn` | allow up to edition 2021, warn from 2024 | An unsafe operation in an `unsafe fn` body without its own `unsafe` block |
| `unsafe_code` | allow | The repo forbids `unsafe` with `unsafe_code = "forbid"` under `[lints.rust]` |
| `unused_must_use` | warn | A dropped `Result` or other `#[must_use]` value |
| `static_mut_refs` | warn; deny by default in edition 2024 (edition guide) | A reference to a `static mut` |
| `missing_docs` | allow | Public items without documentation |
| `unfulfilled_lint_expectations` | warn | An `#[expect(...)]` whose lint no longer fires |

## Tools for the Confirm line

The review names these; it does not run the ones that need a nightly toolchain, privileges, an
installation or a long run. The user runs them, or `/rust-validate`, `/rust-debug` and
`/rust-optimize` do. Since rustup 1.28.1, a `cargo +nightly` command installs a missing nightly
toolchain by itself unless `RUSTUP_AUTO_INSTALL=0` is set (rustup book, "Environment
variables"); whoever runs one checks `rustup toolchain list` first.

| Question | Command | Detail |
|---|---|---|
| Is the `unsafe` code free of undefined behaviour on the tested paths? | `cargo +nightly miri test`, then `MIRIFLAGS="-Zmiri-tree-borrows" cargo +nightly miri test` | Stacked Borrows is Miri's default model; Tree Borrows is the alternative. `cargo miri nextest run` cannot see races between tests (Miri README). `.claude/skills/rust-debugging-profiling-observability/references/ub-detection.md` |
| Concurrent `unsafe` code under many schedules | `MIRIFLAGS="-Zmiri-many-seeds=0..32" cargo +nightly miri test -p <crate>` | Same file, section 6 |
| Is a lock-free protocol correct under every interleaving of a small model? | `RUSTFLAGS="--cfg loom" cargo test --release --lib` | `.claude/skills/rust-lock-free-concurrency/references/verification.md`, "loom" |
| Memory errors or races in the assembled program | `RUSTFLAGS=-Zsanitizer=address RUSTDOCFLAGS=-Zsanitizer=address cargo +nightly test -Zbuild-std --target x86_64-unknown-linux-gnu` (`thread` for ThreadSanitizer) | `ub-detection.md`, section 3; ThreadSanitizer does not understand `fence` |
| Does the hot path allocate? | A counting `#[global_allocator]` test | `.claude/skills/rust-memory-allocators/references/hidden-allocations.md` |
| What does this function compile to? Does it keep a bounds check? | `cargo asm -p <crate> --lib <path>` (cargo-show-asm) | `.claude/skills/rust-compiler-codegen-build/references/pipeline-and-reading-output.md` |
| Which features are on, and who enabled them? | `cargo tree -e features -i <crate>` | `.claude/skills/rust-compiler-codegen-build/references/build-system.md` |
| Does the change break the public API? | `cargo semver-checks` | Below |
| Where is the `unsafe` code in the dependency tree? | `cargo geiger` | It counts; it does not judge (`.claude/skills/rust-unsafe-ffi-security/references/supply-chain-and-verification.md`) |
| Known vulnerabilities in the dependencies | `cargo audit`; `cargo deny check` where the repo has a `deny.toml` | Same file. Only on projects the user trusts: `cargo audit` runs `cargo update` to create a lock file when there is none |

**cargo-semver-checks** (installed by the user) compares the crate's public API with a baseline
and names the rule in the Cargo SemVer chapter that each break violates. By default the baseline
is the crate's latest release on crates.io that is not yanked, not a pre-release and not newer
than the version in `Cargo.toml`; `--baseline-version <X.Y.Z>` picks another registry version,
`--baseline-root <dir>` a copy of the old source on disk, and `--baseline-rev <rev>` a git
revision, which reads the repository's git data: use it only with the user's authorization for
that. Its README lists what it does not catch yet: breaking changes in the types of fields and
parameters, in generics and lifetimes, and those that appear only with a subset of the crate's
features. It treats a type that stops implementing an auto trait as major
(`auto_trait_impl_removed`). A raised `rust-version` is "possibly breaking" in the Cargo SemVer
chapter; judge it by hand.

## Sources

- Clippy lint list, `rust-1.100.0`: https://clippy.rust-lang.org/rust-1.100.0/index.html (849
  lints); Clippy README (groups, `-W clippy::...`): https://github.com/rust-lang/rust-clippy
- rustc lint listing: https://doc.rust-lang.org/rustc/lints/listing/index.html
- Cargo book: `cargo build` (`--locked`, `--keep-going`), `cargo fix`, `cargo test` (`--doc`,
  `--all-targets`), configuration (`build.warnings`), SemVer compatibility:
  https://doc.rust-lang.org/cargo/
- Miri README: https://github.com/rust-lang/miri
- cargo-semver-checks README, its `auto_trait_impl_removed` lint, and `choose_baseline_version`
  in `src/rustdoc_gen.rs` (the default baseline): https://github.com/obi1kenobi/cargo-semver-checks
