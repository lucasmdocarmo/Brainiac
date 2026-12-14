---
name: rust-idioms
description: Everyday Rust idioms with the Rust version each one needs - ownership, borrowing and lifetimes, smart pointers and interior mutability, traits and generics, impl Trait and dyn Trait, the standard conversion and comparison traits, error handling with Result, thiserror and anyhow, async code with Tokio, and testing from unit tests to property tests, benchmarks and Miri. Use when writing or reviewing Rust code and you need the idiomatic form, the fix for a borrow-checker error, or the version that stabilised a feature.
---

# Rust idioms

The idioms that make up day-to-day Rust, each tagged with the release that stabilised it when that is
later than Rust 1.56 (edition 2021): (1.65) means the idiom does not compile on an older toolchain.
Every example on this page is a complete program, compiled and run on the Rust Playground with stable
Rust 1.100.1, edition 2024, clean under Clippy 0.1.100 with its default lints and unchanged by rustfmt,
on 2026-12-07.

Before using a tagged idiom, check what the repo builds with: `edition` and `rust-version` in
`Cargo.toml`, and `rust-toolchain.toml`. Raising either is a task of its own
(`.claude/brainiac/BRAINIAC.md`). The short DO and DON'T rules are in `.claude/rules/`; this skill is the
reasoning and the worked examples behind them.

## Ownership and borrowing

| You want to | Write | Since |
|---|---|---|
| Hand a value over for good | `T` | |
| Let a function read it | `&T`: `&str`, `&[T]`, `&Path`, never `&String` or `&Vec<T>` | |
| Let a function change it in place | `&mut T` | |
| Return borrowed data in most calls, owned data in a few | `Cow<'_, T>` | |
| Several owners | `Rc<T>` on one thread, `Arc<T>` across threads; `Weak<T>` for back-references | |
| Change a value behind `&` | `Cell`, `RefCell` on one thread; `Mutex`, `RwLock`, atomics across threads | |
| A value set once, or built on first use | `OnceLock<T>`, `LazyLock<T>` (`OnceCell`, `LazyCell` on one thread) | 1.70, 1.80 |
| Borrow from spawned threads | `std::thread::scope` | 1.63 |
| Two `&mut` into one slice | `split_at_mut`, `get_disjoint_mut` | 1.86 for the second |

```rust
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::LazyLock;

static ALIASES: LazyLock<HashMap<&'static str, &'static str>> =
    LazyLock::new(|| HashMap::from([("colour", "color"), ("centre", "center")]));

/// Borrows the input when there is nothing to change; allocates only for a known alias.
fn canonical(word: &str) -> Cow<'_, str> {
    let lower = word.to_ascii_lowercase();
    match ALIASES.get(lower.as_str()) {
        Some(replacement) => Cow::Borrowed(replacement),
        None if lower == word => Cow::Borrowed(word),
        None => Cow::Owned(lower),
    }
}

/// Takes a slice, so it accepts a Vec, an array or part of either.
fn longest<'a>(words: &[&'a str]) -> Option<&'a str> {
    words.iter().copied().max_by_key(|word| word.len())
}

fn main() {
    assert!(matches!(canonical("tree"), Cow::Borrowed("tree")));
    assert!(matches!(canonical("Colour"), Cow::Borrowed("color")));
    assert!(matches!(canonical("Tree"), Cow::Owned(_)));

    assert_eq!(longest(&["fig", "banana", "kiwi"]), Some("banana"));
    assert_eq!(longest(&[]), None);
}
```

- **A borrow-checker error is a design question.** The usual fixes, by error code (E0382, E0499,
  E0502, E0505, E0507, E0515, E0597, E0716, E0373 and others), are in `references/ownership.md`.
- **Don't answer it with `.clone()`, `'static` or `unsafe`** added only to make the error go away.
- **`T: 'static` does not mean "lives for ever".** It means the type holds no short-lived borrow; every
  owned type satisfies it.
