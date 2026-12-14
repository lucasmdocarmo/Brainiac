# Review log: `rust-idioms` skill

Date: 2026-11-25 and 2026-11-26. Scope: `kit/.claude/skills/rust-idioms/` (`SKILL.md`, `NOTICE.md` and
the five files under `references/`).

## What was done

The maintainer supplied five code-heavy Rust guides with no author or licence stated (`async.md`,
`error-handling.md`, `ownership.md`, `testing.md`, `traits.md`, about 1,950 lines). Because their origin
is unknown they were used only as a list of topics. Each file was rewritten from scratch: new wording,
new examples, the same file names. Nothing of the original text or code was kept. This log records the
errors found in the originals so that they are not reintroduced, and the verification results.

## How the content was verified

- **Toolchain:** the Rust Playground (`https://play.rust-lang.org`), stable channel, rustc 1.100.0
  (2026-11-09), edition 2024, debug mode; Clippy 0.1.100 with its default lint set.
- **Every `rust` block is a complete program or a library with a test module.** A block with `fn main`
  was built and run (`/execute`, `crateType: bin`) and had to exit with status 0 and no compiler
  warning. Any other block was built with `tests: true` (`crateType: lib`) and every test had to pass.
- **Clippy:** each block was then sent to `/clippy`. The Playground's Clippy does not build test code,
  so for a block with a test module the `#[cfg(test)]`, `#[test]`, `#[tokio::test]`, `#[should_panic]`
  and `#[ignore]` attributes were removed in the copy sent to Clippy (with
  `#![allow(dead_code, unused_imports)]` added), so that the test bodies are linted as ordinary code.
- **Blocks that must not compile** start with `// compile_fail: E0xxx`. Each was sent to `/execute` and
  had to fail with exactly that error code and no other.
- **Blocks that cannot be compiled on the Playground** (a crate it does not carry) start with
  `// not compiled`. Their API was checked against the crate's documentation on docs.rs, version named
  next to the block.
- **Facts** were checked on 2026-11-25/26 against: the Rust release notes
  (`doc.rust-lang.org/stable/releases.html`) for every stabilisation version; the Reference, the
  standard library documentation, the Cargo, rustc, rustdoc and edition guides and the Book on
  `doc.rust-lang.org`; the Clippy lint list (`rust-lang.github.io/rust-clippy/stable`); docs.rs for
  `tokio` 1.54.1, `tokio-util` 0.7.20, `thiserror` 2.0.21 and `anyhow` 1.0.105; crates.io for current
  crate versions; and the tools' own documentation (nexte.st, the cargo-llvm-cov README).

## `references/error-handling.md`

Result: 8 examples, all programs. 8 of 8 built, ran with exit status 0 and no warning, and passed Clippy.
No `unsafe`, so no Miri run.

### Errors and weak points in the original (not carried over)

| Original | Problem | Source |
|---|---|---|
| "Error with backtrace (nightly)" | `std::backtrace::Backtrace` has been stable since Rust 1.65. What is still unstable is `Error::provide`. | release notes 1.65.0; `std::error::Error` docs ("nightly-only experimental API" on `provide`) |
| `let result = Err("error").or_else(\|_\| Ok(42));` | Does not compile: E0282, the new error type cannot be inferred. | compiled on the Playground, 1.100.0 |
| `might_fail`: `panic!("Value too large!")` for an argument over 1000, labelled "unrecoverable" | A panic that depends on the argument value is the opposite of the rule it is meant to show; it contradicts foundation 2 of `BRANIAC.md`. | `.claude/braniac/BRANIAC.md` |
| "Use expect() with descriptive messages instead of unwrap()" as general advice for production code | `expect` panics exactly as `unwrap` does. On a path input can reach, neither is acceptable. | foundation 2; `Result::expect` docs |
| The `thiserror` example with `Database(#[from] sqlx::Error)` and an undefined `Config` | Not compilable as shown, and a public `From` for a dependency's error type exposes that dependency in the API without saying so. | `.claude/rules/error-handling.md` |
| `.context(format!("Failed to read file: {}", path))` | Builds the message on the success path too. `with_context(\|\| ...)` builds it only on failure. | anyhow 1.0.105 docs, `Context` |
| Manual error type with `DatabaseError(String)` and an empty `impl Error` | Throws the underlying error away, so `source()` has nothing to return. Not wrong, but it teaches the lossy form. | `std::error::Error` docs |
| Fragments throughout (`find_user`, `User`, `expensive_computation`, `Config`) | None of the blocks was a complete program; several could not be compiled without invented context. | brief, rule 6 |
| No mention of: `source()` chains, `Send + Sync` on boxed errors, `main` and `ExitCode`, `process::exit`, panics across threads and FFI, `#[must_use]`, overflow, slicing | Added. | see below |

Checked and still true in the original: `try` blocks are nightly-only (Rust 1.100 rejects them with
E0658); the hand-written context wrapper using `#[source]` on an `Option<Box<dyn Error + Send + Sync>>`
compiles with `thiserror` 2.

### Facts confirmed for the new text

