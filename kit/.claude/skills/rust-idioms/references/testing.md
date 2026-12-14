# Testing

How Rust code is tested: unit, integration and doc tests, the `cargo test` command line, fixtures and
test doubles without a framework, async tests, property tests, snapshots, benchmarks, and the tools
that look for undefined behaviour and measure coverage. A version in brackets, such as (1.96), is the
Rust release that stabilised the item; no tag means it predates Rust 1.56 (edition 2021).

The examples marked as compiled are complete library crates with their tests. Each one was built and
its tests run on the Rust Playground with stable Rust 1.100.1, edition 2024, passed Clippy 0.1.100
with its default lints and is left unchanged by rustfmt, on 2026-12-07 (`tokio` 1.54.1, `tempfile`
3.27.0). Three examples could not be
compiled there and say so in their first line: the integration test (it needs a package with a
`tests/` directory) and the `proptest` and Criterion examples (the Playground does not carry those
crates). Their API was checked against the crates' documentation on docs.rs, version named beside each.

`.claude/rules/rust/testing.md` holds the short DO and DON'T list. The repo's own test layout, helper crates
and runner win over anything here.

## Which kind of test

| You want to check | Write | Where |
|---|---|---|
| One function or type, private items included | a unit test | `#[cfg(test)] mod tests` in the same file |
| The public API, as a user of the crate sees it | an integration test | a file in `tests/` |
| That an example in the documentation works | a doc test | a code block in a `///` comment |
| A rule that must hold for every input | a property test | `proptest`, in a unit or integration test |
| Large or structured output against a stored reference | a snapshot test | `insta` |
| How long something takes | a benchmark | `benches/`, with Criterion |
| That `unsafe` code has no undefined behaviour on the tested paths | the same tests under Miri | `cargo +nightly miri test` |

## Unit tests

A unit test is a function marked `#[test]`. By convention it lives in a child module marked
`#[cfg(test)]`, which is compiled only for `cargo test`. Being a child module, it can use the private
items of its parent.

- A test **fails** when it panics, or when it returns `Err` from a `Result` return type.
- `assert!(condition)`, `assert_eq!(left, right)` and `assert_ne!(left, right)` panic on failure; the
  last two print both values, which must implement `Debug` and `PartialEq`. Each takes an optional
  format string and arguments for extra context.
- `assert!(matches!(value, pattern))` checks a shape without needing `PartialEq`.
  `std::assert_matches!` (1.96) does the same and prints the value on failure.
- `#[should_panic(expected = "text")]` passes only if the test panics with a message that contains
  the text. Always give `expected`: without it any panic passes, including one from an unrelated bug.
- A test may return `Result<(), E>` (any `E: Debug`) and use `?`. Such a test cannot also be
  `#[should_panic]`: the compiler rejects the combination.
- `#[ignore = "reason"]` compiles the test but does not run it by default.

