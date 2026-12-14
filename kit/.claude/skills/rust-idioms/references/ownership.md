# Ownership, borrowing and lifetimes

Who owns a value, who may look at it, and for how long: moves and copies, references and slices,
lifetimes, `Cow`, the shared-ownership pointers, interior mutability, `Box`, and the borrow-checker
errors with the usual fix for each. A version in brackets, such as (1.70), is the Rust release that
stabilised the item; no tag means it predates Rust 1.56 (edition 2021).

Every example is a complete program. Each one was compiled and run on the Rust Playground with stable
Rust 1.100.1, edition 2024, passed Clippy 0.1.100 with its default lints and is left unchanged by
rustfmt, on 2026-12-07. The error codes in the last section were confirmed by compiling a failing
snippet for each on Rust 1.100.0.

## Which type says what

| You want to | Write | Since |
|---|---|---|
| Hand a value over for good | `T` (a move) | |
| Let a function read it | `&T`; for text `&str`, for a sequence `&[T]`, for a path `&Path` | |
| Let a function change it in place | `&mut T` | |
| Return something that is borrowed in most calls and built in a few | `Cow<'_, T>` | |
| One owner, value on the heap | `Box<T>` | |
| Several owners, one thread | `Rc<T>`, and `Weak<T>` for back-references | |
| Several owners, several threads | `Arc<T>`, and `sync::Weak<T>` | |
| Change a value behind `&`, one thread | `Cell<T>`, `RefCell<T>` | |
| Change a value behind `&`, several threads | `Mutex<T>`, `RwLock<T>`, an atomic | |
| Set a value once, read it many times | `OnceCell<T>` or `OnceLock<T>`; `LazyCell` or `LazyLock` when the initialiser is fixed | 1.70; 1.80 |

## Moves, `Copy` and `Clone`

Assigning a value, passing it by value or returning it **moves** it: the source may not be used again
(error E0382). The destructor runs once, for the final owner. A move copies at most the value's own
bytes: for a `Vec`, the pointer, length and capacity, not the elements.

- **`Copy`** types are duplicated instead of moved, and always by a plain bit copy: the behaviour cannot
  be customised. A type can be `Copy` only if all its fields are, and not if it implements `Drop`
  (E0184). Integers, floats, `bool`, `char`, shared references `&T` and tuples or arrays of `Copy`
  types are `Copy`. `&mut T`, `String`, `Vec<T>` and `Box<T>` are not.
- **`Clone`** is an explicit `.clone()` that may do any amount of work: `String::clone` allocates and
  copies the text, `Rc::clone` only increments a counter.
- **A closure borrows what it uses by default.** `move` makes it take ownership, which a closure that
  outlives the current function needs (a spawned thread, a returned closure).
- **Values are dropped in a fixed order.** Local variables go in reverse order of declaration; the
  fields of a struct go in declaration order.

```rust
#[derive(Debug, Clone, Copy, PartialEq)]
struct Celsius(f64); // one f64: cheap to copy, no resource to release

#[derive(Debug, Clone, PartialEq)]
struct Reading {
    sensor: String, // owns a heap buffer, so Reading cannot be Copy
    value: Celsius,
}

fn warmest(readings: Vec<Reading>) -> Option<Reading> {
    // Takes ownership of the vector; `into_iter` moves each element out of it.
    readings
        .into_iter()
        .max_by(|a, b| a.value.0.total_cmp(&b.value.0))
}

fn main() {
    let freezing = Celsius(0.0);
    let copy = freezing; // Copy: both names stay usable
    assert_eq!(freezing, copy);

    let hall = Reading {
        sensor: String::from("hall"),
        value: Celsius(19.5),
    };
    let attic = Reading {
        sensor: String::from("attic"),
        value: Celsius(27.0),
    };
    let backup = hall.clone(); // an explicit deep copy

    let all = vec![hall, attic]; // `hall` and `attic` are moved into the vector
    let top = warmest(all); // `all` is moved into the function
    assert_eq!(top.map(|r| r.sensor), Some(String::from("attic")));

    // Destructuring moves the fields out; `backup` as a whole is no longer usable.
    let Reading { sensor, value } = backup;
    assert_eq!((sensor.as_str(), value), ("hall", Celsius(19.5)));

    // Replace a value behind `&mut` instead of moving out of it.
    let mut log = vec![String::from("started")];
    let previous = std::mem::take(&mut log); // leaves an empty Vec behind
    assert_eq!((previous.len(), log.len()), (1, 0));

    // A `move` closure owns its captures and can outlive this scope.
    let prefix = String::from("sensor/");
    let topic = move |name: &str| format!("{prefix}{name}");
    assert_eq!(topic("attic"), "sensor/attic");
}
```

