# Error handling

How a Rust program reports failure: `Result` and `?`, the `Option` and `Result` combinators, error types
written by hand and with `thiserror`, `anyhow` for applications, boxed errors, and the cases where a
panic is right. A version in brackets, such as (1.65), is the Rust release that stabilised the item; no
tag means it predates Rust 1.56 (edition 2021).

Every example is a complete program. Each one was compiled and run on the Rust Playground with stable
Rust 1.100.1, edition 2024, passed Clippy 0.1.100 with its default lints and is left unchanged by
rustfmt, on 2026-12-07. Crate versions there: `thiserror` 2.0.21, `anyhow` 1.0.105.

The base rule is foundation 2 of `.claude/brainiac/rust.md`: an expected failure is a value, a panic
is a bug. `.claude/rules/rust/error-handling.md` holds the short DO and DON'T list; this file is the detail.

## Which tool for which failure

| Situation | Use | Since |
|---|---|---|
| A value may be absent and that needs no explanation | `Option<T>` | |
| An operation can fail and the caller should know why | `Result<T, E>` | |
| Pass a failure up to the caller | `?` | |
| Leave early when a pattern does not match | `let ... else { return ... }` | 1.65 |
| A library's public error | an enum or struct that implements `std::error::Error` (by hand or with `thiserror` 2) | |
| An application that mostly reports errors | one opaque error with context (`anyhow` 1) | |
| No extra crate, error only reported | `Box<dyn Error + Send + Sync>` | |
| A broken invariant: a bug in this program | `panic!`, `unreachable!`, `expect("why it holds")` | |
| The exit status of a program | return `Result` or `ExitCode` from `main` | 1.61 |

## `Result`, `?` and an error type written by hand

`expr?` on a `Result` gives the `Ok` value or returns the error from the enclosing function. Before it
returns, it converts the error with `From`, so one function can use `?` on several error types as long
as each converts into the function's own error type.

An error type implements `Debug`, `Display` and `std::error::Error`. `source()` returns the underlying
error, if there is one. The `Error` documentation asks for messages that are short, lower case and
without a full stop at the end.

```rust
use std::error::Error;
use std::fmt;
use std::num::ParseIntError;

#[derive(Debug)]
enum LimitError {
    Missing,
    NotANumber(ParseIntError),
    OutOfRange(u32),
}

impl fmt::Display for LimitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing => f.write_str("no `limit=` entry"),
            // The cause is returned by `source()`, so it is not repeated in this text.
            Self::NotANumber(_) => f.write_str("limit is not a whole number"),
            Self::OutOfRange(n) => write!(f, "limit {n} is outside 1..=1000"),
        }
    }
}

impl Error for LimitError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::NotANumber(cause) => Some(cause),
            Self::Missing | Self::OutOfRange(_) => None,
        }
    }
}

impl From<ParseIntError> for LimitError {
    fn from(cause: ParseIntError) -> Self {
        Self::NotANumber(cause)
    }
}

/// Finds `limit=<n>` in a line of `key=value` pairs separated by `;`.
fn limit(line: &str) -> Result<u32, LimitError> {
    let raw = line
        .split(';')
        .find_map(|pair| pair.trim().strip_prefix("limit="))
        .ok_or(LimitError::Missing)?; // Option -> Result, then `?`
    let n: u32 = raw.trim().parse()?; // ParseIntError -> LimitError through `From`
    if !(1..=1000).contains(&n) {
        return Err(LimitError::OutOfRange(n));
    }
    Ok(n)
}

/// The message of an error followed by the messages of its sources.
fn chain(error: &dyn Error) -> String {
    let mut text = error.to_string();
    let mut cause = error.source();
    while let Some(inner) = cause {
        text.push_str(": ");
        text.push_str(&inner.to_string());
        cause = inner.source();
    }
    text
}

fn main() {
    assert_eq!(limit("mode=fast; limit=250").ok(), Some(250));
    assert!(matches!(limit("mode=fast"), Err(LimitError::Missing)));
    assert!(matches!(limit("limit=0"), Err(LimitError::OutOfRange(0))));

    let error = limit("limit=many").unwrap_err();
    assert_eq!(error.to_string(), "limit is not a whole number");
    assert_eq!(
        chain(&error),
        "limit is not a whole number: invalid digit found in string"
    );
}
```

- **Put the cause in `source()` or in the `Display` text, not in both.** A reporter that walks the
  chain, like `chain` above, otherwise prints the cause twice.
- **A public error type should be `Send + Sync + 'static`.** Then it can cross a thread, be boxed as
  `dyn Error + Send + Sync` and be downcast. An enum of plain data and standard-library errors is.