```rust
#[derive(Debug, PartialEq)]
pub enum ParseError {
    Empty,
    NotANumber(String),
    TooLarge(u32),
}

/// Parses a percentage such as `"42"` or `" 7 %"`.
pub fn parse_percent(text: &str) -> Result<u8, ParseError> {
    let digits = text.trim().trim_end_matches('%').trim_end();
    if digits.is_empty() {
        return Err(ParseError::Empty);
    }
    let value: u32 = digits
        .parse()
        .map_err(|_| ParseError::NotANumber(digits.to_owned()))?;
    u8::try_from(value)
        .ok()
        .filter(|v| *v <= 100)
        .ok_or(ParseError::TooLarge(value))
}

/// # Panics
///
/// Panics when `parts` is zero.
pub fn split_evenly(total: u32, parts: u32) -> u32 {
    assert!(parts != 0, "parts must not be zero");
    total / parts
}

fn clamp_percent(value: u32) -> u8 {
    u8::try_from(value.min(100)).unwrap_or(100)
}

/// A text bar of ten cells, such as `"####......"` for 40.
pub fn bar(value: u32) -> String {
    let filled = usize::from(clamp_percent(value) / 10);
    format!("{}{}", "#".repeat(filled), ".".repeat(10 - filled))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::assert_matches;

    #[test]
    fn parse_percent_accepts_a_trailing_percent_sign() {
        assert_eq!(parse_percent(" 7 %"), Ok(7));
    }

    #[test]
    fn parse_percent_rejects_a_value_above_100() {
        assert_eq!(parse_percent("101"), Err(ParseError::TooLarge(101)));
    }

    #[test]
    fn parse_percent_reports_the_text_that_is_not_a_number() {
        assert_matches!(parse_percent("abc"), Err(ParseError::NotANumber(text)) if text == "abc");
        assert!(matches!(parse_percent("  "), Err(ParseError::Empty)));
    }

    /// A test that returns `Result` can use `?`; an `Err` fails the test.
    #[test]
    fn parse_percent_accepts_the_boundaries() -> Result<(), ParseError> {
        let low = parse_percent("0")?;
        let high = parse_percent("100")?;
        assert_ne!(low, high, "boundaries must stay distinct");
        Ok(())
    }

    /// Private items of the parent module are reachable from here.
    #[test]
    fn clamp_percent_caps_at_100() {
        for (input, expected) in [(0, 0), (99, 99), (100, 100), (101, 100), (u32::MAX, 100)] {
            assert_eq!(clamp_percent(input), expected, "input was {input}");
        }
        assert_eq!(bar(40), "####......");
    }

    #[test]
    #[should_panic(expected = "must not be zero")]
    fn split_evenly_panics_on_zero_parts() {
        let _ = split_evenly(10, 0);
    }

    #[test]
    #[ignore = "takes minutes; run with -- --ignored"]
    fn parse_percent_survives_every_u32() {
        for value in 0..=u32::MAX {
            // Only a panic fails this test: most of these values are rightly an `Err`.
            let _ = parse_percent(&value.to_string());
        }
    }
}
```

Name a test after the behaviour it checks. The name is what a failed run prints.

## Running tests

`cargo test` builds and runs the unit tests of each target, each file in `tests/`, and the doc tests
of the library. Options before `--` go to Cargo; options after it go to the test binaries (libtest).

| Command | Effect |
|---|---|
| `cargo test` | unit, integration and doc tests of the current package |
| `cargo test --workspace --all-features` | the same for every workspace member, with all features on |
| `cargo test parse` | only tests whose path contains `parse` |
| `cargo test tests::parse_percent_accepts_the_boundaries -- --exact` | only the test with exactly that path |
| `cargo test -- --skip slow` | all tests except those whose path contains `slow` |
| `cargo test --lib` | unit tests of the library only |
| `cargo test --test api` | the integration test file `tests/api.rs` only |
| `cargo test --doc` | doc tests only |
| `cargo test -- --ignored` | only the `#[ignore]` tests; `--include-ignored` runs both kinds |
| `cargo test -- --no-capture` | do not capture what tests print; show it as it happens |
| `cargo test -- --show-output` | show the captured output of passing tests too, after the run |
| `cargo test -- --test-threads=1` | run the tests of each binary one at a time |
| `cargo test --no-run` | build the tests without running them |
| `cargo test --no-fail-fast` | keep going after a test binary fails |

- **`--all-targets` does not include doc tests.** It means `--lib --bins --tests --benches
  --examples`. A command that passes it needs `cargo test --doc` as well.