| Statement | Source |
|---|---|
| `let ... else` 1.65; `Option::is_some_and` 1.70; `Result::inspect_err` 1.76; `Option::is_none_or` 1.82; `core::error` 1.81; `Mutex::clear_poison` 1.77; `ExitCode` and `Termination` 1.61 | release notes |
| `unwrap_or`, `ok_or` evaluate their argument eagerly | `Option` docs |
| Error messages: concise, lower case, no trailing punctuation; `description` deprecated since 1.42, `cause` since 1.33 | `std::error::Error` docs |
| thiserror: not part of the public API; `#[from]` implies `#[source]` and allows no other field but a backtrace; `#[error(transparent)]` forwards `Display` and `source` | docs.rs/thiserror/2.0.21 |
| anyhow: `{}` outermost message, `{:#}` chain on one line, `{:?}` with "Caused by:"; `Context` on `Option`; `downcast_ref` | docs.rs/anyhow/1.0.105 and the compiled example |
| `main` returning `Err(e)` prints `Error: {e:?}` and exits with status 1 on Linux | `Termination` docs; run on the Playground |
| `process::exit` runs no destructors on any thread; exit codes have no portable meaning | `std::process::exit`, `ExitCode` docs |
| Overflow panics with overflow checks and wraps without; division by zero and `MIN / -1` always panic; a narrowing `as` cast truncates | Reference, "Operator expressions"; Cargo profiles |
| An uncaught panic in an `extern "C"` function aborts since 1.81; `"C-unwind"` stable in 1.71 | release notes 1.81.0, 1.71.0 |
| `catch_unwind` is not for general try/catch and catches only unwinding panics | `std::panic::catch_unwind` docs |
| A panic in `drop` during unwinding "will likely abort the program" | `Drop` docs |
| `unwrap_used`, `expect_used`, `panic`, `indexing_slicing`, `string_slice`, `arithmetic_side_effects` are `restriction` lints, allow by default | Clippy lint list, stable (0.1.100) |
| Current major versions: thiserror 2 (2.0.21), anyhow 1 (1.0.105; the Playground has 1.0.104) | crates.io, 2026-11-25 |

## `references/ownership.md`

Result: 10 examples, all programs. 10 of 10 built, ran with exit status 0 and no warning, and passed
Clippy. No `unsafe`, so no Miri run. The 17 error codes in the last table were each confirmed with a
failing snippet (23 snippets, compiled on the Playground, each failing with exactly the code listed).

### Errors and weak points in the original (not carried over)

| Original | Problem | Source |
|---|---|---|
| "Cell: Copy types only" | Wrong. Only `Cell::get` needs `T: Copy`; `set`, `replace` and `take` work for any `T`. | `std::cell` docs |
| Builder example: `ConfigBuilder::default()` | Does not compile (E0599): the struct neither derives nor implements `Default`. Its usage line `.build()?` is also outside any function. | compiled on the Playground |
| `fn process_text(input: &str) -> Cow<str>` | Compiles with a warning since Rust 1.89 (`mismatched_lifetime_syntaxes`): write `Cow<'_, str>`. | release notes 1.89.0; compiled |
| `const GREETING: &'static str` | The `'static` is redundant on a `const` (Clippy `redundant_static_lifetimes`). | compiled, Clippy 0.1.100 |
| `fn borrow(s: &String)` in the first example | Teaches the parameter type its own "best practices" list (and Clippy `ptr_arg`) tells the reader to avoid. | Clippy lint list |
| "Static lifetime (lives for entire program)" as the only statement about `'static` | Misses the bound `T: 'static`, which does not mean the value lives for the whole program. This is the most common misunderstanding of `'static`. | Reference, trait and lifetime bounds; compiled example |
| Self-referential struct built with `unsafe` and `Pin`, presented as a normal pattern, justified by a comment `// Safe: ...` | The code itself ran clean under Miri when a read through the stored pointer was added, so it is not shown to be unsound. But it presents `unsafe` as the answer with no `// SAFETY:` reasoning and no mention of the safe alternatives, against foundation 1. | Miri run on the Playground (nightly 2026-11-24); `BRANIAC.md` |
| `pinned_future`: `Box::pin(fut).await` | The pin is unnecessary: `.await` takes the future directly, as every other example in the guide does. | style point; not a correctness error |
| Thread examples: `thread::spawn(...)` never joined, `lock().unwrap()` | The spawned thread may not run before the program ends, and the unwrap spreads a poisoned lock without comment. | `std::thread`, `Mutex` docs |
| "Use Arc<Mutex<T>> for shared mutable state", "Use Rc<RefCell<T>> ..." as best practices | Stated as the default. They are the fallback after single ownership and message passing. | judgement; consistent with `.claude/rules/performance.md` |
| Missing: `Copy` vs `Clone` rules, elision rules, `Weak`, slices, `OnceCell`/`OnceLock`/`LazyLock`, `RwLock`, scoped threads, borrow-checker error codes, edition 2024 scope changes | Added. | see below |

### Facts confirmed for the new text

| Statement | Source |
|---|---|
| `Copy` is a bit copy that cannot be customised; needs all fields `Copy`; `&T` is `Copy`, `&mut T` is not; `Copy` with `Drop` is E0184 | `std::marker::Copy` docs; compiled |
| One `&mut` or any number of `&`; references always valid; a borrow lasts to the last use | Book ch. 4.2 |
| Locals dropped in reverse declaration order; struct fields in declaration order | Reference, "Destructors" |
| The three elision rules; E0106 otherwise | Reference, "Lifetime elision" |
| Edition 2024: returned `impl Trait` captures all in-scope lifetimes; `use<..>` since 1.82 | edition guide, "RPIT lifetime capture rules"; release notes 1.82.0; compiled (`+ use<>` on a borrowing iterator fails with E0700) |
| Edition 2024: tail-expression temporaries dropped before locals; `if let` temporaries dropped before `else` | edition guide |
| Edition 2024: `static_mut_refs` is deny by default | edition guide, "Disallow references to static mut" |
| `Rc` is `!Send` and `!Sync`; `Arc<T>` is `Send + Sync` when `T` is; `new_cyclic` 1.60 | `Rc`, `Arc` docs; compiled |
| `Mutex<T>: Sync` when `T: Send`; `RwLock<T>: Sync` needs `T: Send + Sync`; `Mutex::new` const since 1.63; `RwLock` priority depends on the OS | `Mutex`, `RwLock` docs; compiled both ways |
| `Cell`, `RefCell`, `OnceCell` are not `Sync`; `RefCell::borrow_mut` panics when already borrowed | `std::cell` docs |
| `OnceCell`, `OnceLock` 1.70; `LazyCell`, `LazyLock` 1.80; `thread::scope` 1.63; `get_disjoint_mut` 1.86 | release notes |
| `let _ = value;` drops at once, `let _name = value;` at end of scope | run on the Playground |