- **A public `From<OtherCrateError>` puts that crate's type in the API.** Its next major version then
  breaks the callers. Wrap it in a variant with a private field, or convert it to data of your own.
- **Callers match on variants, never on message text.** Message wording is not a stable interface.
- **`String` as the error type** gives the caller nothing to match on. It is acceptable in a throwaway
  script and not in a library.
- `Error` is also available as `core::error::Error` (1.81), for crates built without `std`.
- `Error::description` and `Error::cause` are deprecated; write `Display` and `source`.
  `std::backtrace::Backtrace` is stable (1.65), but `Error::provide`, the method that would hand a
  backtrace to a generic caller, is still unstable in 1.100.
- `try { ... }` blocks are not stable: Rust 1.100 rejects them with error E0658.

## `Option` and `Result` combinators

Use a combinator when it reads as one step. Use `match`, `if let` or `let ... else` when there are two
or more branches of real work.

| You have | You want | Call | Since |
|---|---|---|---|
| `Option<T>` | another value inside | `map`, `and_then` (when the closure returns `Option`) | |
| `Option<T>` | a `T`, with a fallback | `unwrap_or(v)`, `unwrap_or_else(f)`, `unwrap_or_default()` | |
| `Option<T>` | a `Result<T, E>` | `ok_or(e)`, `ok_or_else(f)` | |
| `Option<T>` | keep it only if a test passes | `filter` | |
| `Option<T>` | a `bool` from a test on the content | `is_some_and(f)`, `is_none_or(f)` | 1.70, 1.82 |
| `Option<String>`, `&Option<String>` | `Option<&str>` | `as_deref()` | |
| `&mut Option<T>` | the value, leaving `None` behind | `take()` | |
| `Result<T, E>` | another `Ok` or `Err` type | `map`, `map_err` | |
| `Result<T, E>` | chain a second fallible step | `and_then` | |
| `Result<T, E>` | an `Option<T>`, dropping the error | `ok()` | |
| `Result<T, E>` | look at the error on the way past | `inspect_err(f)` | 1.76 |
| `Option<Result<T, E>>` | `Result<Option<T>, E>` | `transpose()` | |
| an iterator of `Result<T, E>` | `Result<Vec<T>, E>`, stopping at the first error | `collect()` | |

`unwrap_or(v)` and `ok_or(e)` evaluate their argument even when it is not needed. Use the `_else` form
when building the fallback allocates or does other work.

```rust
use std::num::ParseIntError;

#[derive(Debug, PartialEq)]
struct Endpoint {
    host: String,
    port: u16,
}

/// `?` also works on `Option`, in a function that returns `Option`.
fn endpoint(text: &str) -> Option<Endpoint> {
    let (host, port) = text.rsplit_once(':')?;
    let port = port.parse().ok()?; // Result -> Option: the reason is dropped
    Some(Endpoint {
        host: host.to_owned(),
        port,
    })
}

/// `let ... else` (1.65): bind on a match, leave the function otherwise.
fn key(pair: &str) -> &str {
    let Some((name, _value)) = pair.split_once('=') else {
        return "";
    };
    name.trim()
}

fn sum(fields: &[&str]) -> Result<u32, ParseIntError> {
    let numbers: Vec<u32> = fields.iter().map(|f| f.parse()).collect::<Result<_, _>>()?;
    Ok(numbers.iter().sum())
}

fn main() {
    let expected = Endpoint {
        host: "db.internal".to_owned(),
        port: 5432,
    };
    assert_eq!(endpoint("db.internal:5432"), Some(expected));
    assert_eq!(endpoint("db.internal"), None);
    assert_eq!(key("retries = 3"), "retries");
    assert_eq!(key("retries"), "");

    let port: Option<&str> = Some("8080");
    assert_eq!(port.and_then(|p| p.parse::<u16>().ok()).unwrap_or(80), 8080);
    assert_eq!(port.map(str::len), Some(4));
    assert_eq!(port.filter(|p| p.starts_with('9')), None);
    assert!(port.is_some_and(|p| p.len() == 4));

    let absent: Option<u16> = endpoint("db.internal").map(|e| e.port);
    assert_eq!(absent.unwrap_or_default(), 0);
    assert_eq!(
        absent.ok_or_else(|| "no port".to_owned()),
        Err("no port".to_owned())
    );

    let name: Option<String> = Some("primary".to_owned());
    assert_eq!(name.as_deref(), Some("primary"));

    let mut seen = Vec::new();
    let parsed = "12x"
        .parse::<u8>()
        .inspect_err(|e| seen.push(e.to_string()))
        .ok();
    assert_eq!((parsed, seen.len()), (None, 1));

    assert_eq!(sum(&["1", "2", "3"]), Ok(6));
    assert!(sum(&["1", "two"]).is_err());

    let maybe: Option<&str> = None;
    let parsed: Result<Option<u8>, ParseIntError> = maybe.map(str::parse::<u8>).transpose();
    assert_eq!(parsed, Ok(None));
}
```

