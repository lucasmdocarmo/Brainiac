---
description: "Runs the BRAINIAC quality gate on a Rust repo: the rustfmt check, a locked build and Clippy with warnings denied, the tests (unit, integration and doc tests, with an empty run counted as a failure), the doc build, the dependency audit where the tools are set up, Miri under Stacked and Tree Borrows for crates with unsafe code, and with --sanitize the nightly AddressSanitizer and ThreadSanitizer runs. Uses the repo's own commands first (justfile, Makefile, xtask, CI), then those in BRAINIAC.md. Fixes what fails within the task's scope, stops after three failed attempts on one problem, never silences a lint or loosens a test, and reports a table. Use after code changes, before a PR, or when asked to validate, build, lint or run the tests."
argument-hint: "[--sanitize] [--miri] [-p <crate>] [changed files...]"
---

Arguments: $ARGUMENTS

Run the gate, fix what fails inside this task's scope, and report every step with what was run
and what was not. Git: none (`.claude/brainiac/BRAINIAC.md`); the files this task changed are known
from the conversation, or the user lists them.

## 0. Find how this repo builds

The repo's own commands win (`.claude/brainiac/rust.md`, "Commands"). Look, in this order:

1. `AGENTS.md`, `CLAUDE.md` and the README for build, test, format and lint commands.
2. A `justfile`, `Makefile`, an `xtask` crate (with its alias in `.cargo/config.toml`) or a
   `scripts/` folder, and the CI configuration, which shows the gate the team actually runs:
   its feature sets, its toolchain, its test runner (cargo-nextest when `.config/nextest.toml`
   exists or CI calls it).
3. Otherwise the BRAINIAC.md commands below.

Read, and leave as they are: `rust-toolchain.toml`, `rust-version`, the edition, `[lints]`,
`clippy.toml`, `rustfmt.toml`, `[profile.*]`. Changing any of them is the user's decision
(foundation 5). `cargo --version` decides how warnings are denied (step 2). `--all-features`
fails in a repo whose features cannot be combined or need system libraries: use the feature
sets the CI uses and say so. `-p <crate>` narrows every step to one package.

**Toolchains are installed by the user.** Since rustup 1.28.1, a command whose toolchain is
missing (a `cargo +nightly ...`, or the one `rust-toolchain.toml` names) installs it
automatically unless `RUSTUP_AUTO_INSTALL=0` is set. Check `rustup toolchain list` first; when
the toolchain a step needs is not listed, ask, or report the step as not run. Run the nightly
steps (6 and 7) with `RUSTUP_AUTO_INSTALL=0`.

The kit's hooks already format the files you edit and summarise `cargo test` runs; this command
does not repeat them.

## 1. Formatting

```bash
cargo fmt --all -- --check
```

- Differences only in files this task changed: `cargo fmt --all`, which then changes exactly
  those files.
- Differences in files this task did not touch: they were unformatted before; report them, do
  not format them.
- A file this task changed that was not formatted before the task (the format hook leaves such
  files alone): stable rustfmt formats whole files (`--file-lines` is unstable), so formatting it
  would bury the change in layout. Report it and ask whether to format it as a separate change.

## 2. Build and lint with warnings denied

```bash
CARGO_BUILD_WARNINGS=deny cargo build --workspace --all-targets --locked
CARGO_BUILD_WARNINGS=deny cargo clippy --workspace --all-targets --all-features
```

- `CARGO_BUILD_WARNINGS` needs Cargo 1.97 or later; it turns lint warnings of the workspace's
  own packages into errors without invalidating the build cache. With an older Cargo, read the
  build output for warnings, and run Clippy as `cargo clippy ... -- -D warnings`. PowerShell:
  `$env:CARGO_BUILD_WARNINGS = 'deny'` first. With `deny`, Cargo stops at the first crate with
  warnings; `--keep-going` shows them all.
- **0 errors, and 0 warnings in the crates this task changed.** Warnings elsewhere are reported,
  not fixed.
- **`--locked` fails** when `Cargo.lock` is missing or would change. If this task added or
  changed a dependency with the user's agreement, that change is expected: build once without
  `--locked` (the resolver gives the highest priority to the versions already in `Cargo.lock`
  and adds what the new requirement needs), read the `Cargo.lock` change, then the locked build
  passes. Otherwise report it; never run `cargo update` or `cargo generate-lockfile` to make it
  pass.
- Fix Clippy warnings by hand. Not `cargo clippy --fix` or `cargo fix`: they apply every
  machine-applicable suggestion in the selected packages at once, outside this task's lines.
- Many errors at once: follow `.claude/commands/rust-fix-build.md` steps 1 to 4 for them.

## 3. Tests

```bash
cargo test --workspace --all-features                    # unit, integration and doc tests
```

With cargo-nextest (when the repo uses it):

```bash
cargo nextest run --workspace --all-features
cargo test --workspace --all-features --doc              # nextest does not run doc tests
```

- **An empty run is a failure.** `cargo test` exits 0 when it finds no test: every test binary
  then prints `running 0 tests`, and the kit's test-summary hook says when no test ran in any
  binary. Treat that as a failed step, and so a filter that matches nothing. cargo-nextest fails
  an empty run by default since 0.9.85 (exit code 4); never pass `--no-tests=pass` or `warn`.
- `--all-targets` leaves doc tests out (`.claude/rules/rust/testing.md`). Only library targets have
  doc tests: `cargo test --doc` stops with "no library targets found" when none of the selected
  packages has one, and the step is then reported as not applicable.
