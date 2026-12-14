---
paths:
  - "**/*.rs"
  - "**/Cargo.toml"
description: >
  Rust performance: measure in release mode before and after, allocation discipline,
  dispatch, hashing, locks and blocking in async code, and build-profile settings.
---

# Rust Performance Rules

The repo's choices win (`00-brainiac.md`): its benchmark harness, its profiles, its allocator and its
hasher. These rules apply where the repo does not decide. Correctness and the safety rules come first.

## Measure

- **DO** measure before optimising and again after: a benchmark or a profile of an optimised build
  (`cargo build --release`, `cargo bench`), on input of realistic size.
  Rationale: The dev profile builds with `opt-level = 0`; its timings say nothing about a release build.

- **DON'T** claim a speed-up without numbers. Report what was measured, how, and both results.
  Rationale: Intuition about optimised code is often wrong, and a change that is not faster only adds risk.

- **DO** say what is guaranteed, not what is assumed: documented complexity, whether a call allocates.
  Rationale: "The optimiser removes it" is a hope until the documentation or a measurement confirms it.

- **DO** pass benchmark inputs and results through `std::hint::black_box`.
  Rationale: The optimiser may otherwise delete the work being timed. `black_box` is documented as
  best-effort, so check that the numbers are plausible.

## Allocation

- **DO** reserve when the size is known (`Vec::with_capacity`, `String::with_capacity`), and reuse a
  buffer across iterations with `clear()`.
  Rationale: `push` never reallocates while capacity is sufficient, and `clear` keeps the capacity.

- **DON'T** add `clone()`, `to_string()`, `to_owned()` or `collect()` that the code does not need. Borrow
  (`&str`, `&[T]`), pass the iterator on, and return `Cow` when a value is owned only sometimes.
  Rationale: Each of them can allocate and copy. Clippy's `perf` group (on by default) catches some
  cases, such as `unnecessary_to_owned`; `redundant_clone` and `needless_collect` are in `nursery`.

```rust
use std::borrow::Cow;
use std::io::BufRead;

/// Borrows when there is nothing to escape and allocates only when there is.
#[must_use]
pub fn escape_ampersands(input: &str) -> Cow<'_, str> {
    if input.contains('&') {
        Cow::Owned(input.replace('&', "&amp;"))
    } else {
        Cow::Borrowed(input)
    }
}

/// Uses one buffer for every line.
pub fn longest_line(mut reader: impl BufRead) -> std::io::Result<usize> {
    let mut line = String::new();
    let mut longest = 0;
    while reader.read_line(&mut line)? != 0 {
        longest = longest.max(line.trim_end().len());
        line.clear();
    }
    Ok(longest)
}
```

## Abstractions

- **DON'T** rewrite an iterator chain as an index loop, or the reverse, for speed without measuring.
  Rationale: No rule says which form is faster for given code; write the clearer one and measure the hot ones.

- **DO** choose between generics and `dyn Trait` by what the code needs. A generic function is compiled
  once per concrete type it is used with (static dispatch); a trait object finds the method at run time
  through its pointer (dynamic dispatch).
  Rationale: It is a trade between code size and call overhead, and which side wins depends on the
  program. Measure before changing one into the other.

- **DON'T** replace the default `HashMap` hasher without a measurement, and never for keys an attacker
  can choose.
  Rationale: The default (currently SipHash 1-3, randomly seeded) is chosen to resist HashDoS. The std
  documentation says other hashers beat it for small or very long keys but typically lack that protection.

## Concurrency

- **DO** keep critical sections short: take the lock, copy or update, release. Never hold a
  `std::sync::Mutex` guard across an `.await` (Clippy `await_holding_lock`, group `suspicious`).
  Rationale: Every thread that wants the lock waits for the whole section, and a guard held across an
  `.await` can deadlock. Tokio's documentation prefers the std mutex unless the guard must live across
  an `.await`; `tokio::sync::Mutex` is for that case.

- **DON'T** block inside async code: no blocking I/O, `std::thread::sleep` or long computation in a
  future. Move it off the executor (for Tokio, `tokio::task::spawn_blocking`).
  Rationale: A future that does not yield stops the executor thread from driving other tasks.

## `unsafe` and build settings

- **DON'T** use `unsafe` (`get_unchecked`, `unwrap_unchecked`) as an optimisation without a measurement
  that shows the gain (`.claude/brainiac/rust.md`, foundation 1).
  Rationale: It trades a checked failure for undefined behaviour, often for no measurable difference.

- **DON'T** change `[profile.*]` settings (`opt-level`, `lto`, `codegen-units`, `panic`, `debug`,
  `overflow-checks`) as a side effect. Propose it, with numbers, as its own change.
  Rationale: They change build time, binary size and behaviour for every build of the workspace; Cargo
  reads profiles only from the workspace root manifest.

- **DON'T** rely on integer overflow behaving the same in every build. By default `overflow-checks` is on
  in the dev and test profiles (overflow panics) and off in release and bench (it wraps).
  Rationale: Code that passes its tests can compute a different value in release. Use `wrapping_*`,
  `checked_*` or `saturating_*` to state the intent (`security.md`).