## `thiserror` for a library's error type

`thiserror` (current major version 2) writes the `Display`, `Error` and `From` implementations of the
previous section from attributes. It generates only those implementations: nothing of `thiserror` shows
in the public API, so adopting or dropping it is not a breaking change.

| Attribute | Effect |
|---|---|
| `#[error("... {field} ...")]` | the `Display` text; `{0}` and `{name}` refer to the fields |
| `#[source]`, or a field named `source` | that field is returned by `source()` |
| `#[from]` | also generates `From<FieldType>`; the field is the source; the variant has no other field (a backtrace aside) |
| `#[error(transparent)]` | `Display` and `source()` are forwarded to the single inner error |

```rust
use std::io::{self, BufRead};
use std::num::ParseIntError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum TotalError {
    #[error("cannot read the input")]
    Read(#[from] io::Error),

    #[error("line {line}: `{text}` is not a whole number")]
    Number {
        line: usize,
        text: String,
        #[source]
        cause: ParseIntError,
    },

    #[error("the total does not fit in 64 bits")]
    Overflow,

    #[error("the input has no values")]
    Empty,
}

/// Adds up the numbers of an input that has one number per line.
pub fn total(input: impl BufRead) -> Result<i64, TotalError> {
    let mut sum = 0_i64;
    let mut seen = false;
    for (index, line) in input.lines().enumerate() {
        let line = line?; // io::Error -> TotalError::Read through the generated `From`
        let text = line.trim();
        if text.is_empty() {
            continue;
        }
        let value: i64 = text.parse().map_err(|cause| TotalError::Number {
            line: index + 1,
            text: text.to_owned(),
            cause,
        })?;
        sum = sum.checked_add(value).ok_or(TotalError::Overflow)?;
        seen = true;
    }
    if seen {
        Ok(sum)
    } else {
        Err(TotalError::Empty)
    }
}

fn main() {
    assert!(matches!(total("4\n\n5\n".as_bytes()), Ok(9)));
    assert!(matches!(total("".as_bytes()), Err(TotalError::Empty)));
    assert!(matches!(
        total("9223372036854775807\n1\n".as_bytes()),
        Err(TotalError::Overflow)
    ));

    let error = total("4\nfive\n".as_bytes()).unwrap_err();
    assert_eq!(error.to_string(), "line 2: `five` is not a whole number");
    assert!(std::error::Error::source(&error).is_some());
}
```

`#[from]` on a dependency's error type is a public `From` implementation: the warning about exposing
another crate's type in the previous section applies to it.

## `anyhow` for an application

`anyhow::Error` (current major version 1) is one opaque error type that any
`std::error::Error + Send + Sync + 'static` converts into with `?`. `anyhow::Result<T>` is
`Result<T, anyhow::Error>`. It fits code whose errors end up printed or logged. It does not fit a
library's public API, because callers get nothing to match on.

- `.context("...")` and `.with_context(|| format!(...))` wrap an error in a message that says what was
  being done. Both also work on `Option`, where `None` becomes an error with that message.
  `with_context` builds the message only on failure.
- `bail!(...)` returns an error at once; `ensure!(condition, ...)` does so when the condition is false;
  `anyhow!(...)` builds an error value.
- `{}` prints the outermost message only. `{:#}` prints the whole chain on one line, separated by `: `.
  `{:?}` prints the chain over several lines under `Caused by:`, and that is what a `main` returning
  `anyhow::Result<()>` prints.
- `downcast_ref::<E>()` gets a typed error back when one decision depends on it.