- **`--nocapture` is the old spelling.** The rustc book documents `--no-capture` and calls
  `--nocapture` a deprecated alias. The new spelling arrived in Rust 1.88 (release notes: "The
  libtest flag `--nocapture` is deprecated in favor of the more consistent `--no-capture` flag"), so
  a toolchain older than 1.88 accepts only `--nocapture`.
- **Tests of one binary run in parallel threads**, by default as many as
  `std::thread::available_parallelism` reports. Test order is not guaranteed. A test that needs
  `--test-threads=1` to pass shares state with another test: fix the sharing.
- **Output of a passing test is hidden.** A failing test's output is printed with the failure.
- Use the repo's own command when it has one (`.claude/brainiac/rust.md`, "Commands").

## Integration tests

Each `.rs` file directly in `tests/` is compiled as its own crate that depends on the library. It
sees only the public API. No `#[cfg(test)]` is needed there.

```text
my-crate/
├── Cargo.toml
├── src/lib.rs
└── tests/
    ├── api.rs            one test binary
    ├── cli.rs            another test binary
    └── common/
        └── mod.rs        shared helpers: a module, not a test binary
```

- **Shared helpers go in `tests/common/mod.rs`**, pulled in with `mod common;`. A file
  `tests/common.rs` would be compiled as a test binary of its own.
- **A crate with only `src/main.rs` cannot be tested this way**: there is no library for the test to
  import. Keep `main.rs` thin and put the logic in `src/lib.rs`.
- **To run the binary itself**, Cargo sets `CARGO_BIN_EXE_<name>` while compiling integration tests:
  `env!("CARGO_BIN_EXE_my-crate")` is the path of the built executable.

```rust
// not compiled: an integration test needs a package with a `tests/` directory.
// File tests/api.rs of a crate named `my_crate` that exports `parse_percent` (see "Unit tests").
use my_crate::{ParseError, parse_percent};

mod common; // tests/common/mod.rs

#[test]
fn every_sample_line_parses() {
    for line in common::sample_lines() {
        assert!(parse_percent(line).is_ok(), "line was {line:?}");
    }
}

#[test]
fn the_error_type_is_part_of_the_public_api() {
    assert_eq!(parse_percent(""), Err(ParseError::Empty));
}
```

## Doc tests

A code block in a doc comment is compiled and run by `cargo test` as a small program that uses the
crate from outside. So an example in the documentation cannot silently rot.

- The code is wrapped in `fn main() { ... }` unless it already has one.
- A line that starts with `# ` is compiled but hidden in the rendered documentation. Use it for set-up
  that would distract.
- To use `?`, end the example with a hidden line that fixes the error type, such as
  `# Ok::<(), std::num::ParseIntError>(())`.
- Attributes after the opening fence change how the block is treated:

| Attribute | The block must | Use for |
|---|---|---|
| (none) | compile and run without panicking | normal examples |
| `no_run` | compile; it is not run | examples that need a network, a file, a long time |
| `should_panic` | compile and panic | showing a documented panic |
| `compile_fail` | fail to compile | showing what the type system forbids |
| `ignore` | nothing: rustdoc skips it | an incomplete snippet or pseudocode that should keep Rust highlighting; a compiling example is better |

- **Only a library target has doc tests.** Examples in a binary crate's comments are not run.
- **Edition 2024** compiles the doc tests of a crate into one binary where it can; each still runs
  in its own process. A block marked `standalone_crate` is kept separate.

In the example below the crate is called `playground` because that is its name on the Rust Playground.

````rust
//! A tiny duration parser.

use std::num::ParseIntError;

/// Parses a duration written in seconds, such as `"90s"`, and returns the number of seconds.
///
/// # Examples
///
/// ```
/// use playground::parse_seconds;
///
/// assert_eq!(parse_seconds("90s")?, 90);
/// assert_eq!(parse_seconds(" 5 ")?, 5);
/// # Ok::<(), std::num::ParseIntError>(())
/// ```
///
/// # Errors
///
/// Returns the integer parsing error when the text is not a whole number of seconds.
///
/// ```
/// assert!(playground::parse_seconds("soon").is_err());
/// ```
pub fn parse_seconds(text: &str) -> Result<u64, ParseIntError> {
    text.trim().trim_end_matches('s').parse()
}

/// Returns `total / parts`.
///
/// # Panics
///
/// Panics when `parts` is zero.
///
/// ```should_panic
/// let _ = playground::per_part(10, 0);
/// ```
///
/// A `Seconds` value is not a plain number, so this does not compile:
///
/// ```compile_fail
/// let wait: playground::Seconds = 5;
/// ```
pub fn per_part(total: u64, parts: u64) -> u64 {
    assert!(parts != 0, "parts must not be zero");
    total / parts
}

/// A number of seconds.
pub struct Seconds(pub u64);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn per_part_rounds_down() {
        assert_eq!(per_part(10, 4), 2);
        assert_eq!(Seconds(3).0, 3);
    }
}
````

