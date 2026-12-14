---
description: "Refactors Rust code without changing its behaviour: pins the current behaviour with characterisation tests first (and runs unsafe code under Miri before touching it), changes the code in small steps that each build with warnings denied and pass the tests, keeps the public API and its semver promises unchanged unless asked (signatures, trait impls, auto traits, error variants, features), stays within the repo's edition and rust-version, checks performance before and after where the code is hot, and reports what was left alone and any bug it preserved. Use when asked to refactor, clean up, restructure, extract, split or modernise Rust code."
argument-hint: "<what to refactor and why>"
---

Refactor request: $ARGUMENTS

Change the structure, not the behaviour. Git: none; to undo a step, edit the files back.

## 1. Scope

- Restate the goal and the exact code in scope. A request that mixes a refactor with a feature or
  a bug fix is two tasks: propose splitting it.
- Find the edition and `rust-version`. "Modernise" means the idioms they allow
  (`.claude/skills/rust-idioms/SKILL.md` gives the version of each), never a raised edition or
  `rust-version` (`.claude/brainiac/rust.md`, foundation 5). An edition migration is a task of
  its own, agreed with the user. Which patterns fit and which are anti-patterns:
  `.claude/skills/rust-design-patterns-std/references/api-and-anti-patterns.md`.
- Size it: callers (Grep for the items), the `pub` items involved, and who depends on the crate:
  a published library or a crate other workspace members use has a semver contract
  (`.claude/skills/advanced-rust-engineering/references/architecture-and-workspaces.md`,
  "Semver discipline").
- Is the code on a declared hot path (`.claude/rules/rust/hot-path.md`)? Then performance is part of
  "behaviour" for this task.

## 2. Characterise

- Find the tests that reach the code (Grep the crate's `#[cfg(test)]` modules, `tests/` and doc
  examples for its items) and run them: `cargo test -p <crate> <filter>`, checking that the
  summary shows the tests ran (a filter that matches nothing exits 0).
- Where coverage is missing, first add characterisation tests that pin what the code does today,
  odd cases included: outputs for the edge inputs, every `Err` variant, panics with their
  message (`#[should_panic(expected = "...")]`), ordering, what is dropped when. They pass on the
  unchanged code. Pin behaviour, not structure: through the public interface
  (`.claude/skills/rust-idioms/references/testing.md`; snapshot tests where the repo already uses
  a snapshot crate).
- Code with `unsafe`: run its tests under Miri, Stacked and Tree Borrows, before changing
  anything (`.claude/commands/rust-validate.md` step 6). Undefined behaviour found now is not
  behaviour to preserve: report it and ask how to proceed.
- Others depend on the crate and the user has cargo-semver-checks: copy the unchanged source now
  (the crate, or the workspace when the crate inherits settings from it, without `target/`) into
  a directory under `target/`, to pass later as `--baseline-root` (no git needed). Its default
  baseline, the crate's latest release on crates.io, would also report every change made since
  that release, not only this refactor's.
- Hot path: take the baseline now, with the repo's benchmark on the shipping profile, and keep
  that build in its own target directory for the comparison (`.claude/commands/rust-optimize.md`
  steps 2 and 3 describe the method).

## 3. Plan

List the steps, each small and checkable: rename, extract a function, a type or a module, split a
module, introduce a newtype, replace `Rc<RefCell<_>>` with one owner, turn a `Box<dyn Trait>`
over a closed set into an enum, remove dead code that nothing reaches (confirm that no caller, no
re-export, no `cfg` or feature-gated code, no macro and no test uses it; in a library, rustc's
`dead_code` lint treats exported items as used, so its silence proves nothing about them). Show
the plan and wait for
agreement when it is large or touches public items.

## 4. Change in small steps

After each step: build with warnings denied and run Clippy (`.claude/commands/rust-validate.md`
step 2), run the characterisation and existing tests, run Miri when the step touched `unsafe` code
or what its invariants rely on, and loom when it touched a lock-free protocol. Keep, unless the
request says otherwise:

- **the public API**: names and paths of `pub` items, signatures, generic bounds, trait impls and
  derives, `#[non_exhaustive]`, Cargo features, and the auto traits: a type that stops being
  `Send`, `Sync` or `Unpin` breaks callers. The Cargo SemVer chapter lists the rest; with the user's
  cargo-semver-checks, `cargo semver-checks --baseline-root <copy>` checks many of them
  mechanically (`.claude/skills/rust-code-review/references/lints-and-tools.md` says what it
  misses);
- **the errors and panics**: error types and variants, what is returned for which input, which
  inputs panic and with what message;
- **observable drop order**: guards, `Drop` impls with side effects, when a lock is released;
- **layout that crosses a boundary**: `repr(C)` types, field order of FFI structs, serialised
  formats (`.claude/skills/rust-data-messaging/references/binary-formats-and-evolution.md`).

On a hot path, watch for refactors that change cost: a generic replaced by `dyn` or a boxed
closure, a borrow replaced by a `clone` or an `Arc`, an iterator chain that now collects into a
`Vec`, a non-generic function moved to another crate (across crates it is a real call unless
it is small, marked `#[inline]`, or the build uses LTO: "What the compiler and the build cost on
a hot path" in `.claude/skills/rust-compiler-codegen-build/SKILL.md`), a value moved across an
`.await` that grows the future. Measure against the
baseline after the steps that could matter; a regression beyond the noise is undone or reported
with its numbers.

Format only what rustfmt changes in the files you edit; do not rename or reformat outside the
scope (`.claude/rules/rust/coding-style.md`).

## 5. Verify

Read `.claude/commands/rust-validate.md` and follow it. Compare behaviour before and after for the
pinned cases, the API with cargo-semver-checks where it ran, and the benchmark for a hot path.

## 6. Report

- What changed, step by step.
- What was deliberately left alone, and why.
- Behaviour that looked like a bug but was preserved: list it as a follow-up; do not fix it
  silently.
- Public API: "unchanged" (and how that was checked), or exactly what changed with the user's
  agreement.
- Performance: before and after numbers on the hot path, or "not on a hot path" or "not
  measured".
- What was run and what was not.

Say what to commit (run no git command) and append one line to `.claude/progress.log`.