## `references/traits.md`

Result: 13 examples, all programs (one of them on `tokio` 1.54.1). 13 of 13 built, ran with exit status
0 and no warning, and passed Clippy. No `unsafe`, so no Miri run. Seven failing snippets were compiled
to confirm the diagnostics the text names (E0038 twice, E0117, E0119, E0658 for return type notation,
the "future cannot be sent between threads safely" error, and the rejection of `[u8; N + 1]`).

### Errors and weak points in the original (not carried over)

| Original | Problem | Source |
|---|---|---|
| `trait NotObjectSafe { fn by_value(self); // NOT OK: takes self by value }` | Wrong. A `self` receiver implies `Self: Sized`, which makes the method non-dispatchable but leaves the trait dyn compatible. `Box<dyn Trait>` for a trait with only such a method compiles. | Reference, "Dyn compatibility"; compiled on the Playground |
| "Object safety" throughout | The Reference's term is now "dyn compatibility" ("formerly known as object safety"); compiler diagnostics say "is not dyn compatible". | Reference; rustc 1.100 output |
| GAT example `WindowsMut::next` | Does not compile (E0502: `self.data.len()` is read inside an expression that borrows `self.data` mutably). If it compiled, `start..start.min(len)` would always be an empty range. | compiled on the Playground |
| `truncate_to`: `&self[..max_len]` on a `str` | Panics when `max_len` is not on a character boundary: `"héllo wörld".truncate_to(2)` panics with "end byte index 2 is not a char boundary". | run on the Playground |
| "Const Traits (Nightly)" with `#[const_trait]` | Still not on stable 1.100 (the feature gate `const_trait_impl` is rejected with E0554). The syntax shown is not confirmed as the current nightly syntax, so the new text only says the feature is not stable. | compiled on the Playground |
| `TryFrom<i64> for UserId` using `value as u64` and `Error = &'static str` | Works, but teaches an `as` cast and a string as the error type inside the one example about checked conversion. `use std::convert::TryFrom` is unnecessary since edition 2021 (it is in the prelude). | edition guide 2021, prelude |
| `TrustedData<T> { data: T, _marker: PhantomData<T> }` under "Marker traits" | The `PhantomData<T>` does nothing next to a real `T` field; the example does not show what `PhantomData` is for. | `PhantomData` docs |
| "Prefer static dispatch for performance" | A performance claim with no source or measurement. | brief, rule 5; `.claude/rules/performance.md` |
| Async traits covered only through the `async-trait` crate (in `async.md`) | `async fn` in traits has been stable since 1.75; the crate is now needed only for `dyn`. | release notes 1.75.0 |
| Missing: `impl Trait`, coherence and the orphan rule, newtypes, `AsRef`/`Borrow`/`Deref`, iterators, `Default`, `Display`/`Debug`, `Eq`/`Hash`/`Ord` consistency, const generics, `async fn` in traits, upcasting | Added. | see below |

### Facts confirmed for the new text

| Statement | Source |
|---|---|
| Dyn-compatibility rules as listed; AFIT and RPITIT methods are not dispatchable; GATs make a trait dyn incompatible | Reference, "Traits", `items.traits.dyn-compatible` |
| Trait object upcasting 1.86; GATs 1.65; `async fn` and `-> impl Trait` in traits 1.75; `use<..>` 1.82; `#[default]` on enums 1.62; const parameter defaults 1.59; inferred const arguments 1.89 | release notes |
| Return type notation is unstable in 1.100 (E0658); `async_fn_in_trait` warns on a public trait | compiled on the Playground |
| `trait_variant::make` is the rust-lang recommendation for a `Send` variant; trait-variant is at 0.1.3 | Rust blog 2023-12-21; crates.io |
| `async-trait` 0.1 rewrites methods to return `Pin<Box<dyn Future + Send + 'async_trait>>` | docs.rs/async-trait/0.1.92 |
| Orphan rule and overlap rule | Reference, "Implementations", `items.impl.trait.orphan-rule` |
| Default object lifetime of `Box<dyn Trait>` is `'static` | Reference, "Lifetime elision" |
| `From`: implement `From`, bound on `Into`; `AsRef` is a cheap reference conversion; `Borrow` requires equivalent `Eq`, `Ord`, `Hash` | `From`, `AsRef`, `Borrow` docs |
| When to implement and not implement `Deref` | `Deref` docs, "When to implement Deref or DerefMut" |
| `k1 == k2 -> hash(k1) == hash(k2)`; `partial_cmp(a, b) == Some(cmp(a, b))`; violations are logic errors, not UB; a sort may panic without a total order | `Hash`, `Ord`, `HashMap`, slice `sort` docs |
| Derived `PartialOrd`: lexicographic by field order; enums by discriminant | `PartialOrd` docs |
| Integer `as` truncates, float-to-integer `as` saturates | Reference, "Operator expressions" |
| Const parameter types: integers, `char`, `bool`; a const parameter must be standalone in a type | Reference, "Generic parameters"; compiled |
| `Display` gives `ToString`; prefer `Display`; `Debug` is programmer-facing and usually derived | `Display`, `Debug` docs |
| Lint groups: `derived_hash_with_manual_eq`, `derive_ord_xor_partial_ord` are `correctness`, deny | Clippy lint list |