## Fixtures and test doubles without a framework

**A fixture is a function.** Write a helper that builds the value a group of tests needs and call it
at the top of each test. Each test then gets its own copy, so tests cannot affect one another.
Clean-up belongs in `Drop`, which also runs when the test fails by panicking.

- **Temporary files**: never a fixed path under `std::env::temp_dir()`. Tests run in parallel, and
  two tests (or two runs) that share a path interfere with each other. `tempfile::tempdir()` (crate
  `tempfile` 3) creates a uniquely named directory and removes it when the value is dropped.
- **Table-driven tests**: an array of inputs and expected outputs with one loop, as in
  `clamp_percent_caps_at_100` above. Put the input in the assertion message, so a failure says which
  row broke.

**A test double is another implementation of a trait.** Put the dependency behind a trait, take it as
a generic parameter or a `&dyn Trait`, and give the test a small hand-written implementation that
returns fixed answers and records what it was asked. No mocking crate is needed for that; `mockall`
(0.15) generates such types from a trait when the hand-written ones become repetitive.

```rust
use std::fs;
use std::io;
use std::path::Path;

/// The dependency, as the code under test sees it.
pub trait Mailer {
    fn send(&self, to: &str, subject: &str) -> Result<(), String>;
}

pub trait Clock {
    fn hour(&self) -> u8;
}

/// Sends a reminder to every address in the file, but not at night. Returns how many were sent.
pub fn send_reminders(list: &Path, mailer: &impl Mailer, clock: &impl Clock) -> io::Result<usize> {
    if !(8..20).contains(&clock.hour()) {
        return Ok(0);
    }
    let mut sent = 0;
    for address in fs::read_to_string(list)?
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
    {
        if mailer.send(address, "Reminder").is_ok() {
            sent += 1;
        }
    }
    Ok(sent)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use tempfile::TempDir;

    /// A fake that records every call and fails for one chosen address.
    #[derive(Default)]
    struct RecordingMailer {
        sent: RefCell<Vec<String>>,
        reject: Option<&'static str>,
    }

    impl Mailer for RecordingMailer {
        fn send(&self, to: &str, _subject: &str) -> Result<(), String> {
            if self.reject == Some(to) {
                return Err(format!("{to} bounced"));
            }
            self.sent.borrow_mut().push(to.to_owned());
            Ok(())
        }
    }

    struct FixedClock(u8);

    impl Clock for FixedClock {
        fn hour(&self) -> u8 {
            self.0
        }
    }

    /// The fixture: a private directory with an address list. The directory is deleted when the
    /// returned `TempDir` is dropped, also when the test panics.
    fn address_list(lines: &str) -> io::Result<(TempDir, std::path::PathBuf)> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("addresses.txt");
        fs::write(&path, lines)?;
        Ok((dir, path))
    }

    #[test]
    fn sends_to_every_address_during_the_day() -> io::Result<()> {
        let (_dir, list) = address_list("ada@example.org\n\ngrace@example.org\n")?;
        let mailer = RecordingMailer::default();

        let sent = send_reminders(&list, &mailer, &FixedClock(10))?;

        assert_eq!(sent, 2);
        assert_eq!(
            *mailer.sent.borrow(),
            ["ada@example.org", "grace@example.org"]
        );
        Ok(())
    }

    #[test]
    fn sends_nothing_at_night() -> io::Result<()> {
        let (_dir, list) = address_list("ada@example.org\n")?;
        let mailer = RecordingMailer::default();

        assert_eq!(send_reminders(&list, &mailer, &FixedClock(23))?, 0);
        assert!(mailer.sent.borrow().is_empty());
        Ok(())
    }

    #[test]
    fn a_bounced_address_is_not_counted() -> io::Result<()> {
        let (_dir, list) = address_list("ada@example.org\ngrace@example.org\n")?;
        let mailer = RecordingMailer {
            reject: Some("ada@example.org"),
            ..Default::default()
        };

        assert_eq!(send_reminders(&list, &mailer, &FixedClock(9))?, 1);
        Ok(())
    }

    #[test]
    fn a_missing_file_is_an_error() {
        let mailer = RecordingMailer::default();
        let result = send_reminders(Path::new("no/such/file.txt"), &mailer, &FixedClock(9));
        assert!(result.is_err_and(|error| error.kind() == io::ErrorKind::NotFound));
    }
}
```