### Taking `self` by value

A method that takes `self` consumes the object. That is the natural shape for a conversion (`into_`
methods) and for a builder whose `build` is the last call.

```rust
#[derive(Debug, PartialEq)]
struct Request {
    url: String,
    retries: u8,
    headers: Vec<(String, String)>,
}

#[derive(Debug)]
struct RequestBuilder {
    url: String,
    retries: u8,
    headers: Vec<(String, String)>,
}

impl RequestBuilder {
    fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            retries: 0,
            headers: Vec::new(),
        }
    }

    #[must_use]
    fn retries(mut self, retries: u8) -> Self {
        self.retries = retries;
        self
    }

    #[must_use]
    fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    /// Consumes the builder: its fields are moved into the request, not cloned.
    fn build(self) -> Request {
        Request {
            url: self.url,
            retries: self.retries,
            headers: self.headers,
        }
    }
}

fn main() {
    let request = RequestBuilder::new("https://example.org/items")
        .retries(3)
        .header("accept", "application/json")
        .build();
    assert_eq!(request.retries, 3);
    assert_eq!(request.headers.len(), 1);
    assert!(request.url.ends_with("/items"));
}
```

## Borrowing and slices

Two rules, checked at compile time:

1. At any moment a value has either any number of shared references (`&T`) or exactly one mutable
   reference (`&mut T`).
2. A reference never outlives the value it points to.

A borrow lasts until the last use of the reference, not until the end of the block. So a `&mut` borrow
may start as soon as the earlier `&` borrows are no longer used.

A **slice** is a borrowed view of a run of elements: `&[T]` into an array or `Vec<T>`, `&str` into
UTF-8 text. Take slices as parameters (`&str`, `&[T]`), not `&String` or `&Vec<T>`: a slice accepts
more callers and loses nothing.

```rust
/// Borrows the text and returns a view into it: nothing is allocated.
fn first_word(text: &str) -> &str {
    text.split_whitespace().next().unwrap_or("")
}

fn mean(samples: &[f64]) -> Option<f64> {
    if samples.is_empty() {
        return None;
    }
    Some(samples.iter().sum::<f64>() / samples.len() as f64)
}

fn clamp_all(samples: &mut [f64], limit: f64) {
    for sample in samples.iter_mut() {
        *sample = sample.min(limit);
    }
}

fn main() {
    let title = String::from("release notes for May");
    assert_eq!(first_word(&title), "release"); // &String coerces to &str
    assert_eq!(first_word("  "), "");

    let mut samples = vec![1.0, 9.0, 4.0, 2.0];
    let peak = samples.iter().copied().fold(f64::MIN, f64::max); // the shared borrow ends here
    clamp_all(&mut samples, 5.0); // so a mutable borrow is allowed
    assert_eq!((peak, samples[1]), (9.0, 5.0));
    assert_eq!(mean(&samples[..2]), Some(3.0)); // a sub-slice
    assert_eq!(mean(&[]), None);

    // Two mutable references into one slice: split it, so the compiler sees they are disjoint.
    let (left, right) = samples.split_at_mut(2);
    std::mem::swap(&mut left[0], &mut right[1]);
    assert_eq!(samples, [2.0, 5.0, 4.0, 1.0]);

    // By index (1.86): an Err when the indices overlap or are out of bounds.
    if let Ok([a, b]) = samples.get_disjoint_mut([0, 3]) {
        *a += *b;
    }
    assert_eq!(samples[0], 3.0);
    assert!(samples.get_disjoint_mut([1, 1]).is_err());

    // Checked access instead of indexing.
    assert_eq!(samples.first(), Some(&3.0));
    assert_eq!(samples.get(10), None);
    assert_eq!(title.get(0..7), Some("release"));
}
```