## `references/async.md`

Result: 10 examples, all programs, on `tokio` 1.54.1, `tokio-util` 0.7.20, `tokio-stream` 0.1.19 and
`futures` 0.3.34. 10 of 10 built, ran with exit status 0 and no warning, and passed Clippy. No `unsafe`,
so no Miri run. No example uses `reqwest`, `sqlx` or any crate the Playground lacks. Examples that
depend on timing run with Tokio's paused clock (`start_paused = true`), so their timing assertions are
exact and they take no real time.

### Errors and weak points in the original (not carried over)

| Original | Problem | Source |
|---|---|---|
| "Use tokio::spawn for CPU-bound tasks on multi-threaded runtime" | Wrong. A spawned task runs on the async worker threads; CPU-bound work there keeps other tasks from running. Tokio's documentation points to `spawn_blocking` with a limit, or a dedicated pool such as rayon. | docs.rs/tokio/1.54.1, "CPU-bound tasks and blocking code"; `spawn_blocking` |
| "Prefer tokio::sync primitives over std::sync in async code" | Contradicts Tokio: "it is ok and often preferred to use the ordinary Mutex from the standard library in asynchronous code"; the async mutex is for a guard held across `.await`. | docs.rs/tokio/1.54.1, `sync::Mutex` |
| "Pin and Futures": `Pin::new(&mut self.delay).poll(cx)` with `delay: tokio::time::Sleep` | Does not compile (E0277: `Sleep` is not `Unpin`). A hand-written `poll` over a pinned field needs pin projection. | compiled on the Playground |
| "Streams": `use tokio_stream::{self as stream, StreamExt};` followed by `use futures::stream::{self, StreamExt};` in one block | Does not compile (E0252, both names defined twice). | compiled on the Playground |
| "Async Traits (with async-trait)" and "Use async-trait for trait-based async code" | Out of date. `async fn` in traits is stable since Rust 1.75; the crate is needed only for `dyn Trait`. | release notes 1.75.0 |
| "Use spawn_blocking for blocking operations (file I/O, ...)" | Misleading for file I/O: `tokio::fs` already runs file operations on the blocking pool. | docs.rs/tokio/1.54.1, `fs` |
| `watch_example`: a spawned loop doing `rx.changed().await.unwrap()` | `changed()` returns `Err` once the sender is dropped, which happens when the function returns: the task then panics, and since its `JoinHandle` was dropped nobody sees it. | `watch` module docs; `JoinHandle` docs |
| `handle.await.unwrap()`, `signal::ctrl_c().await.unwrap()`, `Runtime::new().unwrap()` throughout | Unwraps on paths that fail for outside reasons, against foundation 2. | `BRANIAC.md` |
| `use tokio;` at the top of blocks | A redundant import (Clippy `single_component_path_imports`). | Clippy lint list |
| Two `fn main` in the first block; `reqwest`, `sqlx`, `User`, `Error`, `async_operation1` undefined | Not compilable as shown. | brief, rule 6 |
| Timeout written as `select!` against `sleep` | Works, but `tokio::time::timeout` is the direct tool; and a `sleep` created inside a `select!` in a loop restarts on each iteration, which the original does not mention. | `time::timeout`, `select!` docs |
| Nothing on cancellation safety, the `Send + 'static` bounds, detached `JoinHandle`s, `JoinSet`, bounded versus unbounded channels, `Lagged`, the mutex guard across `.await`, `CancellationToken`, async closures | Added. | see below |

### Facts confirmed for the new text

| Statement | Source |
|---|---|
| Tokio's current major version is 1 (1.54.1); tokio-util 0.7.20; tokio-stream 0.1.19; futures 0.3.34 | crates.io, 2026-11-25; Playground crate list |
| `spawn` bounds `F: Future + Send + 'static`, `F::Output: Send + 'static`; no guarantee a task completes; pending tasks dropped at shutdown | `task::spawn`, `Runtime` docs |
| Dropping a `JoinHandle` detaches; panics are caught and reported as `JoinError` | `JoinHandle` docs; run on the Playground |
| `JoinSet`: results in completion order; drop aborts all; `join_all` panics on a failed task | `JoinSet` docs |
| `select!`: random branch order, `biased;`, `else`, panic without `else`, same-task concurrency; the cancellation-safety lists | `select!` docs |
| `timeout` returns `Result<T, Elapsed>` and drops the future on expiry | `time::timeout` docs |
| mpsc backpressure; broadcast capacity rounded up to a power of two, oldest value dropped, `Lagged`; watch semantics; the watch `Ref` holds a read lock | `mpsc`, `broadcast`, `watch` docs; the `Lagged(2)` count was run |
| std mutex preferred unless the guard crosses an `.await`; async mutex for I/O resources | `sync::Mutex` docs |
| A `std::sync::MutexGuard` across `.await` makes the future not `Send` | compiled on the Playground ("future cannot be sent between threads safely") |
| `await_holding_lock` is in `suspicious`, warn by default | Clippy lint list |
| `spawn_blocking`: cannot be aborted once started; shutdown waits indefinitely unless `shutdown_timeout`; large default limit; rayon suggested for CPU-bound work | `spawn_blocking` docs |
| `Runtime::block_on` panics inside an async context | `Runtime::block_on` docs |
| `#[tokio::main]` default is multi-thread with one worker per core; `start_paused` needs `test-util` and the current-thread runtime; paused time auto-advances when the runtime has no work | `attr.main`, `attr.test`, `time::pause` docs |
| `AsyncIterator` is nightly-only | `std::async_iter::AsyncIterator` docs |
| `buffered` keeps order, `buffer_unordered` does not | docs.rs/futures/0.3.34, `StreamExt` |
| The three parts of shutdown; `CancellationToken` clones share state; `TaskTracker::wait` needs `close` | tokio.rs "Graceful Shutdown"; docs.rs/tokio-util/0.7.20 |
| Async closures and `AsyncFn*` in the prelude, 1.85; their futures can borrow from captures; the traits are not dyn compatible | release notes 1.85.0; Rust blog 2025-02-20; Reference |
| `std::pin::pin!` 1.68 | release notes |
| `.await` outside async is E0728 (not stated in the text; checked while writing) | compiled |