Keep the fixture's guard (`_dir` above) in a named binding for the whole test. `let _ = ...` would
drop it, and delete the directory, at once.

Tests must not depend on process-wide state: the current directory, environment variables, global
statics. In edition 2024 `std::env::set_var` is `unsafe`: outside Windows it is sound only in a
single-threaded program, and the test harness runs tests on several threads.

## Async tests

A test function cannot be `async` by itself: something has to run the future. With Tokio that is
`#[tokio::test]`, which builds a new runtime for each test. Use the runtime the repo uses.

- The default is the **current-thread** runtime. `#[tokio::test(flavor = "multi_thread",
  worker_threads = 2)]` gives a multi-thread one, for code that needs real parallelism to show a bug.
- `#[tokio::test(start_paused = true)]` starts with Tokio's clock paused (it needs Tokio's
  `test-util` feature). Time then jumps forward whenever every task is waiting, so a test of a
  30-second timeout finishes at once and its timing is exact.
- Do not `sleep` to wait for another task. Await its `JoinHandle`, a channel or the future itself.

```rust
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::timeout;

/// Waits for the next message, but not longer than `patience`.
pub async fn next_or_default(inbox: &mut mpsc::Receiver<u32>, patience: Duration) -> u32 {
    match timeout(patience, inbox.recv()).await {
        Ok(Some(value)) => value,
        Ok(None) | Err(_) => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::time::Instant;

    #[tokio::test]
    async fn returns_the_message_when_one_is_waiting() {
        let (sender, mut inbox) = mpsc::channel(1);
        sender.send(7).await.expect("the receiver is alive");
        assert_eq!(
            next_or_default(&mut inbox, Duration::from_secs(30)).await,
            7
        );
    }

    /// Thirty virtual seconds pass; the test takes no real time.
    #[tokio::test(start_paused = true)]
    async fn gives_up_after_the_patience_runs_out() {
        let (_sender, mut inbox) = mpsc::channel::<u32>(1);
        let started = Instant::now();

        assert_eq!(
            next_or_default(&mut inbox, Duration::from_secs(30)).await,
            0
        );
        assert_eq!(started.elapsed(), Duration::from_secs(30));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn returns_the_default_when_the_sender_is_dropped() {
        let (sender, mut inbox) = mpsc::channel::<u32>(1);
        let closer = tokio::spawn(async move { drop(sender) });
        closer.await.expect("the task does not panic");
        assert_eq!(
            next_or_default(&mut inbox, Duration::from_secs(30)).await,
            0
        );
    }
}
```

## Property tests with `proptest`

A property test states a rule and lets the framework look for an input that breaks it. `proptest`
(current major version 1) generates the inputs from **strategies**, runs the test body for each (256
cases by default, `PROPTEST_CASES` overrides it), and on a failure **shrinks** the input to a smaller
one that still fails.