- **Indexing panics** when out of range, and `&text[a..b]` also panics when `a` or `b` is not on a
  character boundary. On a path input can reach, use `get` (`.claude/brainiac/rust.md`, foundation 2).
- **Don't keep a reference into a collection across a call that can grow it.** `push` may reallocate;
  the borrow checker rejects this (E0502). Keep an index, or copy the element out.

## Lifetimes

A lifetime names how long a reference is valid. Annotations do not change how long anything lives:
they tell the compiler how the lifetimes in a signature relate, so it can check both the function and
its callers.

**Elision.** Most signatures need no annotation, because three rules fill them in:

1. Each elided lifetime in the parameters becomes its own lifetime parameter.
2. If the parameters use exactly one lifetime, the elided output lifetimes get that one.
3. If the receiver is `&self` or `&mut self`, the elided output lifetimes get the receiver's.

When the rules leave an output lifetime undecided, the compiler asks for an annotation (E0106).

**`'static`** means two different things:

- `&'static T` is a reference valid for the rest of the program: a string literal, a `static`, a
  leaked allocation.
- `T: 'static` is a bound: the type holds no reference shorter than `'static`. Every type that owns
  all its data satisfies it (`String`, `Vec<u8>`, `i32`). It does not mean the value lives forever.
  `std::thread::spawn` and `tokio::spawn` require it because the new thread or task may outlive the
  caller.

```rust
use std::collections::HashMap;

/// Two reference parameters and a returned reference: elision cannot choose, so the signature says
/// that the result borrows from both arguments.
fn longer<'a>(left: &'a str, right: &'a str) -> &'a str {
    if left.len() >= right.len() {
        left
    } else {
        right
    }
}

/// The result borrows only from `text`; `separator` may be a shorter-lived value.
fn before<'a>(text: &'a str, separator: &str) -> &'a str {
    text.split(separator).next().unwrap_or(text)
}

/// A struct that holds a reference is generic over that reference's lifetime.
struct Tokens<'a> {
    rest: &'a str,
}

impl<'a> Tokens<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            rest: text.trim_start(),
        }
    }

    /// Returns `&'a str`, not a borrow of `self`: a token stays valid after the Tokens value is gone.
    fn next_token(&mut self) -> Option<&'a str> {
        if self.rest.is_empty() {
            return None;
        }
        let end = self
            .rest
            .find(char::is_whitespace)
            .unwrap_or(self.rest.len());
        let (token, rest) = self.rest.split_at(end);
        self.rest = rest.trim_start();
        Some(token)
    }
}

/// Edition 2024: a returned `impl Trait` captures every lifetime in scope, here the borrow of
/// `counts`, with no extra annotation. `+ use<..>` (1.82) narrows what is captured.
fn frequent(counts: &HashMap<String, u32>, at_least: u32) -> impl Iterator<Item = &str> {
    counts
        .iter()
        .filter(move |(_, n)| **n >= at_least)
        .map(|(word, _)| word.as_str())
}

fn spawn_report<T: std::fmt::Debug + Send + 'static>(value: T) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || format!("{value:?}"))
}

