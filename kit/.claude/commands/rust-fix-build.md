---
description: "Builds the Rust workspace, collects every compile error, build-script and link failure and every warning (and with --clippy every Clippy warning), groups them by root cause, and shows a table with the likely cause, the proposed fix and its risk BEFORE changing anything. Fixes only after you choose (all, safe only, or stop), one root cause per round with a rebuild after each, never by silencing a lint, adding unsafe, running cargo update, or changing the edition, rust-version, toolchain or lint levels without your agreement; then runs the tests and reports FIXED or UNABLE_TO_FIX per item. Use when the build is broken or full of warnings."
argument-hint: "[-p <crate>] [--clippy] [--errors-only | --warnings-only] [--yes]"
---

Arguments: $ARGUMENTS

Bring the build to 0 errors and 0 warnings. Steps 1 and 2 change nothing; fixes start only after
the user's answer in step 3. Git: none (`.claude/brainiac/BRAINIAC.md`); to undo a round, edit the
files back.

## 1. Build and collect

- **The build command:** the repo's own (its docs, `justfile`, `Makefile`, `xtask`, CI), else
  `cargo build --workspace --all-targets` with the feature set the CI uses; `-p <crate>` builds
  one package. `--clippy` adds `cargo clippy --workspace --all-targets` with the same options.
- **Keep going past the first failure**, so one broken crate does not hide the rest:
  `--keep-going` (Cargo builds every crate it can; dependents of a failed crate cannot build).
  Collect at the default warning level, without `CARGO_BUILD_WARNINGS=deny`, so warnings are
  listed rather than stopping the build.
- **Keep the output** in a file under `target/` (`... 2>&1 | tee target/fix-build-0.log`) and
  search it instead of reading a truncated console. `--message-format=short` gives one line per
  diagnostic for the inventory; read the full diagnostic, with its `note:` and `help:` lines, for
  the first item of each group. `rustc --explain E0XXX` prints the error code's documentation.
- **Collect** every diagnostic: kind (error, warning, build-script failure, link failure), crate
  and target, file and line, the error code (`E0599`) or lint name (`unused_imports`,
  `clippy::needless_range_loop`), the message. A lint that the repo's `[lints]` or
  `CARGO_BUILD_WARNINGS` turned into an error still names its lint: classify it as a lint.
  Deduplicate: a diagnostic in a generic function or a macro can repeat per use.
- **Group by root cause.** The first error in a crate is usually the cause and later ones its
  echoes. Where the causes are, by kind:
  - borrow-checker errors (`E0382`, `E0499`, `E0502`, `E0505`, `E0597`, `E0716` and others):
    the table of errors and fixes in `.claude/skills/rust-idioms/references/ownership.md`;
  - trait-bound errors: follow the `required by` notes back to the line in this repo; a future
    that is not `Send` is reported without a code, with the value held across the `.await`
    named in a note (`.claude/skills/rust-async-io-networking/references/async-internals.md`,
    section 6);
  - unresolved imports and missing items: a renamed item, a `cfg` or a dependency feature that
    is off (`cargo tree -e features -i <crate>`);
  - a build script that failed (`failed to run custom build command`): its stderr is in the
    output; a native library that is missing or not linked: `cargo:rustc-link-lib` and
    `cargo:rustc-link-search` from the build script
    (`.claude/skills/rust-compiler-codegen-build/references/build-system.md`, sections 3 and 4);
  - a package that needs a newer compiler than the toolchain (`rust-version`), or dependency
    resolution that fails: report it; it is a toolchain or dependency decision.
- When the build has no errors (warnings only), run the tests once now
  (`cargo test --workspace`, or the repo's runner plus `cargo test --doc`; an empty run is a
  failure, as `.claude/commands/rust-validate.md` step 3 says), so failures that were already
  there are not blamed on the fixes.
- `--errors-only` or `--warnings-only` keeps one kind.

## 2. Show the list before touching anything

| # | Kind | Code or lint | Count | Files | Likely cause | Proposed fix | Risk |
|---|---|---|---|---|---|---|---|
| 1 | error | `E0599` | 23 | 6 | `Order::price` renamed to `Order::limit_price` | update the callers | safe |
| 2 | warning | `unused_imports` | 9 | 4 | imports left after a move | remove them | safe |
| 3 | error | (no code) future cannot be sent between threads | 1 | 1 | an `Rc` held across `.await` in a spawned task | drop it before the `.await`, or share an `Arc` | review |
| 4 | warning | `clippy::cast_possible_truncation` | 3 | 1 | `len as u16` on a length from the wire | `u16::try_from(len)` with the error handled | review |
| 5 | warning | `deprecated` | 2 | 2 | a dependency deprecated an API | its documented replacement, or a dependency decision | risky |

Risk:

- **safe:** cannot change what the program does at run time and touches only the lines named: a
  missing `use`, an unused import removed, a renamed item's callers updated, a `mut` the compiler
  asks for, a typo in a name.
- **review:** compiles to different behaviour in some case: a cast replaced by `try_from` (the
  out-of-range case now fails), an ownership restructuring (a clone, a borrow instead of a move:
  when the value drops changes), a `Result` now handled, a new `match` arm for an added variant,
  a deprecated API replaced, an unused variable whose initializer has side effects.
- **risky:** reaches beyond the lines named: a public API change (semver), anything in
  `Cargo.toml` (a dependency added, upgraded or given a feature), `Cargo.lock`, the edition,
  `rust-version`, the toolchain, `[profile.*]`, `[lints]`, new `unsafe`, or anything that needs a
  design decision.

List separately, as report-only: diagnostics in generated code (anything a build script writes
under `OUT_DIR`, prost or bindgen output) and in vendored or registry crates. They are fixed at
their source (the schema, the generator, the dependency version), not here.

## 3. One question

Ask one question: "How should I proceed with these <n> items?", with three answers:

1. "Fix only the safe ones": the items marked safe; the rest stay in the report.
2. "Fix all": every item. Before a fix that changes public behaviour or the public API, say what
   changes.
3. "Stop": keep the list; nothing changes.

`--yes` takes answer 1 without asking. It never approves a suppression or a risky item.

## 4. Fix, one root cause per round

- Errors before warnings; within each, the root cause that clears the most items first.
- One root cause per round, with the smallest edit that removes it, in the repo's edition and
  style. Rebuild with the same command and compare: fewer items, continue; the same items, try a
  different fix; more items, undo the round by editing back and try differently. At most three
  rounds per root cause; then mark it UNABLE_TO_FIX with what was tried.
- Fix by hand. Not `cargo fix` or `cargo clippy --fix`: they apply every machine-applicable
  suggestion in the selected packages at once, and they check the version-control state.
- **Never silence a diagnostic** (`#[allow]`, `#![allow(warnings)]`, `-A` flags, a lowered level
  in `[lints]`, `CARGO_BUILD_WARNINGS=allow`, a `_` prefix on a binding that should be used,
  `let _ =` to drop a `Result`) unless the user agrees for that diagnostic; then scope it to the
  item with `#[expect(lint, reason = "...")]` (`.claude/rules/rust/coding-style.md`).
- **Never** answer a borrow error with `unsafe`, or with a `clone`, `'static` or `Rc<RefCell<_>>`
  added only to make it go away (`.claude/rules/rust/coding-style.md`); a clone that is the right
  design is a review item with its reason written down.
- **Never** raise the edition, `rust-version` or the toolchain, add `#![feature]`, run
  `cargo update` or `cargo generate-lockfile`, edit `Cargo.lock` by hand, or edit generated or
  vendored code to make the build pass (`.claude/brainiac/rust.md`, foundation 5).
- **Large batches** (dozens of root causes across many crates): give the production-code items
  to the `rust-build-fixer` agent and the test-code items to the `rust-test-engineer` agent.
  Give each: its items, the build command, the rules of this step, the three-round limit, and
  "no git".

## 5. Verify

- Build once more with the repo's real gate and without `--keep-going`: warnings denied
  (`CARGO_BUILD_WARNINGS=deny`, Cargo 1.97 or later), `--locked`, and Clippy where the gate
  includes it (`.claude/commands/rust-validate.md` step 2).
- Run the tests, with an empty run counted as a failure. A test that fails after a fix means the
  fix changed behaviour: undo or correct it. Tests that failed before are reported, not fixed
  here.
- A fix that touched `unsafe` code, FFI or shared state between threads: the Miri and sanitizer
  steps of `.claude/commands/rust-validate.md` (steps 6 and 7) that cover it.
- When files changed, append one line to `.claude/progress.log`.

## 6. Report

```markdown
## Fix build: <workspace or crate> (<n> errors, <n> warnings at the start)

| # | Kind | Code or lint | Count | Fix | Status |
|---|---|---|---|---|---|
| 1 | error | `E0599` | 23 | callers updated to `limit_price` in 6 files | FIXED |
| 4 | warning | `clippy::cast_possible_truncation` | 3 | not chosen | SKIPPED |
| 5 | warning | `deprecated` | 2 | needs a dependency decision | UNABLE_TO_FIX |

Build: <n> errors, <n> warnings · Tests: <passed> passed, <failed> failed (<n> failing before the fixes)
Behaviour changes: <each with file:line, or none>
Suppressions added with the user's agreement: <lint, scope, file:line, or none>
Left for the user: <each UNABLE_TO_FIX item, what was tried, the decision it needs>
```

End with the files changed and what to commit; run no git command.