- On a failure, read the first failing test's output and fix the cause in the product code. A
  test written in this task that is wrong: fix it. An existing test that looks wrong: say why and
  change it only after the user agrees. Never delete, `#[ignore]`, skip or loosen a test to get
  green.
- A test that fails in code this task did not touch is reported as such, not fixed here.

## 4. Documentation

```bash
cargo doc --workspace --no-deps
```

Fix warnings (broken intra-doc links, unclosed code blocks) in the crates this task changed;
report the rest. Doc examples are tests and ran in step 3.

## 5. Dependencies

When this task changed a `Cargo.toml` or `Cargo.lock`:

```bash
cargo deny check          # where the repo has a deny.toml and the tool is installed
cargo audit               # where the tool is installed and Cargo.lock exists
```

`cargo audit` creates a lock file with `cargo update` when there is none: run it only with
`Cargo.lock` present. A tool that is not installed is reported as "not run"; installing it is the
user's decision (`.claude/skills/rust-unsafe-ffi-security/references/supply-chain-and-verification.md`).

## 6. Miri, and loom where the repo has models

Run with `--miri`, and also when this task changed a crate that contains `unsafe`
(`.claude/rules/rust/testing.md`):

```bash
cargo +nightly miri test -p <crate>
MIRIFLAGS="-Zmiri-tree-borrows" cargo +nightly miri test -p <crate>
```

- Stacked Borrows is Miri's default model and Tree Borrows the alternative; code should pass
  both (`.claude/skills/rust-unsafe-ffi-security/SKILL.md`, "Aliasing and pointers"). For
  concurrent code add `MIRIFLAGS="-Zmiri-many-seeds=0..32"`
  (`.claude/skills/rust-debugging-profiling-observability/references/ub-detection.md`).
- Miri needs a nightly toolchain with its component: `rustup toolchain list`, and only when a
  nightly is listed, `rustup component list --installed --toolchain nightly`. If either is
  missing, report the step as not run; installing a toolchain or component is the user's
  decision (step 0).
- Tests Miri cannot run (foreign functions, most system calls) are listed with the reason, and
  the sanitizer run of step 7 covers them. A clean run covers only the paths the tests execute.
- A crate with `cfg(loom)` models: `RUSTFLAGS="--cfg loom" cargo test --release --lib -p <crate>`
  (`.claude/skills/rust-lock-free-concurrency/references/verification.md`).

## 7. Sanitizers

Run with `--sanitize`, and also when this task's changes touch `unsafe` memory handling or FFI
(AddressSanitizer) or shared state between threads in `unsafe` code (ThreadSanitizer). Nightly
only, on a target the Unstable Book lists for that sanitizer (the commands below use x86-64
Linux), with the `rust-src` component for `-Zbuild-std`; when the toolchain or the component is
missing, the step is reported as not run (step 0). A separate target directory keeps the normal
build cache:

```bash
RUSTFLAGS=-Zsanitizer=address RUSTDOCFLAGS=-Zsanitizer=address \
  cargo +nightly test -Zbuild-std --target x86_64-unknown-linux-gnu --target-dir target/asan
RUSTFLAGS=-Zsanitizer=thread RUSTDOCFLAGS=-Zsanitizer=thread \
  cargo +nightly test -Zbuild-std --target x86_64-unknown-linux-gnu --target-dir target/tsan
```

- The commands are those of `.claude/skills/rust-debugging-profiling-observability/references/ub-detection.md`,
  section 3: `--target` keeps the flags away from build scripts and procedural macros, and
  `-Zbuild-std` instruments the standard library too. AddressSanitizer and ThreadSanitizer never
  share a build. Rust has no UndefinedBehaviorSanitizer; Miri covers that ground.
- ThreadSanitizer does not understand `std::sync::atomic::fence`: a report in fence-based code is
  checked with loom and Miri, not silenced. C and C++ dependencies need the matching Clang
  `-fsanitize` option, or their synchronisation is invisible.
- A sanitizer report fails the gate. Fix it when it is in this task's code (the method is in
  `.claude/commands/rust-debug.md`); otherwise report it with the full report text.

## 8. Fixing

Fix what fails within the task's scope, then run that step again. After three failed attempts on
the same problem, stop and report what you tried. Never silence a warning, a lint, a test or a
report without the user's agreement: no `#[allow]`, no `-A`, no lowered `[lints]` level, no
`CARGO_BUILD_WARNINGS=allow`, no `#[ignore]` or `#[cfg_attr(miri, ignore)]`, no sanitizer
suppression. When the user agrees, scope it to the item with `#[expect(lint, reason = "...")]`
(Rust 1.81 or later), which warns once the lint stops firing (`.claude/rules/rust/coding-style.md`).

## 9. Report

| Step | Command | Result | What changed |
|---|---|---|---|
| Format | | | |
| Build | | 0 errors, 0 warnings in changed crates | |
| Clippy | | | |
| Tests | | passed / failed / ignored, doc tests included | |
| Docs | | | |
| Dependencies | | | |
| Miri (Stacked, Tree) | | | |
| ASan, TSan | | | |

Under the table: what was not run and why (no nightly, tool not installed, not Linux), failures
that were already there, and anything left for the user. When files changed, list them, say what
to commit (run no git command), and append one line to `.claude/progress.log`.