fn main() {
    assert_eq!(longer("pear", "fig"), "pear");

    let line = String::from("retries=3");
    let name = {
        let separator = String::from("=");
        before(&line, &separator) // `separator` is dropped here; `name` borrows only `line`
    };
    assert_eq!(name, "retries");

    let first = {
        let mut tokens = Tokens::new("  load  the file ");
        tokens.next_token()
    }; // `tokens` is gone, the token still borrows the literal
    assert_eq!(first, Some("load"));

    let counts = HashMap::from([(String::from("a"), 3), (String::from("b"), 1)]);
    assert_eq!(frequent(&counts, 2).collect::<Vec<_>>(), ["a"]);

    // An owned String is `'static` as a bound, although it is created and destroyed at run time.
    let report = spawn_report(String::from("owned")).join();
    assert_eq!(report.ok().as_deref(), Some("\"owned\""));
}
```

- **Return an owned value when no parameter can lend the data.** A reference to a local cannot be
  returned (E0515).
- **Don't add `'static` to make an error go away.** It forbids every borrowed argument. Ask first
  whether the callee really keeps the value beyond the call.
- **Edition 2024 shortened two temporary scopes.** Temporaries in the tail expression of a block are
  dropped before the block's local variables, and temporaries in an `if let` condition are dropped
  before the `else` branch runs. Code that relied on a lock guard or a `RefCell` borrow living longer
  behaves differently after a migration from edition 2021.

## `Cow`: borrow when possible, own when needed

`Cow<'a, B>` holds either `Borrowed(&'a B)` or `Owned(...)`. It dereferences to the borrowed form, so
readers do not care which one they got. `to_mut()` clones into the owned form the first time it is
called on a borrowed value; `into_owned()` gives the owned value, cloning only if it was borrowed.

```rust
use std::borrow::Cow;

/// Replaces tabs with single spaces. Allocates only when the input contains a tab.
fn untabbed(line: &str) -> Cow<'_, str> {
    if line.contains('\t') {
        Cow::Owned(line.replace('\t', " "))
    } else {
        Cow::Borrowed(line)
    }
}

/// Accepts borrowed or owned input and edits it only when needed.
fn ensure_trailing_slash(mut path: Cow<'_, str>) -> Cow<'_, str> {
    if !path.ends_with('/') {
        path.to_mut().push('/'); // clones here if the value was borrowed
    }
    path
}

fn main() {
    assert!(matches!(untabbed("a b"), Cow::Borrowed("a b")));
    assert!(matches!(untabbed("a\tb"), Cow::Owned(_)));
    assert_eq!(untabbed("a\tb").len(), 3); // used as a &str through Deref

    assert!(matches!(
        ensure_trailing_slash(Cow::Borrowed("logs/")),
        Cow::Borrowed(_)
    ));
    let fixed = ensure_trailing_slash(Cow::Borrowed("logs"));
    assert_eq!(fixed, "logs/");
    let owned: String = fixed.into_owned();
    assert_eq!(owned.len(), 5);
}
```

## `Box`, `Rc`, `Arc` and `Weak`

- **`Box<T>`** owns one heap value. Use it for a recursive type (the size would otherwise be
  infinite), for a trait object (`Box<dyn Trait>`), or to move a large value without copying its bytes.
- **`Rc<T>`** is shared ownership counted without atomics. It is neither `Send` nor `Sync`: the
  compiler rejects sending one to another thread (E0277).
- **`Arc<T>`** counts atomically. It is `Send` and `Sync` when `T` is both. It shares the value; it
  does not make it mutable. For shared mutation put a `Mutex`, an `RwLock` or an atomic inside.
- **`Weak<T>`** observes without owning. `upgrade()` returns `None` once the last strong owner is
  gone. Two strong pointers that refer to each other are never freed: make the back-reference `Weak`.
- **`Rc::clone(&x)`** and `Arc::clone(&x)` are the conventional spelling: the reader sees that only a
  counter changes.
- `Rc::new_cyclic` and `Arc::new_cyclic` (1.60) build a value that holds a `Weak` to itself.
  `Rc::make_mut` and `Arc::make_mut` give `&mut T`, cloning the value first if it is shared.

