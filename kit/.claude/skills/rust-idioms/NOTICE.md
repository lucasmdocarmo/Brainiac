# Notice: `rust-idioms`

## Where the topics came from

This skill covers the topics of five Rust guide files that the maintainer supplied: `async.md`,
`error-handling.md`, `ownership.md`, `testing.md` and `traits.md` (about 1,950 lines, mostly code).
The files named no author and no licence. They resemble the reference files of a published community
skill for Rust, but their origin was not established.

Because of that, the supplied files were used only as a list of topics. **None of their text and none
of their code is reproduced here.** Each of the five files under `references/` was written from
scratch, in new wording and with new examples, and keeps only the file name and the subject matter of
the guide it replaces. `SKILL.md` is new.

If the original author or licence becomes known, add it here and to `THIRD-PARTY-NOTICES.md` at the
root of the kit's repository.

## What was added

Beyond the topics of the supplied guides, the skill adds:

- **Ownership:** `Copy` versus `Clone`, the borrowing and elision rules, the two meanings of `'static`,
  slices, `Weak`, `OnceCell`/`OnceLock`/`LazyCell`/`LazyLock`, `RwLock`, scoped threads, alternatives to
  self-referential structs, edition 2024 scope changes, and a table of borrow-checker errors by error
  code with the usual fix for each.
- **Traits:** `impl Trait`, dyn compatibility (the current name of object safety), coherence and the
  orphan rule, newtypes, `AsRef`/`Borrow`/`Deref`, iterators, `Default`, `Display` and `Debug`, the
  consistency rules of `Eq`/`Hash`/`Ord`, `async fn` in traits and its `Send` limitation, const
  generics, trait upcasting.
- **Error handling:** error sources and chains, library versus application guidance, boxed errors, the
  `unwrap` policy of foundation 2, checked arithmetic and indexing, `#[must_use]`, `main` and
  `ExitCode`, panics across threads and FFI.
- **Async:** the `Send + 'static` bounds, `JoinSet`, cancellation safety, the choice between the
  standard and the Tokio mutex, structured shutdown with `CancellationToken` and `TaskTracker`, a
  paragraph on `Pin`, async closures.
- **Testing:** the `cargo test` command line, doc-test attributes, fixtures and test doubles without a
  framework, paused-clock async tests, Miri and sanitizers, coverage, nextest, and the cases where doc
  tests are silently skipped.
- **Version tags:** each idiom stabilised after Rust 1.56 names its release.

## How it was verified

Every statement was checked against a primary source (the Rust release notes, the Reference, the
standard library, Cargo, rustc and rustdoc documentation, the edition guide, and the documentation of
each crate on docs.rs), and every Rust example was compiled, run and linted on the Rust Playground
with stable Rust 1.100.0, edition 2024. The three examples that could not be compiled there say so in
their first line. The errors found in the supplied guides, and the full results, are recorded in
`docs/reviews/rust/rust-idioms.md` in the kit's repository.
