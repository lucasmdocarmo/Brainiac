---
paths:
  - "**/*.rs"
  - "**/Cargo.toml"
description: >
  Rust testing: what to test, where unit, integration and doc tests live, deterministic
  tests, panics and async in tests, and the commands that run them.
---

# Rust Testing Rules

The repo's test style wins (`00-brainiac.md`): its layout, its helper crates, its runner and its naming.
These rules apply where the repo does not decide.

## What to test

- **DO** add tests for new behaviour, and for every bug fixed a test that fails without the fix.
  Rationale: A fix without a test can be undone by the next change with nothing to show it.

- **DO** test the failure paths: each `Err` variant, the empty input, the boundary value, the value just
  past it.
  Rationale: Error handling is code that runs rarely in normal use, so only a test shows it works.

- **DO** name a test after the behaviour it checks: `parse_percent_rejects_a_value_above_100`.
  Rationale: The name is what a failed run prints; it should say what broke without opening the file.

- **DON'T** delete, `#[ignore]` or weaken a failing test to make a change pass. Fix the code, or tell the
  user that the expected behaviour changed and why.
  Rationale: The test records a decision someone made; changing it is a change of behaviour, not a cleanup.

- **DON'T** chase a coverage number.
  Rationale: Coverage shows which lines ran, not whether anything was asserted about them. Use it to find
  untested code.

## Where tests live

- **DO** put unit tests next to the code in `#[cfg(test)] mod tests`, and integration tests in `tests/`.
  Rationale: A unit test can reach private items. Each file in `tests/` is compiled as its own crate and
  sees only the public API, as a user of the library does. Shared helpers go in `tests/common/mod.rs`.

- **DO** keep doc examples compiling and correct; they run as tests.
  Rationale: An example that no longer compiles fails `cargo test`, and one that is wrong misleads every reader.

## Deterministic tests

- **DON'T** depend on real time, the network, the current directory, environment variables or other
  process-wide state.
  Rationale: `cargo test` runs the tests of a binary in parallel threads by default, so shared state makes
  results depend on timing; `std::env::set_var` is even `unsafe` in edition 2024.

- **DON'T** use `sleep` to wait for another thread or task. Wait on the thing itself: join the handle,
  receive from a channel, await the future.
  Rationale: A sleep is too short on a loaded CI machine and wasted time everywhere else.

- **DO** write async tests with the runtime the repo uses (for Tokio, `#[tokio::test]`), and a paused clock
  for timeouts (`#[tokio::test(start_paused = true)]`, which needs Tokio's `test-util` feature).
  Rationale: The test then runs the same executor as the code and does not wait for real seconds.

## Assertions and panics

- **DO** use `unwrap`, `expect` or a `Result` return type freely in tests.
  Rationale: A panic or an `Err` fails the test, which is the intended outcome.

- **DO** give `#[should_panic]` an `expected = "..."` text. The test passes only when the panic message
  contains it.
  Rationale: Without it, any panic passes the test, including one from an unrelated bug.

- **DO** consider a property test where the input space is large (parsers, encoders, arithmetic), using
  the property-testing crate the repo already has.
  Rationale: Hand-picked examples cover the cases someone thought of; generated inputs find the others.

```rust
/// # Panics
///
/// Panics when `parts` is zero.
#[must_use]
pub fn share(total: u32, parts: u32) -> u32 {
    assert!(parts != 0, "parts must not be zero");
    total / parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn share_rounds_down() {
        assert_eq!(share(10, 4), 2);
    }

    #[test]
    #[should_panic(expected = "parts must not be zero")]
    fn share_panics_on_zero_parts() {
        let _ = share(10, 0);
    }
}
```

## Running them

- **DO** run `cargo test --workspace --all-features`, or the repo's own command (`.claude/brainiac/rust.md`,
  "Commands").
  Rationale: With no target option, `cargo test` runs unit, integration and doc tests.

- **DO** add `cargo test --doc` when the command uses `--all-targets` or `cargo nextest run`.
  Rationale: `--all-targets` leaves the doc tests out, and cargo-nextest does not run doc tests.

- **DO** count an empty run as a failure: read the summary, and when every test binary reports
  `running 0 tests`, nothing was tested. Never pass cargo-nextest `--no-tests=pass`.
  Rationale: `cargo test` exits with success when a name filter matches nothing or the tests are not
  compiled; cargo-nextest fails such a run by default since 0.9.85.

- **DO** run crates that contain `unsafe` under Miri, under its default Stacked Borrows model and
  again with `MIRIFLAGS=-Zmiri-tree-borrows`: `RUSTUP_AUTO_INSTALL=0 cargo +nightly miri test`, after
  checking `rustup toolchain list` for a nightly with the `miri` component. When it is missing, report
  the run as not done: installing a toolchain or component is the user's decision
  (`.claude/brainiac/rust.md`, "Commands").
  Rationale: Miri reports undefined behaviour on the paths the tests execute, and only on those: a clean
  run is not a proof of soundness. The two aliasing models are experimental and differ; code should
  pass both. Since rustup 1.28.1, `cargo +nightly` without `RUSTUP_AUTO_INSTALL=0` installs a missing
  nightly by itself.