- Use `prop_assert!`, `prop_assert_eq!` and `prop_assert_ne!` in the body. They report a failure to
  the runner instead of panicking, which is what lets it shrink.
- `prop_assume!(condition)` rejects an input that does not apply.
- A failing case is saved in a file under `proptest-regressions/` (failure persistence). The
  proptest book says to add those files to source control.
- Good properties: a round trip (`decode(encode(x)) == x`), agreement with a simple reference
  implementation, an invariant of the result (sorted, same length), "never panics".

```rust
// not compiled: the Rust Playground does not carry `proptest`. API checked against
// docs.rs/proptest/1.12.0 (`proptest!`, `prop_assert*`, `prop_assume!`, `any`, `prop::collection::vec`).
// Dev-dependency: proptest = "1"
pub fn encode(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn decode(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(1000))]

        #[test]
        fn decoding_an_encoding_gives_the_input_back(bytes in prop::collection::vec(any::<u8>(), 0..64)) {
            prop_assert_eq!(decode(&encode(&bytes)), Some(bytes));
        }

        #[test]
        fn decode_never_panics(text in any::<String>()) {
            let _ = decode(&text);
        }

        #[test]
        fn encoding_doubles_the_length(bytes in prop::collection::vec(any::<u8>(), 0..64)) {
            prop_assert_eq!(encode(&bytes).len(), bytes.len() * 2);
        }

        #[test]
        fn the_mean_lies_between_the_two_values(a in 0_u32..1_000_000, b in 0_u32..1_000_000) {
            prop_assume!(a != b);
            let mean = a.midpoint(b);
            prop_assert!(a.min(b) <= mean && mean <= a.max(b));
        }
    }
}
```

## Snapshot tests

A snapshot test compares a value's rendered form with a reference stored in a file, and fails when
they differ. It suits output that is large or tedious to write by hand: generated code, error
messages, serialised structures. With `insta` (current major version 1), `assert_snapshot!` compares
a `Display` rendering and `assert_debug_snapshot!` a `Debug` rendering; the serialising macros such
as `assert_json_snapshot!` need the matching feature. References are `.snap` files in a `snapshots`
folder next to the test. When output changes, the new version is written beside the old one with a
`.new` extension, and `cargo insta review` (the optional `cargo-insta` tool) shows each difference to
accept or reject. Review every changed snapshot as carefully as a changed assertion: accepting a
change without reading it turns the test into a rubber stamp. Keep volatile data (timestamps, random
ids, absolute paths) out of the snapshot.

## Benchmarks with Criterion

The built-in `#[bench]` attribute is nightly-only. On stable, the usual tool is Criterion (crate
`criterion`, version 0.8). A benchmark is a file in `benches/` with the default harness switched off:

```toml
# Cargo.toml
[dev-dependencies]
criterion = "0.8"

[[bench]]
name = "encode"
harness = false
```

```rust
// not compiled: the Rust Playground does not carry `criterion`. API checked against
// docs.rs/criterion/0.8.2 and the crate's README. File benches/encode.rs; `my_crate::encode` is the
// function from the property-test example.
use std::hint::black_box;

use criterion::{BatchSize, BenchmarkId, Criterion, criterion_group, criterion_main};

fn bench_encode(c: &mut Criterion) {
    let mut group = c.benchmark_group("encode");
    for size in [16_usize, 1024, 65_536] {
        let input = vec![0xa5_u8; size];
        group.bench_with_input(BenchmarkId::from_parameter(size), &input, |b, input| {
            b.iter(|| my_crate::encode(black_box(input)));
        });
    }
    group.finish();
}

fn bench_sort(c: &mut Criterion) {
    c.bench_function("sort 1000 descending", |b| {
        // The set-up closure is not timed: each batch gets fresh unsorted input.
        b.iter_batched(
            || (0..1000_u32).rev().collect::<Vec<_>>(),
            |mut values| {
                values.sort_unstable();
                values
            },
            BatchSize::SmallInput,
        );
    });
}

criterion_group!(benches, bench_encode, bench_sort);
criterion_main!(benches);
```