- **`Rc<RefCell<T>>` and `Arc<Mutex<T>>` are the last choice**, after one owner and message passing.

## Traits and generics

| You need | Use | Since |
|---|---|---|
| One body for many types, resolved at compile time | `fn f<T: Trait>(x: T)` or `fn f(x: impl Trait)` | |
| To return a type you cannot name | `-> impl Trait` | |
| Mixed types in one collection, or a choice at run time | `Box<dyn Trait>`, `&dyn Trait`, `Arc<dyn Trait>` | |
| A closed set of alternatives | an `enum` and `match` | |
| A type fixed by each implementation | an associated type (`Iterator::Item`) | |
| Many implementations for one type | a generic parameter on the trait (`From<T>`) | |
| A foreign trait on a foreign type | a newtype (the orphan rule forbids the direct `impl`) | |
| A conversion that cannot fail, or can | `From` (callers get `Into`), `TryFrom` | |
| An associated type that borrows from `self` | a generic associated type | 1.65 |
| An async method in a trait | `async fn`, or `fn f(&self) -> impl Future<Output = T> + Send` | 1.75 |
| A `&dyn Sub` as a `&dyn Super` | plain coercion (trait upcasting) | 1.86 |

- **"Dyn compatible" is the current name for "object safe".** A trait with an associated constant
  cannot be `dyn`. Nor can one with a generic method, an `async fn`, or a method returning `Self` or
  `impl Trait`, unless that method has `where Self: Sized`.
- **`Eq`, `Hash` and `Ord` must agree**: equal values hash equally, and `partial_cmp` returns
  `Some(cmp)`. Derive them together or write them together.
- **Implement `Deref` only for a type that acts as a pointer to, or an owner of, its target.** Not to
  make a newtype inherit methods.
- **Iterator adaptors are lazy.** Nothing runs until a `for` loop, `collect`, `sum` or another consumer.

## Error handling

| Situation | Use | Since |
|---|---|---|
| Absence that needs no explanation | `Option<T>` | |
| A failure the caller may meet | `Result<T, E>`, propagated with `?` | |
| A library's public error | a type implementing `std::error::Error`, by hand or with `thiserror` 2 | |
| An application that reports errors | `anyhow` 1 with `.with_context(...)` | |
| A bug: a broken invariant | `panic!`, or `expect("why it holds")` | |
| The process exit status | return `Result` or `ExitCode` from `main` | 1.61 |

```rust
use std::error::Error;
use std::fmt;
use std::num::ParseIntError;

#[derive(Debug)]
enum RangeError {
    Missing,
    Number(ParseIntError),
}

impl fmt::Display for RangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing => f.write_str("expected `start..end`"),
            Self::Number(_) => f.write_str("a bound is not a whole number"), // the cause is in source()
        }
    }
}

impl Error for RangeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Number(cause) => Some(cause),
            Self::Missing => None,
        }
    }
}

impl From<ParseIntError> for RangeError {
    fn from(cause: ParseIntError) -> Self {
        Self::Number(cause)
    }
}

fn parse_range(text: &str) -> Result<(u32, u32), RangeError> {
    let Some((start, end)) = text.split_once("..") else {
        return Err(RangeError::Missing); // let-else (1.65)
    };
    Ok((start.trim().parse()?, end.trim().parse()?)) // `?` converts ParseIntError through From
}

fn main() {
    assert!(matches!(parse_range("3..9"), Ok((3, 9))));
    assert!(matches!(parse_range("39"), Err(RangeError::Missing)));
    let error = parse_range("3..x").unwrap_err();
    assert_eq!(error.to_string(), "a bound is not a whole number");
    assert!(error.source().is_some());
}
```

- **No `unwrap`, `expect`, indexing, unchecked arithmetic or narrowing `as` on a path input can
  reach** (foundation 2). Use `?`, `get`, `checked_*`, `try_from`.