```rust
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::{Arc, Mutex};
use std::thread;

/// A recursive type needs indirection: `Box` gives the variant a known size.
enum Expr {
    Number(i64),
    Add(Box<Expr>, Box<Expr>),
    Negate(Box<Expr>),
}

fn eval(expr: &Expr) -> i64 {
    match expr {
        Expr::Number(n) => *n,
        Expr::Add(left, right) => eval(left) + eval(right),
        Expr::Negate(inner) => -eval(inner),
    }
}

struct Folder {
    name: String,
    parent: RefCell<Weak<Folder>>, // a child observes its parent: no cycle
    children: RefCell<Vec<Rc<Folder>>>, // a parent owns its children
}

fn add_child(parent: &Rc<Folder>, name: &str) -> Rc<Folder> {
    let child = Rc::new(Folder {
        name: name.to_owned(),
        parent: RefCell::new(Rc::downgrade(parent)),
        children: RefCell::new(Vec::new()),
    });
    parent.children.borrow_mut().push(Rc::clone(&child));
    child
}

fn path(folder: &Folder) -> String {
    match folder.parent.borrow().upgrade() {
        Some(parent) => format!("{}/{}", path(&parent), folder.name),
        None => folder.name.clone(),
    }
}

fn main() {
    let sum = Expr::Add(
        Box::new(Expr::Number(7)),
        Box::new(Expr::Negate(Box::new(Expr::Number(2)))),
    );
    assert_eq!(eval(&sum), 5);

    let root = Rc::new(Folder {
        name: String::from("root"),
        parent: RefCell::new(Weak::new()),
        children: RefCell::new(Vec::new()),
    });
    let docs = add_child(&root, "docs");
    assert_eq!(path(&docs), "root/docs");
    assert_eq!((Rc::strong_count(&docs), Rc::weak_count(&root)), (2, 1));
    drop(root); // the only strong owner of the root
    assert_eq!(path(&docs), "docs"); // the weak pointer no longer upgrades

    // Shared between threads: Arc for ownership, Mutex for mutation.
    let totals = Arc::new(Mutex::new(Vec::new()));
    let workers: Vec<_> = (1..=3_u32)
        .map(|id| {
            let totals = Arc::clone(&totals);
            thread::spawn(move || {
                let mut guard = totals
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                guard.push(id * 10);
            })
        })
        .collect();
    for worker in workers {
        assert!(worker.join().is_ok());
    }
    let mut seen = totals
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    seen.sort_unstable();
    assert_eq!(seen, [10, 20, 30]);

    // Threads that end before the data does can simply borrow it (1.63): no Arc, no 'static.
    let words = ["alpha", "beta", "gamma"];
    let lengths: usize = thread::scope(|scope| {
        let handles: Vec<_> = words.iter().map(|w| scope.spawn(move || w.len())).collect();
        handles.into_iter().filter_map(|h| h.join().ok()).sum()
    });
    assert_eq!(lengths, 14);
}
```

### `Drop` and scope-bound clean-up

A type that owns a resource releases it in `Drop::drop`, which runs when the owner goes out of scope,
on every exit path including `?` and a panic that unwinds. `drop(value)` ends a value early. Most code
never writes `Drop`: `Vec`, `String`, `File`, `MutexGuard` and the pointers above already clean up.

```rust
use std::cell::RefCell;

/// Records a line when created and another when dropped.
struct Span<'a> {
    name: &'static str,
    log: &'a RefCell<Vec<String>>,
}

impl<'a> Span<'a> {
    fn enter(name: &'static str, log: &'a RefCell<Vec<String>>) -> Self {
        log.borrow_mut().push(format!("enter {name}"));
        Self { name, log }
    }
}

impl Drop for Span<'_> {
    fn drop(&mut self) {
        self.log.borrow_mut().push(format!("exit {}", self.name));
    }
}

fn parse(text: &str, log: &RefCell<Vec<String>>) -> Result<u32, std::num::ParseIntError> {
    let _span = Span::enter("parse", log); // `_span` lives to the end of the function
    let value = text.trim().parse::<u32>()?; // an early return still runs the destructor
    Ok(value * 2)
}

fn main() {
    let log = RefCell::new(Vec::new());
    assert_eq!(parse(" 21 ", &log), Ok(42));
    assert!(parse("x", &log).is_err());
    assert_eq!(
        *log.borrow(),
        ["enter parse", "exit parse", "enter parse", "exit parse"]
    );
}
```