```rust
use anyhow::{Context, Result, bail, ensure};
use std::num::ParseIntError;

/// Parses `width:height`, such as `16:9`.
fn ratio(text: &str) -> Result<(u32, u32)> {
    let (width, height) = text
        .split_once(':')
        .with_context(|| format!("`{text}` has no `:`"))?; // works on Option too
    let width: u32 = width
        .trim()
        .parse()
        .with_context(|| format!("width of `{text}`"))?;
    let height: u32 = height
        .trim()
        .parse()
        .with_context(|| format!("height of `{text}`"))?;
    ensure!(height != 0, "height of `{text}` is zero");
    if width > 100_000 {
        bail!("width {width} is too large");
    }
    Ok((width, height))
}

fn main() {
    assert_eq!(ratio("16 : 9").ok(), Some((16, 9)));
    assert_eq!(ratio("16x9").unwrap_err().to_string(), "`16x9` has no `:`");
    assert_eq!(
        ratio("16:0").unwrap_err().to_string(),
        "height of `16:0` is zero"
    );

    let error = ratio("16:nine").unwrap_err();
    assert_eq!(error.to_string(), "height of `16:nine`");
    assert_eq!(
        format!("{error:#}"),
        "height of `16:nine`: invalid digit found in string"
    );
    assert!(error.downcast_ref::<ParseIntError>().is_some());
}
```

Add context where the code knows something the lower layer does not: which file, which record, which
step. Log an error once, at the top, not in every layer that passes it on.

## `Box<dyn Error + Send + Sync>`

The standard library's own opaque error. `?` converts into it from any error type that is
`Send + Sync + 'static`, and from `&str` and `String`. Write the `Send + Sync` bounds: a plain
`Box<dyn Error>` cannot be returned from a spawned thread or task.

```rust
use std::error::Error;
use std::num::ParseIntError;
use std::thread;

type BoxError = Box<dyn Error + Send + Sync + 'static>;

fn pair(text: &str) -> Result<(i32, i32), BoxError> {
    let (left, right) = text.split_once(',').ok_or("expected `a,b`")?; // &str -> BoxError
    Ok((left.trim().parse()?, right.trim().parse()?)) // ParseIntError -> BoxError
}

fn main() -> Result<(), BoxError> {
    // The Result is the thread's return value, so its error type must be `Send`.
    let worker = thread::spawn(|| pair("4, 5"));
    let (left, right) = worker.join().map_err(|_| "the worker panicked")??;
    assert_eq!(left + right, 9);

    assert_eq!(pair("4;5").unwrap_err().to_string(), "expected `a,b`");
    assert!(
        pair("4,x")
            .unwrap_err()
            .downcast_ref::<ParseIntError>()
            .is_some()
    );
    Ok(())
}
```

## When to panic, and the `unwrap` policy

A panic is for a bug: a state the code cannot continue from and that correct callers never produce.
A failure that input, the file system, the network or another thread can cause is not a bug in this
program, so it is a `Result`.

| On a path input can reach | Write instead |
|---|---|
| `value.unwrap()`, `value.expect(...)` | `?`, `ok_or(...)?`, `let ... else` |
| `slice[i]`, `&text[a..b]` | `slice.get(i)`, `text.get(a..b)` |
| `a + b`, `a * b`, `a / b` on values from input | `checked_add`, `checked_mul`, `checked_div` |
| `big as u8` | `u8::try_from(big)` |

Integer overflow panics in a build with overflow checks (the default for the dev and test profiles) and
wraps in one without them (the default for release). Division by zero panics in every build. An `as`
cast to a narrower integer never panics: it silently drops the high bits.

```rust
/// Reads a two-byte big-endian length at `offset` and returns that many bytes after it.
/// `None` when the packet is too short: no index, addition or cast in here can panic.
#[must_use]
fn field(packet: &[u8], offset: usize) -> Option<&[u8]> {
    let start = offset.checked_add(2)?;
    let length: [u8; 2] = packet.get(offset..start)?.try_into().ok()?;
    let end = start.checked_add(usize::from(u16::from_be_bytes(length)))?;
    packet.get(start..end)
}

#[must_use]
fn percent(part: u64, whole: u64) -> Option<u8> {
    let value = part.checked_mul(100)?.checked_div(whole)?;
    u8::try_from(value).ok()
}

fn main() {
    let packet = [0x00, 0x03, b'a', b'b', b'c', 0xff];
    assert_eq!(field(&packet, 0), Some(&b"abc"[..]));
    assert_eq!(field(&packet, 4), None); // the length field runs past the end
    assert_eq!(field(&packet, usize::MAX), None); // the offset arithmetic would overflow

    assert_eq!(percent(1, 4), Some(25));
    assert_eq!(percent(1, 0), None); // division by zero
    assert_eq!(percent(u64::MAX, 2), None); // the multiplication would overflow
    assert_eq!(percent(30, 1), None); // 3000 does not fit in a u8
}
```

Where `unwrap` and `expect` are fine:

- **Tests, examples, benchmarks and build scripts.** A panic there is the failure report.
- **An invariant the code itself established**, with `expect` and a message that says why it holds:
  `expect("the regex is a literal checked by the tests")`. The `Result` documentation recommends
  wording the message around "should": `"PORT should be set by run.sh"`.
