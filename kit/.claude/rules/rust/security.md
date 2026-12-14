---
paths:
  - "**/*.rs"
  - "**/Cargo.toml"
description: >
  Security rules for Rust code: secrets, input at trust boundaries, arithmetic on untrusted
  values, unsafe and FFI, dependencies and logging.
---

# Security Rules

## Secrets

- **Never put a secret in source, `Cargo.toml`, `.cargo/config.toml`, a test or a committed `.env` file.**
  Read it from the environment or the platform's secret store at run time. A secret that reaches git
  history is compromised and must be rotated.
- **Keep secrets out of `Debug` and `Display`.** A type that holds a token, key or password does not
  derive `Debug`; give it a hand-written implementation that prints a placeholder.

```rust
// DO
pub struct ApiToken(String);

impl std::fmt::Debug for ApiToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ApiToken(<redacted>)")
    }
}

// DON'T
#[derive(Debug)]
pub struct ApiToken(String); // `{:?}` in a log line or a panic message prints the token
```

- **Never read, print or copy a registry token** (`$CARGO_HOME/credentials.toml`, `CARGO_REGISTRY_TOKEN`).

## Input at trust boundaries

- **Validate external input where it enters** (network, files, environment, command line, FFI) and
  turn it into a type that can only hold valid values. Code past the boundary takes the validated type,
  not the raw string or bytes.
- **Never build a shell command line from input.** `std::process::Command` passes each argument to the
  program directly, without a shell: use `.arg()` per argument, and never `sh -c` with a formatted string.
  On Windows, `cmd.exe` and `.bat` files decode their arguments in a non-standard way, so the
  `Command` documentation warns that untrusted input passed to them can run commands: do not pass it.
- **Never build a query from input with `format!`.** Use the database library's bound parameters.
- **Treat a path from input as hostile.** `Path::join` and `PathBuf::push` replace the whole path when
  the argument is absolute, and `..` components are kept as written: check that the result stays inside
  the directory you intend before opening it.
- **Bound what you read.** Put a limit on lengths, counts, nesting depth and total size before
  allocating for or deserializing untrusted data.

## Arithmetic on untrusted values

- **Don't rely on overflow checks being on.** Integer overflow panics in a debug build and, by default,
  wraps silently in a release build. For a length, an offset, an index or a size that input can
  influence, use the explicit operations (`checked_add`, `checked_mul`, `saturating_sub`, ...) and
  handle the `None`.
- **Don't cast untrusted integers with `as`**: it truncates or changes sign without an error. Use
  `try_from` / `try_into` and handle the failure.

```rust
// DO
let end = offset.checked_add(len).ok_or(ParseError::Overflow)?;
let body = data.get(offset..end).ok_or(ParseError::Truncated)?;

// DON'T
let body = &data[offset..offset + len]; // can wrap in release, and panics when out of range
```

## `unsafe` and FFI

- **Every `unsafe` block states why it is sound** in a `// SAFETY:` comment, and stays as small as the
  operation it covers (`.claude/brainiac/rust.md`, foundation 1).
- **Check everything that crosses an FFI boundary**: null pointers, lengths, alignment, string
  encoding and termination, and who frees what. Nothing a foreign caller passes is trusted.
- **Don't let a panic cross an FFI boundary.** Catch it or abort inside the Rust function that foreign
  code calls.

## Dependencies

- **A dependency runs code on the build machine**: build scripts (`build.rs`) and procedural macros
  execute at compile time with the user's rights. Add a crate only after checking who maintains it,
  its licence and its advisories.
- **Run `cargo audit`** (RustSec advisory database) and, where the repo has a `deny.toml`,
  `cargo deny check` (advisories, bans, licences, sources) when dependencies change. Run `cargo audit`
  only where `Cargo.lock` exists: without one it runs `cargo update --workspace` to create it.
- **Don't widen a version requirement or update the lockfile as a side effect** of another task.

## Cryptography

- **Never write your own cryptographic primitive or protocol**, and never compare secrets with `==`
  (it is not constant-time). Use a maintained, reviewed crate and its comparison function.
- **Random values used for security** (tokens, keys, nonces) come from a cryptographically secure
  generator, never from a seeded or default general-purpose one.

## Logging and errors

- **Never log a secret, a token, a request or response body, or personal data.** Log identifiers and
  outcomes.
- **An error returned to a caller outside the trust boundary says what failed, not how the system is
  built**: no file paths, queries, internal addresses or `Debug` dumps of internal state.