- **Libraries return typed errors; applications add context.** Never `anyhow::Error` in a library's API.
- **The cause goes in `source()` or in the message, not both.**
- **Decide what a panic elsewhere means**: `JoinHandle::join` returns `Err`, a `Mutex` is poisoned, and
  since 1.81 a panic that reaches an `extern "C"` boundary aborts the process.

## Async with Tokio

| You need | Use |
|---|---|
| Two futures at once on this task | `tokio::join!`, `tokio::try_join!` |
| Independent work | `tokio::spawn` (the future must be `Send + 'static`); keep the `JoinHandle` |
| A group of tasks | `tokio::task::JoinSet` |
| The first of several events | `tokio::select!`, with cancellation-safe branches |
| A time limit | `tokio::time::timeout` |
| A work queue with backpressure | `tokio::sync::mpsc::channel(n)` |
| One reply; every event to everyone; the latest value | `oneshot`; `broadcast`; `watch` |
| Blocking or CPU-heavy work | `tokio::task::spawn_blocking` |
| Stop many tasks and wait for them | `CancellationToken` and `TaskTracker` (crate `tokio-util` 0.7) |
| A closure that awaits and borrows its captures | `async \|x\| { ... }` with `AsyncFn*` bounds (1.85) |

```rust
use std::time::Duration;
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};
use tokio_util::sync::CancellationToken;

async fn probe(id: u32, delay_ms: u64, stop: CancellationToken) -> Option<u32> {
    tokio::select! {
        () = stop.cancelled() => None, // told to stop: give up cleanly
        () = sleep(Duration::from_millis(delay_ms)) => Some(id),
    }
}

#[tokio::main(flavor = "current_thread", start_paused = true)] // virtual time: needs `test-util`
async fn main() {
    let stop = CancellationToken::new();
    let mut probes = JoinSet::new();
    for (id, delay_ms) in [(1, 10), (2, 20), (3, 60_000)] {
        probes.spawn(probe(id, delay_ms, stop.clone())); // owned arguments: Send + 'static
    }

    let mut answered = Vec::new();
    // One time limit for the whole collection, not one for each probe.
    let in_time = timeout(Duration::from_millis(100), async {
        while let Some(joined) = probes.join_next().await {
            answered.extend(joined.ok().flatten());
        }
    })
    .await;
    assert!(in_time.is_err()); // probe 3 is still waiting

    stop.cancel();
    while let Some(joined) = probes.join_next().await {
        assert_eq!(joined.ok().flatten(), None); // probe 3 stopped on request
    }
    assert_eq!(answered, [1, 2]);
}
```

- **Calling an `async fn` runs nothing.** The body runs when the future is awaited or spawned.
- **Never block in async code**: no blocking I/O, `std::thread::sleep` or long computation in a task.
- **Never hold a `std::sync::Mutex` guard across an `.await`.** Otherwise the std mutex is the right
  one; Tokio's documentation says so. `tokio::sync::Mutex` is for a guard that must cross an `.await`.
- **A branch that loses a `select!` is dropped.** Use only cancellation-safe futures in a `select!`
  loop, and pin a future that must keep its progress between iterations.
- **A dropped `JoinHandle` detaches the task**: its result and its panic go unseen.

## Testing

| You want to check | Write | Run |
|---|---|---|
| A function, private items included | `#[test]` in `#[cfg(test)] mod tests` | `cargo test` |
| The public API | a file in `tests/` (each is its own crate) | `cargo test --test name` |
| A documentation example | a code block in `///` | `cargo test --doc` |
| An async function | `#[tokio::test]` | `cargo test` |
| A rule over all inputs | `proptest` 1 | `cargo test` |
| Speed | Criterion 0.8 in `benches/` | `cargo bench` |
| Undefined behaviour in `unsafe` code | the same tests | `cargo +nightly miri test` |

- **`cargo test --all-targets` and `cargo nextest run` skip doc tests.** Add `cargo test --doc`.
- **Tests run in parallel threads.** No fixed temporary paths, no shared global state, no `sleep` to
  wait for another task.
