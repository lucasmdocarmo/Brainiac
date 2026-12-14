---
description: "Implements a Rust feature the way the repo already works: reads its conventions (edition, rust-version, workspace layout, error types and crates, async runtime, lint configuration, test layout and runner, unsafe policy), plans the change and shows the plan when it adds or changes public API, adds a dependency or a Cargo feature, adds unsafe, threads or tasks, or touches a hot path, writes the tests first where practical, implements within the repo's edition and rust-version, then runs the rust-validate gate, a security pass on code that handles external input, and a measurement on a hot path. Reports what was run and what was not. Use when asked to add a feature, an API, a type, a module or a crate to a Rust code base."
argument-hint: "<what the feature should do>"
---

Feature request: $ARGUMENTS

Build the feature end to end in the repo's own style. Git: none (`.claude/brainiac/BRAINIAC.md`);
the user decides what to commit.

## 1. Understand

- Read `.claude/brainiac/BRAINIAC.md`, the repo's `AGENTS.md` and `CLAUDE.md` (with their "Code
  Review Rules"), and the code around where the feature belongs. Start from the closest existing
  feature and copy its shape.
- Find, before writing anything:
  - the **edition** and **`rust-version`** of each affected crate, and `rust-toolchain.toml`; no
    feature from a newer release, and never raise either (foundation 5). The version each idiom
    needs is in `.claude/skills/rust-idioms/SKILL.md`;
  - the **error strategy**: the crate's error types, `thiserror` or hand-written in libraries,
    `anyhow` or what the repo uses in binaries (`.claude/rules/rust/error-handling.md`);
  - the **async runtime**, if any, and how tasks, channels and shutdown are done already;
  - the **lint configuration** (`[lints]`, `clippy.toml`), `rustfmt.toml`, naming and module
    layout (`.claude/rules/rust/coding-style.md`), and whether the crate forbids `unsafe`;
  - the **tests**: unit tests in `#[cfg(test)] mod tests`, integration tests in `tests/`, the
    runner (`cargo test` or cargo-nextest), property-test or snapshot crates already in use
    (`.claude/skills/rust-idioms/references/testing.md`);
  - the **workspace**: where dependency versions live (`[workspace.dependencies]`), the feature
    flags, who depends on the crate (a published library has a semver contract);
  - whether the feature runs on a declared **hot path** (`.claude/rules/rust/hot-path.md`) or reads
    **external input** (`.claude/rules/rust/security.md`).
- Ask about anything that changes the design before writing code: ownership across the
  interface (borrowed or owned, who keeps what), the API shape, threading or tasks, how errors
  are reported, sync or async.

## 2. Plan

List, briefly: the files and modules to add and change; the public items with what the
signature cannot show, in doc comments (`# Errors`, `# Panics`, `# Safety`, `# Examples`:
BRAINIAC.md, "Comments and documentation"); the `Cargo.toml` changes (dependencies, features);
the tests (the behaviour, every `Err` variant, the boundaries); any dependency, with its licence,
maintenance and advisories checked.

Show the plan and **wait for agreement** when the feature adds or changes public API in a crate
others depend on, adds a dependency or a Cargo feature (foundation 5), adds `unsafe`, adds threads,
tasks or shared state, or touches a declared hot path. Otherwise show it in a few lines and go on.

## 3. Tests first, where practical

Write the test for the behaviour through the public interface, with a name that states it
(`.claude/rules/rust/testing.md`). Declare the minimal signature so the test compiles, then see the
assertion fail before implementing. Deterministic: no real time (a paused Tokio clock for
timeouts, with the `test-util` feature), no sleeps, no real network, no environment variables, a
fixed seed. The `rust-test-engineer` agent can write a larger set (property tests, a fuzz target
for a parser, a `compile_fail` test for an API that must not compile) when the feature needs one.

## 4. Implement

- In the repo's edition and idiom: `.claude/skills/rust-idioms/SKILL.md` for the everyday form;
  `.claude/skills/rust-design-patterns-std/SKILL.md` for the standard-library type or the pattern that
  fits; `.claude/skills/advanced-rust-engineering/references/traits-and-type-system.md` for
  trait and dispatch design.
- Borrowed parameters (`&str`, `&[T]`), owned only when kept; the smallest visibility; private
  fields; `#[must_use]` where the result is the point; `#[non_exhaustive]` on public types that
  may grow; derives the type can honestly support (`.claude/rules/rust/coding-style.md`).
- Errors as values: `Result` for every failure the caller can meet, no `unwrap`, `expect`,
  indexing or unchecked arithmetic on a path input can reach (foundation 2).
- External input: validated into a type where it enters, sizes bounded before allocating,
  `checked_*` and `try_from` on values from outside (`.claude/rules/rust/security.md`).
- `unsafe`, only with the user's agreement from step 2: one operation per block with its
  `// SAFETY:` comment, `# Safety` on every `unsafe fn`, a safe wrapper, and a test that reaches
  it under Miri (`.claude/skills/rust-unsafe-ffi-security/SKILL.md`).
- On a hot path: `.claude/rules/rust/hot-path.md` (no allocation, system call, blocking lock or log in
  the steady state), and a counting `#[global_allocator]` test when the feature claims "no
  allocation" (`.claude/skills/rust-memory-allocators/references/hidden-allocations.md`).
- Shared state between threads: the order of preference in "Choosing the mechanism" of
  `.claude/skills/rust-lock-free-concurrency/SKILL.md` (do not share, share immutable data, one
  atomic, a bounded queue from a crate, a short lock); a lock-free structure of your own only with
  the user's agreement and the evidence that section asks for.
- Async code: nothing that blocks a worker, no guard across `.await`, bounded channels,
  cancellation-safe branches in `select!`
  (`.claude/skills/rust-async-io-networking/SKILL.md`, "Rules").
- Change only what the feature needs: do not reformat, rename or modernise code around it.

## 5. Validate

- Read `.claude/commands/rust-validate.md` and follow it: the format check, the locked build and
  Clippy with warnings denied, the tests with an empty run counted as a failure (doc tests
  included), and Miri when the feature adds or changes `unsafe`.
- The feature reads external input: read `.claude/commands/rust-security-review.md` and follow it
  on the files the feature added or changed, reading them directly (no git needed; Claude Code's
  own `/security-review` is a different checklist).
- The feature runs on a hot path: measure it as `.claude/commands/rust-benchmark.md` describes and
  report the numbers, or say plainly that it was not measured.

Build errors and failing tests you introduce are part of the job: fix them and keep going. Stop
early only for a design question from step 1, or when the same failure survives three different
fixes; then report what you tried.

## 6. Report

- What the feature does and its public interface (signatures, ownership, errors, `Send` and
  `Sync` where it matters).
- Files created and changed, and any `Cargo.toml` change.
- Tests added, and the results of every gate run, with what was not run and why.
- The security pass verdict, and the hot-path numbers or "not measured".
- Open questions and follow-ups.

Say what to commit (run no git command) and append one line to `.claude/progress.log`.
