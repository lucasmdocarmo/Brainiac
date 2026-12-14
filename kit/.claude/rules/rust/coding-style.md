---
paths:
  - "**/*.rs"
  - "**/Cargo.toml"
description: >
  Rust coding style: rustfmt, naming from the Rust API Guidelines, visibility, borrowed
  parameters, derived traits, exhaustive matches and lint configuration.
---

# Rust Coding Style Rules

The repo's own conventions win (`00-brainiac.md`): its `rustfmt.toml`, its `[lints]`, its naming and its
module layout. These rules apply to new code where the repo does not decide. Lint groups named below are
Clippy's in Rust 1.100; a lint outside the default groups runs only when the repo turns it on.

## Formatting and naming

- **DO** let rustfmt decide the layout (`cargo fmt`), and leave `rustfmt.toml` as the repo has it.
  Rationale: Hand formatting that rustfmt would change fails the formatting gate and adds noise to diffs.

- **DO** follow the API Guidelines casing (C-CASE): `UpperCamelCase` for types, traits and enum variants;
  `snake_case` for functions, methods, modules and locals; `SCREAMING_SNAKE_CASE` for constants and
  statics. An acronym is one word: `Uuid`, not `UUID`.
  Rationale: The compiler and every Rust reader expect it; mixed casing reads as a different kind of item.

- **DO** name conversions by cost and ownership (C-CONV): `as_` is free and borrowed to borrowed, `to_`
  does work, `into_` consumes `self`. Name a getter after the field, without `get_` (C-GETTER): `name()`,
  `name_mut()`.
  Rationale: The prefix tells the caller whether a call allocates or takes ownership before they read the body.

## Visibility and signatures

- **DO** give each item the smallest visibility that works: private first, then `pub(crate)`, then `pub`.
  Keep struct fields private (C-STRUCT-PRIVATE).
  Rationale: Everything `pub` in a library is a promise to its users; a private item can change freely.

- **DO** take borrowed views as parameters: `&str`, `&[T]`, `&Path`, not `&String`, `&Vec<T>`, `&PathBuf`
  (Clippy `ptr_arg`, group `style`). Take an owned value when the function keeps it.
  Rationale: A slice accepts a `Vec`, an array or part of either; taking ownership leaves the clone to the caller.

- **DON'T** add `impl AsRef<T>` or `impl Into<T>` parameters by default; use them where callers gain from it.
  Rationale: Every concrete argument type compiles its own copy of a generic function.

- **DON'T** call `.clone()` to quiet the borrow checker. Restructure the borrow, or clone and say why.
  Rationale: A clone added to make an error go away hides an ownership question and may copy a large value.

- **DO** iterate (`for item in &items`, `.iter().enumerate()`), not `for i in 0..items.len()` with `items[i]`.
  Rationale: No index to get wrong and no bounds panic to consider (Clippy `needless_range_loop`, group `style`).

- **DO** put `#[must_use]` on a function whose result is the only reason to call it.
  Rationale: Dropping the result is then a compiler warning (`unused_must_use`) instead of a silent bug.

## Types

- **DO** derive the common traits a type can honestly support (C-COMMON-TRAITS): `Debug`, `Clone`, `Copy`,
  `PartialEq`, `Eq`, `Hash`, `PartialOrd`, `Ord`, `Default`. Write `Debug` by hand for a secret (`security.md`).
  Rationale: Users of the type cannot add a foreign trait to it later (the orphan rule).

- **DO** keep `Eq`, `Hash` and `Ord` in agreement: equal values hash equally, and `partial_cmp` returns
  `Some(cmp)`. Derive them together or write them together.
  Rationale: `HashMap` and `BTreeMap` rely on it; a mismatch makes their behaviour unpredictable.

- **DO** match your own enums variant by variant, with no catch-all `_` arm. Mark a public enum that may
  grow `#[non_exhaustive]`.
  Rationale: A new variant is then a compile error (E0004) at every `match` that must handle it. The
  attribute forces a wildcard arm only on other crates; inside the defining crate it has no effect.

```rust
// DO
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Level {
    Low,
    High,
}

#[must_use]
pub fn total(readings: &[u32]) -> u64 {
    readings.iter().map(|&r| u64::from(r)).sum()
}

pub fn label(level: Level) -> &'static str {
    match level {
        Level::Low => "low",
        Level::High => "high",
    }
}

// DON'T (compiles, and no default lint objects)
pub fn label(level: Level) -> &'static str {
    match level {
        Level::Low => "low",
        _ => "high", // a variant added later becomes "high" without a diagnostic
    }
}
```

## Lints, editions, `unsafe`, comments

- **DO** set lint levels in `Cargo.toml` under `[lints]` or `[workspace.lints]` (Cargo 1.74 or later), not
  in attributes spread over the source. A lint that overrides its group needs the group at a lower
  `priority` (for example `pedantic = { level = "warn", priority = -1 }`).
  Rationale: One place shows what the crate enforces, and Cargo passes it to every target.

- **DO** silence a single lint with `#[expect(lint, reason = "...")]` (Rust 1.81 or later), not `#[allow]`.
  Rationale: When the lint stops firing, `unfulfilled_lint_expectations` warns, so the exception does not
  outlive its cause.

- **DO** write for the edition in `Cargo.toml` and say which edition an answer assumes when it matters.
  Rationale: Some syntax depends on it: `let` chains in `if` and `while` need edition 2024 (Rust 1.88).

- **DO** follow `.claude/brainiac/rust.md` for `unsafe` (foundation 1) and for comments and doc comments.
  Rationale: Those rules are stated once there and apply to every line written here.