Bind a guard to a name such as `_span`. A bare `_` does not bind: `let _ = Span::enter(...)` drops the
guard at once.

## Interior mutability

Interior mutability moves the "one writer or many readers" rule from compile time to run time, or
replaces it with a lock. Use it when a value must change behind a shared reference: a cache, a
counter, shared state. It is not a way around a borrow error in ordinary code.

| Type | Threads | How it keeps the rule | Notes | Since |
|---|---|---|---|---|
| `Cell<T>` | one (not `Sync`) | never hands out a reference to the content | `get` needs `T: Copy`; `set`, `replace` and `take` work for any `T` | |
| `RefCell<T>` | one (not `Sync`) | counts borrows at run time | `borrow_mut` panics while another borrow is alive; `try_borrow_mut` returns `Err` | |
| `OnceCell<T>` | one (not `Sync`) | can be written once | `get_or_init` | 1.70 |
| `LazyCell<T>` | one (not `Sync`) | runs its initialiser on first access | | 1.80 |
| `Mutex<T>` | many (`Sync` when `T: Send`) | blocks until the lock is free | poisoned when a holder panics; `Mutex::new` is `const` (1.63), so it can initialise a `static` | |
| `RwLock<T>` | many (`Sync` when `T: Send + Sync`) | many readers or one writer | which side has priority depends on the operating system | |
| `OnceLock<T>` | many | can be written once | the usual type for a global set at run time | 1.70 |
| `LazyLock<T>` | many | runs its initialiser on first access | the usual type for a lazily built `static` | 1.80 |
| `AtomicU64`, `AtomicBool`, ... | many | single atomic operations | for counters and flags | |

```rust
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, OnceLock, RwLock};

/// Single-threaded: a memoising lookup behind `&self`.
struct Squares {
    calls: Cell<u32>,
    cache: RefCell<HashMap<u64, u64>>,
    label: OnceCell<String>,
}

impl Squares {
    fn get(&self, n: u64) -> u64 {
        self.calls.set(self.calls.get() + 1);
        *self.cache.borrow_mut().entry(n).or_insert(n * n) // the borrow ends with this statement
    }

    fn label(&self) -> &str {
        self.label
            .get_or_init(|| format!("{} cached", self.cache.borrow().len()))
    }
}

// Thread-safe globals, with no `static mut` and no extra crate.
static REQUESTS: AtomicU64 = AtomicU64::new(0);
static RECENT: Mutex<Vec<String>> = Mutex::new(Vec::new()); // const constructor (1.63)
static LIMITS: RwLock<(u32, u32)> = RwLock::new((1, 100));
static BUILD: OnceLock<String> = OnceLock::new(); // set once at run time (1.70)
static UNITS: LazyLock<HashMap<&'static str, u32>> = // built on first use (1.80)
    LazyLock::new(|| HashMap::from([("kb", 1_000), ("mb", 1_000_000)]));

fn record(path: &str) {
    REQUESTS.fetch_add(1, Ordering::Relaxed);
    let mut recent = RECENT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    recent.push(path.to_owned());
}

fn main() {
    let squares = Squares {
        calls: Cell::new(0),
        cache: RefCell::new(HashMap::new()),
        label: OnceCell::new(),
    };
    assert_eq!((squares.get(12), squares.get(12)), (144, 144));
    assert_eq!(squares.calls.get(), 2);
    assert_eq!(squares.label(), "1 cached");

    // The run-time check: a second mutable borrow is refused while the first is alive.
    let first = squares.cache.borrow_mut();
    assert!(squares.cache.try_borrow_mut().is_err());
    drop(first);
    assert!(squares.cache.try_borrow_mut().is_ok());

    record("/health");
    record("/items");
    assert_eq!(REQUESTS.load(Ordering::Relaxed), 2);
    assert_eq!(RECENT.lock().map(|recent| recent.len()).unwrap_or(0), 2);

    if let Ok(mut limits) = LIMITS.write() {
        limits.1 = 500;
    }
    assert_eq!(LIMITS.read().map(|limits| *limits).ok(), Some((1, 500)));

    assert_eq!(BUILD.get_or_init(|| String::from("dev")), "dev");
    assert!(BUILD.set(String::from("release")).is_err()); // already set
    assert_eq!(UNITS.get("mb"), Some(&1_000_000));
}
```

