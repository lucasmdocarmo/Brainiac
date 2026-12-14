# Review log: advanced-rust-engineering, part 2

Reviewed 2026-11-25 and 2026-11-26. Scope: eight reference files of
`kit/.claude/skills/advanced-rust-engineering/references/` (Domains 8 to 15). The other eight
references and `SKILL.md` are in part 1.

## Method

- **Toolchain:** Rust Playground (`play.rust-lang.org`), stable channel = rustc 1.100.0 (2026-11-09),
  Clippy 0.1.100, edition 2024, debug mode; Miri on the Playground's nightly. Crates as the Playground
  provides them: hdrhistogram 7.6.0, rayon 1.12.0, thiserror 2.0.21, anyhow 1.0.104, tracing 0.1.44,
  rand 0.9.5, tokio 1.54.1, tower 0.5.3.
- **Crates the Playground does not have** (criterion, proptest, libfuzzer-sys, tonic, kube, loom) could
  not be compiled. Their snippets were checked against docs.rs for the current major version and are
  marked "docs.rs only" below.
- **Current crate versions** were read from the crates.io API on 2026-11-25.
- **Fragments** were wrapped in a harness (imports, a `main`, stub types). The published text is the
  code that was compiled, without the harness.
- **Timing and percentage figures with no source were removed**, as instructed. Each removal is listed
  under its file. Arithmetic that follows from a stated formula (queueing, Amdahl) was recomputed and kept.
- "Reference" means <https://doc.rust-lang.org/reference/>. "Miri README" means
  <https://github.com/rust-lang/miri/blob/master/README.md>.

Depth per file is stated in each heading: "full" means every checkable claim was looked up or compiled;
"spot" means the file was read through and only the listed claims were checked.

---

## 1. `unsafe-and-ffi.md` (Domain 11) — full

### Corrections

| # | Was | Now | Source |
|---|---|---|---|
| 1 | "Exactly five superpowers" | Five as the Book counts them, plus the three further items the Reference lists (safe `#[target_feature]` call, declaring `extern`, unsafe attributes), with the edition 2024 requirements (`unsafe extern`, `#[unsafe(no_mangle)]`, `unsafe_op_in_unsafe_fn` warning) | <https://doc.rust-lang.org/book/ch20-01-unsafe-rust.html>; <https://doc.rust-lang.org/reference/unsafety.html>; <https://blog.rust-lang.org/2024/10/17/Rust-1.82.0/>; <https://doc.rust-lang.org/edition-guide/rust-2024/unsafe-op-in-unsafe-fn.html> |
| 2 | "Call an `unsafe fn` or an `extern` function" | Items of an `extern` block not marked `safe` (items can be `safe` since 1.82) | Rust 1.82 release post, "Safe items with unsafe extern" |
| 3 | UB table row: "Unwinding across an FFI boundary ... Panic escaping `extern "C"`" listed as UB | The UB is a foreign exception unwinding into Rust through a non-unwinding ABI. A Rust panic leaving `extern "C"` aborts (not UB) | <https://doc.rust-lang.org/reference/panic.html> (`panic.unwind.ffi.undefined`); <https://blog.rust-lang.org/2024/09/05/Rust-1.81.0/> |
| 4 | "In edition 2024 a panic in an `extern "C"` function aborts by default" | Since Rust 1.81, in every edition; `"C-unwind"` (1.71) named as the ABI that permits unwinding | Rust 1.81 and 1.71 release posts |
| 5 | "creating a `&mut T` while any other reference to that `T` is live is UB even if you never use it" stated as settled law | The Reference says the aliasing rules are not determined; Stacked Borrows and Tree Borrows are Miri's experimental models; the practical rule is kept | <https://doc.rust-lang.org/reference/behavior-considered-undefined.html> (`undefined.alias`); Miri README |
| 6 | `addr_of_mut!` / `&raw mut` with no version | `&raw mut` / `&raw const` are Rust 1.82 or later | Rust 1.82 release post |
| 7 | Data race detector: "TSan, loom" | "Miri, TSan, loom" (Miri detects data races) | Miri README |
| 8 | Miri "is 10–100× slower than native" | Figure removed ("much slower"): the Miri README gives no number | Miri README |
| 9 | Miri "does not execute FFI or most syscalls" | By default cannot call foreign functions, few system APIs, no networking; one interleaving per seed; does not catch every violation | Miri README |
| 10 | `rustup +nightly component add miri  # one-time` | Marked as a toolchain install the user runs; Miri labelled nightly-only | Miri README; kit safety rules |
| 11 | Sanitizers named with no toolchain note | Labelled nightly (`-Zsanitizer`) | <https://doc.rust-lang.org/beta/unstable-book/compiler-flags/sanitizer.html> |
| 12 | `RingBuf`: the `SAFETY` comment relied on a `push` that did not exist; null check by `assert!`; comment "64B align: one cache line" | `push` added (bounds-checked write), `handle_alloc_error` on null, comment says only "64-byte alignment" | <https://doc.rust-lang.org/std/alloc/trait.GlobalAlloc.html> (callers "are encouraged to call `handle_alloc_error`") |
| 13 | FFI block declared `engine_free`, never used (compiler warning `dead_code`) | Declaration removed | Playground output |
| 14 | `bindgen`: "the generated items are all `unsafe`" | "every generated function is `unsafe` to call"; CLI mentioned | <https://rust-lang.github.io/rust-bindgen/command-line-usage.html> |
| 15 | `cxx`: "Safe bidirectional bridge with a shared IDL" | "Bidirectional bridge declared once in a `#[cxx::bridge]` module" | <https://cxx.rs/> |
| 16 | "C++ has no stable ABI, so the only reliable interop is ..." | Rust has no ABI string for C++ | <https://doc.rust-lang.org/reference/items/external-blocks.html> |
| 17 | cxx: "Exceptions do not cross into Rust: the generated shim catches them and returns a `Result`" | Only for functions declared in the bridge as returning `Result<T>`; otherwise `std::terminate` | <https://cxx.rs/binding/result.html> |
| 18 | Strings bullet | Added `c"text"` literals (Rust 1.77, `&CStr`) | <https://blog.rust-lang.org/2024/03/21/Rust-1.77.0/> |

### Checked and found correct

- UB categories dangling, invalid value (`bool`, `char`, enum discriminant, null reference), uninitialized
  read, misaligned access, data race: Reference, "Behavior considered undefined".
- `MIRIFLAGS="-Zmiri-strict-provenance"` and `-Zmiri-tree-borrows`; `cargo +nightly miri test`: Miri README.
- `staticlib` and `cdylib` crate types and their purpose: Reference, Linkage.
- `cxx` supports `std::unique_ptr`, `std::string`, `std::vector`: <https://cxx.rs/bindings.html>.
- `bindgen` allowlisting; `cbindgen`, `autocxx` (0.31.0, 2026-11-15), `cc` (1.11.3), `cmake` (0.1.58)
  exist and had releases in 2026: crates.io.
- The boundary rules on ownership, callbacks and enums follow from the Reference's invalid-value rule
  and are consistent with `.claude/rules/security.md`.

### Not verifiable, left as the author's advice

- The "leaf-first" migration sequence is method advice, not a checkable fact. Unchanged.

### Compile results

| Block | Execute (stable 1.100) | Clippy | Miri |
|---|---|---|---|
| `RingBuf` (with a `main` that pushes past capacity, reads the slice and moves the value to a thread) | ok, no warnings | clean | clean |
| FFI to C (`crateType: lib`) | ok, no warnings | clean | not applicable (foreign call) |

Before the edit the FFI block compiled with one `dead_code` warning (`engine_free`).

---

## 2. `testing-and-verification.md` (Domain 14) — full

### Corrections

| # | Was | Now | Source |
|---|---|---|---|
| 1 | Miri "10–100× slow"; sanitizers "2–20× slow" | Figures removed (no source gives them); Miri and sanitizers labelled nightly; Miri row says it covers only the paths the tests run and also data races | Miri README; <https://doc.rust-lang.org/beta/unstable-book/compiler-flags/sanitizer.html> |
| 2 | Kani: "Proofs over bounded input domains" | Proves or refutes within the harness's bounds, or runs out of resources | <https://model-checking.github.io/kani/> |
| 3 | `cargo install cargo-fuzz` as a step; `cargo fuzz add` with no `init`; path `fuzz_targets/decode_target.rs`; no toolchain note | Install described as the user's to run; `cargo +nightly fuzz init` added; path is `fuzz/fuzz_targets/...`; nightly stated; `-max_total_time` explained | <https://github.com/rust-fuzz/cargo-fuzz> (README, `src/templates.rs`); <https://rust-fuzz.github.io/book/cargo-fuzz/setup.html>; <https://llvm.org/docs/LibFuzzer.html> |
| 4 | "Combine with a sanitizer (`RUSTFLAGS="-Zsanitizer=address"`)" | `cargo fuzz run` already defaults to `--sanitizer address`; the other values listed | cargo-fuzz `src/options.rs` (`default_value = "address"`) |
| 5 | "`bolero` unifies proptest-style properties with fuzzing and Kani, letting one harness serve all three" | Front end for property testing and fuzzing engines, with a Kani plugin crate | <https://camshaft.github.io/bolero/>; <https://docs.rs/bolero/0.13.7/bolero/> (dependency list); crates.io `bolero-kani` |
| 6 | "A loom model with more than ~3 threads and a handful of operations will not terminate" | Exponential growth; `MAX_THREADS` = 5 in loom 0.7; `LOOM_MAX_PREEMPTIONS`; code must use loom types under `cfg(loom)` | <https://docs.rs/loom/0.7.3/loom/>; <https://docs.rs/loom/0.7.3/loom/constant.MAX_THREADS.html> |
| 7 | `fuzz/` "separate crate, not a workspace member (nightly-only deps)" | By default `cargo fuzz init` expects `fuzz` in `workspace.members`; `--fuzzing-workspace=true` gives an independent workspace; the reason is the nightly build, not the dependencies | cargo-fuzz README |
| 8 | "every public API example in documentation is compiled and run by `cargo test`" | Library targets only; `--all-targets` and nextest skip doc tests, with a pointer to `.claude/rules/testing.md` | <https://doc.rust-lang.org/cargo/commands/cargo-test.html> |
| 9 | `assert!(matches!(size_of::<Result<T, E>>(), n if n <= 24))` | `assert!(size_of::<Result<T, E>>() <= 24)` (same check, direct form) | Playground |
| 10 | `Env` trait with no version or crate note | Note: return-position `impl Trait` in traits is Rust 1.75; `Rng` is from `rand` | <https://blog.rust-lang.org/2023/12/28/Rust-1.75.0/> |
| 11 | proptest block used `any::<Message>()` silently | Comment: `Message` must implement `Arbitrary` | <https://docs.rs/proptest/1.12.0/proptest/prelude/index.html> |

