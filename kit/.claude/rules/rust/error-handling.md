---
paths:
  - "**/*.rs"
  - "**/Cargo.toml"
description: >
  Rust error handling: Result and `?` for expected failures, library error types,
  context when propagating, and where a panic is acceptable.
---

# Rust Error Handling Rules

The repo's error strategy wins (`00-brainiac.md`): its error types and its error crates stay as they are.
Foundation 2 in `.claude/brainiac/rust.md` is the base rule; this file adds the detail. The Clippy lints
named here are off by default (group in brackets, Rust 1.100) and run only where the repo enables them.

## Results

- **DO** return `Result` for a failure the caller can meet in normal use, and propagate with `?`.
  Use `Option` only when a missing value is normal and needs no explanation.
  Rationale: The signature then shows that the call can fail, and the caller must decide what to do.

- **DON'T** use `unwrap()`, `expect()`, `panic!`, `slice[i]` or a narrowing `as` cast on a path input can
  reach. Use `?`, `.get(i)` and `try_from` (`security.md`).
  Rationale: The first four panic on bad input and the cast silently changes the value. Lints: `unwrap_used`,
  `expect_used`, `panic`, `indexing_slicing` (restriction), `cast_possible_truncation` (pedantic).

- **DO** write an `expect` message that says why the value should be there: `"PORT should be set by run.sh"`.
  Rationale: The `std::error` documentation recommends this "expect as precondition" wording; the panic
  then shows the broken assumption next to the underlying error.

- **DON'T** drop a `Result`. `let _ = ...` on one needs a comment that says why the failure does not matter.
  Rationale: `Result` is `#[must_use]`; `let _ =` turns off the only warning (`unused_must_use`).

## Error types

- **DO** give a library its own error type that implements `std::error::Error`, `Display` and `Debug`, and
  is `Send + Sync + 'static`. Never use `()` as an error type.
  Rationale: Callers can then match on it, pass it between threads, box it as `dyn Error` and downcast it.

- **DO** return the underlying error from `source()` or include it in the `Display` text, not both. Write
  messages in lower case without a full stop at the end.
  Rationale: The `Error` documentation asks for both; a printed error chain otherwise shows the cause twice.

- **DON'T** expose a dependency's error type in a library's public API by accident (a public variant or a
  public `From` impl), and don't return `anyhow::Error` from a library.
  Rationale: The dependency's type becomes part of the API, so its major-version bump breaks callers. An
  opaque error gives callers nothing to match on.

- **DO** use an opaque error with context (`anyhow`, or what the repo uses) in an application, and add
  what was being done when propagating: `.with_context(|| format!("reading {}", path.display()))`.
  Rationale: "No such file or directory" alone does not say which file or which step.

- **DON'T** log an error and also return it. Handle it or return it; the top level logs once.
  Rationale: Each layer that does both adds another copy of the same failure to the log.

- **DON'T** decide what to do by comparing an error's message text. Match on the variant or the kind.
  Rationale: Message wording is not a stable interface, and a variant match is checked by the compiler.

```rust
// DO
use std::{error::Error, fmt, fs, io, num::ParseIntError, path::Path};

#[derive(Debug)]
pub enum ConfigError {
    Read(io::Error),
    Port(ParseIntError),
}
impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read(_) => f.write_str("cannot read the configuration file"),
            Self::Port(_) => f.write_str("port is not a number between 0 and 65535"),
        }
    }
}
impl Error for ConfigError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Read(e) => Some(e),
            Self::Port(e) => Some(e),
        }
    }
}
pub fn read_port(path: &Path) -> Result<u16, ConfigError> {
    let text = fs::read_to_string(path).map_err(ConfigError::Read)?;
    text.trim().parse().map_err(ConfigError::Port)
}

// DON'T (compiles without a warning under the default lints)
pub fn read_port(path: &Path) -> u16 {
    let text = fs::read_to_string(path).unwrap(); // panics when the file is missing
    text.trim().parse::<u32>().unwrap() as u16 // panics on bad text; 70000 becomes 4464
}
```

## Panics (for bugs only: foundation 2)

- **DO** decide what a panic in another thread means. `JoinHandle::join` returns `Err` when the thread
  panicked, and a `std::sync::Mutex` it held is poisoned: `lock()` then returns `Err`.
  Rationale: Unwrapping that `Err` spreads the panic; `PoisonError::into_inner` gives the guard back when
  the data is known to be consistent. Choose one on purpose.

- **DON'T** panic in `Drop`.
  Rationale: `drop` also runs while a panic unwinds; a second panic there usually aborts the process.

- **DON'T** let a panic reach foreign code (`security.md`).
  Rationale: Since Rust 1.81 an uncaught panic at an `extern "C"` boundary aborts the process.

- **DO** return `Result` or `ExitCode` from `main` instead of calling `std::process::exit` deep in the code.
  Rationale: `exit` runs no destructors. An `Err` from `main` is printed with `Debug` and exits with a
  failure code; return `ExitCode` after printing the error yourself when users need a readable message.