## `references/testing.md`

Result: 7 `rust` blocks. 4 are library crates with tests, built with `tests: true`: 4 of 4 built without
warnings, all 18 tests passed (unit tests and doc tests, including `should_panic` and `compile_fail` doc
tests), and all passed Clippy. 3 blocks are marked `// not compiled`:

| Block | Why it was not compiled | How it was checked instead |
|---|---|---|
| Integration test (`tests/api.rs`) | needs a package with a `tests/` directory; the Playground builds one file | layout and rules checked against the Book, ch. 11.3, and the Cargo reference |
| `proptest` example | the Playground does not carry `proptest` | macro and function names checked on docs.rs/proptest/1.12.0. The code that does not use `proptest` (`encode`, `decode`, `midpoint`) was compiled and run separately. That run found a real bug in the first draft: `u8::from_str_radix` accepts a leading `+`, so `decode("+1")` returned a value. The published `decode` checks for hex digits first |
| Criterion example | the Playground does not carry `criterion` | names checked on docs.rs/criterion/0.8.2 and the crate's README (criterion-rs/criterion.rs) |

No `unsafe`, so no Miri run. The `toml`, `bash` and `text` blocks are not Rust and were not compiled;
the commands in them were checked against the tools' documentation.

### Errors and weak points in the original (not carried over)

| Original | Problem | Source |
|---|---|---|
| `#[should_panic(expected = "division by zero")]` around `divide(10, 0)` | The message of an integer division by zero is "attempt to divide by zero". With a plain `/` in `divide` the test fails: "panic did not contain expected string". (`divide` was not defined in the guide.) | run on the Playground |
| Fixture using `std::env::temp_dir().join("test")`, and a file test using `temp_dir().join("test_file.txt")` | A fixed path shared by every test and every run. Tests run in parallel threads, so they interfere, and the fixture's `Drop` deletes a directory another test may be using. | rustc book, "Tests" (parallel by default) |
| `criterion = "0.5"`, `use criterion::{black_box, ...}` | Out of date: the current version is 0.8.2, and `criterion::black_box` is deprecated in favour of `std::hint::black_box`. The "Advanced Benchmarking" block also calls `black_box` without importing it. | crates.io; docs.rs/criterion/0.8.2 |
| "Use cargo test -- --nocapture" | `--nocapture` is now a deprecated alias; the documented flag is `--no-capture`. | rustc book, "Tests" (1.100) |
| "Measure code coverage and aim for high coverage" | Coverage shows which lines ran, not whether they were checked; the kit's rule says not to chase a number. | `.claude/rules/testing.md` |
| Property tests written with `assert_eq!` | Works, but proptest provides `prop_assert_eq!`, which reports a failure to the runner instead of panicking. | docs.rs/proptest/1.12.0 |
| `use tokio;`, `use mylib;` | Redundant imports (Clippy `single_component_path_imports`). | Clippy lint list |
| `assert!(value > 0, ...)` with `value` undefined; `#[sqlx::test]`; `generate_random_vec`, `naive_search` | Not compilable as shown. | brief, rule 6 |
| Nothing on: `--all-targets` skipping doc tests, cargo-nextest not running doc tests, `should_panic` not combining with a `Result` return, one crate per file in `tests/`, binary crates, parallel execution, Miri, sanitizers | Added. | see below |

Checked and found correct in the original: the `ignore` doc-test attribute skips the block (rustdoc
describes it for incomplete snippets and pseudocode); `tests/common/mod.rs` for shared helpers;
`#[tokio::test(flavor = "multi_thread", worker_threads = 2)]`; `harness = false` for Criterion.

### Facts confirmed for the new text