- **Keep a `RefCell` borrow as short as one statement.** A `borrow_mut()` that is still alive when the
  same cell is borrowed again is a panic at run time, not a compile error.
- **`Rc<RefCell<T>>` and `Arc<Mutex<T>>` are the last choice.** First try one owner that passes
  `&mut T` down, or message passing.
- **Never hold a `std::sync::Mutex` guard across an `.await`** (`references/async.md`).
- `static mut` is not needed for any of this. In edition 2024 taking a reference to a `static mut` is
  a deny-by-default lint (`static_mut_refs`).

## Self-referential structs

A struct cannot hold a reference into one of its own fields in safe Rust. No lifetime can be written
for it, and a move of the struct would copy the bytes and leave the reference pointing at the old
location. `Pin` does not solve this by itself: it only promises that a value will not move again, and
building a self-referential type on that promise takes `unsafe` code.

The usual answers, in order of preference:

1. **Store positions, not references.** Keep the owner and an index or a `Range<usize>` into it, and
   produce the reference on demand.
2. **Split the owner from the view.** The caller keeps the `String`; the parsed structure borrows it
   with a lifetime parameter (`Tokens<'a>` above).
3. **Share the owner** with `Rc` or `Arc`, and keep positions next to it.
4. Only when none of these fits, a reviewed crate or `unsafe` code under the rules of foundation 1 in
   `.claude/brainiac/rust.md`.

```rust
use std::ops::Range;

/// Owns the text and remembers where each field is. No lifetime parameter, freely movable.
struct Record {
    line: String,
    fields: Vec<Range<usize>>,
}

impl Record {
    fn parse(line: String) -> Self {
        let mut fields = Vec::new();
        let mut start = 0;
        for (index, byte) in line.bytes().enumerate() {
            if byte == b',' {
                fields.push(start..index);
                start = index + 1;
            }
        }
        fields.push(start..line.len());
        Self { line, fields }
    }

    /// The reference is created here, tied to `&self`, and cannot outlive the record.
    fn field(&self, index: usize) -> Option<&str> {
        self.line.get(self.fields.get(index)?.clone())
    }
}

fn main() {
    let record = Record::parse(String::from("7,Ada,London"));
    let moved = record; // moving it is fine: the ranges are plain numbers
    assert_eq!(moved.field(1), Some("Ada"));
    assert_eq!(moved.field(2), Some("London"));
    assert_eq!(moved.field(3), None);
}
```

## Borrow-checker errors and their usual fix

Read the whole diagnostic first: it names the borrow, the conflicting use and often the fix. `rustc
--explain E0502` prints the long explanation for a code.