### Checked and found correct

- `proptest!` syntax (`name in strategy`), `prop_assert_eq!`, `prop::collection::vec(any::<u8>(), 0..4096)`:
  docs.rs proptest 1.12.0.
- `#![no_main]` + `fuzz_target!(|data: &[u8]| { ... })`: the template cargo-fuzz 0.13 generates.
- `RUSTFLAGS="--cfg loom" cargo test --release --test <name>`: loom 0.7.3 docs.
- `cargo +nightly miri test -p <crate>`: Miri README.
- `turmoil` (0.7.2, deterministic simulation of hosts and network) and `madsim` (0.2.34, "Deterministic
  Simulator for distributed systems") exist: docs.rs, crates.io. `trybuild` 1.0.125: compile-fail tests.
- Integration tests: one executable per file in `tests/`, public API only: Cargo book, "Cargo Targets".
- Hidden `# fn main() -> Result<...> {` lines in doctests: rustdoc book, "Documentation tests".
- `size_of` without an import: in the prelude since Rust 1.80 (compiled).

### Compile results

| Block | Result |
|---|---|
| `Env` trait plus the two `size_of` assertions (harness: `rand` 0.9.5, stub `NodeId`/`Message`) | execute ok, no warnings; Clippy clean |
| proptest block | docs.rs only (proptest is not on the Playground; `Message`, `encode`, `decode` are the reader's) |
| fuzz target | docs.rs only (libfuzzer-sys is not on the Playground); identical in shape to the generated template |
| YAML (Miri/loom CI lines) | commands checked against the Miri README and loom docs; not executed |

No `unsafe` in this file, so no Miri run.

---

## 3. `performance-tuning.md` (Domain 8) — full

### Corrections

| # | Was | Now | Source |
|---|---|---|---|
| 1 | `criterion = "0.5"`; `use criterion::{black_box, ...}` | `criterion = "0.8"` (current: 0.8.2); `std::hint::black_box` (stable since 1.66). `criterion::black_box` is deprecated | <https://docs.rs/criterion/0.8.2/criterion/fn.black_box.html> ("Deprecated: use `std::hint::black_box()` instead"); <https://doc.rust-lang.org/std/hint/fn.black_box.html> |
| 2 | CI gate: `--save-baseline pr` then `--baseline main  # compares; fails the job on a regression beyond noise` | `--save-baseline main` on main, `--baseline main` on the PR; text states that Criterion prints the comparison and has no documented fail-on-regression switch | <https://bheisler.github.io/criterion.rs/book/user_guide/command_line_options.html>; criterion `src/lib.rs` (`configure_from_args`: `process::exit(1)` only for argument errors), `src/report.rs` ("Performance has regressed.") |
| 3 | `iai-callgrind` | `gungraun`, its successor (iai-callgrind's last release is 0.16.1, 2025-07; gungraun 0.20.0, 2026-09); needs Valgrind | <https://docs.rs/gungraun/latest/gungraun/>; <https://github.com/gungraun/gungraun> (README, migration guide link); crates.io |
| 4 | "it ... does not flake. Use criterion for local truth, iai for the CI gate" | Reworded to what the tools document; Criterion's FAQ on CI cited | <https://bheisler.github.io/criterion.rs/book/faq.html> |
| 5 | `perf record -g --call-graph dwarf` + `cargo flamegraph` | `perf record --call-graph dwarf`, or `cargo flamegraph` which runs `perf` itself; note on `--no-rosegment` with lld | <https://man7.org/linux/man-pages/man1/perf-record.1.html>; <https://github.com/flamegraph-rs/flamegraph> (README) |
| 6 | "IPC below ~1.0 with high LLC misses means memory-bound"; "Above ~2% miss rate on a hot loop is worth attention" | Thresholds removed (no source); the cells say what to compare | removal |
| 7 | `criterion`/`divan`: "Statistical comparison with confidence intervals"; iai: "no noise" | "Statistical comparison of repeated timings"; "do not depend on machine load" | wording limited to what both tools document |
| 8 | `perf c2c`: "The contended cache line and the two instructions" | "The contended cache lines and the accesses that hit them" | <https://man7.org/linux/man-pages/man1/perf-c2c.1.html> |
| 9 | Coordinated omission: "Reported p99 can be off by orders of magnitude"; "`wrk2`, `oha` ... do this correctly" | Magnitude removed; `oha` only with `-q` and `--latency-correction` | <https://github.com/hatoo/oha> (README: "It's ignored if neither -q nor --burst-delay is set"); <https://github.com/giltene/wrk2> |
| 10 | Histogram block: `loop { ... }` followed by `println!` (compiler warning `unreachable_code`; the report never ran) | A bounded `for` loop | Playground (Clippy output before and after) |
| 11 | Comments "~20ns via vDSO clock_gettime", "logarithmic buckets: constant relative error", "O(1) record, no allocation, no lock" | Timing removed; comments say what the crate documents (significant digits, constant work, no allocation with fixed bounds, `Err` above the bound) | <https://docs.rs/hdrhistogram/7.6.0/hdrhistogram/>; <https://doc.rust-lang.org/std/time/struct.Instant.html> |
| 12 | "`Instant::now()` costs roughly 20–25 ns through the vDSO ... 2% of the budget" | Figures removed; says to measure it | removal |
| 13 | "Skipping step 5 is the single most common failure mode"; "Highest ratio of tail-latency improvement to effort"; "SIMD on a cache-missing loop does nothing" | Superlatives removed or restated as mechanism | removal |
| 14 | "`likely`-shaped code" | `std::hint::cold_path()` (stable 1.95); `std::hint::likely` is nightly-only | <https://doc.rust-lang.org/std/hint/index.html>; <https://doc.rust-lang.org/std/hint/fn.cold_path.html> |
| 15 | No link to the rule | Intro points to `.claude/rules/performance.md` | consistency |

### Checked and found correct

- `criterion_group!`, `criterion_main!`, `Criterion::bench_function`, `Bencher::iter_batched`,
  `BatchSize::SmallInput`, feature `html_reports`, `[[bench]] harness = false`: docs.rs criterion 0.8.2.
- `Histogram::<u64>::new_with_bounds(low, high, sigfig)`, `record` returning `Result`,
  `value_at_quantile`, `max`: docs.rs hdrhistogram 7.6.0.
- `perf stat -e` event names (`cycles`, `instructions`, `cache-misses`, `LLC-load-misses`, `branches`,
  `branch-misses`): perf-list man page. `perf trace` ("strace inspired tool"), `strace -c -f`: man pages.
- `dhat` crate 0.3.3 (heap profiling through a wrapping global allocator), `heaptrack`, Valgrind Massif,
  `tokio-console`, `hyperfine` (`--warmup`), `divan` 0.1.21: their own documentation.
- `#[cold]`: Reference, code generation attributes.
- The description of coordinated omission and the open-loop fix matches the wrk2 README.

### Compile results

| Block | Result |
|---|---|
| Criterion benchmark | docs.rs only (criterion is not on the Playground) |
| hdrhistogram block (harness: `main`, stub `handle_request`) | before: compiles with `unreachable_code` warning, never prints. After: execute ok, prints the percentiles, no warnings; Clippy clean |
| YAML gate | options checked against the Criterion user guide; not executed |

No `unsafe` in this file.

---

## 4. `architecture-and-workspaces.md` (Domain 15) — full

### Corrections

| # | Was | Now | Source |
|---|---|---|---|
| 1 | **`#[tracing::instrument(skip(store), fields(order_id = %req.id))]` did not compile** unless `OrderRequest: Debug`, and when it does compile it records the whole request in the span, contrary to its own comment ("skip large or secret args") and to `.claude/rules/security.md` | `skip_all` with explicit `fields`; a paragraph explains why | <https://docs.rs/tracing/0.1.44/tracing/attr.instrument.html> (arguments are recorded with `fmt::Debug` unless skipped; `skip_all`); Playground error E0277 |
| 2 | Semver list: "adding a field to a public struct (unless `#[non_exhaustive]`)", "making a previously-inferred type more specific" | The cases as the SemVer chapter states them (public field when no private field exists; private field when all are public; enum variant without `non_exhaustive`; adding `non_exhaustive`; non-defaulted trait item; tightened bounds; function parameters). The "previously-inferred type" item is not in the chapter and was removed | <https://doc.rust-lang.org/cargo/reference/semver.html> |
| 3 | "`cargo-semver-checks` in CI catches most of these" | "many"; its README says it does not catch every violation | <https://github.com/obi1kenobi/cargo-semver-checks> (README, "Will `cargo-semver-checks` catch every semver violation?") |
| 4 | `secrecy::Secret<String>` | `secrecy::SecretString` (secrecy 0.10; `Secret<T>` no longer exists), plus pointer to the hand-written `Debug` in `security.md` | <https://docs.rs/secrecy/0.10.3/secrecy/> |
| 5 | `resolver = "3"  # edition 2024 resolver` | Cargo 1.84+; default only with an edition 2024 root package; a virtual workspace must set it; what it changes relative to `"2"` | <https://doc.rust-lang.org/cargo/reference/workspaces.html>; <https://doc.rust-lang.org/cargo/reference/resolver.html> (resolver versions); <https://blog.rust-lang.org/2025/01/09/Rust-1.84.0/> |
| 6 | `[workspace.lints.clippy]` shown with no note that members must opt in | `[lints] workspace = true` in each member; Cargo 1.74 | <https://doc.rust-lang.org/cargo/reference/workspaces.html#the-lints-table>; <https://blog.rust-lang.org/2023/11/16/Rust-1.74.0/> |
| 7 | "`cargo udeps` for unused dependencies" | `cargo +nightly udeps`: the tool needs nightly | <https://github.com/est31/cargo-udeps> (README) |
| 8 | "`tokio`'s `full` pulls in everything and inflates compile time" | `full` enables every feature except `test-util` and unstable ones (compile-time claim removed) | <https://docs.rs/tokio/latest/tokio/> (feature flags) |
| 9 | `#[source]` "preserves the chain for {:#} and backtraces" | `#[source]` makes `Error::source()` return it; `{:#}` is anyhow's chain format | <https://docs.rs/thiserror/2.0.21/thiserror/>; <https://docs.rs/anyhow/1.0.104/anyhow/struct.Error.html> |
| 10 | "Rust forbids the cycles" | "Cargo forbids dependency cycles" | <https://doc.rust-lang.org/cargo/reference/resolver.html> ("the resolver does not allow cycles in the graph", dev-dependencies excepted) |
| 11 | "the domain crate compiles in a second"; "a log line is hundreds of nanoseconds at best and a lock at worst" | Figures removed, mechanism kept | removal |
| 12 | "Accept `impl AsRef<Path>` / `impl Into<String>` at the surface for ergonomics" | "only where callers gain from it", matching `.claude/rules/coding-style.md` | consistency with the rule |
| 13 | Mutually exclusive features | Added the Cargo book's fallback (`compile_error!`); noted that `cargo hack` is a separate tool and what `--no-dev-deps` does | <https://doc.rust-lang.org/cargo/reference/features.html#mutually-exclusive-features>; <https://github.com/taiki-e/cargo-hack> (README) |

### Checked and found correct

- Features are additive because Cargo unifies them: Cargo book, Features, "Feature unification".
- `cargo hack check --feature-powerset --no-dev-deps`: cargo-hack README.
- `[workspace.dependencies]` with `{ workspace = true }` in members; `members = ["crates/*"]`: Cargo book, Workspaces.
- `clippy::undocumented_unsafe_blocks` exists (restriction group): Clippy lint list.
- `cargo tree -d`: Cargo book.
- `thiserror` 2: `#[error("...{key}")]`, `#[source]`, `#[from]`; `#[non_exhaustive]` on an enum: docs.rs, Reference.
- `tracing` 0.1 `fields(name = %expr)`, structured fields in `debug!`/`info!`; `tracing-subscriber` 0.3
  features `env-filter` and `json`: docs.rs.
- `figment` (0.10.19) and `config` (0.15.27) exist: crates.io.
- The dependency-direction diagram, configuration precedence and API-design bullets are design advice
  and agree with `.claude/rules/coding-style.md` and `error-handling.md`.

### Compile results

| Block | Result |
|---|---|
| `StoreError` + `place_order` (harness: stub `Store`, `OrderRequest`, `OrderId`, `#[tokio::main]`) | before: error E0277 (`OrderRequest` doesn't implement `Debug`). After: execute ok, no warnings; Clippy clean |
| Workspace TOML | keys checked against the Cargo book; not executed |

No `unsafe` in this file.

---

## 5. `hpc-and-parallelism.md` (Domain 10) — full

### Corrections

| # | Was | Now | Source |
|---|---|---|---|
| 1 | SIMD example: `unsafe fn sum_avx2` with `unsafe { _mm256_add_ps(..) }` — compiles with warning `unused_unsafe` on Rust 1.100, and Clippy's default `chunks_exact_to_as_chunks` fires | A safe `#[target_feature]` fn, `as_chunks::<8>()` (Rust 1.88), `unsafe` only on the pointer load/store, plus the missing caller with `is_x86_feature_detected!` and a scalar fallback | <https://blog.rust-lang.org/2025/04/03/Rust-1.86.0/> (safe `#[target_feature]`); <https://blog.rust-lang.org/2025/05/15/Rust-1.87.0/> ("Safe architecture intrinsics"); <https://doc.rust-lang.org/std/primitive.slice.html#method.as_chunks>; Playground output |
| 2 | "`core::arch` intrinsics. Stable, architecture-specific, `unsafe`" | The 1.86 and 1.87 rules stated; pointer-taking intrinsics still `unsafe` | same |
| 3 | "`std::simd` ... Nightly-only" | Kept, with the feature name and "as of Rust 1.100" | <https://doc.rust-lang.org/std/simd/index.html> ("nightly-only experimental API. (portable_simd #86656)") |
| 4 | "LLVM vectorizes it ... This is free and portable"; "`cargo asm`" | "may vectorize it; nothing guarantees it"; `cargo asm` is the `cargo-show-asm` tool | <https://github.com/pacak/cargo-show-asm> |
| 5 | "the compiler will not autovectorize `f32` sums without `-ffast-math` equivalents — Rust has none, deliberately" | No global flag; `f32::algebraic_add` etc. are stable since Rust 1.98 as the per-operation opt-in | <https://doc.rust-lang.org/std/primitive.f32.html#algebraic-operators> |
| 6 | rayon comment "inner loop is sequential and autovectorizes" (contradicts the file's own statement about float sums); "rayon's tree reduction is O(log n) deep" | Comments say only what holds; a sentence notes that the parallel float sum can differ from the sequential one | rayon docs (`sum` on parallel iterators); reasoning from the file's own SIMD section |
| 7 | "task overhead (a few hundred ns per task)"; "Start at work per chunk ≈ 100 µs"; "adaptive splitting ... wasteful for uniform cheap work" | Figures removed; `with_min_len` named as the control | <https://docs.rs/rayon/1.12.0/rayon/iter/trait.IndexedParallelIterator.html#method.with_min_len> |
| 8 | "build a dedicated `ThreadPoolBuilder` with a bounded thread count and pinning" | `num_threads`, and pinning done by the user in `start_handler` (rayon has no pinning option) | <https://docs.rs/rayon/1.12.0/rayon/struct.ThreadPoolBuilder.html> |
| 9 | "(bridge with a oneshot channel instead)" | `rayon::spawn` plus a oneshot channel | <https://docs.rs/rayon/1.12.0/rayon/fn.spawn.html> |
| 10 | NUMA diagram "local DRAM ~80ns / ~140ns", "UPI/IF"; "halves effective bandwidth" | Figures and vendor link name removed; "measure it" | removal |
| 11 | "Linux allocates a page on the node of the thread that first touches it" | Qualified: under the default policy (local allocation) | <https://www.kernel.org/doc/html/latest/admin-guide/mm/numa_memory_policy.html> |
| 12 | "a 3:1 skew wastes two thirds of the added cores"; shard-per-core "best tails" | Removed | removal |
| 13 | GPU table listed `cust` without comment; "PCIe transfer is on the order of 10 GB/s" | Maintenance note (cust 0.3.2 is from 2022; Rust-CUDA "rebooted", "early development"); `candle` is published as `candle-core`; figure removed | crates.io API (2026-11-25); <https://github.com/Rust-GPU/Rust-CUDA> (README) |
| 14 | "`rsmpi`"; "10–100 µs ... ~100 ns ... a factor of 100–1000" | Crate name `mpi` (project rsmpi, 0.8.2, 2026-07); figures removed | <https://docs.rs/mpi/0.8.2/mpi/>; crates.io |

### Checked and found correct

- `rayon` 1.x: `par_chunks`, `map`, `sum`, global pool by default, `ThreadPoolBuilder::build_global`: docs.rs 1.12.0.
- `#[target_feature(enable = "avx2")]`, `is_x86_feature_detected!`, `_mm256_setzero_ps`, `_mm256_loadu_ps`,
  `_mm256_add_ps`, `_mm256_storeu_ps` in `core::arch::x86_64`: std docs, compiled.
- `numastat -p`, `numactl --cpunodebind --membind`: man pages. `perf c2c`: man page.
- Amdahl's bound (10% serial gives at most 10×) and the Gustafson remark: arithmetic.
- `cudarc` 0.19.10, `wgpu` 30.0.2, `candle-core` 0.11.1, `burn` 0.22.1 exist with 2026 releases: crates.io.

### Unconfirmed, marked in the text

- `perf stat -e node-load-misses` is not in the perf-list man page (it is a CPU-dependent hardware
  cache event). The text now says "where the CPU exposes the event".

### Compile results

| Block | Execute | Clippy | Miri |
|---|---|---|---|
| rayon sum (harness: `main`, a `Vec<f64>`) | ok, no warnings | clean | not run (no `unsafe`) |
| SIMD, original | ok with warning `unused_unsafe` | 2 warnings | — |
| SIMD, published (harness: `main` calling `sum`) | ok, no warnings, prints 171 | clean | clean (Miri reports no UB; it does not say which branch of the feature check it took) |

---

## 6. `low-latency-and-tail.md` (Domain 9) — full for code, APIs, kernel interfaces and the queueing arithmetic; the design advice itself is not checkable

### Corrections

| # | Was | Now | Source |
|---|---|---|---|
| 1 | "`scripts/latency_budget.py` does this arithmetic" | Removed: the file does not exist in the kit | kit tree |
| 2 | Budget example presented without a label; "(kernel bypass would remove ~6)" | Labelled as an invented example of the form; the bypass figure removed | removal |
| 3 | Tail-latency table: "Ordered by how often they turn out to be the cause"; magnitudes "µs to ms", "ms", "10s of µs", "µs", "µs each" | Presented as a checklist; unsourced magnitudes replaced by "Measure". The throttling bound is kept because it follows from the default period | <https://www.kernel.org/doc/html/latest/admin-guide/cgroup-v2.html> (`cpu.max` default "max 100000") |
| 4 | "For M/M/1, mean waiting time scales as ρ/(1−ρ)"; "M/G/1 adds a factor of (1+C²)/2" | Stated exactly (time in queue, in service times; Pollaczek–Khinchine; C = 1 reproduces the table) | standard queueing formulas; table recomputed: 1.0, 2.33, 4.0, 9.0, 19.0, 99.0; 0.8 vs 0.4 gives a factor of 6 |
| 5 | Allocator shim comment "~1ns overhead" | Removed | removal |
| 6 | Shim shown without how to install it or what it counts | `#[global_allocator]` line; default `realloc`/`alloc_zeroed` go through `alloc` (verified by running: one `Vec` growth plus one `vec![0; n]` counted 2); run the test alone | <https://doc.rust-lang.org/std/alloc/trait.GlobalAlloc.html>; Playground run |
| 7 | "L1 (32–48 KiB) and L2 (0.5–2 MiB)"; "no amount of instruction-level optimization will help" | Sizes read from `lscpu`; "likely memory-bound; confirm with counters" | <https://man7.org/linux/man-pages/man1/lscpu.1.html> |
| 8 | "It requires `core::arch::x86_64::_mm_prefetch`" | "On x86-64 it is ..." (stable since 1.27) | <https://doc.rust-lang.org/core/arch/x86_64/fn._mm_prefetch.html> |
| 9 | Busy-poll table: wake latency "Tens of ns" vs "1–10 µs (futex + scheduler)" | Mechanism instead of figures | removal |
| 10 | "`spin_loop()` ... issues the pause hint, which reduces power and improves the sibling hyperthread's throughput" | What std documents: the CPU may save power or switch hyper-threads; std's advice to bound the spin | <https://doc.rust-lang.org/std/hint/fn.spin_loop.html> |
| 11 | Hedging: "a small percentage of extra load ... for a large p999 reduction" | About 5% duplicated at a p95 threshold (by definition of p95); the gain must be measured | arithmetic |
| 12 | Jitter checklist: "verify `nr_throttled` is zero"; "anything above a few µs" | `nr_throttled` in `cpu.stat` not increasing; figure removed; note that steps 2–4 are machine-wide changes for the operator | cgroup v2 documentation; kit safety rules |

### Checked and found correct

- `isolcpus=`, `nohz_full=`, `idle=poll`: kernel-parameters documentation. `mlockall` (`MCL_CURRENT`,
  `MCL_FUTURE`): mlock(2). `TCP_NODELAY` disables Nagle: tcp(7).
- `Vec::clear` keeps capacity: std docs.
- `GlobalAlloc` signatures; `unsafe impl`; edition 2024 `unsafe {}` blocks inside the `unsafe fn`s: compiled.
- `ArrayVec`/`SmallVec` exist (arrayvec 0.7, smallvec 1 are on the Playground list).

### Not verifiable, left as design advice

- Hedged requests, hybrid spin-then-park, the order of the jitter checklist, "Rust has no GC pause" as
  the reason the language is not on the list. No figures remain attached to them.

### Compile results

| Block | Execute | Clippy | Miri |
|---|---|---|---|
| Counting allocator (harness: `#[global_allocator]`, a `main` that grows a `Vec` and reads the counter) | ok, no warnings; counts as expected | clean | clean |

---

## 7. `distributed-systems.md` (Domain 12) — full for the Rust code and crate facts; spot for protocol theory

### Corrections

| # | Was | Now | Source |
|---|---|---|---|
| 1 | **Service skeleton could not compile**: a tower-wrapped service passed to `Server::add_service`, which requires `Service<..., Error = Infallible> + NamedService` | The stack is built with `ServiceBuilder::...into_inner()` and given to `Server::layer`; `add_service` gets the generated service; explanation added | <https://docs.rs/tonic/0.14.9/tonic/transport/server/struct.Server.html> (`add_service` bounds; the `layer` example with `ServiceBuilder::new().load_shed().timeout(..).into_inner()`) |
| 2 | `tonic = "0.12"`, `tower = "0.5"` with no features, tower-http not listed | `tonic = "0.14"` (current 0.14.9), tower features `limit`, `load-shed`, `timeout`, `tower-http = "0.7"` with `trace` | crates.io; docs.rs feature pages |
| 3 | Comment "spans carry request ids into logs" on `TraceLayer` | "a tracing span per request" (the layer does not add request ids) | <https://docs.rs/tower-http/0.7.1/tower_http/trace/struct.TraceLayer.html> |
| 4 | "Reversed, the limiter queues and the timeout fires later — same rejection, worse latency" | Reversed, callers wait at the limiter and nothing is shed (the timeout in this stack is inside both layers, so it does not bound the wait) | <https://docs.rs/tower/0.5.3/tower/struct.ServiceBuilder.html#order>; <https://docs.rs/tower/0.5.3/tower/load_shed/struct.LoadShed.html> |
| 5 | Latency table with figures (L1 ~1 ns ... cross-continent ~70–150 ms); "a millisecond or so ... tens" | Figures removed (no primary source); the ordering and the instruction to measure remain | removal |
| 6 | "`openraft` and `raft-rs` are the mature Rust implementations" | Versions and status as their own pages state them (openraft 0.10, API may change before 1.0; `raft` 0.7.0, last release 2023-03) | <https://github.com/databendlabs/openraft> (README, "API status"); crates.io |
| 7 | Raft diagram: a leader with three followers and "quorum (2 of 3) acks"; "RTT to the second-fastest follower" | Three-node cluster drawn; the bound stated for three and five nodes | majority arithmetic; <https://raft.github.io/> |
| 8 | "fsync (~100 µs–1 ms on NVMe with `fdatasync`)"; "slightly increases latency"; "Costs ~5% extra load" | Figures removed or derived (5% follows from the p95 threshold) | removal |
| 9 | Quorum row: "Read-your-writes with proper quorums" | "Every read quorum overlaps every write quorum; not linearizable by itself" | arithmetic of R+W>N |
| 10 | `bincode`: "Fast; no cross-language or evolution story" | Its own documentation says it is now unmaintained | <https://docs.rs/bincode/3.0.0/bincode/> ("Bincode is now unmaintained") |
| 11 | "`rkyv`'s `check_archived_root`" | `rkyv::access` in 0.8 (the 0.7 name kept as a note) | <https://docs.rs/rkyv/0.8.18/rkyv/fn.access.html>; <https://docs.rs/rkyv/0.7.45/rkyv/validation/validators/fn.check_archived_root.html> |
| 12 | `serde_json`: "10–100× slower than binary"; rkyv "Near-zero deserialization" | Figures removed | removal |
| 13 | "a spawned task keeps running after the handle is dropped" | Kept, with tokio's wording and the remedy | <https://docs.rs/tokio/latest/tokio/task/struct.JoinHandle.html> |

### Checked and found correct

- `Server::builder().tcp_nodelay(..).http2_keepalive_interval(Some(..)).layer(..).add_service(..)` and
  `Router::serve_with_shutdown(addr, signal)`: docs.rs tonic 0.14.9.
- `ServiceBuilder` methods `layer`, `load_shed`, `concurrency_limit`, `timeout`, `into_inner`; "layers
  added first will be called with the request first": docs.rs tower 0.5.3.
- `RESOURCE_EXHAUSTED` is the gRPC status for exhausted resources: <https://grpc.io/docs/guides/status-codes/>.
- Read index versus lease-based reads and the clock assumption: `raft` 0.7.0 `ReadOnlyOption`
  (`Safe`, `LeaseBased`) documentation.
- `prost` 0.14, `flatbuffers`, `capnp` 0.28 exist with recent releases: crates.io.

### Read through, not checked against a primary source

- The backpressure, retry-budget, circuit-breaker, idempotency and failure-mode sections, the
  replication table apart from the quorum row, and the CRDT remark. They are standard design
  guidance with no figures; nothing in them contradicted a source I read, but I did not look each
  one up.

### Compile results

| Block | Result |
|---|---|
| Tower stack (`ServiceBuilder ... into_inner()`), applied to a stub `service_fn` over `http::Request` and called once | Playground: execute ok (tower 0.5.3, tower-http 0.6.11 — the Playground does not have 0.7), no warnings |
| The `tonic::transport::Server` half | docs.rs only (tonic is not on the Playground). The original form is rejected by the documented bounds of `add_service` |

No `unsafe` in this file.

---

## 8. `kubernetes-and-deployment.md` (Domain 13) — full for the Dockerfile, the Rust/crate facts and the Kubernetes statements listed; the kube-rs fragment is docs.rs only

### Corrections

| # | Was | Now | Source |
|---|---|---|---|
| 1 | **Dockerfile had trailing comments on instruction lines** (`FROM gcr.io/distroless/cc-debian12   # glibc present...`, `USER 65532:65532   # non-root...`): a `#` there is not a comment, so `FROM` and `USER` receive extra arguments | Comments moved to their own lines; a sentence states the rule | <https://docs.docker.com/reference/dockerfile/> ("A # marker anywhere else in a line is treated as an argument") |
| 2 | `gcr.io/distroless/cc-debian12` | `gcr.io/distroless/cc-debian13` (the image list in the distroless README is now Debian 13); "glibc and libgcc" | <https://github.com/GoogleContainerTools/distroless> (README; `cc/README.md`; `common/variables.bzl`: `NONROOT = 65532`) |
| 3 | `FROM rust:1.85`; `# syntax=docker/dockerfile:1.7` | `rust:1.100` with the note that 1.85 is the minimum for edition 2024; `dockerfile:1` as the Dockerfile reference writes it | Docker Hub tag API (both tags exist); Dockerfile reference |
| 4 | "minutes -> seconds on rebuild" | Removed | removal |
| 5 | "`--locked` is what makes the build reproducible" | What `--locked` does: uses the lock file's versions and fails if it is missing or would change | <https://doc.rust-lang.org/cargo/commands/cargo-build.html> |
| 6 | "musl's default allocator is markedly slower under multithreaded allocation pressure — historically a large regression" | Performance claim removed (no primary source fetched); kept: static C runtime by default on this target, the allocator is musl's, benchmark against an explicit global allocator | <https://doc.rust-lang.org/reference/linkage.html> (static-by-default list); <https://doc.rust-lang.org/rustc/platform-support.html> |
| 7 | "This is where the majority of slow-in-the-cluster reports resolve" | "Check this first" | removal of an unsourced proportion |
| 8 | cgroup example given as fact ("94 ms p99 spike", "3% usage") | Labelled as a worked example with its arithmetic (200/32 ≈ 6 ms; 2/64 ≈ 3%); cgroup v2 and the default period named | <https://www.kernel.org/doc/html/latest/admin-guide/cgroup-v2.html> (`cpu.max`); <https://kubernetes.io/docs/reference/config-api/kubelet-config.v1beta1/> (`cpuCFSQuotaPeriod` default "100ms") |
| 9 | "`available_parallelism()` ... respects cgroup quota and affinity. This applies to the tokio worker pool, rayon's pool" | On Linux; tokio's default uses it; rayon documents "the number of logical CPUs", so set `num_threads`; the function's documented caveats mentioned | <https://doc.rust-lang.org/std/thread/fn.available_parallelism.html>; <https://docs.rs/tokio/latest/tokio/runtime/struct.Builder.html#method.worker_threads>; <https://docs.rs/rayon/1.12.0/rayon/struct.ThreadPoolBuilder.html#method.num_threads> |
| 10 | "`nr_throttled` ... Non-zero means ..." | "keeps increasing" (it is a cumulative counter); cgroup v2 path | cgroup v2 documentation |
| 11 | "exclusive cores and no throttling" | "exclusive cores; the Kubernetes documentation says CFS quota is not used for those containers" | <https://kubernetes.io/docs/concepts/policy/node-resource-managers/> |
| 12 | "RSS is what counts"; "jemalloc with aggressive `background_thread` and decay settings, or mimalloc's purging"; "at 3 a.m." | Reworded; option names given (`dirty_decay_ms`, `muzzy_decay_ms`, `MIMALLOC_PURGE_DELAY`) | <https://jemalloc.net/jemalloc.3.html>; <https://microsoft.github.io/mimalloc/environment.html>; <https://kubernetes.io/docs/concepts/configuration/manage-resources-containers/> |
| 13 | QoS table: Guaranteed "requests == limits for CPU and memory"; Burstable "requests < limits"; "Last to be evicted" | The documented criteria (every container; Burstable = not Guaranteed and at least one request or limit); "least likely to be evicted" | <https://kubernetes.io/docs/concepts/workloads/pods/pod-qos/> |
| 14 | Liveness "restarts the pod" | "restarts the container" | <https://kubernetes.io/docs/concepts/configuration/liveness-readiness-startup-probes/> |
| 15 | Drain: "typically 3-10 s" | Figure removed | removal |
| 16 | `kube = { version = "0.95", ... }, k8s-openapi = ...`; `name` used but never defined | `kube = "5"` (current 5.2.0), `k8s-openapi = "0.29"` with a version feature; `let name = obj.name_any();`; the fragment's own types named | <https://docs.rs/kube/5.2.0/kube/>; <https://docs.rs/kube/5.2.0/kube/trait.ResourceExt.html>; docs.rs k8s-openapi 0.29.0 features |
| 17 | "return `Action::requeue` with backoff on transient errors" | Return `Err`; the `error_policy` function given to `Controller::run` picks the delay | <https://docs.rs/kube/5.2.0/kube/runtime/struct.Controller.html> |
| 18 | "so a schema mismatch is a compile error"; "the reconcile function is a pure function" | The schema is generated from the same structs (no drift inside one build; the installed CRD can be older); the desired-state computation is the pure part | <https://docs.rs/kube/5.2.0/kube/derive.CustomResource.html> |
| 19 | Node table: "no CFS throttling, no migration"; "CPU and device memory on the same NUMA node"; "Disable swap (kubelet default)" | As the documentation states each; marked as the cluster operator's settings | node-resource-managers page; <https://kubernetes.io/docs/tasks/administer-cluster/topology-manager/>; <https://kubernetes.io/docs/concepts/cluster-administration/swap-memory-management/> |
| 20 | "tail-based sampling ... head-based sampling discards exactly the slow requests you want" | Says where each decision is made and that tail sampling needs a collecting component | <https://opentelemetry.io/docs/concepts/sampling/> |
| 21 | No statement of who pushes images or applies manifests | One sentence each: pushing an image, applying the CRD and deploying are the user's steps | kit safety rules |

### Checked and found correct

- `RUN --mount=type=cache,target=...`; `COPY --from=build`; `ENTRYPOINT` exec form: Dockerfile reference.
  `/usr/local/cargo` is `CARGO_HOME` in the official `rust` image: rust-lang/docker-rust Dockerfile.
- CPU limits enforced by throttling, memory limits by OOM kills: Kubernetes resource-management page.
- Startup probe holds back liveness probes until it succeeds; readiness failure removes the pod from
  EndpointSlices; SIGTERM first, then a kill after the grace period: Kubernetes probes and pod-lifecycle pages.
- kube 5.2: `#[derive(CustomResource)]` with `#[kube(group, version, kind, namespaced)]` and
  `#[kube(status = "...")]`; `Api::patch(&str, &PatchParams, &Patch<P>)`; `PatchParams::apply(manager)`;
  `Patch::Apply`; `Action::requeue(Duration)`: docs.rs.
- Huge pages must be pre-allocated on the node: Kubernetes huge-pages page.
- `metrics-exporter-prometheus` 0.18.3 exists: docs.rs.

### Not verified, left as advice

- Serving `/metrics` on a separate port, aligned histogram buckets, the drain order, `hostNetwork` /
  SR-IOV / DPDK and tainted node pools in the node table. "Liveness probes should not check
  dependencies" is advice; the Kubernetes page supports the cascading-failure warning, now cited in the text.
- That the binary must be copied out of the cache-mounted `target` in the same `RUN` follows from how
  cache mounts work; I did not build the image to confirm it.

### Compile results

| Block | Result |
|---|---|
| Dockerfile | instructions and flags checked against the Dockerfile reference; not built |
| kube-rs fragment | docs.rs only (kube is not on the Playground; the fragment needs the operator's own types) |

No `unsafe` in this file.

---

## Summary

- Rust blocks in the eight files: 13. Compiled on the Playground with Clippy: 8 (`RingBuf`, FFI,
  `Env` trait, hdrhistogram, `StoreError` + `place_order`, rayon, SIMD, counting allocator), plus the
  tower half of the service skeleton. Miri: 3 (`RingBuf`, SIMD, counting allocator), all clean.
  Checked against docs.rs only: 5 (criterion, proptest, fuzz target, the tonic half of the skeleton, kube-rs).
- Blocks that did not compile, or compiled with warnings, before the review: `place_order`
  (`#[instrument]`, error E0277), the tonic skeleton (rejected by the documented bounds of `add_service`),
  the hdrhistogram loop (`unreachable_code`), the SIMD function (`unused_unsafe`), the FFI block
  (`dead_code`). The Dockerfile was also invalid (trailing comments).
- Still marked in the text as not confirmed: `perf stat -e node-load-misses` availability (HPC file).

---

## Round 3 (2026-11-26)

Scope: the same eight files. Every entry of "Unconfirmed, marked in the text", "Read through, not
checked against a primary source", "Not verified, left as advice" and "docs.rs only" above is closed
here. The method, the sources of the figures and the comment-doctrine decision are described in the
part 1 log, round 3; this section lists what changed in these files. Sources were fetched on
2026-11-26.

### 1. `perf stat -e node-load-misses` (was: unconfirmed)

Closed. perf composes hardware cache event names from a fixed table in
`tools/perf/util/evsel.c`: cache `node`, operation `load`/`loads`, result `misses`/`refs`, so
`node-loads` and `node-load-misses` are valid names. The kernel constant behind them is
`PERF_COUNT_HW_CACHE_NODE`, "(since Linux 3.1) for measuring local memory accesses"
(perf_event_open(2)). Whether the event counts anything depends on the CPU's PMU driver, which is why
the perf-list man page does not list it; `perf list cache` shows what the machine offers.
`hpc-and-parallelism.md` now says exactly this. Whether a given machine has the event **cannot be
checked without that machine**; the text tells the reader how to check.
Sources: <https://github.com/torvalds/linux/blob/master/tools/perf/util/evsel.c>;
<https://man7.org/linux/man-pages/man2/perf_event_open.2.html>;
<https://man7.org/linux/man-pages/man1/perf-list.1.html>.

### 2. `distributed-systems.md`: protocol theory against the papers

| Statement | Result | Source (read today) |
|---|---|---|
| Raft: commit needs a majority; persistent state is written before answering an RPC; five servers tolerate two failures | Confirmed; the section now cites the paper | Ongaro and Ousterhout, "In Search of an Understandable Consensus Algorithm (Extended Version)", figure 2 and section 5: <https://raft.github.io/raft.pdf> |
| Linearizable reads: read index or lease | Confirmed and made precise: the leader exchanges heartbeats with a majority before answering (section 8); the dissertation names the saved commit index `readIndex` (section 6.4); a lease "would rely on timing for safety" | Same paper, section 8; Ongaro, "Consensus: Bridging Theory and Practice" (Stanford, 2014), section 6.4 |
| Timing: safety must not depend on timing, availability does (`broadcastTime` much less than `electionTimeout` much less than MTBF) | Confirmed; used in the new FLP bullet | Raft paper, section 5.6 |
| Paxos: a value is chosen by a majority of acceptors, and any two majorities intersect | Confirmed (the file only names Paxos) | Lamport, "Paxos Made Simple", ACM SIGACT News 32(4), 2001 (PDF from the author's site) |
| FLP | **Added**, worded from the abstract: every protocol for asynchronous consensus "has the possibility of nontermination, even with only one faulty process" | Fischer, Lynch and Paterson, JACM 32(2), 1985: <https://groups.csail.mit.edu/tds/papers/Lynch/jacm85.pdf> |
| CAP | **Added**: a constraint during partitions, between consistency (safety) and availability (liveness) | Gilbert and Lynch, "Perspectives on the CAP Theorem", IEEE Computer, 2012 (<https://groups.csail.mit.edu/tds/papers/Gilbert/Brewer2.pdf>), which restates their 2002 proof. The 2002 PDF was fetched too but its text layer could not be extracted, so the wording follows the 2012 paper. |
| PACELC | **Added**: "if there is a partition (P), how does the system trade off availability and consistency (A and C); else (E) ... latency (L) and consistency (C)" | Abadi, "Consistency Tradeoffs in Modern Distributed Database System Design", IEEE Computer 45(2), 2012: <https://www.cs.umd.edu/~abadi/papers/abadi-pacelc.pdf> |
| Quorum row (R + W > N is not linearizable by itself; latency set by the slowest of the W replicas) | Confirmed, both parts now cited | DeCandia et al., "Dynamo", SOSP 2007; Abadi 2012: such systems "cannot achieve full consistency as defined by Gilbert and Lynch, even if R + W > N" |
| CRDT remark | Confirmed and reworded from the source: a replica is modified without coordination; replicas with the same updates reach the same state; extra metadata (tombstones) is the cost | Preguiça, "Conflict-free Replicated Data Types: An Overview", arXiv:1806.10254, 2018 |
| Hedged requests after p95, about 5% extra load | Confirmed and cited | Dean and Barroso, "The Tail at Scale", CACM 56(2), 2013 |
| Deadline propagation | Confirmed and cited. **Corrected in passing:** the text does not claim that gRPC propagates deadlines automatically; grpc.io says that is so "by some gRPC implementations" only | Google SRE book, "Addressing Cascading Failures": <https://sre.google/sre-book/addressing-cascading-failures/>; <https://grpc.io/docs/guides/deadlines/> |
| Retry budget, jittered backoff | Confirmed and cited with the book's own arithmetic (three attempts: almost 3x; a 10% per-client budget: about 1.1x; "always use randomized exponential backoff") | Google SRE book, "Handling Overload" and "Addressing Cascading Failures" |
| Circuit breaker | Confirmed (threshold, open state, trial call in the half-open state) | <https://martinfowler.com/bliki/CircuitBreaker.html> |
| Idempotency key and dedupe window | Confirmed for HTTP: a unique key per operation; the resource "SHOULD define such expiration policy and publish it" | draft-ietf-httpapi-idempotency-key-header-09 (an Internet-Draft, said so in the text) |
| Backpressure, failure-mode questions, observability list | Design guidance without figures. Every checkable fact inside them was verified in round 2 or above (`RESOURCE_EXHAUSTED`, the detached `JoinHandle`, hedging). Kept as advice. | - |
| Latency table | **Numbers restored with their source**: Jeff Dean's LADIS 2009 list, labelled as 2009 orders of magnitude with no machine named, with a column on how to measure each today. No NVMe row: the source has none. | part 1 log, round 3, section 3 |
| prost row: "Parse allocates" | Reworded to the documented fact: a `string` field becomes a `String`, a `bytes` field a `Vec<u8>` | prost README (0.14) |

Crate facts re-checked on docs.rs and crates.io: tonic 0.14.9 (`Server::builder`, `tcp_nodelay`,
`http2_keepalive_interval`, `layer`, `add_service` with its `Service<Request<Body>, Error = Infallible>
+ NamedService` bound, `serve_with_shutdown`, `load_shed(bool)`, `timeout`,
`concurrency_limit_per_connection`), tower 0.5.3 (`ServiceBuilder::{layer, load_shed, concurrency_limit,
timeout, into_inner}`), tower-http 0.7.1 (`TraceLayer::new_for_grpc`), openraft 0.10.1 (README: "Upgrades
before `1.0.0` may include incompatible changes"), raft 0.7.0 (2023-03-07), prost 0.14.6, bincode 3.0.0
("Bincode is now unmaintained"), rkyv 0.8.18 (`rkyv::access`), flatbuffers 25.12.19, capnp 0.28.2,
serde_json 1.0.154. All as the text states.

### 3. `kubernetes-and-deployment.md` against kubernetes.io and kube-rs

Re-read today and confirmed: the QoS classes and their criteria (pod-qos page; BestEffort now also
mentions pod-level requests and limits, which does not change the table); liveness, readiness and
startup probes and the warning that "incorrect implementation of liveness probes can lead to cascading
failures"; SIGTERM, the grace period and the kill signal; removal of the pod from EndpointSlices;
CPU limits by CFS quota, and the static CPU manager policy for Guaranteed pods with integer CPU
requests ("CFS quota is not used to bound" those containers); Topology Manager `single-numa-node`;
pre-allocated huge pages; swap behavior; `cpuCFSQuotaPeriod`.

Items that were "not verified, left as advice":

| Item | Result | Source |
|---|---|---|
| Binary copied out of the cache-mounted `target` in the same `RUN` | Confirmed and now explained in the text: "Mounted files are not persisted in the final image" | <https://docs.docker.com/build/cache/optimize/>; <https://docs.docker.com/reference/dockerfile/> (`RUN --mount=type=cache`) |
| `hostNetwork`, SR-IOV, DPDK | Reworded to what is documented: `spec.hostNetwork` is a pod field that the Baseline Pod Security Standard disallows; the SR-IOV network device plugin advertises virtual functions as resources, including for DPDK drivers | <https://kubernetes.io/docs/concepts/security/pod-security-standards/>; <https://github.com/k8snetworkplumbingwg/sriov-network-device-plugin> |
| Dedicated node pool with taints | Confirmed ("Dedicated Nodes": taint the nodes, add a toleration to the pods); row reworded | <https://kubernetes.io/docs/concepts/scheduling-eviction/taint-and-toleration/> |
| `/metrics` on a separate port | No primary source prescribes it. Kept, and now labelled in the text as a design choice with its reason. | - |
| Aligned histogram buckets, drain order | Reasoning from the documented facts above (percentiles cannot be merged across different buckets; endpoint removal is asynchronous). Kept as advice. | pod-lifecycle page |

kube-rs: kube 5.2.0 (released 2026-11-24) and k8s-openapi 0.29.0 (features `latest`, `v1_33` to
`v1_37`). Re-read on docs.rs: `#[derive(CustomResource)]` with `group`, `version`, `kind`, `namespaced`,
`status`; `ResourceExt::name_any`; `Api::patch`; `PatchParams::apply(manager: &str)`; `Patch::Apply`;
`Action::requeue`; `Controller::run(reconciler, error_policy, context)`.

### 4. The five blocks checked against docs.rs only

| Block | Crate version today | Calls re-checked | Compiled |
|---|---|---|---|
| Criterion benchmark (`performance-tuning.md`) | criterion 0.8.2 | `criterion_group!`, `criterion_main!`, `Criterion::bench_function(&mut self, id: &str, f)`, `Bencher::iter`, `Bencher::iter_batched(setup, routine, BatchSize)`, `BatchSize::SmallInput`; `criterion::black_box` still deprecated in favour of `std::hint::black_box`; `--save-baseline`, `--baseline` | **Rewritten** (see 5). Compiles, runs and is Clippy clean against a stand-in `criterion` module with those signatures. Not with the real crate: not on the Playground. |
| proptest (`testing-and-verification.md`) | proptest 1.12.0 | `proptest!`, `any`, `prop_assert_eq!`, `prop::collection::vec(element, size)`, the prelude | Not compilable here (crate absent; the fragment needs the reader's `Message`, `encode`, `decode`). |
| Fuzz target (same file) | libfuzzer-sys 0.4.13, cargo-fuzz 0.13.2 | `fuzz_target!(|data: &[u8]| { ... })` | Not compilable here. |
| tonic half of the service skeleton (`distributed-systems.md`) | tonic 0.14.9 | see section 2 | The tower stack: compiled and run on the Playground (tower 0.5.3, tower-http 0.6.11; 0.7.1 checked on docs.rs), `200 OK`, Clippy clean. The tonic calls: docs.rs only. |
| kube-rs fragment (`kubernetes-and-deployment.md`) | kube 5.2.0 | see section 3 | Not compilable here. |

Each block now states, next to the code, the crate version and what was and was not done.

### 5. Comment rule applied, and examples re-run

All Rust blocks in the eight files were rewritten to the kit's comment rule (a comment says why; no
trailing restatements). Re-run on stable 1.100 with Clippy; Miri where there is `unsafe`:

| File | Blocks | Result |
|---|---|---|
| `unsafe-and-ffi.md` | `RingBuf` (now with doc comments, a `# Panics` section, and `expect` messages that say why); FFI block (`crateType: lib`) | both pass, Clippy clean; `RingBuf` under Miri: pass |
| `testing-and-verification.md` | `Env` trait (harness: rand 0.9.5, stub types); proptest and fuzz blocks not compilable | pass, Clippy clean |
| `performance-tuning.md` | criterion file (stand-in module); hdrhistogram fragment (wrapped) | pass, Clippy clean |
| `architecture-and-workspaces.md` | `StoreError` and `place_order` in one harness | pass, runs, Clippy clean |
| `hpc-and-parallelism.md` | rayon fragment (wrapped); SIMD `sum` | pass, Clippy clean; SIMD prints 171, under Miri: pass |
| `low-latency-and-tail.md` | open-loop latency program (new); counting allocator (harness with `#[global_allocator]`) | pass, Clippy clean; allocator under Miri: pass, counts 2 as expected |
| `distributed-systems.md` | tower stack | pass (section 4) |
| `kubernetes-and-deployment.md` | kube fragment | not compilable |

### 6. Low-latency content added (overview level)

| File | Added | Verified by |
|---|---|---|
| `low-latency-and-tail.md` | "What costs time on a hot path": the nine mechanisms with the tool that shows each and the reference that fixes it; a table of sourced figures (cache levels, main memory, branch misprediction, atomic read-modify-write, `PAUSE`, mutex, datacenter round trip) and the statement that system calls, page faults and context switches have no citable figure; how to measure each | Sources in the part 1 log, round 3, section 3. `spin_loop()` compiles to `pause` on x86-64 (Compiler Explorer, rustc 1.100). |
| same | The tail-latency table's "Size: Measure" column replaced by "How to see it" (a tool per row) | man pages listed in the part 1 log; `TCP_QUICKACK` "is not permanent" (tcp(7)) |
| same | "Measuring the tail": p50, p99, p99.9, p99.99 and max with the sample count; measuring from the intended start; `record_correct`; a complete open-loop program | hdrhistogram 7.6.0 docs (`new_with_bounds`, `saturating_record`, `record_correct(value, interval)`, `value_at_quantile`, `max`, `len`); built and run. The fan-out figure is arithmetic: 1 - 0.99^100 = 63%. The printed run is labelled as one run on a shared machine. |
| same | Busy-poll: the `PAUSE` latency change and `SO_BUSY_POLL` | Intel manual, section 2.7.4; socket(7) |
| same | Jitter list: `rcu_nocbs`, irqbalance defaults, `smp_affinity_list`, governor, THP settings; a "Hot-path review checklist" from Part IV of the master guideline | part 1 log, round 3, section 2 |
| `performance-tuning.md` | `perf stat -d` row; one criterion file that is the measuring method for the cost tables (`fetch_add`, uncontended `Mutex`, `Arc::clone` and drop, `Box::new` and free, plus the `decode` benchmark); p99.99 and the sample count in the histogram fragment, `saturating_record` so that the slowest sample is not dropped; pointer to the open-loop program | criterion 0.8.2 docs; hdrhistogram docs; perf-stat(1); taskset(1); divan 0.1.21 docs (attribute-based, `harness = false`) |

### 7. Crate versions named in the eight files, re-checked on crates.io today

criterion 0.8.2, divan 0.1.21, gungraun 0.20.0 (iai-callgrind 0.16.1, 2025-07-30), hdrhistogram 7.6.0,
proptest 1.12.0, libfuzzer-sys 0.4.13, cargo-fuzz 0.13.2, bolero 0.13.7, turmoil 0.7.2, madsim 0.2.34,
trybuild 1.0.125, loom 0.7.3, rayon 1.12.0, cudarc 0.19.10, wgpu 30.0.2, candle-core 0.11.1, burn 0.22.1,
mpi 0.8.2, cust 0.3.2 (2022), tonic 0.14.9, tower 0.5.3, tower-http 0.7.1, kube 5.2.0, k8s-openapi 0.29.0,
metrics-exporter-prometheus 0.18.3, thiserror 2.0.21, anyhow 1.0.105, tracing 0.1.44,
tracing-subscriber 0.3.23, secrecy 0.10.3, figment 0.10.19, config 0.15.27, cargo-hack 0.6.46,
cargo-semver-checks 0.51.0, cargo-udeps 0.1.61, autocxx 0.31.0, cxx 1.0.205, bindgen 0.73.2,
cbindgen 0.29.4, cc 1.11.3, cmake 0.1.58. Every version named in the text is still current.

### Open after round 3

Only what cannot be done without a toolchain, a cluster or the hardware, each stated in the text:

- The criterion, proptest, fuzz, tonic and kube examples were not compiled with the real crates.
- The Dockerfile was not built and nothing was applied to a cluster.
- Whether `node-load-misses` exists on a given CPU.
- The figures were read from their sources, not measured here.

Nothing else is open.

## Addendum (2026-11-30), pointers to the new skills

`SKILL.md` gained a table naming the skill that covers each domain in depth. `compiler-and-codegen.md`
now says that `target-cpu=native` ties the binary to the build machine and points to the named-level
alternative; `async-and-runtimes.md` names `tokio::runtime::LocalRuntime` (stable in tokio 1.54.1,
checked by the `rust-async-io-networking` review) next to `LocalSet`. In `rust-memory-allocators`,
`os-memory.md` now states the `mlockall(MCL_CURRENT)` rule: without `CAP_IPC_LOCK` the process's whole
virtual size (`total_vm`) must fit in `RLIMIT_MEMLOCK` (read in `mm/mlock.c` on the kernel's master
branch on 2026-11-30).

## Final revision (2026-12-07)

An independent second read of `SKILL.md`, `NOTICE.md` and all sixteen references (parts 1 and 2),
against the primary sources fetched today, `FACTS-RUST.md` and the eight newer Rust skills that
treat each domain in depth. Toolchain: Rust Playground stable 1.100.1 (rustfmt 1.11.0, Clippy
0.1.100), Miri on nightly 1.102 with `"aliasingModel": "stacked"` and `"tree"`; Compiler Explorer
rustc 1.100.0 (`r11000`) for assembly. Crate versions: crates.io API, 2026-12-07.

### Changes, with the source that settles each

| File | Was | Now | Source |
|---|---|---|---|
| `concurrency-and-memory-model.md` | "`fetch_update` (Rust 1.53)" | 1.45 on the integer atomics, 1.53 on `AtomicBool` and `AtomicPtr` (as in `rust-lock-free-concurrency/references/memory-model-and-atomics.md`) | RELEASES.md 1.45.0 ("added to all atomic integer types") and 1.53.0 |
| same | SPSC cost note implied padding was enough | Padding removes false sharing, not the true sharing: each `push` still loads `head`, each `pop` loads `tail`; pointer to the cached-index ring of `rust-lock-free-concurrency/references/queues.md` | The queue's own code; the lock-free skill's design notes |
| same | No word on allocation by bounded channels | A bound is not allocation-free: tokio's `mpsc` allocates blocks of 32 as it fills (127 allocations for 4 096 slots, tokio 1.54.1); `sync_channel(n > 0)` preallocates | tokio 1.54.1 `sync::mpsc` "Allocation behavior"; measurement in `rust-data-messaging/references/off-the-hot-thread.md` |
| same | "Verified on Rust 1.100 ... under Miri"; loom stand-in run "under Miri" | Re-run on 1.100.1 in debug and release, Clippy, rustfmt, Miri under Stacked and Tree Borrows; same for the loom-path harness | Runs below |
| same, `testing-and-verification.md` | loom "at most 5 threads" | "5 threads, the main one included" (wording of `rust-lock-free-concurrency/references/verification.md`) | loom 0.7.3 `MAX_THREADS` |
| `low-latency-and-tail.md` | Latency budget added per-stage numbers with no caveat | New paragraph: the stage numbers are budgets; percentiles do not add; end-to-end p99 is at least the largest stage p99, equals the sum when stages are slow together, can exceed the sum when they are slow on different requests (two independent stages: one is past its p99 on almost 2% of requests); accept on the p99 measured end to end. Raised by the coordinator from another reviewer; the inequality and the counter-example were worked through here (two stages each 1 µs on 99%, 100 µs on 1%: the p99 of the sum is 101 µs, not 2 µs) | Probability: P(X+Y > a+b) can reach P(X>a)+P(Y>b) |
| same (two rows) | `perf lock contention` for lock waits | Off-CPU stacks ending in `futex_wait` (`offcputime`, `perf sched`), `perf trace -s`, `perf stat -e context-switches`, a counting wrapper; `perf lock` reports kernel lock types only | perf-lock(1); `rust-lock-free-concurrency/references/locks.md`, "Measuring contention"; FACTS-RUST.md |
| same | Counting allocator "behind a Cargo feature, so the counter never ships in a release build" (a feature can be on in release) | Installed only in the test binary, or behind a feature only tests enable | Cargo features are independent of profiles (Cargo book) |
| `async-and-runtimes.md` | A `MutexGuard` across `.await` is "an error as soon as it is spawned on a multi-thread runtime" | A compile error as soon as the future goes to `tokio::spawn`, which needs `Send` on both flavors | tokio 1.54.1 `spawn` signature; compiled (the `Send` error at `tokio::spawn`) |
| same | tokio-console needs `--cfg tokio_unstable` and console-subscriber | Also tokio's `tracing` feature; console-subscriber 0.5.0 | `rust-async-io-networking/references/tokio-runtime.md`; crates.io |
| same | glommio and monoio listed as current choices | Last releases stated (glommio 0.9.0, March 2024; monoio 0.2.4, August 2024, repository active); `compio` 0.19.2 added as the actively released option | crates.io 2026-12-07; FACTS-RUST.md; `rust-async-io-networking/references/thread-per-core-and-io-uring.md` |
| same | "cannot require the returned future to be `Send`" | Adds: return type notation is still unstable in 1.100 | Unstable Book `return_type_notation` (issue 109417); no entry in RELEASES.md; compiled: the generic `tokio::spawn` is rejected |
| same | State-machine diagram with a box narrower than its label; one line with trailing spaces | Aligned; trailing spaces removed | Editing leftover |
| `compiler-and-codegen.md` | "a `for` loop is still rejected in a `const fn` on Rust 1.100 (E0658)" | E0015: the loop calls `Iterator::next`, which is not `const` | Compiled on 1.100.1: "error[E0015]: cannot use `for` loop on `Range<u32>` in constant functions" |
| same | `lto = false` "is thin LTO inside each crate only" | ThinLTO across one crate's codegen units only, and none with `codegen-units = 1` | Cargo book, profiles, `lto`; `rust-compiler-codegen-build/references/profiles-and-flags.md` |
| same | `rustup component add llvm-tools-preview` | Component `llvm-tools`; the rustc book still uses the older name | `rust-compiler-codegen-build/references/lto-pgo-bolt.md` |
| same | "Resolve the branch once into a function pointer at initialization rather than per call" | The detection result is cached but still loaded and tested per use; for a hot kernel keep a function pointer, and dispatch per buffer, not per element, because the pointer call cannot be inlined | std `is_x86_feature_detected!`; `rust-compiler-codegen-build/references/codegen-control.md`, section 5 |
| same | Assembly claims without the set-up that reproduces them | States that the two `lookup` functions need `#[inline(never)]` to be emitted in a library (1.75 cross-crate inlining), and that `clamp_low` is a `csel` on AArch64 | Compiler Explorer rustc 1.100.0, `-C opt-level=3`, x86-64 and `aarch64-unknown-linux-gnu` |
| same | `static TABLE` in a library fragment (two dead-code warnings) | `pub static TABLE` | Compiled |
| `memory-and-allocation.md` | "a single collection can also use its own allocator" | `Vec` and `Box` only; `String` has no allocator parameter; `VecDeque`, `HashMap`, `BTreeMap` with one, `Rc::new_in`, `Arc::new_in`, `Box::try_new_in`, `Vec::try_with_capacity_in` still unstable | RELEASES.md 1.100.0 (the stabilised list); FACTS-RUST.md; `rust-memory-allocators/references/allocator-traits.md` |
| same | `struct Queue` fragment warned "never constructed" | `pub` struct and fields | Compiled |
| `schedulers-and-os.md` | A spinning `SCHED_FIFO` thread "can keep every other thread off its core" | Starves the core, kernel work included; only RT throttling (to Linux 6.11) or the fair server (from 6.12) remains, by default 50 ms per second for waiting normal tasks | FACTS-RUST.md; `rust-embedded-os-systems/references/kernel-tuning.md`, section 4 |
| same | Pinning failure checked with `debug_assert!` only, so a release build ran unpinned silently | Reported on stderr in every build (start-up, not the hot path); `CoreId { pub id: usize }` added to the checked signatures | `.claude/rules/error-handling.md` ("never lose a failure"); docs.rs core_affinity 0.8.3 |
| same | io_uring crates listed without maintenance state | `io-uring` and `compio` actively released; `tokio-uring`, `glommio`, `monoio` no release since 2024; `kernel.io_uring_disabled` (1: `CAP_SYS_ADMIN` or `io_uring_group`; 2: disabled) | crates.io; FACTS-RUST.md |
| `hpc-and-parallelism.md` | "as of November 2026" | Re-checked on 2026-12-07 (cudarc 0.19.10 2026-09-24, wgpu 31.0.1 2026-12-05, candle-core 0.11.1 2026-10-31, burn 0.22.1 2026-10-20; cust 0.3.2 2022) | crates.io API |
| `unsafe-and-ffi.md` | Misalignment detected by "Miri, UBSan" | Miri; a debug build panics on a misaligned `*ptr` (Rust 1.70 or later), but a misaligned `ptr::read` went unreported in a debug build of 1.100.1; no UBSan for Rust | RELEASES.md 1.70.0 (alignment checks as debug assertions); both cases run on the Playground; FACTS-RUST.md (`-Zsanitizer=undefined` does not exist) |
| `ownership-and-lifetimes.md` | "`Vec` elements front to back" | Arrays and tuples first to last (Reference); `Vec` does not guarantee its drop order | Rust Reference, "Destructors"; std `Vec`, "Guarantees": "does not guarantee the order in which elements are dropped" |
| `distributed-systems.md` | bincode "its docs (3.0.0) say it is now unmaintained" | 3.0.0 is a `compile_error!`; RUSTSEC-2025-0141 | FACTS-RUST.md; `rust-data-messaging/references/binary-formats-and-evolution.md` |
| same | prost row silent on unknown fields | prost drops unknown fields, so a relay loses newer fields | Same data-messaging reference (prost README) |
| `kubernetes-and-deployment.md` | `metrics-exporter-prometheus` 0.18; kube 5.2.0 | 0.19 (0.19.0, 2026-11-30); the kube types are still in the 5.3.0 item list | crates.io; docs.rs kube 5.3.0 `all.html` |
| `performance-tuning.md` | heaptrack and Valgrind listed with no limit | They see only allocations through the C `malloc`, not a statically linked jemalloc or mimalloc | `rust-debugging-profiling-observability/references/ub-detection.md`; FACTS-RUST.md |
| `code-style-and-doctrine.md` | `fn render` in a library fragment (dead-code warning) | `pub fn render` | Compiled |
| All files with blocks | Several blocks were not rustfmt output | Replaced by rustfmt's output (stable, edition 2024): `compiler-and-codegen.md` (2 blocks), `memory-and-allocation.md` (3), `low-latency-and-tail.md` (1), `concurrency-and-memory-model.md` (2), `performance-tuning.md` (1, the criterion file) | `.claude/rules/coding-style.md` (rustfmt decides layout) |

### Re-verified and found correct (in bulk)

- Release notes: `cold_path` 1.95; `select_unpredictable` 1.88; `update`/`try_update` 1.95;
  `algebraic_*` 1.98; `-Cprofile-sample-use` 1.100.0; custom allocators 1.100.0; `as_chunks` 1.88;
  safe `#[target_feature]` 1.86; safe intrinsics 1.87; precise capturing 1.82; cross-crate inlining
  of small functions 1.75; lld default on x86-64 Linux 1.90; mutable `noalias` 1.54; Windows futex
  locks 1.78. `likely`/`unlikely` and the `prefetch_*` hints are
  still experimental (std `hint` page); `std::simd` is still `portable_simd`; `AtomicU128` does not
  resolve on stable x86-64 (E0432).
- std documentation: `cold_path` and `select_unpredictable` both say the hint can lower
  performance and advise benchmarking; `Vec::new` does not allocate; the growth strategy is not
  guaranteed; tokio's `worker_threads` default is `available_parallelism`; `broadcast::channel`
  rounds the capacity up to a power of two.
- The Rust Performance Book: LTO "can improve runtime speed by 10-20% or more", PGO "by 10% or more".
- Miri README: the final aliasing model is likely stricter than Tree Borrows; no networking; most
  FFI unavailable; it cannot ensure soundness; leaks are reported.
- rayon 1.12.0 `num_threads`: default from `RAYON_NUM_THREADS` or the logical CPU count, and it
  points to `available_parallelism`. cargo-fuzz `init --fuzzing-workspace` defaults to false.
  IETF `draft-ietf-httpapi-idempotency-key-header-09` (2026-11-21) is still a draft.
- `let _ = mutex.lock();` is rejected by `let_underscore_lock` (deny by default) on 1.100.1.
- Clippy 1.100.0 groups of every lint named (from the lint list): `unnecessary_to_owned`,
  `box_collection`, `useless_vec`, `vec_init_then_push`, `slow_vector_initialization` perf;
  `format_push_string`, `inefficient_to_string`, `format_collect` pedantic; `redundant_clone`,
  `needless_collect` nursery; `await_holding_lock` suspicious; `undocumented_unsafe_blocks`
  restriction.
- Assembly (Compiler Explorer, rustc 1.100.0, x86-64, `-C opt-level=3`): `lookup_unchecked` is one
  load; `lookup_checked` compares and calls `panic_bounds_check`; `clamp_low` is `cmp` + `cmova`;
  `add_indexed` keeps three bounds checks in its scalar tail loop after a vectorised prefix;
  `add_asserted` has three compares and one `panic` before the loop; `add_resliced` three checks and
  three `slice_index_fail` paths before the loop; `add_zipped` has no panic path.
- Crate versions named in the text, all current on crates.io today: crossbeam-utils 0.8.23,
  crossbeam-queue 0.3.14, rtrb 0.4.1, loom 0.7.3, parking_lot 0.13.0, tokio 1.54.1, console-subscriber
  0.5.0, cargo-pgo 0.3.0, hdrhistogram 7.6.0, criterion 0.8.2, divan 0.1.21, dhat 0.3.3, mimalloc
  0.1.52, rayon 1.12.0, core_affinity 0.8.3, num_cpus 1.17.0, rustix 1.1.6, proptest 1.12.0,
  libfuzzer-sys 0.4.13, cargo-fuzz 0.13.2, tonic 0.14.9, tower 0.5.3, tower-http 0.7.1, prost 0.14.6,
  rkyv 0.8.x, openraft 0.10.2, raft 0.7.0 (2023), k8s-openapi 0.29.0, thiserror 2.0.21, secrecy
  0.10.3.

### Run

| What | Where | Result |
|---|---|---|
| SPSC queue with a two-thread driver (200 `String`s through a queue of 8, three left for `Drop`; a capacity-1 queue) | Playground 1.100.1 debug and release; Clippy; Miri stacked and tree | All pass, no leak |
| loom-path blocks with a stand-in `loom` module (loom 0.7.3 signatures) and the model test run 50 times with real threads | Same | All pass; the only warnings are the stand-in's unused items outside `cfg(test)` |
| Hint example with a driver; target-feature dispatch with a driver | Same | All pass |
| Hidden-allocation counter | Debug, release, Miri both models | Output unchanged: 1, 0, 9, 1, 1, 1, 0, 1, 1, 1, 0, 0 |
| `low-latency-and-tail.md` histogram program; counting allocator with a driver | Debug, release, Clippy, rustfmt; Miri both models for the allocator | All pass (`realloc` routed through `alloc`: 6 calls for 100 pushes of `u64`) |
| `RingBuf` with a driver (pushes past capacity, moved to another thread) | Debug, release, Clippy, Miri both models | All pass |
| Naive and optimised `render` with the counting allocator | Debug, release | 4 allocations and 0, as the text says |
| `Env` trait against stand-ins (`rand` 0.10.4 `Rng`, std `Instant`/`Duration`) | Playground | Compiles, Clippy clean |
| Pinning example against a `core_affinity` stand-in | Debug, release, Clippy, rustfmt | Pass; the failure message prints |
| Every other complete block in the sixteen references | Playground build, Clippy, rustfmt | Pass |

Not compiled, as before and stated next to each block: the dhat, mimalloc, criterion, proptest,
libfuzzer, tonic, kube and rayon fragments (crates not on the Playground, or fragments), the
`#[instrument]` fragment and the one-line comment-doctrine snippets. The loom model was not run
under loom (loom is not on the Playground).

### Not settled here

- The Intel manual and Agner Fog figures were not re-read today (round 3 read them); the text
  gives the edition of each.
- Whether `ptr::read`'s alignment precondition is checked in a user's debug build depends on how
  the standard library was built; the text states only what 1.100.1 on the Playground did.

### Outside this skill

- No contradiction found with the newer skills. `rust-compiler-codegen-build/SKILL.md` says
  `select_unpredictable` gave a branch on AArch64 for its `lower_bound`; for this file's `clamp_low`
  AArch64 got a `csel`. Both agree that the hint is not a guarantee.

`bash eng/check-kit.sh`: one problem, outside these files (`skills/rust-design-patterns-std: no
SKILL.md`, a skill another task is writing).

### Addendum (2026-12-07, coordinator)

`concurrency-and-memory-model.md`: "no 128-bit atomic" now reads "no stable 128-bit atomic"; `AtomicU128`
exists behind the unstable `integer_atomics` feature (compiled by the `rust-lock-free-concurrency`
final revision: E0658 on AArch64, not found on x86-64, on 1.100.1). The part-1 log's tikv-jemallocator
0.7.0 is superseded: 0.8.0 was released on 2026-12-06 (crates.io), as `rust-memory-allocators` now states.