| Statement | Source |
|---|---|
| `std::assert_matches!` is stable in 1.96, imported with `use std::assert_matches;` | release notes 1.96.0; compiled |
| `#[should_panic]` with a `Result` return type is rejected ("functions using `#[should_panic]` must return `()`"); `expected` is a substring match | compiled and run on the Playground; Reference, "Testing attributes" |
| `cargo test` options and the split at `--`; `--all-targets` = `--lib --bins --tests --benches --examples`; `--doc`; doc tests only for the library target | Cargo book, `cargo test` |
| `--exact`, `--skip`, `--ignored`, `--include-ignored`, `--test-threads`, `--no-capture` (with `--nocapture` as deprecated alias), `--show-output`; tests run in parallel by default, thread count from `available_parallelism` | rustc book, "Tests" |
| Each file in `tests/` is a separate crate; `tests/common/mod.rs`; no integration tests for a crate with only `src/main.rs` | Book, ch. 11.3 |
| `CARGO_BIN_EXE_<name>` is set when building integration tests and benchmarks | Cargo reference, "Environment variables" |
| Doc tests: `fn main` wrapping, `# ` hidden lines, `?` with a hidden `Ok::<(), E>(())`, `no_run`, `should_panic`, `compile_fail`, `ignore`, `standalone_crate` | rustdoc book, "Documentation tests" |
| Edition 2024 merges doc tests into one binary where possible; they still run in separate processes | edition guide, "Rustdoc combined tests"; Playground output ("merged doctests compilation") |
| `tempfile` 3: temporary directories are deleted on drop | docs.rs/tempfile/3.27.0 |
| `std::env::set_var` is `unsafe` in edition 2024; sound only single-threaded outside Windows | edition guide; `std::env::set_var` docs |
| `#[tokio::test]`: a current-thread runtime for each test; `flavor`, `worker_threads`; `start_paused` needs `test-util` | docs.rs/tokio/1.54.1, `attr.test`; compiled and run |
| proptest: 256 cases by default, `PROPTEST_CASES`; `proptest-regressions`; `prop_assert*`, `prop_assume!`; prelude contents | docs.rs/proptest/1.12.0; proptest book |
| insta 1.49: `assert_snapshot!`, `assert_debug_snapshot!`, feature-gated serialising macros, `.snap` and `.new` files, `cargo insta review` | docs.rs/insta/1.49.0 |
| Criterion 0.8.2: `[[bench]]` with `harness = false`, `criterion_group!`, `criterion_main!`, `bench_function`, `benchmark_group`, `bench_with_input`, `BenchmarkId::from_parameter`, `iter_batched`, `BatchSize::SmallInput` | docs.rs/criterion/0.8.2; README |
| `#[bench]` is nightly-only | rustc book, "Tests"; release notes 1.88.0 |
| Miri: what it detects, `cargo miri test`/`run`, `rustup +nightly component add miri`, `cfg(miri)`, "when Miri does not find UB" caveat, no FFI or platform APIs | rust-lang/miri README |
| Sanitizers: `-Zsanitizer=...`, the `--target` and `-Zbuild-std` example | unstable book, "sanitizer" |
| cargo-llvm-cov 0.9: `cargo llvm-cov`, `--html`, `--lcov --output-path`, `nextest`, `--doctests` unstable | taiki-e/cargo-llvm-cov README |
| cargo-nextest 0.9: one process per test; doc tests not supported, run `cargo test --doc` | nexte.st |
| cargo-fuzz: needs nightly; `cargo fuzz init`, `fuzz/fuzz_targets/`, `fuzz_target!`, `cargo fuzz run` | Rust Fuzz Book |

## `SKILL.md`

New file, 297 lines: YAML header, a decision table and the main rules for each of the five topics, a
table of newer syntax by version, an index of the reference files, and "Related skills". It has 4
examples of its own, all programs: 4 of 4 built, ran with exit status 0 and no warning, and passed
Clippy (one uses `tokio` 1.54.1 and `tokio-util` 0.7.20).

Facts confirmed for it beyond those listed above: `let` chains are stable in 1.88 for edition 2024 only;
`if let` guards on match arms in 1.95; `#[expect]` in 1.81; edition 2024 requires `unsafe extern` for
extern blocks (release notes; edition guide; the example with a `let` chain and an `if let` guard was
compiled).

## `NOTICE.md`

New file. States that the skill covers the topics of five supplied guides with no stated author or
licence, that none of their text or code is reproduced, what was added, and how it was verified.

## Totals

| File | `rust` blocks | Built and run | Tests passed | Clippy clean | Not compiled |
|---|---|---|---|---|---|
| `SKILL.md` | 4 | 4 | (programs) | 4 | 0 |
| `references/error-handling.md` | 8 | 8 | (programs) | 8 | 0 |
| `references/ownership.md` | 10 | 10 | (programs) | 10 | 0 |
| `references/traits.md` | 13 | 13 | (programs) | 13 | 0 |
| `references/async.md` | 10 | 10 | (programs) | 10 | 0 |
| `references/testing.md` | 7 | 4 | 18 of 18 | 4 | 3 |
| **Total** | **52** | **49** | **18 of 18** | **49** | **3** |

- Toolchain: Rust Playground, stable rustc 1.100.0 (2026-11-09), edition 2024, debug mode; Clippy
  0.1.100, default lints. The final pass was run on the files as saved in the kit, on 2026-11-26.
- Miri: not needed. No published example contains `unsafe`.
- Besides the published examples, more than 30 failing snippets were compiled to confirm error codes
  and diagnostics that the text names (borrow-checker codes, E0038, E0117, E0119, E0277, E0658, E0728,
  the `should_panic` rules), and several of the original guides' snippets were compiled to confirm
  the errors recorded above.
- `bash eng/check-kit.sh`: "kit check: 9 rules, 5 hook scripts, 2 skills, 0 agents, 0 commands OK".

## Left unconfirmed or deliberately not stated

- **The current nightly syntax of const traits.** The text says only that `const trait` and
  `impl const` are not available on stable 1.100 (confirmed: the feature gate is rejected with E0554).
- **How much slower Miri is than a native run.** No figure is given.
- **Whether generics or `dyn Trait` is faster**, and every other speed comparison: the text states what
  each does and points to measurement.
- **When libtest gained `--no-capture`.** The text says what the rustc book for 1.100 documents; an
  older toolchain may accept only `--nocapture`.