| Code | The compiler says | Usual cause | Usual fix |
|---|---|---|---|
| E0382 | use of moved value | used after an assignment, a by-value call or `for x in v` moved it | borrow (`&v`, `for x in &v`); clone only when two owners are needed |
| E0499 | cannot borrow as mutable more than once at a time | two live `&mut` to the same value, often through two `&mut self` methods | finish with the first before taking the second; `split_at_mut`, `get_disjoint_mut` (1.86); borrow the fields directly |
| E0502 | cannot borrow as mutable because it is also borrowed as immutable | a reference into a collection is still used after the collection is changed | copy the element out, or use an index; change after the last read |
| E0505 | cannot move out of a value because it is borrowed | a move while a reference is still used later | move after the last use of the reference, or clone what the reference was for |
| E0506 | cannot assign to a value because it is borrowed | an assignment while a reference is still used later | as E0505 |
| E0507 | cannot move out of a value which is behind a reference | `let x = r.field;`, `*r` or `v[i]` for a type that is not `Copy` | borrow it (`&r.field`), `clone()`, `std::mem::take`, `Option::take`, or consume the owner (`into_iter`) |
| E0509 | cannot move out of a type that implements `Drop` | moving a field out of such a struct | `std::mem::take` the field, or borrow it |
| E0515 | cannot return a reference to a local variable | returning `&local` or a view of a value built in the function | return the owned value; `Cow` when it is sometimes borrowed |
| E0597 | borrowed value does not live long enough | the reference is used after the scope of its owner | declare the owner in the outer scope, or move the value out |
| E0716 | temporary value dropped while borrowed | `let t = make_string().trim();` | bind the temporary first: `let s = make_string(); let t = s.trim();` |
| E0106 | missing lifetime specifier | a returned reference and no elision rule that applies | name the lifetime that links the result to its source, or return an owned value |
| E0373 | closure may outlive the current function | `thread::spawn(\|\| ...)` that borrows a local | `move` the value in, or `std::thread::scope` (1.63) to borrow |
| E0521 | borrowed data escapes outside of the function | a short borrow stored somewhere longer-lived | store an owned value, or give both the same lifetime parameter |
| E0310 | the parameter type may not live long enough | a generic `T` put in `Box<dyn Trait>` or sent to a thread | add `T: 'static` when the value really is kept; otherwise carry the lifetime (`Box<dyn Trait + 'a>`) |
| E0596 | cannot borrow as mutable | the binding or the reference is not `mut` | `let mut`, or take `&mut T` |
| E0594 | cannot assign to data behind a `&` reference | writing through a shared reference | take `&mut T`; interior mutability only if the design calls for it |
| E0277 | `Rc<T>` cannot be sent between threads safely | an `Rc` or `RefCell` captured by a spawned thread | `Arc`, with `Mutex` or `RwLock` for mutation |

Three "fixes" that are almost always wrong: a `.clone()` added only to silence the error, a `'static`
bound added only to silence the error, and `unsafe`. The first two hide a design question; the third
turns a compile error into undefined behaviour (`.claude/brainiac/rust.md`, foundation 1).

The program below is the corrected form of six of these errors.

```rust
use std::thread;

struct Inbox {
    unread: u32,
    subjects: Vec<String>,
}

impl Inbox {
    /// E0507: take the value out from behind `&mut self` by leaving a default in its place.
    fn drain(&mut self) -> Vec<String> {
        self.unread = 0;
        std::mem::take(&mut self.subjects)
    }
}

/// E0515: the label is built here, so it is returned by value.
fn label(id: u32) -> String {
    format!("job-{id}")
}

fn main() {
    // E0382: iterate over a borrow so the vector is still usable afterwards.
    let names = vec![String::from("ada"), String::from("grace")];
    let mut total = 0;
    for name in &names {
        total += name.len();
    }
    assert_eq!((total, names.len()), (8, 2));

    // E0502: copy the element out before changing the vector.
    let mut scores = vec![3, 1, 2];
    let first = scores[0];
    scores.push(first * 2);
    assert_eq!(scores, [3, 1, 2, 6]);

    // E0499: borrow two different fields directly instead of calling two `&mut self` methods.
    let mut inbox = Inbox {
        unread: 1,
        subjects: vec![String::from("hello")],
    };
    let (unread, subjects) = (&mut inbox.unread, &mut inbox.subjects);
    subjects.push(String::from("re: hello"));
    *unread += 1;
    assert_eq!(inbox.unread, 2);
    assert_eq!(inbox.drain().len(), 2);
    assert!(inbox.subjects.is_empty());

    // E0716: give the temporary a name so that it outlives the view into it.
    let padded = String::from("  report  ");
    let trimmed = padded.trim();
    assert_eq!(trimmed, "report");

    // E0373: move the value into the thread, or borrow it from a scoped thread.
    let owned = label(7);
    let moved = thread::spawn(move || owned.len()).join();
    assert_eq!(moved.ok(), Some(5));
    let borrowed = thread::scope(|scope| scope.spawn(|| padded.len()).join());
    assert_eq!(borrowed.ok(), Some(10));
}
```