- **Run with `cargo bench`.** Benchmarks build with the `bench` profile, which is optimised. A timing
  from a debug build says nothing.
- **`std::hint::black_box` (1.66), not `criterion::black_box`**: the latter is deprecated in
  Criterion 0.8 in favour of the standard one. Pass inputs through it so that the optimiser cannot
  compute the result at compile time. It is documented as best-effort.
- **Compare like with like**: same machine, same load, same input. Report the numbers and how they
  were measured (`.claude/rules/rust/performance.md`).

## Miri and the sanitizers

Both need a nightly toolchain. Installing one, or a component, changes the machine: that is the
user's decision (`.claude/brainiac/BRAINIAC.md`).

**Miri** interprets the program and reports undefined behaviour as it happens: out-of-bounds and
use-after-free accesses, misaligned or invalid values, data races, violations of the aliasing rules
(experimental), and memory leaks.

```bash
cargo +nightly miri test            # the test suite under Miri
cargo +nightly miri test parse      # the same filters as cargo test
cargo +nightly miri run             # a binary
```

- **It finds undefined behaviour only on the paths the tests execute.** Miri's own documentation: a
  finding means the code is unsound; no finding means that those executions were clean, not that the
  code is sound.
- Miri is an interpreter with no access to most platform APIs or to foreign code. Gate a test it
  cannot run with `#[cfg_attr(miri, ignore)]`; `cfg(miri)` is set under Miri.
- The component is installed with `rustup +nightly component add miri` (the user runs it).
- Every crate with `unsafe` code should have its tests run under Miri (foundation 1).

**Sanitizers** instrument a native build: AddressSanitizer for memory errors, ThreadSanitizer for
data races, MemorySanitizer for reads of uninitialised memory, LeakSanitizer for leaks. They work on
programs that call C or C++ code, which Miri cannot run. The flag is unstable
(`-Zsanitizer=...`), and the unstable book's example passes `--target` and `-Zbuild-std`:

```bash
RUSTFLAGS=-Zsanitizer=address cargo +nightly test -Zbuild-std --target x86_64-unknown-linux-gnu
```

Which sanitizer works on which target is listed in the unstable book's "sanitizer" chapter.

## Coverage, nextest and fuzzing

**Coverage with `cargo llvm-cov`** (a separate tool, version 0.9). It wraps `cargo test` and uses the
compiler's source-based coverage:

```bash
cargo llvm-cov                                   # run the tests, print a summary
cargo llvm-cov --html                            # write an HTML report
cargo llvm-cov --lcov --output-path lcov.info    # LCOV, for CI services
cargo llvm-cov nextest                           # run through cargo-nextest
```

Doc tests are not included by default; its `--doctests` option is marked unstable. Coverage shows
which code ran, not whether anything was asserted about it: use it to find untested code, not as a
target.

**`cargo nextest`** (a separate tool, version 0.9) is an alternative test runner: `cargo nextest run`.
It runs every test in its own process. **It does not run doc tests**; its documentation says to run
`cargo test --doc` as a separate step. Because each test is a process, state that tests share inside
one binary under `cargo test` (a global, a `OnceLock`) is not shared under nextest.

**Fuzzing with `cargo fuzz`** feeds a function with generated byte strings, guided by coverage, to
find inputs that panic or trip a sanitizer. It needs a nightly compiler. `cargo fuzz init` creates a
`fuzz/` directory; a target is a file under `fuzz/fuzz_targets/` built around
`fuzz_target!(|data: &[u8]| { ... })`, and `cargo fuzz run <target>` runs it. It fits
parsers and decoders of untrusted input. A property test covers much of the same ground on stable
Rust inside the normal test run.

Installing any of these tools (`cargo install ...`) is the user's call, as is adding them to CI.