- **Give `#[should_panic]` an `expected` text**, and test the `Err` paths as carefully as the `Ok` ones.
- **A clean Miri run covers only the paths the tests execute.**

## Newer syntax worth knowing

| Feature | Since | Note |
|---|---|---|
| `let ... else` | 1.65 | early exit when a pattern does not match |
| `#[expect(lint, reason = "...")]` | 1.81 | like `#[allow]`, but warns when the lint no longer fires |
| `impl Trait + use<'a, T>` | 1.82 | states exactly what a returned `impl Trait` captures |
| Edition 2024 | 1.85 | returned `impl Trait` captures all lifetimes in scope; shorter temporary scopes in `if let` and tail expressions; `unsafe extern` blocks; `std::env::set_var` is `unsafe` |
| `let` chains: `if let Some(x) = a && x > 0` | 1.88 | edition 2024 only |
| `if let` guards on `match` arms | 1.95 | |
| `std::assert_matches!` | 1.96 | |

```rust
/// `#42` is a number, a word starting with a letter is a name, anything else is rejected.
fn classify(text: &str) -> Option<String> {
    let text = text.trim();
    // A `let` chain (1.88, edition 2024): patterns and conditions in one `if`.
    if let Some(digits) = text.strip_prefix('#')
        && let Ok(number) = digits.parse::<u32>()
    {
        return Some(format!("number {number}"));
    }
    match text.chars().next() {
        // An `if let` guard (1.95): the arm applies only if the inner pattern matches too.
        Some(first)
            if let Some(rest) = text.strip_prefix(first)
                && first.is_alphabetic() =>
        {
            Some(format!("name {}{rest}", first.to_uppercase()))
        }
        _ => None,
    }
}

fn main() {
    assert_eq!(classify(" #42 ").as_deref(), Some("number 42"));
    assert_eq!(classify("rust").as_deref(), Some("name Rust"));
    assert_eq!(classify("#x"), None);
}
```

## Reference files

| File | What it holds |
|---|---|
| `references/ownership.md` | moves, `Copy` and `Clone`, borrowing rules, slices, lifetimes and elision, `'static`, `Cow`, `Box`, `Rc`, `Arc`, `Weak`, `Drop`, interior mutability, self-referential structs, and a table of borrow-checker errors with the fix for each |
| `references/traits.md` | defining traits, generics and bounds, `impl Trait`, `dyn Trait` and dyn compatibility, associated types, blanket impls, coherence and the orphan rule, newtypes, conversion traits, iterators, operators, `Default`, `Display` and `Debug`, `Eq`/`Hash`/`Ord` consistency, GATs, `async fn` in traits, const generics, marker traits |
| `references/error-handling.md` | `Result` and `?`, combinators, error types by hand, `thiserror`, `anyhow`, boxed errors, when to panic, the `unwrap` policy, `#[must_use]`, `main` and `ExitCode`, panics across threads and FFI |
| `references/async.md` | futures and the runtime, tasks and `JoinSet`, `select!` and cancellation safety, timeouts, channels, mutexes, blocking work, streams, structured shutdown, `Pin`, async closures, async methods in traits |
| `references/testing.md` | unit, integration and doc tests, `cargo test` options, fixtures and test doubles, async tests, `proptest`, `insta`, Criterion, Miri and sanitizers, coverage, nextest, fuzzing |

## Related skills

- `rust-design-patterns-std` (`.claude/skills/rust-design-patterns-std/SKILL.md`): the standard library
  in depth (collections, iterators, strings, smart pointers, I/O, threads) with what each costs on a hot
  path, design patterns as Rust writes them, and Rust for C++ engineers.
- `advanced-rust-engineering` (`.claude/skills/advanced-rust-engineering/SKILL.md`): systems-level Rust
  beyond these idioms: `unsafe` and FFI, memory layout, atomics, runtime internals, performance tuning.