- **Not as a shortcut** for "this cannot fail here" when the value came from outside the function.

Clippy can enforce the policy. `unwrap_used`, `expect_used`, `panic`, `indexing_slicing`,
`string_slice` and `arithmetic_side_effects` are in its `restriction` group, which is off by default
(Clippy 0.1.100); a repo turns them on one by one under `[lints.clippy]` in `Cargo.toml`.

### `#[must_use]`

`Result` is marked `#[must_use]`: ignoring one is the `unused_must_use` warning. Add the attribute to
a function whose return value is the only reason to call it (`field` and `percent` above), and to a
type that does nothing until used, with a reason: `#[must_use = "call build() to get the value"]`.
`let _ = fallible();` silences the warning, so it needs a comment that says why the failure does not
matter.

## `main`, exit codes and `process::exit`

`main` may return any type that implements `std::process::Termination` (1.61): `()`, `ExitCode`, or
`Result<T, E>` where `T` implements `Termination` and `E` implements `Debug`. When `main` returns
`Err(e)`, the runtime prints `Error: ` followed by the `Debug` form of `e` to standard error and exits
with the platform's failure status: the `Termination` documentation names `libc::EXIT_FAILURE`, and
`ExitCode::FAILURE` is documented as the canonical failure code of the platform (1 on Linux, observed
on the Playground).

That `Debug` output suits developers. For a message meant for users, or for a status other than
success and failure, print the error yourself and return an `ExitCode` (1.61).

```rust
use std::num::ParseIntError;
use std::process::ExitCode;

/// Adds up the command-line arguments.
fn run(args: &[String]) -> Result<u64, ParseIntError> {
    let mut total = 0_u64;
    for arg in args {
        total = total.saturating_add(arg.parse()?);
    }
    Ok(total)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(total) => {
            println!("{total}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::from(2)
        }
    }
}
```

- **`std::process::exit` runs no destructors**, on the current thread or on any other: buffered writers
  are not flushed and temporary files are not removed. Return from `main` instead.
- **A library never calls `process::exit`** and never decides the exit status.
- Exit statuses other than `ExitCode::SUCCESS` and `ExitCode::FAILURE` have no portable meaning.

## Panics across threads and across FFI

- **Threads.** A panic unwinds only the thread it happened on. `JoinHandle::join` returns `Err` with
  the panic payload. A `std::sync::Mutex` that the thread held is poisoned: later `lock()` calls return
  `Err`. Decide what that means. Unwrapping spreads the panic to every user of the lock;
  `PoisonError::into_inner` hands the guard back when the data is known to be consistent, and
  `Mutex::clear_poison` (1.77) removes the mark.
- **FFI.** A panic must not unwind out of an `extern "C"` function into foreign code. Since Rust 1.81
  such a panic aborts the process. Catch it at the boundary with `std::panic::catch_unwind` and turn it
  into an error code. The `"C-unwind"` ABI (1.71) exists for the case where unwinding across the
  boundary is intended and both sides support it.
- **`catch_unwind` is not a general try/catch.** Its documentation says so. It catches only unwinding
  panics, so it catches nothing in a build with `panic = "abort"`.
- **Don't panic in `Drop`.** `drop` also runs while a panic unwinds, and a second panic at that point
  will likely abort the program (the `Drop` documentation's wording).

```rust
use std::panic;
use std::sync::{Arc, Mutex};
use std::thread;

/// Callable from C. Integer division panics when `parts` is 0, and for `i32::MIN / -1`;
/// neither panic may leave this function.
extern "C" fn share(total: i32, parts: i32) -> i32 {
    panic::catch_unwind(|| total / parts).unwrap_or(-1)
}

fn main() {
    assert_eq!(share(10, 2), 5);
    assert_eq!(share(10, 0), -1); // the panic hook still prints the message to standard error

    let readings = Arc::new(Mutex::new(vec![1, 2, 3]));
    let worker = {
        let readings = Arc::clone(&readings);
        thread::spawn(move || {
            let _guard = readings
                .lock()
                .expect("no thread has panicked with the lock yet");
            panic!("the worker failed while holding the lock");
        })
    };

    assert!(worker.join().is_err()); // the worker's panic arrives here as an Err
    assert!(readings.is_poisoned());
    let guard = readings
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    assert_eq!(guard.len(), 3);
}
```

`share` would be a better C API with an explicit status and an out-parameter, because -1 is also a
valid quotient; the point here is where the panic stops.