- **The exit status of a `main` that returns `Err`** is described as "the platform's failure status
  (1 on the Playground's Linux)"; other platforms were not run.
- **The origin and licence of the five supplied guides** (see `NOTICE.md`).

## For the maintainer to decide

- `THIRD-PARTY-NOTICES.md` was not changed: nothing from the supplied guides is reproduced. If their
  author is identified, decide whether an acknowledgement belongs there.
- `CHANGELOG.md` and the `version` fields were not changed by this task (they are outside its files).
- The reference files are long (about 520 to 1,150 lines) because every example is a complete program.
  If a shorter form is wanted, the examples are the part to trim, not the rules.
- Crate versions named in the text (`tokio` 1.54, `tokio-util` 0.7, `thiserror` 2, `anyhow` 1,
  `proptest` 1.12, `criterion` 0.8, `insta` 1.49, `mockall` 0.15, `cargo-nextest` 0.9,
  `cargo-llvm-cov` 0.9) are those current on 2026-11-25 and need a re-check when the kit is updated.

## Round 3 (2026-11-26)

Every item of "Left unconfirmed or deliberately not stated" and "For the maintainer to decide" is
closed below. Sources were fetched on 2026-11-26.

| Item | Result | Source |
|---|---|---|
| `license:` line in the skill header | None present: the header of `SKILL.md` has only `name` and `description`. Nothing to remove. | file read |
| Current nightly syntax of const traits | Closed. The Unstable Book documents the feature `const_trait_impl` as "Allows `impl const Trait for T` syntax", tracking issue 143874. `references/traits.md` now names that form, the feature and the issue, and no longer mentions a `const trait` declaration form, which the Unstable Book page does not show. | <https://doc.rust-lang.org/nightly/unstable-book/language-features/const-trait-impl.html> |
| When libtest gained `--no-capture` | Closed: Rust 1.88.0 (2025-06-26). Release notes: "The libtest flag `--nocapture` is deprecated in favor of the more consistent `--no-capture` flag" (rust-lang/rust PR 139224). `references/testing.md` now states the version and that an older toolchain accepts only `--nocapture`. The rustc book for 1.100 still lists `--nocapture` as a deprecated alias. | <https://github.com/rust-lang/rust/blob/master/RELEASES.md> (section 1.88.0); <https://doc.rust-lang.org/rustc/tests/index.html> |
| Exit status of a `main` that returns `Err` | Closed by the documentation: the `Termination` page says "In case of a failure, `libc::EXIT_FAILURE` is returned", and `ExitCode::FAILURE` is "the canonical `ExitCode` for unsuccessful termination on this platform". `references/error-handling.md` now says so. Observed value on Linux: 1. **Not run on Windows or macOS: impossible here (no such machine and no toolchain);** the text makes no claim about the number on those systems. | <https://doc.rust-lang.org/std/process/trait.Termination.html>; <https://doc.rust-lang.org/std/process/struct.ExitCode.html> |
| How much slower Miri is than a native run | Closed as "no figure exists to cite": the Miri README gives none, so the text gives none. Not an open item. | <https://github.com/rust-lang/miri/blob/master/README.md> (read in round 2) |
| Whether generics or `dyn Trait` is faster | Closed: no general figure exists. The mechanism, the sourced figures for an indirect call's surroundings and the benchmark that measures it are now in `advanced-rust-engineering/references/traits-and-type-system.md`; this skill keeps pointing to measurement. | see the part 1 log, round 3 |
| Origin and licence of the five supplied guides | **Cannot be closed from here:** the files carry no author or licence and nothing online identifies them. `NOTICE.md` already states this and that no text or code was kept. Only the maintainer can supply the origin. | `NOTICE.md` |
| Crate versions named in the text | Re-checked on crates.io today, all still current: tokio 1.54.1, tokio-util 0.7.20, tokio-stream 0.1.19, futures 0.3.34, thiserror 2.0.21, anyhow 1.0.105, proptest 1.12.0, criterion 0.8.2, insta 1.49.0, mockall 0.15.0, tempfile 3.27.0, cargo-nextest 0.9.152, cargo-llvm-cov 0.9.2, trait-variant 0.1.3, async-trait 0.1.92. No text change needed. | crates.io API, 2026-11-26 |
| The three `// not compiled` blocks of `references/testing.md` | Re-checked. proptest and criterion are still not on the Playground (crate list fetched today); `proptest!`, `prop_assert_eq!`, `any`, `prop::collection::vec` re-read on docs.rs for proptest 1.12.0, and `criterion_group!`, `criterion_main!`, `Criterion::bench_function`, `Bencher::iter_batched`, `BatchSize::SmallInput` for criterion 0.8.2 (`criterion::black_box` is still marked deprecated). The integration-test block needs a package layout and stays not compiled. The version is stated next to each block. | <https://play.rust-lang.org/meta/crates>; docs.rs pages of both crates |
| Comment rule | The skill's examples already follow `.claude/braniac/BRANIAC.md` (a comment says why); no example was changed in this round, so none was re-run. | file read |
| `THIRD-PARTY-NOTICES.md`, `CHANGELOG.md`, version fields | Outside this skill's files: the coordinator's. Nothing from the guides is reproduced, so no notice is required by this skill. | - |
| Length of the reference files | Left as is: every example is a complete program, which the brief requires. | - |

Books: none of the four books named for this round was used for `rust-idioms` in round 3, so its
`NOTICE.md` is unchanged.

Files changed in this round: `references/traits.md` (one sentence), `references/error-handling.md`
(one sentence), `references/testing.md` (one bullet).

Open after round 3: only the two items marked above as impossible from here (the exit status on
Windows and macOS, which the text does not claim; the origin of the supplied guides).

## Final revision (2026-12-07)

An independent second read of `SKILL.md`, `NOTICE.md` and the five references, against the primary
sources fetched today, `FACTS-RUST.md` and the newer Rust skills. Toolchain: Rust Playground stable
1.100.1 (rustfmt 1.11.0, Clippy 0.1.100); crates there: tokio 1.54.1, tokio-util 0.7.20,
tokio-stream 0.1.19, futures 0.3.34, thiserror 2.0.21, anyhow 1.0.105, tempfile 3.27.0.

### Changes, with the source that settles each

| File | Was | Now | Source |
|---|---|---|---|
| All five references and `SKILL.md` | 37 of the 52 blocks were not rustfmt output (lines up to about 120 characters, one-line `if`/`else`, struct literals on one line): `SKILL.md` 1, `async.md` 7, `error-handling.md` 6, `ownership.md` 8, `traits.md` 11, `testing.md` 4 (one of them the proptest block, which is not compiled) | Each block replaced by rustfmt's output (stable, edition 2024, default settings); every compiled block re-run afterwards. The `tests/api.rs` block is left as is: rustfmt cannot format it without its `mod common` file | `.claude/rules/coding-style.md` ("let rustfmt decide the layout"); the Playground's `/format` |
| All five references and `SKILL.md` | "compiled ... with stable Rust 1.100.0 ... on 2026-11-26" | 1.100.1, "left unchanged by rustfmt", 2026-12-07 | Runs below |
| `references/error-handling.md` | "`anyhow` 1.0.104" | 1.0.105, the version the Playground and crates.io serve | Playground `/meta/crates`; crates.io (1.0.105, 2026-11-23) |
| `references/async.md` | `#[tokio::main]` "with one worker per CPU core" | One worker per CPU the process may use: `available_parallelism()`, or `TOKIO_WORKER_THREADS` | tokio 1.54.1 `runtime::Builder::worker_threads` ("determined by calling std::thread::available_parallelism"; the variable is overridden by the method) |
| same, "Channels" | No hot-path note | A bounded `mpsc` allocates blocks of 32 (64-bit target) as it fills and frees emptied ones: 127 allocations to fill 4 096 slots (tokio 1.54.1); `sync_channel(n > 0)` preallocates; pointer to `rust-data-messaging/references/off-the-hot-thread.md` | tokio 1.54.1 `sync::mpsc` "Allocation behavior"; FACTS-RUST.md |
| `references/traits.md` | Hand-written `Debug` for `ApiToken` printed the token's length (`ApiToken(<6 bytes>)`) | Prints only a placeholder, `ApiToken(<redacted>)`, as `.claude/rules/security.md` shows; an `authorization()` method uses the field, so the example has no dead-code warning | `.claude/rules/security.md` ("prints a placeholder") |
| `references/testing.md` | `let _ = parse_percent(...)` in the ignored exhaustive test, with no comment | A comment says why the `Result` is dropped: only a panic fails that test | `.claude/rules/error-handling.md` (`let _ =` on a `Result` needs a reason) |
| `references/ownership.md` | Error codes "confirmed ... on the same toolchain" | "on Rust 1.100.0", the toolchain of that check | Wording only |

### Re-verified and found correct (in bulk)

- Release notes: `if let` guards 1.95; `assert_matches!` and `debug_assert_matches!` 1.96; let
  chains 1.88 (edition 2024); custom allocators 1.100; inferred const arguments `[0; _]` 1.89.
- `try` blocks: rejected with E0658 on 1.100.1 (compiled). `Error::provide` is still experimental
  (`error_generic_member_access`); `description` deprecated since 1.42, `cause` since 1.33.
  Return type notation is still unstable (Unstable Book, issue 109417), so the "`Send` is not part
  of the trait" limit of `async fn` in traits stands; a generic `tokio::spawn` of such a future is
  rejected on 1.100.1 (compiled).
- `broadcast::channel` rounds the capacity up to a power of two (tokio 1.54.1 docs).
- `let _ = mutex.lock();` is rejected by `let_underscore_lock` (deny by default) on 1.100.1.
- Clippy 1.100.0 groups: `await_holding_lock` suspicious; `derived_hash_with_manual_eq` and
  `derive_ord_xor_partial_ord` correctness; `unwrap_used`, `expect_used`, `panic`,
  `indexing_slicing`, `string_slice`, `arithmetic_side_effects` restriction; `needless_range_loop`
  and `ptr_arg` style.
- Crate versions named in the text, current on crates.io today: tokio 1.54.1, tokio-util 0.7.20,
  tokio-stream 0.1.19, futures 0.3.34, thiserror 2.0.21, anyhow 1.0.105, proptest 1.12.0, criterion
  0.8.2, insta 1.49.0, mockall 0.15.0, tempfile 3.27.0, cargo-nextest 0.9.152, cargo-llvm-cov 0.9.4
  (the text says 0.9), trait-variant 0.1.3, async-trait 0.1.92.

### Run

| File | Blocks | Result |
|---|---|---|
| `SKILL.md` | 4 programs | Build, run, Clippy, rustfmt: pass |
| `references/async.md` | 10 programs | Pass |
| `references/error-handling.md` | 8 programs | Pass |
| `references/ownership.md` | 10 programs | Pass |
| `references/traits.md` | 13 programs | Pass |
| `references/testing.md` | 4 crates with their tests (18 tests, 4 of them doc tests) | Pass; 3 blocks not compiled, as each says in its first line |

No block in this skill contains `unsafe`, so none needed Miri.

### Not settled here

Nothing new. The two items open after round 3 stay as they were.

### Outside this skill

No disagreement found with the newer skills on the points this skill states.

### Addendum (2026-12-07, coordinator)

`references/async.md`: a `std::sync::MutexGuard` held across `.await` was said to compile on a
current-thread runtime. `tokio::spawn` requires `F: Future + Send + 'static` on both runtime flavors
(docs.rs, tokio 1.54.1), and the `rust-async-io-networking` final revision compiled a probe that fails at
`tokio::spawn` on a current-thread runtime. The text now names where such a future does compile
(`block_on`, `spawn_local` on a `LocalSet`, a `LocalRuntime`), as `advanced-rust-engineering` already did.
